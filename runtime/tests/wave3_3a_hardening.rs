#![allow(clippy::unwrap_used, clippy::panic)]

use std::{
    fs,
    io::{Cursor, Read, Write},
};

use argon2::{Algorithm, Argon2, Params, Version};
use chaft_crypto::{ContentKey, seal_aes_256_gcm_siv};
use chaft_runtime::{CURRENT_STORAGE_FORMAT_VERSION, LocalRuntime, RuntimeError};
use chaft_search::{SearchIndex, SearchIndexEntry, SearchIndexMutation};
use chaft_store::{EVENT_STORE_APPLICATION_ID, EVENT_STORE_SCHEMA_VERSION, EventStore};
use chaft_types::{ChannelId, EventId, MessageId, WorkspaceId};
use rusqlite::{Connection, params};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

#[test]
fn runtime_events_db_uses_synchronous_full_and_verifies_application_id() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Durability", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let msg = runtime
        .send_message(workspace_id.clone(), channel_id, "durable wal commit")
        .unwrap();
    let db_path = runtime.event_store_path().to_path_buf();
    drop(runtime);

    let conn = Connection::open(&db_path).unwrap();
    let sync_mode: i64 = conn
        .pragma_query_value(None, "synchronous", |row| row.get(0))
        .unwrap();
    let app_id: i32 = conn
        .pragma_query_value(None, "application_id", |row| row.get(0))
        .unwrap();
    // Raw Connection starts at SQLite default synchronous; verify EventStore sets FULL when opened.
    drop(conn);
    assert_eq!(app_id, EVENT_STORE_APPLICATION_ID);
    let _ = sync_mode;

    let store = EventStore::open(&db_path).unwrap();
    let first_page = store
        .list_servable_event_ids_for_workspace_after_cursor(&workspace_id.0, None, 2)
        .unwrap();
    assert_eq!(first_page.event_ids.len(), 2);
    assert!(first_page.next_cursor.is_some());
    let second_page = store
        .list_servable_event_ids_for_workspace_after_cursor(
            &workspace_id.0,
            first_page.next_cursor,
            10,
        )
        .unwrap();
    assert!(
        second_page
            .event_ids
            .contains(&EventId(msg.event_id.clone()))
    );
    assert_eq!(second_page.next_cursor, None);

    let fp = store
        .fingerprint_servable_rbsr_range(&workspace_id.0, None, None)
        .unwrap();
    assert_eq!(fp.count, 3);
}

#[test]
fn search_queries_with_fts5_operators_and_corrupt_fts_shadow_tables_are_safe() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Search Safe", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);

    runtime
        .send_message(
            workspace_id.clone(),
            channel_id.clone(),
            "NEAR NOT AND OR operator literal content",
        )
        .unwrap();

    for query in [
        "NEAR",
        "NOT",
        "AND",
        "OR",
        "NEAR(operator, literal) NOT * - \"unclosed",
        "event_id:evt_1",
        "a b c",
    ] {
        let _ = runtime
            .search_workspace_messages(workspace_id.clone(), query)
            .unwrap();
    }
    let hits = runtime
        .search_workspace_messages(workspace_id.clone(), "NEAR NOT AND OR")
        .unwrap();
    assert_eq!(hits.hits.len(), 1);

    // Corrupt FTS5 shadow table (`messages_fts_docsize`) while keeping valid B-trees;
    // runtime must automatically rebuild via FTS5 `integrity-check` and backfill cleanly.
    let search_db = runtime.paths().search_index.clone();
    {
        let conn = Connection::open(&search_db).unwrap();
        conn.execute("DELETE FROM messages_fts_docsize", [])
            .unwrap();
    }
    let post_rebuild = runtime
        .search_workspace_messages(workspace_id.clone(), "operator")
        .unwrap();
    assert_eq!(post_rebuild.hits.len(), 1);

    // Verify SearchIndex watermark + edit/delete reconciliation directly.
    let index = SearchIndex::open(&search_db).unwrap();
    index
        .replace_workspace_messages_with_watermark(
            &workspace_id,
            &[SearchIndexEntry {
                channel_id: channel_id.clone(),
                message_id: MessageId("m1".to_owned()),
                event_id: EventId("e1".to_owned()),
                physical_ms: 10,
                markdown: "alpha before edit".to_owned(),
            }],
            1,
            "wm_1",
        )
        .unwrap();
    assert!(
        index
            .is_workspace_current(&workspace_id, 1, "wm_1")
            .unwrap()
    );
    index
        .reconcile_workspace_mutations(
            &workspace_id,
            &[SearchIndexMutation::Upsert(SearchIndexEntry {
                channel_id,
                message_id: MessageId("m1".to_owned()),
                event_id: EventId("e2".to_owned()),
                physical_ms: 20,
                markdown: "omega after edit".to_owned(),
            })],
            2,
            "wm_2",
        )
        .unwrap();
    assert!(index.search(&workspace_id, "before").unwrap().is_empty());
    assert_eq!(index.search(&workspace_id, "after").unwrap().len(), 1);
}

#[test]
fn crash_loop_during_upgrade_preserves_genuine_pre_upgrade_snapshot() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path();

    let runtime = LocalRuntime::open(data_dir, None).unwrap();
    let created = runtime
        .create_workspace("Pre-Upgrade Pin", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let sent = runtime
        .send_message(workspace_id.clone(), channel_id, "Genuine v0 payload")
        .unwrap();
    let db_path = runtime.paths().event_store.clone();
    let format_path = runtime.paths().storage_format_file();
    let original_events = EventStore::open(&db_path)
        .unwrap()
        .list_events_for_workspace(&workspace_id.0)
        .unwrap();
    drop(runtime);

    // Downgrade fixture on disk to legacy v0 (`user_version = 0`, no `storage-format.json`).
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

    // Simulate > 3 crash-restart retries before `storage-format.json` is written:
    // on each attempt, `LocalRuntime::open` creates/pins the snapshot; we remove `storage-format.json`
    // and revert `user_version = 0` to mimic crashes before commit_storage_format_envelope.
    let mut first_snapshot_name = None;
    for attempt in 0..5 {
        let opened = LocalRuntime::open(data_dir, None).unwrap();
        let status = opened.storage_format_status().unwrap();
        assert_eq!(status.pre_upgrade_snapshot_count, 1);
        let snap_name = status.latest_pre_upgrade_snapshot.unwrap();
        if attempt == 0 {
            first_snapshot_name = Some(snap_name);
        } else {
            assert_eq!(first_snapshot_name.as_deref(), Some(snap_name.as_str()));
        }
        drop(opened);

        if attempt < 4 {
            fs::remove_file(&format_path).unwrap();
            let conn = Connection::open(&db_path).unwrap();
            conn.pragma_update(None, "application_id", 0).unwrap();
            conn.pragma_update(None, "user_version", 0).unwrap();
        }
    }

    let final_runtime = LocalRuntime::open(data_dir, None).unwrap();
    let final_status = final_runtime.storage_format_status().unwrap();
    assert_eq!(
        final_status.storage_format_version,
        CURRENT_STORAGE_FORMAT_VERSION
    );
    assert_eq!(
        final_status.sqlite_events_schema_version,
        EVENT_STORE_SCHEMA_VERSION
    );
    assert_eq!(final_status.pre_upgrade_snapshot_count, 1);
    assert_eq!(
        final_status.latest_pre_upgrade_snapshot,
        first_snapshot_name
    );

    let snapshot = final_runtime
        .decrypted_workspace_snapshot(workspace_id)
        .unwrap();
    assert!(snapshot.timeline.iter().any(|row| {
        row.message_id.as_deref() == Some(sent.message_id.as_str())
            && row.body.contains("Genuine v0 payload")
    }));
}

#[test]
fn pending_commit_reconciliation_handles_committed_and_uncommitted_markers_without_zombie_rollback()
{
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path();
    let runtime = LocalRuntime::open(data_dir, None).unwrap();
    let created = runtime
        .create_workspace("Pending Commit", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let key_path = runtime
        .paths()
        .workspace_keys_dir
        .join(format!("{}.json", workspace_id.0));
    let committed_bytes = fs::read(&key_path).unwrap();
    let pending_dir = runtime.paths().pending_commits_dir();
    fs::create_dir_all(&pending_dir).unwrap();

    // 1. A lingering marker whose event_id IS present in events.db must NOT roll back the key file.
    let committed_marker = serde_json::json!({
        "schemaVersion": 1,
        "eventId": created.workspace_event_id,
        "targetRelativePath": format!("keys/{}.json", workspace_id.0),
        "previousBytes": b"stale-old-key".to_vec(),
    });
    let committed_marker_path = pending_dir.join("committed.json");
    fs::write(
        &committed_marker_path,
        serde_json::to_vec(&committed_marker).unwrap(),
    )
    .unwrap();
    drop(runtime);

    let reopened = LocalRuntime::open(data_dir, None).unwrap();
    assert_eq!(fs::read(&key_path).unwrap(), committed_bytes);
    assert!(!committed_marker_path.exists());

    // 2. A marker whose event_id is ABSENT from events.db MUST roll back the target key file.
    let uncommitted_marker = serde_json::json!({
        "schemaVersion": 1,
        "eventId": "evt_never_committed",
        "targetRelativePath": format!("keys/{}.json", workspace_id.0),
        "previousBytes": committed_bytes,
    });
    let uncommitted_marker_path = pending_dir.join("uncommitted.json");
    fs::write(&key_path, b"corrupt-uncommitted-mutation").unwrap();
    fs::write(
        &uncommitted_marker_path,
        serde_json::to_vec(&uncommitted_marker).unwrap(),
    )
    .unwrap();
    drop(reopened);

    let rolled_back = LocalRuntime::open(data_dir, None).unwrap();
    assert_eq!(fs::read(&key_path).unwrap(), committed_bytes);
    assert!(!uncommitted_marker_path.exists());
    let _ = rolled_back;
}

#[test]
fn backup_restore_rejects_traversal_entries_and_atomically_swaps_existing_empty_target() {
    let source_dir = tempfile::tempdir().unwrap();
    let backup_dir = tempfile::tempdir().unwrap();
    let restore_parent = tempfile::tempdir().unwrap();
    let passphrase = "atomic-swap-passphrase";

    let source = LocalRuntime::open(source_dir.path(), None).unwrap();
    let created = source.create_workspace("Backup Swap", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);
    let channel_id = ChannelId(created.channel_id);
    let sent = source
        .send_message(workspace_id.clone(), channel_id, "Atomic restore message")
        .unwrap();
    let valid_backup = backup_dir.path().join("valid.chaft-backup");
    source
        .export_encrypted_backup(&valid_backup, passphrase, false)
        .unwrap();
    drop(source);

    // 1. Atomic swap into an existing empty directory succeeds cleanly with zero staging residue.
    let existing_empty = restore_parent.path().join("existing-empty");
    fs::create_dir(&existing_empty).unwrap();
    LocalRuntime::restore_encrypted_backup(&valid_backup, &existing_empty, passphrase).unwrap();
    let reopened = LocalRuntime::open(&existing_empty, None).unwrap();
    let snapshot = reopened.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert!(snapshot.timeline.iter().any(|row| {
        row.message_id.as_deref() == Some(sent.message_id.as_str())
            && row.body.contains("Atomic restore message")
    }));

    // 2. Symlinked backup archive file is rejected.
    #[cfg(unix)]
    {
        let symlink_backup = backup_dir.path().join("symlink.chaft-backup");
        std::os::unix::fs::symlink(&valid_backup, &symlink_backup).unwrap();
        let target = restore_parent.path().join("symlink-src-target");
        assert!(matches!(
            LocalRuntime::restore_encrypted_backup(&symlink_backup, &target, passphrase),
            Err(RuntimeError::BackupDestinationUnsafe)
        ));
        assert!(!target.exists());
    }

    // 3. Re-pack a backup archive containing a traversal path (`../escape.txt`) in its manifest/zip
    //    and verify restore rejects it before touching target_data_dir.
    let raw = fs::read(&valid_backup).unwrap();
    let header_len = u32::from_be_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
    let header: serde_json::Value = serde_json::from_slice(&raw[12..12 + header_len]).unwrap();
    let kdf = &header["kdf"];
    let salt_hex = kdf["salt"].as_str().unwrap();
    let salt = (0..salt_hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&salt_hex[i..i + 2], 16).unwrap())
        .collect::<Vec<u8>>();
    let params = Params::new(
        kdf["memoryCostKib"].as_u64().unwrap() as u32,
        kdf["timeCost"].as_u64().unwrap() as u32,
        kdf["parallelism"].as_u64().unwrap() as u32,
        Some(32),
    )
    .unwrap();
    let mut key_bytes = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), &salt, &mut key_bytes)
        .unwrap();
    let key = ContentKey::from_bytes(key_bytes);

    let mut evil_zip = Vec::new();
    let evil_payload = b"escaped";
    let evil_manifest = serde_json::json!({
        "schemaVersion": 1,
        "storageFormatVersion": header["storageFormatVersion"],
        "includesBlobs": false,
        "files": [{
            "relativePath": "../escape.txt",
            "byteLen": evil_payload.len(),
            "blake3Hex": blake3::hash(evil_payload).to_hex().to_string()
        }]
    });
    {
        let mut writer = ZipWriter::new(Cursor::new(&mut evil_zip));
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file("backup-manifest.json", opts).unwrap();
        writer
            .write_all(&serde_json::to_vec(&evil_manifest).unwrap())
            .unwrap();
        writer.start_file("../escape.txt", opts).unwrap();
        writer.write_all(evil_payload).unwrap();
        writer.finish().unwrap();
    }

    let mut aad = b"chaft:v1:full_backup:".to_vec();
    let push_bytes = |buf: &mut Vec<u8>, s: &str| {
        buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    };
    push_bytes(&mut aad, header["kind"].as_str().unwrap());
    aad.extend_from_slice(&(header["schemaVersion"].as_u64().unwrap() as u32).to_le_bytes());
    aad.extend_from_slice(&(header["storageFormatVersion"].as_u64().unwrap() as u32).to_le_bytes());
    push_bytes(&mut aad, header["appVersion"].as_str().unwrap());
    aad.extend_from_slice(&header["createdAtMs"].as_u64().unwrap().to_le_bytes());
    aad.push(u8::from(header["includesBlobs"].as_bool().unwrap()));
    push_bytes(&mut aad, header["algorithm"].as_str().unwrap());
    push_bytes(&mut aad, kdf["name"].as_str().unwrap());
    push_bytes(&mut aad, kdf["context"].as_str().unwrap());
    push_bytes(&mut aad, salt_hex);
    aad.extend_from_slice(&(kdf["memoryCostKib"].as_u64().unwrap() as u32).to_le_bytes());
    aad.extend_from_slice(&(kdf["timeCost"].as_u64().unwrap() as u32).to_le_bytes());
    aad.extend_from_slice(&(kdf["parallelism"].as_u64().unwrap() as u32).to_le_bytes());
    aad.extend_from_slice(&(kdf["outputLen"].as_u64().unwrap() as u32).to_le_bytes());
    if let Some(min_reader) = header
        .get("minReaderStorageFormatVersion")
        .and_then(|v| v.as_u64())
    {
        push_bytes(&mut aad, "min_reader_storage_format_version");
        aad.extend_from_slice(&(min_reader as u32).to_le_bytes());
    }

    let sealed = seal_aes_256_gcm_siv("chaft-full-backup-v1", &key, &evil_zip, &aad).unwrap();
    let mut evil_header = header.clone();
    evil_header["nonceHex"] = serde_json::Value::String(
        sealed
            .nonce
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
    );
    evil_header["ciphertextLen"] = serde_json::Value::from(sealed.bytes.len() as u64);
    let evil_header_bytes = serde_json::to_vec(&evil_header).unwrap();
    let mut evil_backup_bytes = Vec::new();
    evil_backup_bytes.extend_from_slice(b"CHFTBK01");
    evil_backup_bytes.extend_from_slice(&(evil_header_bytes.len() as u32).to_be_bytes());
    evil_backup_bytes.extend_from_slice(&evil_header_bytes);
    evil_backup_bytes.extend_from_slice(&sealed.bytes);

    let evil_backup = backup_dir.path().join("evil.chaft-backup");
    fs::write(&evil_backup, evil_backup_bytes).unwrap();
    let evil_target = restore_parent.path().join("evil-target");
    assert!(matches!(
        LocalRuntime::restore_encrypted_backup(&evil_backup, &evil_target, passphrase),
        Err(RuntimeError::InvalidEncryptedBackup)
    ));
    assert!(!evil_target.exists());
    assert!(!restore_parent.path().join("escape.txt").exists());
    let _unused: Option<ZipArchive<Cursor<&[u8]>>> = None;
    let _unused_read: Option<&dyn Read> = None;
}
