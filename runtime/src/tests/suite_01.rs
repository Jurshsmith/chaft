use super::*;

#[test]
fn runtime_open_rejects_blank_data_dir_before_filesystem_work() {
    assert_required_metadata_field_error(
        LocalRuntime::open(PathBuf::new(), None),
        "data directory",
    );
}

#[test]
fn runtime_open_rejects_oversized_data_dir_before_filesystem_work() {
    assert_oversized_runtime_path_error(
        LocalRuntime::open(PathBuf::from("d".repeat(RUNTIME_PATH_MAX_BYTES + 1)), None),
        "data directory",
    );
}

#[test]
fn runtime_open_rejects_oversized_identity_file_before_filesystem_work() {
    assert_oversized_runtime_path_error(
        LocalRuntime::open(
            "runtime",
            Some(PathBuf::from("i".repeat(RUNTIME_PATH_MAX_BYTES + 1))),
        ),
        "identity file",
    );
}

#[test]
fn runtime_open_treats_blank_identity_passphrase_as_absent() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some(" \t\n ")).unwrap();

    assert!(runtime.identity_passphrase.is_none());
    let identity_json = fs::read_to_string(tempdir.path().join("device.json")).unwrap();
    assert!(identity_json.contains("ed25519_signing_key_hex"));
    assert!(!identity_json.contains("argon2id-aes-256-gcm-siv"));
}

#[test]
fn runtime_open_rejects_oversized_identity_passphrase_before_filesystem_work() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path().join("runtime");
    let passphrase = "p".repeat(RUNTIME_PASSPHRASE_MAX_BYTES + 1);

    assert_oversized_runtime_passphrase_error(LocalRuntime::open_with_identity_passphrase(
        &data_dir,
        None,
        Some(&passphrase),
    ));
    assert!(!data_dir.exists());
}

#[test]
fn runtime_open_rejects_oversized_derived_paths_before_filesystem_work() {
    assert_oversized_runtime_path_error(
        LocalRuntime::open(PathBuf::from("d".repeat(RUNTIME_PATH_MAX_BYTES)), None),
        "identity file",
    );
}

#[test]
fn runtime_persists_identity_and_creates_encrypted_workspace_events() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let first_device_id = runtime.device_id().clone();
    let created = runtime
        .create_workspace("Chaft Runtime", "general")
        .unwrap();
    let sent = runtime
        .send_message(
            WorkspaceId(created.workspace_id.clone()),
            ChannelId(created.channel_id.clone()),
            "private runtime message",
        )
        .unwrap();

    assert!(sent.encrypted);

    let reopened = LocalRuntime::open(tempdir.path(), None).unwrap();
    assert_eq!(reopened.device_id(), &first_device_id);

    let events = reopened
        .workspace_events(&WorkspaceId(created.workspace_id.clone()))
        .unwrap();
    let events_json = serde_json::to_string(&events).unwrap();

    assert_eq!(events.len(), 3);
    assert!(!events_json.contains("private runtime message"));
    assert!(events_json.contains("aes256_gcm_siv"));
    assert_eq!(events[1].event.parents, vec![events[0].event_id.clone()]);
    assert_eq!(events[2].event.parents, vec![events[1].event_id.clone()]);

    let snapshot = reopened
        .workspace_snapshot(WorkspaceId(created.workspace_id))
        .unwrap();

    assert_eq!(snapshot.name, "Chaft Runtime");
    assert_eq!(snapshot.channels[0].name, "general");
    assert_eq!(snapshot.timeline[0].body, "Encrypted message");
    assert!(snapshot.timeline[0].encrypted);
}

#[test]
fn runtime_updates_channel_details_and_snapshot() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft Runtime", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    let updated = runtime
        .update_channel_details(
            workspace_id.clone(),
            channel_id.clone(),
            Some("launch-room".to_owned()),
            Some("Launch planning and decisions".to_owned()),
        )
        .unwrap();

    assert_eq!(updated.channel_id, channel_id.0.as_str());
    assert_eq!(updated.name.as_deref(), Some("launch-room"));
    assert_eq!(
        updated.topic.as_deref(),
        Some("Launch planning and decisions")
    );
    assert_eq!(updated.archived, None);

    let events = runtime.workspace_events(&workspace_id).unwrap();
    assert!(matches!(
        events.last().map(|event| &event.event.body),
        Some(EventBody::ChannelDetailsUpdated { channel_id: event_channel_id, .. })
            if event_channel_id == &channel_id
    ));

    let snapshot = runtime.workspace_snapshot(workspace_id.clone()).unwrap();
    let channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == channel_id.0.as_str())
        .unwrap();
    assert_eq!(channel.name, "launch-room");
    assert_eq!(channel.topic, "Launch planning and decisions");
    assert!(!channel.archived);

    let archived = runtime
        .update_channel_archive(workspace_id.clone(), channel_id.clone(), true)
        .unwrap();
    assert_eq!(archived.archived, Some(true));
    let snapshot = runtime.workspace_snapshot(workspace_id.clone()).unwrap();
    let channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == channel_id.0.as_str())
        .unwrap();
    assert!(channel.archived);

    let restored = runtime
        .update_channel_archive(workspace_id.clone(), channel_id.clone(), false)
        .unwrap();
    assert_eq!(restored.archived, Some(false));
    let snapshot = runtime.workspace_snapshot(workspace_id).unwrap();
    let channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == channel_id.0.as_str())
        .unwrap();
    assert!(!channel.archived);

    assert_required_metadata_field_error(
        runtime.update_channel_details(WorkspaceId(created.workspace_id), channel_id, None, None),
        "channel details",
    );
}

#[test]
fn runtime_detects_invalid_signature_compromise_signals() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime.create_workspace("Signals", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());

    let clean = runtime
        .detect_workspace_compromise_signals(workspace_id.clone())
        .unwrap();
    assert!(!clean.has_signals);
    assert_eq!(clean.recommended_action, None);

    let sent = runtime
        .send_message(workspace_id.clone(), channel_id, "signed before tamper")
        .unwrap();
    let mut forged = runtime
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    forged.signature[0] ^= 1;
    let forged = SignedEvent::from_author_signature(
        forged.event,
        forged.author_public_key,
        forged.signature,
    );
    runtime.store.append_event(&forged).unwrap();

    let report = runtime
        .detect_workspace_compromise_signals(workspace_id.clone())
        .unwrap();
    assert!(report.has_signals);
    assert_eq!(report.signal_count, 1);
    assert_eq!(report.invalid_signature_count, 1);
    assert_eq!(report.local_device_signal_count, 1);
    assert!(report.should_rotate_local_secret_state);
    assert_eq!(
        report.recommended_action.as_deref(),
        Some(COMPROMISE_ACTION_ROTATE_WORKSPACE_FOR_SUSPECTED_COMPROMISE)
    );
    assert_eq!(report.signals[0].event_id, forged.event_id.0);
    assert_eq!(
        report.signals[0].kind,
        COMPROMISE_SIGNAL_INVALID_SELF_CONTAINED_SIGNATURE
    );
    assert!(report.signals[0].local_device);
    assert_eq!(report.signals[0].reason, "invalid signature");
}

#[test]
fn runtime_reports_remote_invalid_signature_without_local_rotation_trigger() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Remote Signals", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let remote_identity = DeviceIdentity::generate();

    let mut remote_event = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        remote_identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "forged remote".to_owned(),
            attachments: Vec::new(),
        },
    );
    remote_event.parents = vec![EventId(created.channel_event_id)];
    let mut forged = remote_identity.sign_event(remote_event);
    forged.signature[0] ^= 1;
    let forged = SignedEvent::from_author_signature(
        forged.event,
        forged.author_public_key,
        forged.signature,
    );
    runtime.store.append_event(&forged).unwrap();

    let report = runtime
        .detect_workspace_compromise_signals(workspace_id)
        .unwrap();
    assert_eq!(report.signal_count, 1);
    assert_eq!(report.local_device_signal_count, 0);
    assert!(!report.should_rotate_local_secret_state);
    assert_eq!(
        report.recommended_action.as_deref(),
        Some(COMPROMISE_ACTION_REVIEW_INVALID_SIGNATURES)
    );
    assert!(!report.signals[0].local_device);
    assert_eq!(
        report.signals[0].author_device_id,
        remote_identity.device_id().0
    );
}

#[test]
fn runtime_responds_to_local_compromise_signal_once() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Respond Signals", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "local signal before response",
        )
        .unwrap();
    let mut forged = runtime
        .workspace_events(&workspace_id)
        .unwrap()
        .into_iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    forged.signature[0] ^= 1;
    let forged = SignedEvent::from_author_signature(
        forged.event,
        forged.author_public_key,
        forged.signature,
    );
    runtime.store.append_event(&forged).unwrap();

    let first_response = runtime
        .respond_to_workspace_compromise_signals(workspace_id.clone())
        .unwrap();
    assert!(first_response.rotated_local_secret_state);
    assert_eq!(
        first_response.action_taken.as_deref(),
        Some(COMPROMISE_ACTION_ROTATE_WORKSPACE_FOR_SUSPECTED_COMPROMISE)
    );
    assert_eq!(
        first_response.responded_signal_event_ids,
        vec![forged.event_id.0.clone()]
    );
    assert!(first_response.already_handled_signal_event_ids.is_empty());
    assert!(first_response.skipped_reason.is_none());
    assert!(first_response.rotation.is_some());

    let event_count_after_first_response = runtime.workspace_events(&workspace_id).unwrap().len();
    let second_response = runtime
        .respond_to_workspace_compromise_signals(workspace_id.clone())
        .unwrap();
    assert!(!second_response.rotated_local_secret_state);
    assert!(second_response.action_taken.is_none());
    assert_eq!(
        second_response.skipped_reason.as_deref(),
        Some(COMPROMISE_RESPONSE_SKIPPED_LOCAL_SIGNALS_ALREADY_HANDLED)
    );
    assert!(second_response.responded_signal_event_ids.is_empty());
    assert_eq!(
        second_response.already_handled_signal_event_ids,
        vec![forged.event_id.0]
    );
    assert_eq!(
        runtime.workspace_events(&workspace_id).unwrap().len(),
        event_count_after_first_response
    );
}

#[test]
fn runtime_compromise_response_does_not_rotate_for_remote_signal() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Remote Response Signals", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let remote_identity = DeviceIdentity::generate();

    let mut remote_event = SignableEvent::new(
        workspace_id.clone(),
        Some(ChannelId(created.channel_id.clone())),
        remote_identity.device_id().clone(),
        EventBody::MessageCreated {
            message_id: MessageId::new(),
            markdown: "remote signal".to_owned(),
            attachments: Vec::new(),
        },
    );
    remote_event.parents = vec![EventId(created.channel_event_id)];
    let mut forged = remote_identity.sign_event(remote_event);
    forged.signature[0] ^= 1;
    let forged = SignedEvent::from_author_signature(
        forged.event,
        forged.author_public_key,
        forged.signature,
    );
    runtime.store.append_event(&forged).unwrap();
    let event_count_before_response = runtime.workspace_events(&workspace_id).unwrap().len();

    let response = runtime
        .respond_to_workspace_compromise_signals(workspace_id.clone())
        .unwrap();
    assert!(!response.rotated_local_secret_state);
    assert!(response.action_taken.is_none());
    assert_eq!(
        response.skipped_reason.as_deref(),
        Some(COMPROMISE_RESPONSE_SKIPPED_REMOTE_SIGNALS_REQUIRE_REVIEW)
    );
    assert!(response.responded_signal_event_ids.is_empty());
    assert!(response.already_handled_signal_event_ids.is_empty());
    assert_eq!(response.report.signal_count, 1);
    assert_eq!(response.report.local_device_signal_count, 0);
    assert_eq!(
        runtime.workspace_events(&workspace_id).unwrap().len(),
        event_count_before_response
    );
}

#[test]
fn runtime_persists_in_progress_blob_transfer_attempts() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("backup-node".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };

    let started = runtime
        .record_blob_transfer_started(
            "wrk_transfer",
            &peer,
            "blob_hash",
            BlobTransferMode::ChunkedBlob,
            8,
            Some(4),
            vec!["chunk_a".to_owned(), "chunk_b".to_owned()],
            vec!["chunk_b".to_owned()],
            vec!["chunk_a".to_owned()],
        )
        .unwrap();

    assert_eq!(started.status, BlobTransferStatus::InProgress);
    assert!(started.finished_at_unix_ms.is_none());
    assert_eq!(started.chunk_count, 2);
    assert_eq!(started.planned_chunk_count, 1);
    assert_eq!(started.remote_available_chunk_count, 1);
    let reopened = LocalRuntime::open(tempdir.path(), None).unwrap();
    assert_eq!(
        reopened.blob_transfer_ledger().unwrap().entries,
        vec![started.clone()]
    );

    let failed = reopened
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some("network unavailable".to_owned()),
        )
        .unwrap();
    assert_eq!(failed.status, BlobTransferStatus::Failed);
    assert_eq!(failed.error.as_deref(), Some("network unavailable"));
    assert_eq!(
        LocalRuntime::open(tempdir.path(), None)
            .unwrap()
            .blob_transfer_ledger()
            .unwrap()
            .entries,
        vec![failed]
    );
}

#[test]
fn runtime_caps_blob_transfer_ledger_entries_after_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let entry_count = BLOB_TRANSFER_LEDGER_MAX_ENTRIES + 3;
    let entries = (0..entry_count)
        .map(|index| BlobTransferAttempt {
            attempt_id: format!("attempt-{index}"),
            workspace_id: "wrk_transfer".to_owned(),
            peer_id: "backup-node".to_owned(),
            peer_endpoint: "127.0.0.1:7777".to_owned(),
            blob_hash: format!("blob-{index}"),
            mode: BlobTransferMode::ChunkedBlob,
            status: BlobTransferStatus::Failed,
            attempt_count: index as u32,
            total_byte_len: 8,
            chunk_size: Some(4),
            chunk_count: 999,
            chunk_hashes: vec![format!("chunk-{index}-a"), format!("chunk-{index}-b")],
            planned_chunk_count: 999,
            planned_chunk_hashes: vec![format!("chunk-{index}-b")],
            remote_available_chunk_count: 999,
            remote_available_chunk_hashes: vec![format!("chunk-{index}-a")],
            started_at_unix_ms: index as u64,
            finished_at_unix_ms: Some(index as u64 + 1),
            error: Some("needs retry".to_owned()),
        })
        .collect::<Vec<_>>();
    let ledger = BlobTransferLedger {
        schema_version: BLOB_TRANSFER_LEDGER_SCHEMA_VERSION,
        entries,
    };
    fs::write(
        runtime.paths().blob_transfer_ledger.clone(),
        serde_json::to_vec_pretty(&ledger).unwrap(),
    )
    .unwrap();

    let read = runtime.blob_transfer_ledger().unwrap();

    assert_eq!(read.entries.len(), BLOB_TRANSFER_LEDGER_MAX_ENTRIES);
    assert_eq!(read.entries[0].attempt_id, "attempt-3");
    assert_eq!(
        read.entries[BLOB_TRANSFER_LEDGER_MAX_ENTRIES - 1].attempt_id,
        format!("attempt-{}", entry_count - 1)
    );
    assert_eq!(read.entries[0].chunk_count, 2);
    assert_eq!(read.entries[0].planned_chunk_count, 1);
    assert_eq!(read.entries[0].remote_available_chunk_count, 1);
}

#[test]
fn runtime_caps_blob_transfer_ledger_chunk_lists_after_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let chunk_count = BLOB_DESCRIPTOR_MAX_CHUNKS + 3;
    let chunk_hashes = (0..chunk_count)
        .map(|index| format!("chunk-{index}"))
        .collect::<Vec<_>>();
    let planned_chunk_hashes = (0..chunk_count)
        .map(|index| format!("planned-{index}"))
        .collect::<Vec<_>>();
    let remote_available_chunk_hashes = (0..chunk_count)
        .map(|index| format!("remote-{index}"))
        .collect::<Vec<_>>();
    let ledger = BlobTransferLedger {
        schema_version: BLOB_TRANSFER_LEDGER_SCHEMA_VERSION,
        entries: vec![BlobTransferAttempt {
            attempt_id: "attempt-big-chunks".to_owned(),
            workspace_id: "wrk_transfer".to_owned(),
            peer_id: "backup-node".to_owned(),
            peer_endpoint: "127.0.0.1:7777".to_owned(),
            blob_hash: "blob-big-chunks".to_owned(),
            mode: BlobTransferMode::ChunkedBlob,
            status: BlobTransferStatus::Failed,
            attempt_count: 1,
            total_byte_len: 8,
            chunk_size: Some(4),
            chunk_count: chunk_count + 100,
            chunk_hashes,
            planned_chunk_count: chunk_count + 100,
            planned_chunk_hashes,
            remote_available_chunk_count: chunk_count + 100,
            remote_available_chunk_hashes,
            started_at_unix_ms: 1,
            finished_at_unix_ms: Some(2),
            error: Some("needs retry".to_owned()),
        }],
    };
    fs::write(
        runtime.paths().blob_transfer_ledger.clone(),
        serde_json::to_vec_pretty(&ledger).unwrap(),
    )
    .unwrap();

    let read = runtime.blob_transfer_ledger().unwrap();
    let entry = &read.entries[0];

    assert_eq!(entry.chunk_count, BLOB_DESCRIPTOR_MAX_CHUNKS);
    assert_eq!(entry.chunk_hashes.len(), BLOB_DESCRIPTOR_MAX_CHUNKS);
    assert_eq!(
        entry.chunk_hashes[BLOB_DESCRIPTOR_MAX_CHUNKS - 1],
        format!("chunk-{}", BLOB_DESCRIPTOR_MAX_CHUNKS - 1)
    );
    assert_eq!(entry.planned_chunk_count, BLOB_DESCRIPTOR_MAX_CHUNKS);
    assert_eq!(entry.planned_chunk_hashes.len(), BLOB_DESCRIPTOR_MAX_CHUNKS);
    assert_eq!(
        entry.remote_available_chunk_count,
        BLOB_DESCRIPTOR_MAX_CHUNKS
    );
    assert_eq!(
        entry.remote_available_chunk_hashes.len(),
        BLOB_DESCRIPTOR_MAX_CHUNKS
    );
}

#[test]
fn runtime_caps_blob_transfer_error_strings() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("backup-node".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };
    let started = runtime
        .record_blob_transfer_started(
            "wrk_transfer",
            &peer,
            "blob_hash",
            BlobTransferMode::WholeBlob,
            8,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let oversized_error = "é".repeat(BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES);

    let failed = runtime
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some(oversized_error.clone()),
        )
        .unwrap();

    let written_error = failed.error.as_ref().unwrap();
    assert_eq!(written_error.len(), BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES);
    assert!(written_error.is_char_boundary(written_error.len()));
    assert_eq!(
        runtime.blob_transfer_ledger().unwrap().entries[0]
            .error
            .as_ref()
            .unwrap()
            .len(),
        BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES
    );

    let ledger = BlobTransferLedger {
        schema_version: BLOB_TRANSFER_LEDGER_SCHEMA_VERSION,
        entries: vec![BlobTransferAttempt {
            attempt_id: "attempt-big-error".to_owned(),
            workspace_id: "wrk_transfer".to_owned(),
            peer_id: "backup-node".to_owned(),
            peer_endpoint: "127.0.0.1:7777".to_owned(),
            blob_hash: "blob-big-error".to_owned(),
            mode: BlobTransferMode::WholeBlob,
            status: BlobTransferStatus::Failed,
            attempt_count: 1,
            total_byte_len: 8,
            chunk_size: None,
            chunk_count: 0,
            chunk_hashes: Vec::new(),
            planned_chunk_count: 0,
            planned_chunk_hashes: Vec::new(),
            remote_available_chunk_count: 0,
            remote_available_chunk_hashes: Vec::new(),
            started_at_unix_ms: 1,
            finished_at_unix_ms: Some(2),
            error: Some(oversized_error),
        }],
    };
    fs::write(
        runtime.paths().blob_transfer_ledger.clone(),
        serde_json::to_vec_pretty(&ledger).unwrap(),
    )
    .unwrap();

    let read_error = runtime.blob_transfer_ledger().unwrap().entries[0]
        .error
        .clone()
        .unwrap();
    assert_eq!(read_error.len(), BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES);
    assert!(read_error.is_char_boundary(read_error.len()));
}

#[test]
fn runtime_caps_blob_transfer_ledger_identifying_strings_after_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let oversized_chunk_hash = "é".repeat(ATTACHMENT_BLOB_HASH_MAX_BYTES);
    let ledger = BlobTransferLedger {
        schema_version: BLOB_TRANSFER_LEDGER_SCHEMA_VERSION,
        entries: vec![BlobTransferAttempt {
            attempt_id: "é".repeat(BLOB_TRANSFER_ATTEMPT_ID_MAX_BYTES),
            workspace_id: "w".repeat(WORKSPACE_ID_MAX_BYTES + 3),
            peer_id: "p".repeat(PEER_ENDPOINT_ID_MAX_BYTES + 3),
            peer_endpoint: "e".repeat(PEER_ENDPOINT_MAX_BYTES + 3),
            blob_hash: "b".repeat(ATTACHMENT_BLOB_HASH_MAX_BYTES + 3),
            mode: BlobTransferMode::ChunkedBlob,
            status: BlobTransferStatus::Failed,
            attempt_count: 1,
            total_byte_len: 8,
            chunk_size: Some(4),
            chunk_count: 1,
            chunk_hashes: vec![oversized_chunk_hash.clone()],
            planned_chunk_count: 1,
            planned_chunk_hashes: vec![oversized_chunk_hash.clone()],
            remote_available_chunk_count: 1,
            remote_available_chunk_hashes: vec![oversized_chunk_hash],
            started_at_unix_ms: 1,
            finished_at_unix_ms: Some(2),
            error: Some("needs retry".to_owned()),
        }],
    };
    fs::write(
        runtime.paths().blob_transfer_ledger.clone(),
        serde_json::to_vec_pretty(&ledger).unwrap(),
    )
    .unwrap();

    let read = runtime.blob_transfer_ledger().unwrap();
    let entry = &read.entries[0];

    assert!(entry.attempt_id.len() <= BLOB_TRANSFER_ATTEMPT_ID_MAX_BYTES);
    assert!(entry.attempt_id.is_char_boundary(entry.attempt_id.len()));
    assert_eq!(entry.workspace_id.len(), WORKSPACE_ID_MAX_BYTES);
    assert_eq!(entry.peer_id.len(), PEER_ENDPOINT_ID_MAX_BYTES);
    assert_eq!(entry.peer_endpoint.len(), PEER_ENDPOINT_MAX_BYTES);
    assert_eq!(entry.blob_hash.len(), ATTACHMENT_BLOB_HASH_MAX_BYTES);
    assert_eq!(entry.chunk_hashes[0].len(), ATTACHMENT_BLOB_HASH_MAX_BYTES);
    assert!(entry.chunk_hashes[0].is_char_boundary(entry.chunk_hashes[0].len()));
    assert_eq!(
        entry.planned_chunk_hashes[0].len(),
        ATTACHMENT_BLOB_HASH_MAX_BYTES
    );
    assert!(entry.planned_chunk_hashes[0].is_char_boundary(entry.planned_chunk_hashes[0].len()));
    assert_eq!(
        entry.remote_available_chunk_hashes[0].len(),
        ATTACHMENT_BLOB_HASH_MAX_BYTES
    );
    assert!(
        entry.remote_available_chunk_hashes[0]
            .is_char_boundary(entry.remote_available_chunk_hashes[0].len())
    );
}

#[test]
fn runtime_clears_whole_blob_transfer_chunk_metadata_after_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let ledger = BlobTransferLedger {
        schema_version: BLOB_TRANSFER_LEDGER_SCHEMA_VERSION,
        entries: vec![BlobTransferAttempt {
            attempt_id: "attempt-whole-with-chunks".to_owned(),
            workspace_id: "wrk_transfer".to_owned(),
            peer_id: "backup-node".to_owned(),
            peer_endpoint: "127.0.0.1:7777".to_owned(),
            blob_hash: "blob-with-fake-chunks".to_owned(),
            mode: BlobTransferMode::WholeBlob,
            status: BlobTransferStatus::Failed,
            attempt_count: 1,
            total_byte_len: 8,
            chunk_size: Some(4),
            chunk_count: 2,
            chunk_hashes: vec!["chunk-a".to_owned(), "chunk-b".to_owned()],
            planned_chunk_count: 1,
            planned_chunk_hashes: vec!["chunk-b".to_owned()],
            remote_available_chunk_count: 1,
            remote_available_chunk_hashes: vec!["chunk-a".to_owned()],
            started_at_unix_ms: 1,
            finished_at_unix_ms: Some(2),
            error: Some("needs retry".to_owned()),
        }],
    };
    fs::write(
        runtime.paths().blob_transfer_ledger.clone(),
        serde_json::to_vec_pretty(&ledger).unwrap(),
    )
    .unwrap();

    let read = runtime.blob_transfer_ledger().unwrap();
    let entry = &read.entries[0];

    assert_eq!(entry.mode, BlobTransferMode::WholeBlob);
    assert_eq!(entry.chunk_size, None);
    assert_eq!(entry.chunk_count, 0);
    assert!(entry.chunk_hashes.is_empty());
    assert_eq!(entry.planned_chunk_count, 0);
    assert!(entry.planned_chunk_hashes.is_empty());
    assert_eq!(entry.remote_available_chunk_count, 0);
    assert!(entry.remote_available_chunk_hashes.is_empty());
}

#[test]
fn runtime_secret_file_concurrent_writes_use_unique_temp_files() {
    let tempdir = tempfile::tempdir().unwrap();
    let secret_path = tempdir.path().join("secret.json");
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|index| {
            let secret_path = secret_path.clone();
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                write_secret_file(&secret_path, format!("secret {index}").as_bytes()).unwrap();
            })
        })
        .collect::<Vec<_>>();

    for handle in handles {
        handle.join().unwrap();
    }

    let contents = fs::read_to_string(&secret_path).unwrap();
    assert!(contents.starts_with("secret "));
    assert!(contents.ends_with('\n'));
    assert!(secret_temp_artifacts_under(tempdir.path()).is_empty());
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(&secret_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn runtime_rejects_oversized_blob_transfer_ledger_before_parse() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let file = fs::File::create(&runtime.paths().blob_transfer_ledger).unwrap();
    file.set_len(BLOB_TRANSFER_LEDGER_MAX_BYTES as u64 + 1)
        .unwrap();

    assert_oversized_metadata_file_error(
        runtime.blob_transfer_ledger(),
        "blob transfer ledger",
        BLOB_TRANSFER_LEDGER_MAX_BYTES,
    );
}

#[test]
fn runtime_rejects_oversized_compromise_response_ledger_before_parse() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let file = fs::File::create(&runtime.paths().compromise_response_ledger).unwrap();
    file.set_len(COMPROMISE_RESPONSE_LEDGER_MAX_BYTES as u64 + 1)
        .unwrap();

    assert_oversized_metadata_file_error(
        runtime.read_compromise_response_ledger(),
        "compromise response ledger",
        COMPROMISE_RESPONSE_LEDGER_MAX_BYTES,
    );
}

#[test]
fn runtime_rejects_oversized_blob_transfer_peer_id_before_ledger_write() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("p".repeat(PEER_ENDPOINT_ID_MAX_BYTES + 1)),
        endpoint: "127.0.0.1:7777".to_owned(),
    };

    match runtime.record_blob_transfer_started(
        "wrk_transfer",
        &peer,
        "blob_hash",
        BlobTransferMode::WholeBlob,
        8,
        None,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ) {
        Err(RuntimeError::MetadataFieldTooLarge {
            field: "peer ID",
            actual_bytes,
            max_bytes: PEER_ENDPOINT_ID_MAX_BYTES,
        }) if actual_bytes == PEER_ENDPOINT_ID_MAX_BYTES + 1 => {}
        Ok(_) => panic!("expected oversized peer ID error, got ok"),
        Err(error) => panic!("expected oversized peer ID error, got {error}"),
    }

    assert!(runtime.blob_transfer_ledger().unwrap().entries.is_empty());
}

#[test]
fn planned_chunk_upload_records_remote_chunks_in_descriptor_order() {
    let mut bytes = vec![0; (DIRECT_BLOB_CHUNK_SIZE * 2) + 512];
    for (index, chunk) in bytes.chunks_mut(DIRECT_BLOB_CHUNK_SIZE).enumerate() {
        chunk.fill(index as u8);
    }
    let descriptor = describe_blob(&bytes, DIRECT_BLOB_CHUNK_SIZE);
    let expected_chunk_hashes = descriptor.chunk_hashes.clone();
    let remote_availability = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: vec![
            expected_chunk_hashes[2].clone(),
            expected_chunk_hashes[0].clone(),
        ],
        missing_chunk_hashes: vec![expected_chunk_hashes[1].clone()],
    };

    let (chunk_size, chunk_hashes, planned_chunk_hashes, remote_available_chunk_hashes) =
        planned_chunk_upload(&bytes, Some(&remote_availability));

    assert_eq!(chunk_size, DIRECT_BLOB_CHUNK_SIZE as u64);
    assert_eq!(chunk_hashes, expected_chunk_hashes.clone());
    assert_eq!(planned_chunk_hashes, vec![expected_chunk_hashes[1].clone()]);
    assert_eq!(
        remote_available_chunk_hashes,
        vec![
            expected_chunk_hashes[0].clone(),
            expected_chunk_hashes[2].clone()
        ]
    );
}

#[test]
fn planned_chunk_upload_ignores_invalid_remote_availability() {
    let mut bytes = vec![0; (DIRECT_BLOB_CHUNK_SIZE * 2) + 512];
    for (index, chunk) in bytes.chunks_mut(DIRECT_BLOB_CHUNK_SIZE).enumerate() {
        chunk.fill(index as u8);
    }
    let descriptor = describe_blob(&bytes, DIRECT_BLOB_CHUNK_SIZE);
    let expected_chunk_hashes = descriptor.chunk_hashes.clone();
    let remote_availability = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: vec![
            expected_chunk_hashes[0].clone(),
            blob_hash(b"foreign runtime availability chunk"),
        ],
        missing_chunk_hashes: expected_chunk_hashes[1..].to_vec(),
    };

    let (chunk_size, chunk_hashes, planned_chunk_hashes, remote_available_chunk_hashes) =
        planned_chunk_upload(&bytes, Some(&remote_availability));

    assert_eq!(chunk_size, DIRECT_BLOB_CHUNK_SIZE as u64);
    assert_eq!(chunk_hashes, expected_chunk_hashes.clone());
    assert_eq!(planned_chunk_hashes, expected_chunk_hashes);
    assert!(remote_available_chunk_hashes.is_empty());
}

#[test]
fn planned_chunk_upload_records_repeated_chunk_hash_once() {
    let bytes = vec![7; DIRECT_BLOB_CHUNK_SIZE * 2];
    let descriptor = describe_blob(&bytes, DIRECT_BLOB_CHUNK_SIZE);
    assert_eq!(descriptor.chunk_hashes.len(), 2);
    assert_eq!(descriptor.chunk_hashes[0], descriptor.chunk_hashes[1]);

    let (chunk_size, chunk_hashes, planned_chunk_hashes, remote_available_chunk_hashes) =
        planned_chunk_upload(&bytes, None);

    assert_eq!(chunk_size, DIRECT_BLOB_CHUNK_SIZE as u64);
    assert_eq!(chunk_hashes, descriptor.chunk_hashes.clone());
    assert_eq!(
        planned_chunk_hashes,
        vec![descriptor.chunk_hashes[0].clone()]
    );
    assert!(remote_available_chunk_hashes.is_empty());

    let remote_availability = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(descriptor.clone()),
        available_chunk_hashes: descriptor.chunk_hashes.clone(),
        missing_chunk_hashes: Vec::new(),
    };
    let (_, _, planned_chunk_hashes, remote_available_chunk_hashes) =
        planned_chunk_upload(&bytes, Some(&remote_availability));

    assert!(planned_chunk_hashes.is_empty());
    assert_eq!(
        remote_available_chunk_hashes,
        vec![descriptor.chunk_hashes[0].clone()]
    );
}

#[test]
fn planned_chunk_upload_ignores_remote_chunks_from_mismatched_descriptor() {
    let mut bytes = vec![0; (DIRECT_BLOB_CHUNK_SIZE * 2) + 512];
    for (index, chunk) in bytes.chunks_mut(DIRECT_BLOB_CHUNK_SIZE).enumerate() {
        chunk.fill(index as u8);
    }
    let descriptor = describe_blob(&bytes, DIRECT_BLOB_CHUNK_SIZE);
    let expected_chunk_hashes = descriptor.chunk_hashes.clone();
    let mut mismatched_descriptor = descriptor.clone();
    mismatched_descriptor.chunk_hashes[1] = blob_hash(b"wrong runtime descriptor chunk");
    let remote_availability = BlobAvailability {
        hash: descriptor.hash.clone(),
        has_whole_blob: false,
        descriptor: Some(mismatched_descriptor.clone()),
        available_chunk_hashes: vec![mismatched_descriptor.chunk_hashes[0].clone()],
        missing_chunk_hashes: mismatched_descriptor.chunk_hashes[1..].to_vec(),
    };

    let (chunk_size, chunk_hashes, planned_chunk_hashes, remote_available_chunk_hashes) =
        planned_chunk_upload(&bytes, Some(&remote_availability));

    assert_eq!(chunk_size, DIRECT_BLOB_CHUNK_SIZE as u64);
    assert_eq!(chunk_hashes, expected_chunk_hashes.clone());
    assert_eq!(planned_chunk_hashes, expected_chunk_hashes);
    assert!(remote_available_chunk_hashes.is_empty());
}

#[test]
fn planned_retry_peers_preserves_first_endpoint_occurrence_without_ledger() {
    let first = PeerAddress {
        peer_id: PeerId("first".to_owned()),
        endpoint: "127.0.0.1:7001".to_owned(),
    };
    let duplicate = PeerAddress {
        peer_id: PeerId("duplicate".to_owned()),
        endpoint: first.endpoint.clone(),
    };
    let second = PeerAddress {
        peer_id: PeerId("second".to_owned()),
        endpoint: "127.0.0.1:7002".to_owned(),
    };
    let peers = vec![first.clone(), duplicate, second.clone()];

    let ordered = planned_retry_peers(&peers, &[], "wrk_retry_plan", "blob_retry_plan")
        .into_iter()
        .map(|peer| peer.peer_id.0.clone())
        .collect::<Vec<_>>();

    assert_eq!(ordered, vec![first.peer_id.0, second.peer_id.0]);
}

#[test]
fn planned_retry_peers_prioritize_success_and_deprioritize_failed_endpoints() {
    let workspace_id = "wrk_retry_plan";
    let blob_hash_value = blob_hash(b"retry plan blob");
    let failed = PeerAddress {
        peer_id: PeerId("failed".to_owned()),
        endpoint: "127.0.0.1:7001".to_owned(),
    };
    let neutral = PeerAddress {
        peer_id: PeerId("neutral".to_owned()),
        endpoint: "127.0.0.1:7002".to_owned(),
    };
    let duplicate_neutral = PeerAddress {
        peer_id: PeerId("duplicate-neutral".to_owned()),
        endpoint: neutral.endpoint.clone(),
    };
    let succeeded = PeerAddress {
        peer_id: PeerId("succeeded".to_owned()),
        endpoint: "127.0.0.1:7003".to_owned(),
    };
    let attempt = |peer: &PeerAddress,
                   workspace_id: &str,
                   blob_hash_value: &str,
                   status: BlobTransferStatus| {
        BlobTransferAttempt {
            attempt_id: format!("attempt-{}-{status:?}", peer.peer_id.0),
            workspace_id: workspace_id.to_owned(),
            peer_id: peer.peer_id.0.clone(),
            peer_endpoint: peer.endpoint.clone(),
            blob_hash: blob_hash_value.to_owned(),
            mode: BlobTransferMode::WholeBlob,
            status,
            attempt_count: 1,
            total_byte_len: 4,
            chunk_size: None,
            chunk_count: 0,
            chunk_hashes: Vec::new(),
            planned_chunk_count: 0,
            planned_chunk_hashes: Vec::new(),
            remote_available_chunk_count: 0,
            remote_available_chunk_hashes: Vec::new(),
            started_at_unix_ms: 1,
            finished_at_unix_ms: Some(2),
            error: None,
        }
    };
    let attempts = vec![
        attempt(
            &failed,
            workspace_id,
            &blob_hash_value,
            BlobTransferStatus::Failed,
        ),
        attempt(
            &succeeded,
            workspace_id,
            &blob_hash_value,
            BlobTransferStatus::Succeeded,
        ),
        attempt(
            &neutral,
            "other_workspace",
            &blob_hash_value,
            BlobTransferStatus::Failed,
        ),
        attempt(
            &neutral,
            workspace_id,
            &blob_hash(b"other blob"),
            BlobTransferStatus::Failed,
        ),
    ];
    let peers = vec![
        failed.clone(),
        neutral.clone(),
        duplicate_neutral,
        succeeded.clone(),
    ];

    let planned = planned_retry_peers(&peers, &attempts, workspace_id, &blob_hash_value)
        .into_iter()
        .map(|peer| peer.peer_id.0.clone())
        .collect::<Vec<_>>();

    assert_eq!(
        planned,
        vec![succeeded.peer_id.0, neutral.peer_id.0, failed.peer_id.0]
    );
}

#[test]
fn runtime_creates_one_encrypted_device_scoped_personal_channel() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Personal Chat", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let first = runtime
        .create_direct_message_channel(
            workspace_id.clone(),
            "Ignored display label",
            runtime.device_id().clone(),
        )
        .unwrap();
    let second = runtime
        .create_direct_message_channel(
            workspace_id.clone(),
            "A different ignored label",
            runtime.device_id().clone(),
        )
        .unwrap();

    assert_eq!(second.channel_id, first.channel_id);
    assert_eq!(second.event_id, first.event_id);

    runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(first.channel_id.clone()),
            "remember this",
        )
        .unwrap();
    let snapshot = runtime
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let personal_channel = snapshot
        .channels
        .iter()
        .find(|channel| channel.channel_id == first.channel_id)
        .unwrap();

    assert_eq!(personal_channel.name, "dm-you");
    assert!(personal_channel.is_private);
    assert!(!personal_channel.direct_message);
    assert!(personal_channel.personal_notes);
    assert_eq!(
        personal_channel.member_device_ids,
        vec![runtime.device_id().0.clone()]
    );
    assert_eq!(personal_channel.unread_count, 0);
    assert!(
        snapshot
            .timeline
            .iter()
            .any(|item| item.body == "remember this")
    );

    let reopened = LocalRuntime::open(tempdir.path(), None).unwrap();
    let after_restart = reopened
        .create_direct_message_channel(workspace_id, "You", reopened.device_id().clone())
        .unwrap();
    assert_eq!(after_restart.channel_id, first.channel_id);
    assert_eq!(after_restart.event_id, first.event_id);
}

#[test]
fn direct_message_routing_reuses_only_the_exact_unshared_audience() {
    let tempdir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(tempdir.path().join("alice"), None).unwrap();
    let bob = LocalRuntime::open(tempdir.path().join("bob"), None).unwrap();
    let casey = LocalRuntime::open(tempdir.path().join("casey"), None).unwrap();
    let workspace_id = WorkspaceId(
        alice
            .create_workspace("Routing", "general")
            .unwrap()
            .workspace_id,
    );
    for teammate in [&bob, &casey] {
        alice
            .invite_member(
                workspace_id.clone(),
                teammate.device_id().clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
    }

    let same_named_room = alice
        .create_channel(workspace_id.clone(), "dm-same-name", true)
        .unwrap();
    let room_id = ChannelId(same_named_room.channel_id);
    alice
        .add_channel_member(
            workspace_id.clone(),
            room_id.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    alice
        .add_channel_member(
            workspace_id.clone(),
            room_id.clone(),
            casey.device_id().clone(),
        )
        .unwrap();

    let bob_dm = alice
        .create_direct_message_channel(workspace_id.clone(), "Same name", bob.device_id().clone())
        .unwrap();
    let casey_dm = alice
        .create_direct_message_channel(workspace_id.clone(), "Same name", casey.device_id().clone())
        .unwrap();
    assert_ne!(bob_dm.channel_id, room_id.0);
    assert_ne!(bob_dm.channel_id, casey_dm.channel_id);
    let reopened = alice
        .create_direct_message_channel(workspace_id.clone(), "New name", bob.device_id().clone())
        .unwrap();
    assert_eq!(reopened.channel_id, bob_dm.channel_id);

    let expanded = ChannelId(bob_dm.channel_id);
    alice
        .add_channel_member(
            workspace_id.clone(),
            expanded.clone(),
            casey.device_id().clone(),
        )
        .unwrap();
    alice
        .remove_channel_member(
            workspace_id.clone(),
            expanded.clone(),
            casey.device_id().clone(),
        )
        .unwrap();
    let fresh = alice
        .create_direct_message_channel(workspace_id.clone(), "New name", bob.device_id().clone())
        .unwrap();
    assert_ne!(fresh.channel_id, expanded.0);

    let snapshot = alice.decrypted_workspace_snapshot(workspace_id).unwrap();
    assert!(
        snapshot
            .channels
            .iter()
            .filter(|channel| channel.channel_id == room_id.0 || channel.channel_id == expanded.0)
            .all(|channel| !channel.direct_message)
    );
    assert!(
        snapshot
            .channels
            .iter()
            .any(|channel| channel.channel_id == fresh.channel_id && channel.direct_message)
    );
}

#[test]
fn notes_do_not_reuse_a_previously_shared_room() {
    let tempdir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(tempdir.path().join("alice"), None).unwrap();
    let bob = LocalRuntime::open(tempdir.path().join("bob"), None).unwrap();
    let workspace_id = WorkspaceId(
        alice
            .create_workspace("Notes routing", "general")
            .unwrap()
            .workspace_id,
    );
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let old_notes = alice
        .create_direct_message_channel(workspace_id.clone(), "You", alice.device_id().clone())
        .unwrap();
    let previously_shared = ChannelId(old_notes.channel_id);
    alice
        .add_channel_member(
            workspace_id.clone(),
            previously_shared.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    alice
        .remove_channel_member(
            workspace_id.clone(),
            previously_shared.clone(),
            bob.device_id().clone(),
        )
        .unwrap();
    let fresh = alice
        .create_direct_message_channel(workspace_id.clone(), "You", alice.device_id().clone())
        .unwrap();
    assert_ne!(fresh.channel_id, previously_shared.0);

    let snapshot = alice.decrypted_workspace_snapshot(workspace_id).unwrap();
    let notes_channels = snapshot
        .channels
        .iter()
        .filter(|channel| channel.personal_notes)
        .map(|channel| channel.channel_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(notes_channels, vec![fresh.channel_id.as_str()]);
}

#[test]
fn runtime_reopens_passphrase_encrypted_identity_file() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("identity pass"))
            .unwrap();
    let first_device_id = runtime.device_id().clone();
    let created = runtime
        .create_workspace("Encrypted Identity Runtime", "general")
        .unwrap();
    let identity_json = fs::read_to_string(tempdir.path().join("device.json")).unwrap();

    assert!(identity_json.contains("argon2id-aes-256-gcm-siv"));
    assert!(!identity_json.contains("ed25519_signing_key_hex"));

    let reopened =
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("identity pass"))
            .unwrap();
    assert_eq!(reopened.device_id(), &first_device_id);
    assert_eq!(reopened.list_workspaces().unwrap().len(), 1);

    assert!(matches!(
        LocalRuntime::open(tempdir.path(), None),
        Err(RuntimeError::Identity(
            IdentityError::EncryptedIdentityPassphraseRequired
        ))
    ));
    assert!(matches!(
        LocalRuntime::open_with_identity_passphrase(tempdir.path(), None, Some("wrong pass")),
        Err(RuntimeError::Identity(IdentityError::Crypto(
            CryptoError::OpenFailed
        )))
    ));
    assert!(!created.workspace_id.is_empty());
}
