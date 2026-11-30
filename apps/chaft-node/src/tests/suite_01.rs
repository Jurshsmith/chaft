use super::*;

#[test]
fn node_access_envelope_dedupe_is_workspace_scoped() {
    let tempdir = tempfile::tempdir().unwrap();
    let one = json!({
        "kind": "chaft.workspace-join-request.v1",
        "workspaceId": "wrk_access_one",
        "requestId": "req_same",
        "note": "first workspace"
    })
    .to_string();
    let two = json!({
        "kind": "chaft.workspace-join-request.v1",
        "workspaceId": "wrk_access_two",
        "requestId": "req_same",
        "note": "second workspace"
    })
    .to_string();

    write_access_envelope_entry(
        tempdir.path(),
        JOIN_REQUEST_INBOX_DIR,
        "requestText",
        None,
        &one,
    )
    .unwrap();
    write_access_envelope_entry(
        tempdir.path(),
        JOIN_REQUEST_INBOX_DIR,
        "requestText",
        None,
        &one,
    )
    .unwrap();
    write_access_envelope_entry(
        tempdir.path(),
        JOIN_REQUEST_INBOX_DIR,
        "requestText",
        None,
        &two,
    )
    .unwrap();

    let workspace_one = list_access_envelope_entries(
        tempdir.path(),
        JOIN_REQUEST_INBOX_DIR,
        "requestText",
        "wrk_access_one",
        20,
    )
    .unwrap();
    let workspace_two = list_access_envelope_entries(
        tempdir.path(),
        JOIN_REQUEST_INBOX_DIR,
        "requestText",
        "wrk_access_two",
        20,
    )
    .unwrap();

    assert_eq!(workspace_one.len(), 1);
    assert_eq!(workspace_two.len(), 1);
    assert!(
        String::from_utf8(workspace_one[0].clone())
            .unwrap()
            .contains("first workspace")
    );
    assert!(
        String::from_utf8(workspace_two[0].clone())
            .unwrap()
            .contains("second workspace")
    );
}

#[test]
fn node_access_envelope_rejects_workspace_mismatch() {
    let tempdir = tempfile::tempdir().unwrap();
    let envelope = json!({
        "kind": "chaft.workspace-join-response.v1",
        "workspaceId": "wrk_payload",
        "requestId": "req_mismatch",
        "resolution": "declined"
    })
    .to_string();

    let error = write_access_envelope_entry(
        tempdir.path(),
        JOIN_RESPONSE_INBOX_DIR,
        "responseText",
        Some("wrk_explicit"),
        &envelope,
    )
    .unwrap_err();

    assert!(error.to_string().contains("workspace ID mismatch"));
    assert!(
        list_access_envelope_entries(
            tempdir.path(),
            JOIN_RESPONSE_INBOX_DIR,
            "responseText",
            "wrk_payload",
            20
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn repair_storage_metadata_report_repairs_node_store_metadata() {
    let node_dir = tempfile::tempdir().unwrap();
    let store_path = node_dir.path().join("events.db");
    let store = EventStore::open(&store_path).unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    store.append_event(&root).unwrap();
    set_signature_valid_metadata(&store_path, &root.event_id, false);
    insert_corrupt_event_json(
        &store_path,
        &workspace_id,
        "evt_corrupt_node_repair_tripwire",
    );

    let before = mirror_status_storage_health(&store, &workspace_id);
    assert_eq!(before["promotableServableMetadataCount"].as_u64(), Some(1));
    assert_eq!(before["poisonedServableMetadataCount"].as_u64(), Some(1));

    let report = repair_storage_metadata_report(&store, &workspace_id).unwrap();

    assert_eq!(
        report["workspaceId"].as_str(),
        Some(workspace_id.0.as_str())
    );
    assert_eq!(
        report["repair"]["signatureValidMetadataBeforeCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        report["repair"]["signatureValidMetadataAfterCount"].as_u64(),
        Some(1)
    );
    assert_eq!(report["repair"]["repairedMetadataCount"].as_u64(), Some(2));
    assert_eq!(
        report["repair"]["promotedServableMetadataCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        report["repair"]["clearedUnservableMetadataCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        report["storageHealth"]["corruptEventCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        report["storageHealth"]["poisonedServableMetadataCount"].as_u64(),
        Some(0)
    );
    assert_eq!(
        report["storageHealth"]["promotableServableMetadataCount"].as_u64(),
        Some(0)
    );
    assert_eq!(
        report["storageHealth"]["servableEventCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        store
            .list_servable_events_for_workspace(&workspace_id.0)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn mirror_status_file_replaces_previous_json() {
    let node_dir = tempfile::tempdir().unwrap();
    let status_file = node_dir.path().join("mirror-status.json");
    let temp_file = node_dir.path().join("mirror-status.json.tmp");

    write_mirror_status_file_result(&status_file, &json!({ "health": "old" })).unwrap();
    fs::write(&temp_file, b"stale temp status").unwrap();
    write_mirror_status_file_result(
        &status_file,
        &json!({
            "health": "healthy",
            "lastResult": "success",
        }),
    )
    .unwrap();

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert!(!temp_file.exists());
}

#[test]
fn mirror_status_write_rejects_oversized_json_without_replacing_previous_status() {
    let node_dir = tempfile::tempdir().unwrap();
    let status_file = node_dir.path().join("mirror-status.json");
    write_mirror_status_file_result(
        &status_file,
        &json!({
            "health": "healthy",
            "lastResult": "success",
        }),
    )
    .unwrap();

    let oversized_status = json!({
        "health": "partial",
        "lastError": "x".repeat(MIRROR_STATUS_FILE_MAX_BYTES + 1),
    });
    let error = write_mirror_status_file_result(&status_file, &oversized_status).unwrap_err();
    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert!(
        error
            .to_string()
            .contains("mirror status JSON is too large")
    );
    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert!(mirror_status_temp_artifacts_under(node_dir.path()).is_empty());
}

#[test]
fn mirror_status_file_concurrent_writes_use_unique_temp_files() {
    let node_dir = tempfile::tempdir().unwrap();
    let status_file = Arc::new(node_dir.path().join("mirror-status.json"));
    let writer_count = 8usize;
    let barrier = Arc::new(Barrier::new(writer_count));
    let mut handles = Vec::new();

    for writer in 0..writer_count {
        let status_file = Arc::clone(&status_file);
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            barrier.wait();
            write_mirror_status_file_result(
                &status_file,
                &json!({
                    "health": "healthy",
                    "writer": writer,
                }),
            )
            .unwrap();
        }));
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file.as_ref()).unwrap()).unwrap();
    let writer = status["writer"].as_u64().unwrap();

    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert!(writer < writer_count as u64);
    assert!(mirror_status_temp_artifacts_under(node_dir.path()).is_empty());
}

#[test]
fn mirror_status_read_rejects_oversized_file_before_parse() {
    let node_dir = tempfile::tempdir().unwrap();
    let status_file = node_dir.path().join("mirror-status.json");
    let file = fs::File::create(&status_file).unwrap();
    file.set_len(MIRROR_STATUS_FILE_MAX_BYTES as u64 + 1)
        .unwrap();

    let error = read_mirror_status_file(&status_file).unwrap_err();
    assert!(error.to_string().contains("mirror status file"));
    assert!(error.to_string().contains("is too large"));
}

#[test]
fn mirror_status_read_write_reject_invalid_paths_before_filesystem_work() {
    let oversized_status_file = PathBuf::from("s".repeat(NODE_PATH_MAX_BYTES + 1));

    let blank_write =
        write_mirror_status_file_result(Path::new(""), &json!({ "health": "healthy" }))
            .unwrap_err();
    let oversized_write =
        write_mirror_status_file_result(&oversized_status_file, &json!({ "health": "healthy" }))
            .unwrap_err();
    let blank_read = read_mirror_status_file(Path::new("")).unwrap_err();
    let oversized_read = read_mirror_status_file(&oversized_status_file).unwrap_err();

    assert!(
        blank_write
            .to_string()
            .contains("mirror status file cannot be empty")
    );
    assert!(
        oversized_write
            .to_string()
            .contains("mirror status file is too large")
    );
    assert!(
        blank_read
            .to_string()
            .contains("mirror status file cannot be empty")
    );
    assert!(
        oversized_read
            .to_string()
            .contains("mirror status file is too large")
    );
}

#[test]
fn mirror_status_caps_partial_samples_and_preserves_counts() {
    let node_dir = tempfile::tempdir().unwrap();
    let status_file = node_dir.path().join("mirror-status.json");
    let workspace_id = WorkspaceId::new();
    let peer_endpoint = "direct+tcp://127.0.0.1:7001".to_owned();
    let peer = PeerAddress {
        peer_id: PeerId(peer_endpoint.clone()),
        endpoint: peer_endpoint.clone(),
    };
    let peer_set = MirrorPeerSet {
        configured: vec![peer.clone()],
        discovered: Vec::new(),
        active: vec![peer],
    };
    let missing_blob_hashes = (0..MAX_MIRROR_STATUS_MISSING_BLOB_HASH_SAMPLE_ROWS + 3)
        .map(|index| format!("missing-blob-{index:03}"))
        .collect::<Vec<_>>();
    let gaps = (0..MAX_MIRROR_STATUS_GAP_SAMPLE_ROWS + 3)
        .map(|index| MirrorWorkspaceGap {
            event_id: format!("event-{index:03}"),
            missing_parent_ids: vec![format!("parent-{index:03}")],
        })
        .collect::<Vec<_>>();
    let attempt = MirrorWorkspaceAttemptReport {
        peer_endpoint,
        successful_peer_count: 1,
        peer_failures: Vec::new(),
        report: MirrorWorkspaceReport {
            requested_event_count: 100,
            fetched_event_count: 90,
            fetched_blob_count: 12,
            missing_blob_count: missing_blob_hashes.len(),
            missing_blob_hashes,
            ignored_event_count: 4,
            gap_count: gaps.len(),
            gaps,
        },
    };
    let storage_health = json!({
        "workspaceId": workspace_id.0,
        "totalEventCount": 100,
        "parseableEventCount": 100,
        "corruptEventCount": 0,
        "signatureValidMetadataCount": 100,
        "servableEventCount": 100,
        "poisonedServableMetadataCount": 0,
        "promotableServableMetadataCount": 0,
        "nonServableParseableEventCount": 0,
    });

    write_mirror_success_status(
        Some(&status_file),
        &workspace_id,
        &peer_set,
        None,
        1_700_000_000_000,
        &storage_health,
        &attempt,
    );

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();
    let last_report = &status["lastReport"];

    assert_eq!(status["health"].as_str(), Some("partial"));
    assert_eq!(status["partial"].as_bool(), Some(true));
    assert_eq!(
        status["storageHealth"]["totalEventCount"].as_u64(),
        Some(100)
    );
    assert_eq!(
        status["storageHealth"]["poisonedServableMetadataCount"].as_u64(),
        Some(0)
    );
    assert_eq!(
        last_report["missingBlobCount"].as_u64(),
        Some((MAX_MIRROR_STATUS_MISSING_BLOB_HASH_SAMPLE_ROWS + 3) as u64)
    );
    assert_eq!(
        last_report["missingBlobHashes"].as_array().unwrap().len(),
        MAX_MIRROR_STATUS_MISSING_BLOB_HASH_SAMPLE_ROWS
    );
    assert_eq!(
        last_report["missingBlobHashes"][MAX_MIRROR_STATUS_MISSING_BLOB_HASH_SAMPLE_ROWS - 1]
            .as_str(),
        Some("missing-blob-063")
    );
    assert_eq!(
        last_report["gapCount"].as_u64(),
        Some((MAX_MIRROR_STATUS_GAP_SAMPLE_ROWS + 3) as u64)
    );
    assert_eq!(
        last_report["gaps"].as_array().unwrap().len(),
        MAX_MIRROR_STATUS_GAP_SAMPLE_ROWS
    );
    assert_eq!(
        last_report["gaps"][MAX_MIRROR_STATUS_GAP_SAMPLE_ROWS - 1]["eventId"].as_str(),
        Some("event-063")
    );
}

#[test]
fn mirror_status_caps_peer_failure_error_text() {
    let node_dir = tempfile::tempdir().unwrap();
    let status_file = node_dir.path().join("mirror-status.json");
    let workspace_id = WorkspaceId::new();
    let peer_endpoint = "direct+tcp://127.0.0.1:7001".to_owned();
    let peer = PeerAddress {
        peer_id: PeerId(peer_endpoint.clone()),
        endpoint: peer_endpoint.clone(),
    };
    let peer_set = MirrorPeerSet {
        configured: vec![peer.clone()],
        discovered: Vec::new(),
        active: vec![peer],
    };
    let long_error = "é".repeat(MAX_MIRROR_STATUS_ERROR_BYTES);
    let attempt_error = MirrorWorkspaceAttemptError {
        peer_failures: vec![MirrorPeerFailure {
            peer_endpoint,
            error: long_error,
        }],
    };
    let storage_health = json!({
        "workspaceId": workspace_id.0,
        "totalEventCount": 0,
        "parseableEventCount": 0,
        "corruptEventCount": 0,
        "signatureValidMetadataCount": 0,
        "servableEventCount": 0,
        "poisonedServableMetadataCount": 0,
        "promotableServableMetadataCount": 0,
        "nonServableParseableEventCount": 0,
    });

    write_mirror_failure_status(
        Some(&status_file),
        &workspace_id,
        &peer_set,
        None,
        1_700_000_000_000,
        &storage_health,
        &attempt_error,
    );

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();
    let last_error = status["lastError"].as_str().unwrap();
    let peer_error = status["peerFailures"][0]["error"].as_str().unwrap();

    assert_eq!(status["health"].as_str(), Some("unreachable"));
    assert!(last_error.len() <= MAX_MIRROR_STATUS_ERROR_BYTES);
    assert!(peer_error.len() <= MAX_MIRROR_STATUS_ERROR_BYTES);
    assert!(last_error.ends_with(STATUS_TRUNCATED_SUFFIX));
    assert!(peer_error.ends_with(STATUS_TRUNCATED_SUFFIX));
}

#[test]
fn mirror_status_local_storage_health_can_make_success_partial() {
    let node_dir = tempfile::tempdir().unwrap();
    let status_file = node_dir.path().join("mirror-status.json");
    let workspace_id = WorkspaceId::new();
    let peer_endpoint = "direct+tcp://127.0.0.1:7001".to_owned();
    let peer = PeerAddress {
        peer_id: PeerId(peer_endpoint.clone()),
        endpoint: peer_endpoint.clone(),
    };
    let peer_set = MirrorPeerSet {
        configured: vec![peer.clone()],
        discovered: Vec::new(),
        active: vec![peer],
    };
    let attempt = MirrorWorkspaceAttemptReport {
        peer_endpoint,
        successful_peer_count: 1,
        peer_failures: Vec::new(),
        report: MirrorWorkspaceReport {
            requested_event_count: 1,
            fetched_event_count: 1,
            fetched_blob_count: 0,
            missing_blob_count: 0,
            missing_blob_hashes: Vec::new(),
            ignored_event_count: 0,
            gap_count: 0,
            gaps: Vec::new(),
        },
    };
    let storage_health = json!({
        "workspaceId": workspace_id.0,
        "totalEventCount": 3,
        "parseableEventCount": 2,
        "corruptEventCount": 1,
        "signatureValidMetadataCount": 2,
        "servableEventCount": 1,
        "poisonedServableMetadataCount": 1,
        "promotableServableMetadataCount": 0,
        "nonServableParseableEventCount": 1,
    });

    write_mirror_success_status(
        Some(&status_file),
        &workspace_id,
        &peer_set,
        None,
        1_700_000_000_000,
        &storage_health,
        &attempt,
    );

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("partial"));
    assert_eq!(status["partial"].as_bool(), Some(true));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["gapCount"].as_u64(), Some(0));
    assert_eq!(
        status["storageHealth"]["corruptEventCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        status["storageHealth"]["poisonedServableMetadataCount"].as_u64(),
        Some(1)
    );
}

#[test]
fn mirror_status_summary_includes_health_counters_and_hosted_endpoint() {
    let status = json!({
        "schemaVersion": 1,
        "workspaceId": "wrk_status",
        "configuredPeers": ["127.0.0.1:7001", "127.0.0.1:7002"],
        "discoveredPeers": ["127.0.0.1:7003"],
        "activePeers": ["127.0.0.1:7001", "127.0.0.1:7002", "127.0.0.1:7003"],
        "hostedEndpoint": {
            "endpoint": "iroh://node?addr=127.0.0.1:7003",
            "transport": "iroh",
        },
        "checkedAtUnixMs": 1_700_000_000_000u64,
        "lastResult": "success",
        "health": "partial",
        "lastSuccessfulPeer": "127.0.0.1:7002",
        "peerFailures": [
            {
                "peerEndpoint": "127.0.0.1:7001",
                "error": "offline",
            },
        ],
        "lastReport": {
            "successfulPeerCount": 1,
            "requestedEventCount": 5,
            "fetchedEventCount": 3,
            "fetchedBlobCount": 2,
            "missingBlobCount": 1,
            "gapCount": 1,
        },
        "storageHealth": {
            "totalEventCount": 9,
            "corruptEventCount": 1,
            "poisonedServableMetadataCount": 2,
            "promotableServableMetadataCount": 3,
            "nonServableParseableEventCount": 4,
        },
    });

    let summary = mirror_status_summary_text_at(&status, 1_700_000_005_000u64);

    assert!(summary.contains("workspace=wrk_status"));
    assert!(summary.contains("health=partial"));
    assert!(summary.contains("checkedAtUnixMs=1700000000000"));
    assert!(summary.contains("ageMs=5000"));
    assert!(summary.contains("hostedEndpoint=iroh://node?addr=127.0.0.1:7003"));
    assert!(summary.contains("hostedTransport=iroh"));
    assert!(summary.contains("configuredPeers=2"));
    assert!(summary.contains("discoveredPeers=1"));
    assert!(summary.contains("activePeers=3"));
    assert!(summary.contains("successfulPeers=1"));
    assert!(summary.contains("missingBlobs=1"));
    assert!(summary.contains("gaps=1"));
    assert!(summary.contains("failures=1"));
    assert!(summary.contains("storageRows=9"));
    assert!(summary.contains("storageCorrupt=1"));
    assert!(summary.contains("storagePoisoned=2"));
    assert!(summary.contains("storagePromotable=3"));
    assert!(summary.contains("storageNonServable=4"));
    assert!(ensure_mirror_status_healthy(&status).is_err());
}

#[test]
fn mirror_status_healthy_gate_accepts_only_healthy_status() {
    assert!(ensure_mirror_status_healthy(&json!({ "health": "healthy" })).is_ok());
    assert!(ensure_mirror_status_healthy(&json!({ "health": "partial" })).is_err());
    assert!(ensure_mirror_status_healthy(&json!({})).is_err());
}

#[test]
fn mirror_status_freshness_gate_uses_checked_at_timestamp() {
    let status = json!({ "checkedAtUnixMs": 10_000u64 });

    assert!(ensure_mirror_status_fresh(&status, 5, 15_000).is_ok());
    assert!(ensure_mirror_status_fresh(&status, 5, 15_001).is_err());
    assert!(ensure_mirror_status_fresh(&json!({}), 5, 15_000).is_err());
    assert!(ensure_mirror_status_fresh(&status, 0, 10_000).is_ok());
    assert!(ensure_mirror_status_fresh(&status, 0, 10_001).is_err());
}

#[test]
fn mirror_blob_hashes_ignore_unmaterialized_gap_events() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let device_id = DeviceId("dev_owner".to_owned());
    let root = signed(SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::WorkspaceCreated {
            name: "Node Mirror".to_owned(),
        },
    ));
    let mut channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        device_id.clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel.parents = vec![root.event_id.clone()];
    let channel = signed(channel);
    let complete_message_id = MessageId::new();
    let (complete_blob_bytes, complete_blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &complete_message_id,
        b"materialized mirror attachment",
    );
    let mut complete_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id.clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            complete_message_id,
            Some(encrypted_attachment_ref(
                "materialized-blob",
                complete_blob_bytes.len() as u64,
                complete_blob_encryption,
            )),
        ),
    );
    complete_message.parents = vec![channel.event_id.clone()];
    let complete_message = signed(complete_message);
    let gap_message_id = MessageId::new();
    let (gap_blob_bytes, gap_blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &gap_message_id,
        b"gap mirror attachment",
    );
    let mut gap_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        device_id,
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            gap_message_id,
            Some(encrypted_attachment_ref(
                "gap-blob",
                gap_blob_bytes.len() as u64,
                gap_blob_encryption,
            )),
        ),
    );
    gap_message.parents = vec![EventId("evt_missing_gap_parent".to_owned())];
    let gap_message = signed(gap_message);

    for event in [&root, &channel, &complete_message, &gap_message] {
        store.append_event(event).unwrap();
    }

    let materialized = materialized_workspace_events(&store, &workspace_id).unwrap();
    let blob_hashes = attachment_blob_hashes(&materialized);

    assert_eq!(blob_hashes, vec!["materialized-blob".to_owned()]);
    assert_eq!(
        store
            .list_events_for_workspace(&workspace_id.0)
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn mirror_blob_hashes_ignore_corrupt_local_event_json() {
    let node_dir = tempfile::tempdir().unwrap();
    let store_path = node_dir.path().join("events.db");
    let store = EventStore::open(&store_path).unwrap();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel.parents = vec![root.event_id.clone()];
    let channel = owner.sign_event(channel);
    let message_id = MessageId::new();
    let (blob_bytes, blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &message_id,
        b"materialized mirror attachment",
    );
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            message_id,
            Some(encrypted_attachment_ref(
                "materialized-blob",
                blob_bytes.len() as u64,
                blob_encryption,
            )),
        ),
    );
    message.parents = vec![channel.event_id.clone()];
    let message = owner.sign_event(message);

    for event in [&root, &channel, &message] {
        store.append_event(event).unwrap();
    }
    insert_corrupt_event_json(
        &store_path,
        &workspace_id,
        "evt_corrupt_node_materialization_tripwire",
    );
    assert!(store.list_events_for_workspace(&workspace_id.0).is_err());

    let materialized = materialized_workspace_events(&store, &workspace_id).unwrap();
    let blob_hashes = attachment_blob_hashes(&materialized);

    assert_eq!(materialized.len(), 3);
    assert_eq!(blob_hashes, vec!["materialized-blob".to_owned()]);
}

#[test]
fn mirror_blob_hashes_ignore_invalid_signature_event_blobs() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel.parents = vec![root.event_id.clone()];
    let channel = owner.sign_event(channel);
    let valid_message_id = MessageId::new();
    let (valid_blob_bytes, valid_blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &valid_message_id,
        b"valid mirror attachment",
    );
    let mut valid_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            valid_message_id,
            Some(encrypted_attachment_ref(
                "valid-blob",
                valid_blob_bytes.len() as u64,
                valid_blob_encryption,
            )),
        ),
    );
    valid_message.parents = vec![channel.event_id.clone()];
    let valid_message = owner.sign_event(valid_message);
    let forged_message_id = MessageId::new();
    let (forged_blob_bytes, forged_blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &forged_message_id,
        b"forged mirror attachment",
    );
    let mut forged_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            forged_message_id,
            Some(encrypted_attachment_ref(
                "forged-blob",
                forged_blob_bytes.len() as u64,
                forged_blob_encryption,
            )),
        ),
    );
    forged_message.parents = vec![valid_message.event_id.clone()];
    let mut forged_message = owner.sign_event(forged_message);
    forged_message.signature[0] ^= 1;

    for event in [&root, &channel, &valid_message, &forged_message] {
        store.append_event(event).unwrap();
    }

    let materialized = materialized_workspace_events(&store, &workspace_id).unwrap();
    let blob_hashes = attachment_blob_hashes(&materialized);

    assert_eq!(blob_hashes, vec!["valid-blob".to_owned()]);
    assert_eq!(
        store
            .list_events_for_workspace(&workspace_id.0)
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn discovered_peer_addresses_ignore_invalid_signature_endpoint_hints() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut forged_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "forged-backup".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7999".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    forged_endpoint.parents = vec![root.event_id.clone()];
    let mut forged_endpoint = owner.sign_event(forged_endpoint);
    forged_endpoint.signature[0] ^= 1;
    for event in [&root, &forged_endpoint] {
        store.append_event(event).unwrap();
    }

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    assert!(peers.is_empty());
}

#[test]
fn discovered_peer_addresses_ignore_oversized_endpoint_hints() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "oversized-backup".to_owned(),
            endpoint: "e".repeat(PEER_ENDPOINT_MAX_BYTES + 1),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    endpoint.parents = vec![root.event_id.clone()];
    let endpoint = owner.sign_event(endpoint);
    for event in [&root, &endpoint] {
        store.append_event(event).unwrap();
    }

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    assert!(peers.is_empty());
}

#[test]
fn discovered_peer_addresses_ignore_blank_endpoint_hints() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    store.append_event(&root).unwrap();

    for (endpoint_id, endpoint, transport) in [
        (" ", "direct+tcp://127.0.0.1:7997", "direct-tcp"),
        ("blank-endpoint", " ", "direct-tcp"),
        ("blank-transport", "direct+tcp://127.0.0.1:7998", " "),
    ] {
        let mut blank_hint = SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.device_id().clone(),
            EventBody::PeerEndpointPublished {
                endpoint_id: endpoint_id.to_owned(),
                endpoint: endpoint.to_owned(),
                transport: transport.to_owned(),
                is_backup_peer: true,
                expires_at_ms: None,
                replica_storage_class: None,
                replica_retention_hint: None,
            },
        );
        blank_hint.parents = vec![root.event_id.clone()];
        store.append_event(&owner.sign_event(blank_hint)).unwrap();
    }

    let mut supported_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "direct-node".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7999".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    supported_endpoint.parents = vec![root.event_id.clone()];
    store
        .append_event(&owner.sign_event(supported_endpoint))
        .unwrap();

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].endpoint, "direct+tcp://127.0.0.1:7999");
}

#[test]
fn discovered_peer_addresses_ignore_unsupported_endpoint_schemes() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut unsupported_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "centralized-ws".to_owned(),
            endpoint: "wss://central.example.invalid/sync".to_owned(),
            transport: "wss".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    unsupported_endpoint.parents = vec![root.event_id.clone()];
    let unsupported_endpoint = owner.sign_event(unsupported_endpoint);
    let mut supported_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "direct-node".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7999".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    supported_endpoint.parents = vec![root.event_id.clone()];
    let supported_endpoint = owner.sign_event(supported_endpoint);
    for event in [&root, &unsupported_endpoint, &supported_endpoint] {
        store.append_event(event).unwrap();
    }

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].endpoint, "direct+tcp://127.0.0.1:7999");
}

#[test]
fn discovered_peer_addresses_ignore_mismatched_endpoint_transport_labels() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut mismatched_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "bad-label".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7998".to_owned(),
            transport: "iroh".to_owned(),
            is_backup_peer: false,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    mismatched_endpoint.parents = vec![root.event_id.clone()];
    let mismatched_endpoint = owner.sign_event(mismatched_endpoint);
    let mut supported_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "direct-node".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7999".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    supported_endpoint.parents = vec![root.event_id.clone()];
    let supported_endpoint = owner.sign_event(supported_endpoint);
    for event in [&root, &mismatched_endpoint, &supported_endpoint] {
        store.append_event(event).unwrap();
    }

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].endpoint, "direct+tcp://127.0.0.1:7999");
}

#[test]
fn workspace_id_arg_trims_cli_input() {
    let workspace_id = workspace_id_arg("  wrk_node_mirror  ".to_owned()).unwrap();

    assert_eq!(workspace_id.0, "wrk_node_mirror");
}

#[test]
fn workspace_id_arg_rejects_blank_cli_input() {
    let error = workspace_id_arg(" \t\n ".to_owned()).unwrap_err();

    assert!(error.to_string().contains("workspace ID cannot be empty"));
}

#[test]
fn node_path_args_reject_blank_paths() {
    let error = checked_node_path_arg(PathBuf::new(), "data directory").unwrap_err();

    assert!(error.to_string().contains("data directory cannot be empty"));
}

#[test]
fn node_path_args_reject_oversized_paths() {
    let error = checked_node_path_arg(
        PathBuf::from("d".repeat(NODE_PATH_MAX_BYTES + 1)),
        "data directory",
    )
    .unwrap_err();

    assert!(error.to_string().contains("data directory is too large"));
}

#[test]
fn node_derived_paths_reject_oversized_paths() {
    let data_dir = PathBuf::from("d".repeat(NODE_PATH_MAX_BYTES));
    let error = checked_node_child_path(&data_dir, "events.db", "event store path").unwrap_err();

    assert!(error.to_string().contains("event store path is too large"));
}

#[test]
fn node_store_helpers_reject_invalid_paths_before_filesystem_work() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = tempdir.path().join("node-data");
    let oversized_store = PathBuf::from("e".repeat(NODE_PATH_MAX_BYTES + 1));
    let oversized_blob = PathBuf::from("b".repeat(NODE_PATH_MAX_BYTES + 1));

    let store_error = match open_node_store(&data_dir, &oversized_store) {
        Ok(_) => panic!("expected oversized store path to fail"),
        Err(error) => error,
    };
    let blob_error =
        match open_node_store_with_blobs(&data_dir, &data_dir.join("events.db"), &oversized_blob) {
            Ok(_) => panic!("expected oversized blob path to fail"),
            Err(error) => error,
        };

    assert!(
        store_error
            .to_string()
            .contains("event store path is too large")
    );
    assert!(
        blob_error
            .to_string()
            .contains("blob store path is too large")
    );
    assert!(!data_dir.exists());
}

#[test]
fn mirror_status_file_path_rejects_oversized_explicit_path() {
    let error = mirror_status_file_path(
        Path::new("data"),
        Some(PathBuf::from("s".repeat(NODE_PATH_MAX_BYTES + 1))),
    )
    .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("mirror status file is too large")
    );
}

#[test]
fn mirror_status_file_path_rejects_oversized_default_path() {
    let data_dir = PathBuf::from("d".repeat(NODE_PATH_MAX_BYTES));
    let error = mirror_status_file_path(&data_dir, None).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("mirror status file is too large")
    );
}

#[test]
fn workspace_id_arg_rejects_oversized_cli_input() {
    let error = workspace_id_arg("w".repeat(WORKSPACE_ID_MAX_BYTES + 1)).unwrap_err();

    assert!(error.to_string().contains("workspace ID is too large"));
}

#[test]
fn mirror_peer_addresses_reject_oversized_configured_endpoints() {
    let error = mirror_peer_addresses(vec!["e".repeat(PEER_ENDPOINT_MAX_BYTES + 1)]).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("mirror peer endpoint is too large")
    );
}

#[test]
fn mirror_peer_addresses_reject_unsupported_configured_endpoint_schemes() {
    for endpoint in [
        "https://central.example.invalid/sync",
        "wss://central.example.invalid/sync",
        "relay://relay.example.invalid/device",
        "discovery://workspace",
    ] {
        let error = mirror_peer_addresses(vec![endpoint.to_owned()]).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("direct TCP or native Iroh direct route"),
            "unexpected error for {endpoint}: {error}"
        );
    }
}

#[test]
fn mirror_peer_addresses_reject_malformed_configured_direct_endpoints() {
    for endpoint in [
        "direct+tcp://127.0.0.1:0",
        "tcp://127.0.0.1:0",
        "127.0.0.1:0",
        "127.0.0.1:not-a-port",
        "direct+tcp://127.0.0.1",
    ] {
        let error = mirror_peer_addresses(vec![endpoint.to_owned()]).unwrap_err();

        assert!(
            error
                .to_string()
                .contains("direct TCP or native Iroh direct route"),
            "unexpected error for {endpoint}: {error}"
        );
    }
}
