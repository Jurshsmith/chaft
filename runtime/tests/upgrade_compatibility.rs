#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;

use chaft_runtime::{CURRENT_STORAGE_FORMAT_VERSION, LocalRuntime, RuntimeError};
use chaft_store::{EVENT_STORE_SCHEMA_VERSION, EventStore};
use chaft_types::{ChannelId, WorkspaceId};
use rusqlite::{Connection, params};

#[test]
fn legacy_canary_v0_data_dir_upgrades_losslessly_with_automatic_pre_upgrade_snapshot() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path();

    // 1. Seed a realistic runtime with workspace, channel, encrypted message, and OpenMLS group.
    let runtime = LocalRuntime::open(data_dir, None).unwrap();
    let created = runtime
        .create_workspace("Upgrade Continuity", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "Pre-upgrade encrypted hello",
        )
        .unwrap();
    let _mls = runtime
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    let original_events = EventStore::open(&runtime.paths().event_store)
        .unwrap()
        .list_events_for_workspace(&workspace_id.0)
        .unwrap();
    let db_path = runtime.paths().event_store.clone();
    let format_path = runtime.paths().storage_format_file();
    drop(runtime);

    // 2. Rewrite `events.db` into an exact legacy v0.1.0-canary.4 shape (user_version = 0,
    //    no `raw_signable_bytes`, no `schema_migrations`, no `storage-format.json`).
    fs::remove_file(&format_path).unwrap();
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{suffix}", db_path.display()));
    }
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE events (
                event_id TEXT PRIMARY KEY NOT NULL,
                workspace_id TEXT NOT NULL,
                channel_id TEXT,
                author_device_id TEXT NOT NULL,
                physical_ms INTEGER NOT NULL,
                logical INTEGER NOT NULL,
                self_contained_signature_valid INTEGER,
                event_json BLOB NOT NULL
            );
            ",
        )
        .unwrap();
        for event in &original_events {
            let json = serde_json::to_vec(event).unwrap();
            conn.execute(
                "
                INSERT INTO events (
                    event_id, workspace_id, channel_id, author_device_id,
                    physical_ms, logical, self_contained_signature_valid, event_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)
                ",
                params![
                    event.event_id.0,
                    event.event.workspace_id.0,
                    event.event.channel_id.as_ref().map(|id| id.0.as_str()),
                    event.event.author_device_id.0,
                    event.event.timestamp.physical_ms,
                    event.event.timestamp.logical,
                    json,
                ],
            )
            .unwrap();
        }
        conn.pragma_update(None, "user_version", 0).unwrap();
    }
    fs::write(data_dir.join("desktop.json"), b"{\"theme\":\"dark\"}\n").unwrap();

    // 3. Re-open with the upgraded runtime: must auto-snapshot and migrate cleanly.
    let upgraded = LocalRuntime::open(data_dir, None).unwrap();
    let status = upgraded.storage_format_status().unwrap();
    assert_eq!(
        status.storage_format_version,
        CURRENT_STORAGE_FORMAT_VERSION
    );
    assert_eq!(
        status.sqlite_events_schema_version,
        EVENT_STORE_SCHEMA_VERSION
    );
    assert_eq!(status.pre_upgrade_snapshot_count, 1);
    let snapshot_name = status.latest_pre_upgrade_snapshot.unwrap();
    let snapshot_dir = upgraded.paths().backups_dir().join(&snapshot_name);
    assert!(snapshot_dir.join("events.db").is_file());
    assert!(snapshot_dir.join("device.json").is_file());
    assert!(snapshot_dir.join("desktop.json").is_file());
    assert!(snapshot_dir.join("snapshot-manifest.json").is_file());

    // 4. Verify 100% message decryption and new encrypted writes succeed after migration.
    let snapshot = upgraded
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    assert!(snapshot.timeline.iter().any(|row| row.message_id.as_deref()
        == Some(sent.message_id.as_str())
        && row.body.contains("Pre-upgrade encrypted hello")));
    let post_upgrade = upgraded
        .send_message(workspace_id.clone(), channel_id, "Post-upgrade message")
        .unwrap();
    assert!(!post_upgrade.event_id.is_empty());

    // 5. Clean upgrade shutdown WAL checkpoint succeeds.
    assert!(upgraded.prepare_for_upgrade_shutdown().unwrap());
}

#[test]
fn forward_compatible_storage_format_envelope_is_not_downgraded_on_open() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path();

    let runtime = LocalRuntime::open(data_dir, None).unwrap();
    let format_path = runtime.paths().storage_format_file();
    drop(runtime);

    // Format version 3 with minReaderVersion == CURRENT_STORAGE_FORMAT_VERSION (2) is
    // forward-compatible and must open cleanly without downgrading any version field.
    let forward_envelope = serde_json::json!({
        "envelopeVersion": 1,
        "storageFormatVersion": CURRENT_STORAGE_FORMAT_VERSION + 1,
        "minReaderVersion": CURRENT_STORAGE_FORMAT_VERSION,
        "lastWriterAppVersion": "2.0.0",
        "sqliteEventsSchemaVersion": EVENT_STORE_SCHEMA_VERSION,
        "sqliteSearchSchemaVersion": 5,
        "openmlsStorageVersion": 4,
        "createdAtMs": 100,
        "lastMigratedAtMs": 200
    });
    fs::write(
        &format_path,
        serde_json::to_vec_pretty(&forward_envelope).unwrap(),
    )
    .unwrap();

    let reopened = LocalRuntime::open(data_dir, None).unwrap();
    let status = reopened.storage_format_status().unwrap();
    assert_eq!(
        status.storage_format_version,
        CURRENT_STORAGE_FORMAT_VERSION + 1
    );
    assert_eq!(status.min_reader_version, CURRENT_STORAGE_FORMAT_VERSION);
    assert_eq!(
        status.sqlite_events_schema_version,
        EVENT_STORE_SCHEMA_VERSION
    );
    assert_eq!(status.sqlite_search_schema_version, 5);
    assert_eq!(status.openmls_storage_version, 4);
}

#[test]
fn newer_storage_format_refuses_open_without_mutating_disk() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path();

    let runtime = LocalRuntime::open(data_dir, None).unwrap();
    let format_path = runtime.paths().storage_format_file();
    let db_path = runtime.paths().event_store.clone();
    drop(runtime);

    let future_envelope = serde_json::json!({
        "envelopeVersion": 1,
        "storageFormatVersion": 99,
        "minReaderVersion": 99,
        "lastWriterAppVersion": "9.9.9",
        "sqliteEventsSchemaVersion": 99,
        "sqliteSearchSchemaVersion": 1,
        "openmlsStorageVersion": 9,
        "createdAtMs": 1,
        "lastMigratedAtMs": 2
    });
    let future_bytes = serde_json::to_vec_pretty(&future_envelope).unwrap();
    fs::write(&format_path, &future_bytes).unwrap();
    let db_before = fs::read(&db_path).unwrap();

    let result = LocalRuntime::open(data_dir, None);
    assert!(matches!(
        result,
        Err(RuntimeError::NewerStorageFormat {
            found_format_version: 99,
            min_reader_version: 99,
            ..
        })
    ));
    assert_eq!(fs::read(&format_path).unwrap(), future_bytes);
    assert_eq!(fs::read(&db_path).unwrap(), db_before);
}

#[test]
fn encrypted_full_backup_and_restore_preserves_messages_keys_and_config() {
    let source_dir = tempfile::tempdir().unwrap();
    let backup_dir = tempfile::tempdir().unwrap();
    let restore_dir = tempfile::tempdir().unwrap();
    let backup_file = backup_dir.path().join("chaft-backup.json");

    let source = LocalRuntime::open(source_dir.path(), None).unwrap();
    let created = source
        .create_workspace("Backup Verification", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = source
        .send_message(
            workspace_id.clone(),
            channel_id,
            "Secret message preserved in encrypted backup",
        )
        .unwrap();
    fs::write(
        source.paths().data_dir.join("desktop.json"),
        b"{\"theme\":\"midnight\"}\n",
    )
    .unwrap();

    let exported = source
        .export_encrypted_backup(&backup_file, "correct-horse-battery-staple", true)
        .unwrap();
    assert!(exported.file_count >= 3);
    let disk_bytes = fs::read(&backup_file).unwrap();
    assert!(disk_bytes.starts_with(b"CHFTBK01"));
    assert_eq!(exported.ciphertext_bytes, disk_bytes.len());
    assert_eq!(
        exported.archive_blake3,
        blake3::hash(&disk_bytes).to_hex().to_string()
    );
    // Compact binary container must stay compact (not 10x JSON-expanded).
    let events_db_len = fs::metadata(&source.paths().event_store).unwrap().len() as usize;
    assert!(
        disk_bytes.len() < events_db_len.saturating_mul(2).saturating_add(16 * 1024),
        "expected compact backup archive, got {} bytes for {} byte events.db",
        disk_bytes.len(),
        events_db_len
    );
    drop(source);

    // Wrong passphrase must fail cleanly and leave restore target empty with no staging residue.
    let bad_restore_parent = tempfile::tempdir().unwrap();
    let bad_restore_target = bad_restore_parent.path().join("bad-restore");
    assert!(
        LocalRuntime::restore_encrypted_backup(
            &backup_file,
            &bad_restore_target,
            "wrong-passphrase",
        )
        .is_err()
    );
    assert!(!bad_restore_target.exists());
    assert!(
        fs::read_dir(bad_restore_parent.path())
            .unwrap()
            .next()
            .is_none()
    );

    // Tampered ciphertext must fail cleanly and leave no staging or partial target files.
    let corrupt_file = backup_dir.path().join("corrupt.chaft-backup");
    let mut tampered = disk_bytes.clone();
    let last = tampered.last_mut().unwrap();
    *last ^= 0xFF;
    fs::write(&corrupt_file, &tampered).unwrap();
    let corrupt_target = bad_restore_parent.path().join("corrupt-target");
    assert!(
        LocalRuntime::restore_encrypted_backup(
            &corrupt_file,
            &corrupt_target,
            "correct-horse-battery-staple",
        )
        .is_err()
    );
    assert!(!corrupt_target.exists());
    assert!(
        fs::read_dir(bad_restore_parent.path())
            .unwrap()
            .next()
            .is_none()
    );

    // Correct passphrase restores everything into a fresh directory.
    let restored_summary = LocalRuntime::restore_encrypted_backup(
        &backup_file,
        restore_dir.path(),
        "correct-horse-battery-staple",
    )
    .unwrap();
    assert_eq!(restored_summary.restored_file_count, exported.file_count);
    assert_eq!(
        fs::read_to_string(restore_dir.path().join("desktop.json")).unwrap(),
        "{\"theme\":\"midnight\"}\n"
    );

    let reopened = LocalRuntime::open(restore_dir.path(), None).unwrap();
    let snapshot = reopened.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert!(snapshot.timeline.iter().any(|row| {
        row.message_id.as_deref() == Some(sent.message_id.as_str())
            && row
                .body
                .contains("Secret message preserved in encrypted backup")
    }));
}

#[test]
fn encrypted_backup_rejects_destination_inside_data_dir_and_preserves_invite_dirs() {
    let source_dir = tempfile::tempdir().unwrap();
    let backup_dir = tempfile::tempdir().unwrap();
    let restore_dir = tempfile::tempdir().unwrap();

    let source = LocalRuntime::open(source_dir.path(), None).unwrap();
    let _ = source.create_workspace("Extra Dirs", "general").unwrap();
    fs::create_dir_all(source.paths().data_dir.join("invite-claims")).unwrap();
    fs::write(
        source
            .paths()
            .data_dir
            .join("invite-claims")
            .join("claim.json"),
        b"{\"claim\":1}",
    )
    .unwrap();
    fs::create_dir_all(source.paths().data_dir.join("join-request-inbox")).unwrap();
    fs::write(
        source
            .paths()
            .data_dir
            .join("join-request-inbox")
            .join("req.json"),
        b"{\"req\":1}",
    )
    .unwrap();

    // Destination inside data_dir (both direct and nested non-existent subdir) must be rejected.
    let inside_direct = source.paths().data_dir.join("backup.chaft-backup");
    assert!(matches!(
        source.export_encrypted_backup(&inside_direct, "valid-passphrase", false),
        Err(RuntimeError::BackupDestinationInsideRuntime)
    ));
    let inside_nested = source
        .paths()
        .data_dir
        .join("nested-nonexistent")
        .join("backup.chaft-backup");
    assert!(matches!(
        source.export_encrypted_backup(&inside_nested, "valid-passphrase", false),
        Err(RuntimeError::BackupDestinationInsideRuntime)
    ));
    assert!(!source.paths().data_dir.join("nested-nonexistent").exists());

    // Destination targeting an existing directory must be rejected.
    assert!(matches!(
        source.export_encrypted_backup(backup_dir.path(), "valid-passphrase", false),
        Err(RuntimeError::BackupDestinationUnsafe)
    ));

    // Export outside data_dir includes invite-claims and join-request-inbox.
    let backup_file = backup_dir.path().join("with-extra-dirs.chaft-backup");
    source
        .export_encrypted_backup(&backup_file, "valid-passphrase", false)
        .unwrap();
    drop(source);

    let restored_target = restore_dir.path().join("restored");
    LocalRuntime::restore_encrypted_backup(&backup_file, &restored_target, "valid-passphrase")
        .unwrap();
    assert_eq!(
        fs::read(restored_target.join("invite-claims").join("claim.json")).unwrap(),
        b"{\"claim\":1}"
    );
    assert_eq!(
        fs::read(restored_target.join("join-request-inbox").join("req.json")).unwrap(),
        b"{\"req\":1}"
    );
}

#[test]
fn concurrent_open_during_key_rotations_preserves_committed_keys() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path().to_path_buf();

    let runtime = LocalRuntime::open(&data_dir, None).unwrap();
    let created = runtime
        .create_workspace("Concurrent Open", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_reader = std::sync::Arc::clone(&stop);
    let reader_dir = data_dir.clone();
    let reader = std::thread::spawn(move || {
        while !stop_reader.load(std::sync::atomic::Ordering::Relaxed) {
            let opened = LocalRuntime::open(&reader_dir, None).unwrap();
            assert!(!opened.device_id().0.is_empty());
        }
    });

    for index in 0..8 {
        runtime.rotate_workspace_key(workspace_id.clone()).unwrap();
        runtime
            .send_message(
                workspace_id.clone(),
                channel_id.clone(),
                format!("after rotation {index}"),
            )
            .unwrap();
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    reader.join().unwrap();

    let final_runtime = LocalRuntime::open(&data_dir, None).unwrap();
    let snapshot = final_runtime
        .decrypted_workspace_snapshot(workspace_id)
        .unwrap();
    for index in 0..8 {
        let needle = format!("after rotation {index}");
        assert!(snapshot.timeline.iter().any(|row| row.body == needle));
    }
}
