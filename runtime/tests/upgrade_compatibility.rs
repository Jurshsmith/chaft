#![allow(clippy::unwrap_used, clippy::panic)]

use std::fs;

use chaft_runtime::{CURRENT_STORAGE_FORMAT_VERSION, LocalRuntime, RuntimeError};
use chaft_store::{EVENT_STORE_SCHEMA_VERSION, EventStore};
use chaft_types::{ChannelId, MessageId, WorkspaceId};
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

    // 3. Re-open concurrently as desktop startup does. Both readers must share one snapshot.
    let barrier = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        let opens: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    LocalRuntime::open(data_dir, None).unwrap();
                })
            })
            .collect();
        for opened in opens {
            opened.join().unwrap();
        }
    });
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

fn copy_dir_tree(src: &std::path::Path, dst: &std::path::Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let file_type = entry.file_type().unwrap();
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_tree(&entry.path(), &target);
        } else if file_type.is_file() {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn local_runtime_open_recovers_crash_wal_and_refuses_newer_schema_crash_wal_without_mutating() {
    let live_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(live_dir.path(), None).unwrap();
    let created = runtime.create_workspace("Crash WAL", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            channel_id,
            "Uncheckpointed crash WAL message",
        )
        .unwrap();
    let live_db = runtime.paths().event_store.clone();
    let live_wal = live_dir.path().join("events.db-wal");
    drop(runtime);

    // Hold a live WAL connection with autocheckpoint disabled so a new WAL frame exists without
    // checkpointing into events.db, then copy events.db + events.db-wal WITHOUT events.db-shm.
    let conn = Connection::open(&live_db).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO local_state_entries (namespace, entry_key, schema_version, payload, updated_at_ms) VALUES ('test', 'wal', 1, X'01', 1)",
        [],
    )
    .unwrap();
    assert!(fs::metadata(&live_wal).unwrap().len() > 0);

    let crashed_ok_dir = tempfile::tempdir().unwrap();
    copy_dir_tree(
        &live_dir.path().join("keys"),
        &crashed_ok_dir.path().join("keys"),
    );
    fs::copy(
        live_dir.path().join("device.json"),
        crashed_ok_dir.path().join("device.json"),
    )
    .unwrap();
    fs::copy(
        live_dir.path().join("storage-format.json"),
        crashed_ok_dir.path().join("storage-format.json"),
    )
    .unwrap();
    fs::copy(&live_db, crashed_ok_dir.path().join("events.db")).unwrap();
    fs::copy(&live_wal, crashed_ok_dir.path().join("events.db-wal")).unwrap();
    assert!(!crashed_ok_dir.path().join("events.db-shm").exists());

    let recovered = LocalRuntime::open(crashed_ok_dir.path(), None).unwrap();
    let snapshot = recovered
        .decrypted_workspace_snapshot(workspace_id)
        .unwrap();
    assert!(snapshot.timeline.iter().any(|row| {
        row.message_id.as_deref() == Some(sent.message_id.as_str())
            && row.body.contains("Uncheckpointed crash WAL message")
    }));

    // Now write user_version = 99 ONLY in the uncheckpointed WAL and verify LocalRuntime::open
    // refuses it with NewerStorageFormat without mutating events.db, events.db-wal, or creating -shm.
    conn.pragma_update(None, "user_version", 99).unwrap();
    let crashed_newer_dir = tempfile::tempdir().unwrap();
    copy_dir_tree(
        &live_dir.path().join("keys"),
        &crashed_newer_dir.path().join("keys"),
    );
    fs::copy(
        live_dir.path().join("device.json"),
        crashed_newer_dir.path().join("device.json"),
    )
    .unwrap();
    fs::copy(&live_db, crashed_newer_dir.path().join("events.db")).unwrap();
    fs::copy(&live_wal, crashed_newer_dir.path().join("events.db-wal")).unwrap();
    drop(conn);

    let newer_db = crashed_newer_dir.path().join("events.db");
    let newer_wal = crashed_newer_dir.path().join("events.db-wal");
    let newer_shm = crashed_newer_dir.path().join("events.db-shm");
    let db_before = fs::read(&newer_db).unwrap();
    let wal_before = fs::read(&newer_wal).unwrap();
    assert!(!newer_shm.exists());

    let err = LocalRuntime::open(crashed_newer_dir.path(), None);
    assert!(matches!(
        err,
        Err(RuntimeError::NewerStorageFormat {
            min_reader_version: 99,
            ..
        })
    ));
    assert_eq!(fs::read(&newer_db).unwrap(), db_before);
    assert_eq!(fs::read(&newer_wal).unwrap(), wal_before);
    assert!(!newer_shm.exists());
}

#[test]
fn search_index_rebuild_backfills_after_write_first_and_across_multiple_workspaces() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();

    let ws_a = runtime.create_workspace("Alpha Space", "general").unwrap();
    let ws_b = runtime.create_workspace("Beta Space", "general").unwrap();
    let ws_a_id = WorkspaceId(ws_a.workspace_id);
    let ch_a_id = ChannelId(ws_a.channel_id);
    let ws_b_id = WorkspaceId(ws_b.workspace_id);
    let ch_b_id = ChannelId(ws_b.channel_id);

    runtime
        .send_message(
            ws_a_id.clone(),
            ch_a_id.clone(),
            "alpha historical searchable needle",
        )
        .unwrap();
    runtime
        .send_message(
            ws_b_id.clone(),
            ch_b_id.clone(),
            "beta historical searchable needle",
        )
        .unwrap();
    let doomed_b = runtime
        .send_message(ws_b_id.clone(), ch_b_id.clone(), "beta doomed needle")
        .unwrap();

    assert_eq!(
        runtime
            .search_workspace_messages(ws_a_id.clone(), "alpha")
            .unwrap()
            .hits
            .len(),
        1
    );
    assert_eq!(
        runtime
            .search_workspace_messages(ws_b_id.clone(), "beta")
            .unwrap()
            .hits
            .len(),
        2
    );

    // Simulate a newer-schema search.db that must be rebuilt.
    let search_db = runtime.paths().search_index.clone();
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{suffix}", search_db.display()));
    }
    {
        let conn = Connection::open(&search_db).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
    }

    // Write-first BEFORE any search: send in Workspace A and delete in Workspace B.
    runtime
        .send_message(
            ws_a_id.clone(),
            ch_a_id.clone(),
            "alpha post-rebuild searchable needle",
        )
        .unwrap();
    runtime
        .delete_message(ws_b_id.clone(), MessageId(doomed_b.message_id))
        .unwrap();

    // Searching Workspace A must backfill historical + new messages.
    let hits_a = runtime
        .search_workspace_messages(ws_a_id.clone(), "alpha")
        .unwrap();
    assert_eq!(hits_a.hits.len(), 2);
    assert!(
        hits_a
            .hits
            .iter()
            .any(|hit| hit.body.contains("alpha historical searchable needle"))
    );
    assert!(
        hits_a
            .hits
            .iter()
            .any(|hit| hit.body.contains("alpha post-rebuild searchable needle"))
    );

    // Searching Workspace B afterwards must ALSO backfill Workspace B independently.
    let hits_b = runtime
        .search_workspace_messages(ws_b_id.clone(), "beta")
        .unwrap();
    assert_eq!(hits_b.hits.len(), 1);
    assert!(
        hits_b.hits[0]
            .body
            .contains("beta historical searchable needle")
    );

    // Corrupt search.db, perform a write-first send in Workspace B, reopen runtime, and verify both
    // workspaces backfill cleanly across restarts.
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{suffix}", search_db.display()));
    }
    fs::write(&search_db, b"corrupt search index bytes").unwrap();
    runtime
        .send_message(ws_b_id.clone(), ch_b_id, "beta post-corrupt needle")
        .unwrap();
    drop(runtime);

    let reopened = LocalRuntime::open(tempdir.path(), None).unwrap();
    let reopened_b = reopened.search_workspace_messages(ws_b_id, "beta").unwrap();
    assert_eq!(reopened_b.hits.len(), 2);
    let reopened_a = reopened
        .search_workspace_messages(ws_a_id, "alpha")
        .unwrap();
    assert_eq!(reopened_a.hits.len(), 2);
}

#[test]
fn encrypted_backup_enforces_export_restore_size_caps_and_normalizes_dot_restore_targets() {
    let source_dir = tempfile::tempdir().unwrap();
    let backup_dir = tempfile::tempdir().unwrap();
    let restore_parent = tempfile::tempdir().unwrap();

    let source = LocalRuntime::open(source_dir.path(), None).unwrap();
    let created = source.create_workspace("Size And Dot", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let sent = source
        .send_message(workspace_id.clone(), channel_id, "Dot target message")
        .unwrap();

    // 1. Per-entry cap (512 MiB): exporting with an oversized blob must fail before archiving.
    let blobs_dir = source.paths().blob_store.clone();
    fs::create_dir_all(&blobs_dir).unwrap();
    let huge_blob = blobs_dir.join("oversized.blob");
    let huge_file = fs::File::create(&huge_blob).unwrap();
    huge_file.set_len(512 * 1024 * 1024 + 1).unwrap();
    drop(huge_file);

    let rejected_backup = backup_dir.path().join("rejected.chaft-backup");
    assert!(matches!(
        source.export_encrypted_backup(&rejected_backup, "size-cap-passphrase", true),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "encrypted backup entry",
            ..
        })
    ));
    assert!(!rejected_backup.exists());
    fs::remove_file(&huge_blob).unwrap();

    // 2. Cumulative cap (1 GiB): 3 x 400 MiB blobs are each under 512 MiB but sum to 1.2 GiB.
    for index in 0..3 {
        let blob_path = blobs_dir.join(format!("cumulative_{index}.blob"));
        let file = fs::File::create(&blob_path).unwrap();
        file.set_len(400 * 1024 * 1024).unwrap();
    }
    assert!(matches!(
        source.export_encrypted_backup(&rejected_backup, "size-cap-passphrase", true),
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "encrypted backup extracted payload",
            ..
        })
    ));
    assert!(!rejected_backup.exists());

    // 3. Exporting without blobs succeeds even while oversized blobs exist on disk.
    let backup_file = backup_dir.path().join("clean.chaft-backup");
    source
        .export_encrypted_backup(&backup_file, "size-cap-passphrase", false)
        .unwrap();
    drop(source);

    // 4. Restore into an existing empty target with trailing `/.` must stage in its parent, not
    //    inside the target directory.
    let existing_target = restore_parent.path().join("existing-target");
    fs::create_dir_all(&existing_target).unwrap();
    let existing_summary = LocalRuntime::restore_encrypted_backup(
        &backup_file,
        existing_target.join("."),
        "size-cap-passphrase",
    )
    .unwrap();
    assert_eq!(existing_summary.target_data_dir, existing_target);
    for entry in fs::read_dir(&existing_target).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(!name.to_string_lossy().starts_with(".chaft-restore-staging"));
    }
    let reopened_existing = LocalRuntime::open(&existing_target, None).unwrap();
    let snapshot_existing = reopened_existing
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    assert!(snapshot_existing.timeline.iter().any(|row| {
        row.message_id.as_deref() == Some(sent.message_id.as_str())
            && row.body.contains("Dot target message")
    }));

    // 5. Restore into a non-existent target with trailing `/.` also normalizes cleanly.
    let fresh_target = restore_parent.path().join("fresh-target");
    let fresh_summary = LocalRuntime::restore_encrypted_backup(
        &backup_file,
        fresh_target.join("."),
        "size-cap-passphrase",
    )
    .unwrap();
    assert_eq!(fresh_summary.target_data_dir, fresh_target);
    let reopened_fresh = LocalRuntime::open(&fresh_target, None).unwrap();
    let snapshot_fresh = reopened_fresh
        .decrypted_workspace_snapshot(workspace_id)
        .unwrap();
    assert!(snapshot_fresh.timeline.iter().any(|row| {
        row.message_id.as_deref() == Some(sent.message_id.as_str())
            && row.body.contains("Dot target message")
    }));

    // 6. Symlink target with trailing `/.` must still be rejected.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let real_empty = restore_parent.path().join("real-empty");
        fs::create_dir_all(&real_empty).unwrap();
        let symlink_target = restore_parent.path().join("symlink-target");
        symlink(&real_empty, &symlink_target).unwrap();
        assert!(matches!(
            LocalRuntime::restore_encrypted_backup(
                &backup_file,
                symlink_target.join("."),
                "size-cap-passphrase",
            ),
            Err(RuntimeError::BackupRestoreTargetNotEmpty)
        ));
    }
}

#[test]
fn storage_format_preserves_unknown_keys_and_backup_honors_min_reader_version() {
    let source_dir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(source_dir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Forward Compat", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    runtime
        .send_message(workspace_id.clone(), channel_id, "Preserved message")
        .unwrap();
    drop(runtime);

    // Preserve unknown keys + minReaderVersion = 2 in storage-format.json across LocalRuntime::open.
    let envelope_path = source_dir.path().join("storage-format.json");
    let mut envelope_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&envelope_path).unwrap()).unwrap();
    envelope_json["storageFormatVersion"] = serde_json::json!(3);
    envelope_json["minReaderVersion"] = serde_json::json!(2);
    envelope_json["lastWriterAppVersion"] = serde_json::json!("0.0.0-old");
    envelope_json["futureFeatureFlag"] = serde_json::json!(true);
    fs::write(
        &envelope_path,
        serde_json::to_vec_pretty(&envelope_json).unwrap(),
    )
    .unwrap();

    let reopened = LocalRuntime::open(source_dir.path(), None).unwrap();
    let after_open: serde_json::Value =
        serde_json::from_slice(&fs::read(&envelope_path).unwrap()).unwrap();
    assert_eq!(after_open["storageFormatVersion"], 3);
    assert_eq!(after_open["minReaderVersion"], 2);
    assert_eq!(after_open["futureFeatureFlag"], true);

    // Export encrypted backup while storageFormatVersion = 3, minReaderVersion = 2, events.db = v2.
    let backup_dir = tempfile::tempdir().unwrap();
    let compatible_backup = backup_dir.path().join("compat-v3-min2.chfbak");
    reopened
        .export_encrypted_backup(&compatible_backup, "compat-passphrase", false)
        .unwrap();
    drop(reopened);

    let restored_target = tempfile::tempdir().unwrap();
    let restored_dir = restored_target.path().join("restored");
    LocalRuntime::restore_encrypted_backup(&compatible_backup, &restored_dir, "compat-passphrase")
        .unwrap();
    let restored_runtime = LocalRuntime::open(&restored_dir, None).unwrap();
    let snapshot = restored_runtime
        .decrypted_workspace_snapshot(workspace_id)
        .unwrap();
    assert!(
        snapshot
            .timeline
            .iter()
            .any(|row| row.body.contains("Preserved message"))
    );
    drop(restored_runtime);

    // Now test storageFormatVersion = 3 with minReaderVersion = 3: restore must fail closed
    // with NewerStorageFormat without creating the target directory.
    let mut blocking_envelope: serde_json::Value =
        serde_json::from_slice(&fs::read(&envelope_path).unwrap()).unwrap();
    blocking_envelope["minReaderVersion"] = serde_json::json!(3);
    fs::write(
        &envelope_path,
        serde_json::to_vec_pretty(&blocking_envelope).unwrap(),
    )
    .unwrap();
    let reopened_for_blocking = LocalRuntime::open(source_dir.path(), None);
    assert!(matches!(
        reopened_for_blocking,
        Err(RuntimeError::NewerStorageFormat {
            found_format_version: 3,
            min_reader_version: 3,
            ..
        })
    ));

    // Export from a live handle reading the minReaderVersion=3 envelope directly, then test restore fail-closed.
    blocking_envelope["minReaderVersion"] = serde_json::json!(2);
    fs::write(
        &envelope_path,
        serde_json::to_vec_pretty(&blocking_envelope).unwrap(),
    )
    .unwrap();
    let live_exporter = LocalRuntime::open(source_dir.path(), None).unwrap();
    blocking_envelope["minReaderVersion"] = serde_json::json!(3);
    fs::write(
        &envelope_path,
        serde_json::to_vec_pretty(&blocking_envelope).unwrap(),
    )
    .unwrap();
    let incompatible_backup = backup_dir.path().join("incompat-v3-min3.chfbak");
    live_exporter
        .export_encrypted_backup(&incompatible_backup, "compat-passphrase", false)
        .unwrap();

    let blocked_target = restored_target.path().join("should-not-exist");
    let restore_err = LocalRuntime::restore_encrypted_backup(
        &incompatible_backup,
        &blocked_target,
        "compat-passphrase",
    );
    assert!(matches!(
        restore_err,
        Err(RuntimeError::NewerStorageFormat {
            found_format_version: 3,
            min_reader_version: 3,
            ..
        })
    ));
    assert!(!blocked_target.exists());
}
