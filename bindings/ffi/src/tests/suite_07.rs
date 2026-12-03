use super::*;

#[test]
fn runtime_direct_network_ffi_publishes_event_with_trust_snapshot() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Partial Publish", "general")
        .unwrap();
    let sent = alice
        .send_message(
            WorkspaceId(created.workspace_id.clone()),
            ChannelId(created.channel_id),
            "ffi proof publish plaintext",
        )
        .unwrap();
    let sent_event_id = sent.event_id.clone();
    drop(alice);

    let (endpoint_tx, endpoint_rx) = mpsc::channel();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let node_store_path = node_dir.path().join("events.db");
    let node_store_for_assert = node_store_path.clone();
    let server_thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let node_store = EventStore::open(&node_store_path).unwrap();
            let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
                .await
                .unwrap();
            endpoint_tx
                .send(server.local_addr().unwrap().to_string())
                .unwrap();
            server.serve_until_shutdown(shutdown_rx).await.unwrap();
        });
    });
    let endpoint = endpoint_rx.recv_timeout(Duration::from_secs(5)).unwrap();

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id_c = CString::new(created.workspace_id.clone()).unwrap();
    let event_id_c = CString::new(sent_event_id.clone()).unwrap();
    let endpoint_c = CString::new(endpoint).unwrap();
    let published_json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_event_with_trust_snapshot_direct_result_json(
                alice_dir_c.as_ptr(),
                std::ptr::null(),
                workspace_id_c.as_ptr(),
                event_id_c.as_ptr(),
                endpoint_c.as_ptr(),
            ),
        )
    };
    let published = serde_json::from_str::<Value>(&published_json).unwrap();
    assert_eq!(published["ok"], true);
    assert_eq!(published["value"]["workspaceId"], created.workspace_id);
    assert_eq!(
        published["value"]["publishedEventIds"][0],
        Value::String(sent_event_id.clone())
    );

    shutdown_tx.send(()).unwrap();
    server_thread.join().unwrap();

    let node_store = EventStore::open(node_store_for_assert).unwrap();
    let node_events = node_store
        .list_events_for_workspace(&created.workspace_id)
        .unwrap();
    assert_eq!(node_events.len(), 1);
    assert_eq!(node_events[0].event_id.0, sent_event_id);
}

#[test]
fn runtime_direct_network_ffi_backs_up_workspace_content_slices() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Partial Backup", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = alice
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "ffi backup slice plaintext",
        )
        .unwrap();
    let reaction = alice
        .add_reaction(workspace_id, MessageId(sent.message_id.clone()), "+1")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let private_channel = alice
        .create_channel(workspace_id.clone(), "strategy", true)
        .unwrap();
    let private_channel_id = ChannelId(private_channel.channel_id);
    let key_package = alice
        .publish_openmls_device_key_package(workspace_id.clone())
        .unwrap();
    alice
        .create_openmls_workspace_group(workspace_id.clone())
        .unwrap();
    alice
        .create_openmls_channel_group(workspace_id.clone(), private_channel_id)
        .unwrap();
    let openmls_updates = alice.update_workspace_openmls_groups(workspace_id).unwrap();
    let sent_event_id = sent.event_id.clone();
    let reaction_event_id = reaction.event_id.clone();
    let expected_event_ids = vec![
        sent_event_id.clone(),
        reaction_event_id.clone(),
        key_package.event_id.clone(),
        openmls_updates.updated_event_ids[0].clone(),
        openmls_updates.updated_event_ids[1].clone(),
    ];
    drop(alice);

    let (endpoint_tx, endpoint_rx) = mpsc::channel();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let node_store_path = node_dir.path().join("events.db");
    let node_store_for_assert = node_store_path.clone();
    let server_thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let node_store = EventStore::open(&node_store_path).unwrap();
            let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
                .await
                .unwrap();
            endpoint_tx
                .send(server.local_addr().unwrap().to_string())
                .unwrap();
            server.serve_until_shutdown(shutdown_rx).await.unwrap();
        });
    });
    let endpoint = endpoint_rx.recv_timeout(Duration::from_secs(5)).unwrap();

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id_c = CString::new(created.workspace_id.clone()).unwrap();
    let endpoint_c = CString::new(endpoint).unwrap();
    let backed_up_json = unsafe {
        take_ffi_string(chaft_runtime_backup_workspace_direct_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            endpoint_c.as_ptr(),
        ))
    };
    let backed_up = serde_json::from_str::<Value>(&backed_up_json).unwrap();
    assert_eq!(backed_up["ok"], true, "backed_up response: {backed_up}");
    assert_eq!(backed_up["value"]["workspaceId"], created.workspace_id);
    assert_eq!(
        backed_up["value"]["publishedEventIds"].as_array().unwrap(),
        &expected_event_ids
            .iter()
            .cloned()
            .map(Value::String)
            .collect::<Vec<_>>()
    );

    shutdown_tx.send(()).unwrap();
    server_thread.join().unwrap();

    let node_store = EventStore::open(node_store_for_assert).unwrap();
    let node_events = node_store
        .list_events_for_workspace(&created.workspace_id)
        .unwrap();
    assert_eq!(
        node_events
            .into_iter()
            .map(|event| event.event_id.0)
            .collect::<Vec<_>>(),
        expected_event_ids
    );
}

#[test]
fn runtime_direct_network_ffi_retries_blob_transfer_ledger() {
    let alice_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Blob Retry", "general")
        .unwrap();
    drop(alice);

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id_c = CString::new(created.workspace_id.clone()).unwrap();
    let peers_c = CString::new("127.0.0.1:7777;127.0.0.1:7778").unwrap();
    let retried_json = unsafe {
        take_ffi_string(chaft_runtime_retry_blob_transfers_direct_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            peers_c.as_ptr(),
        ))
    };
    let retried = serde_json::from_str::<Value>(&retried_json).unwrap();
    assert_eq!(retried["ok"], true);
    assert_eq!(retried["value"]["workspaceId"], created.workspace_id);
    assert_eq!(retried["value"]["pendingAttemptCount"], 0);
    assert!(
        retried["value"]["pendingAttemptIds"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(retried["value"]["blobTransferAttemptCount"], 0);
    assert!(
        retried["value"]["blobTransferAttempts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn runtime_direct_network_ffi_deduplicates_retry_peer_endpoints_before_limit() {
    let alice_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Retry Dedupe", "general")
        .unwrap();
    drop(alice);

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id_c = CString::new(created.workspace_id.clone()).unwrap();
    let repeated_peer_list = (0..=PEER_ENDPOINT_LIST_MAX_ITEMS)
        .map(|_| "127.0.0.1:7777")
        .collect::<Vec<_>>()
        .join(";");
    let repeated_peer_list = CString::new(repeated_peer_list).unwrap();
    let retried_json = unsafe {
        take_ffi_string(chaft_runtime_retry_blob_transfers_direct_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            repeated_peer_list.as_ptr(),
        ))
    };
    let retried = serde_json::from_str::<Value>(&retried_json).unwrap();

    assert_eq!(retried["ok"], true);
    assert_eq!(retried["value"]["workspaceId"], created.workspace_id);
    assert_eq!(retried["value"]["pendingAttemptCount"], 0);
}

#[test]
fn runtime_direct_network_ffi_rejects_oversized_peer_endpoint_inputs() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Endpoint Limit", "general")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let oversized_endpoint = CString::new("e".repeat(PEER_ENDPOINT_MAX_BYTES + 1)).unwrap();
    let published_json = unsafe {
        take_ffi_string(chaft_runtime_publish_workspace_direct_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            oversized_endpoint.as_ptr(),
        ))
    };
    let published = serde_json::from_str::<Value>(&published_json).unwrap();
    assert_eq!(published["ok"], false);
    assert_eq!(published["error"]["code"], "peer_endpoint_too_large");
    assert!(
        published["error"]["message"]
            .as_str()
            .unwrap()
            .contains("peer endpoint is too large")
    );

    let peer_list = (0..=PEER_ENDPOINT_LIST_MAX_ITEMS)
        .map(|index| format!("direct+tcp://127.0.0.1:{}", 10_000 + index))
        .collect::<Vec<_>>()
        .join(";");
    let peer_list = CString::new(peer_list).unwrap();
    let retried_json = unsafe {
        take_ffi_string(chaft_runtime_retry_blob_transfers_direct_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            peer_list.as_ptr(),
        ))
    };
    let retried = serde_json::from_str::<Value>(&retried_json).unwrap();
    assert_eq!(retried["ok"], false);
    assert_eq!(retried["error"]["code"], "peer_endpoint_list_too_large");

    let oversized_listen = CString::new("l".repeat(PEER_ENDPOINT_MAX_BYTES + 1)).unwrap();
    let started_json = unsafe {
        take_ffi_string(chaft_runtime_start_direct_peer_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            oversized_listen.as_ptr(),
        ))
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();
    assert_eq!(started["ok"], false);
    assert_eq!(started["error"]["code"], "peer_endpoint_too_large");
}

#[test]
fn runtime_direct_network_ffi_rejects_unsupported_peer_endpoint_inputs() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Chaft FFI Endpoint Policy", "general")
        .unwrap();
    drop(runtime);

    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let unsupported_endpoint = CString::new("https://central.example.invalid/sync").unwrap();
    let published_json = unsafe {
        take_ffi_string(chaft_runtime_publish_workspace_direct_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            unsupported_endpoint.as_ptr(),
        ))
    };
    let published = serde_json::from_str::<Value>(&published_json).unwrap();

    assert_eq!(published["ok"], false);
    assert_eq!(published["error"]["code"], "peer_endpoint_unsupported");
    assert!(
        published["error"]["message"]
            .as_str()
            .unwrap()
            .contains("direct TCP or native Iroh direct route")
    );
}

#[test]
fn runtime_direct_network_ffi_rejects_unsupported_peer_before_runtime_open() {
    let tempdir = tempfile::tempdir().unwrap();
    let unsupported_endpoint = CString::new("https://central.example.invalid/sync").unwrap();
    let workspace_id = CString::new("wrk_reject_before_open").unwrap();
    let event_id = CString::new(format!(
        "evt_{}",
        "0".repeat(chaft_types::EVENT_ID_HASH_HEX_BYTES)
    ))
    .unwrap();

    let calls: Vec<Box<dyn Fn(*const c_char) -> String>> = vec![
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_publish_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                unsupported_endpoint.as_ptr(),
            ))
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_backup_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                unsupported_endpoint.as_ptr(),
            ))
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(
                chaft_runtime_publish_event_with_trust_snapshot_direct_result_json(
                    data_dir,
                    std::ptr::null(),
                    workspace_id.as_ptr(),
                    event_id.as_ptr(),
                    unsupported_endpoint.as_ptr(),
                ),
            )
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_pull_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                unsupported_endpoint.as_ptr(),
            ))
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_sync_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                unsupported_endpoint.as_ptr(),
            ))
        }),
    ];

    for (index, call) in calls.into_iter().enumerate() {
        let data_path = tempdir.path().join(format!("missing-runtime-{index}"));
        let data_dir = CString::new(data_path.to_string_lossy().as_bytes()).unwrap();
        let json = call(data_dir.as_ptr());
        let value = serde_json::from_str::<Value>(&json).unwrap();

        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["code"], "peer_endpoint_unsupported");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("direct TCP or native Iroh direct route")
        );
        assert!(
            !data_path.exists(),
            "unsupported peer endpoint should be rejected before runtime open"
        );
    }
}

#[test]
fn runtime_direct_network_ffi_rejects_blank_workspace_before_runtime_open() {
    let tempdir = tempfile::tempdir().unwrap();
    let workspace_id = CString::new("   ").unwrap();
    let event_id = CString::new(format!(
        "evt_{}",
        "0".repeat(chaft_types::EVENT_ID_HASH_HEX_BYTES)
    ))
    .unwrap();
    let peer_endpoint = CString::new("direct+tcp://127.0.0.1:1").unwrap();

    let calls: Vec<Box<dyn Fn(*const c_char) -> String>> = vec![
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_publish_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                peer_endpoint.as_ptr(),
            ))
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_backup_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                peer_endpoint.as_ptr(),
            ))
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(
                chaft_runtime_publish_event_with_trust_snapshot_direct_result_json(
                    data_dir,
                    std::ptr::null(),
                    workspace_id.as_ptr(),
                    event_id.as_ptr(),
                    peer_endpoint.as_ptr(),
                ),
            )
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_pull_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                peer_endpoint.as_ptr(),
            ))
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_sync_workspace_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                peer_endpoint.as_ptr(),
            ))
        }),
        Box::new(|data_dir| unsafe {
            take_ffi_string(chaft_runtime_retry_blob_transfers_direct_result_json(
                data_dir,
                std::ptr::null(),
                workspace_id.as_ptr(),
                peer_endpoint.as_ptr(),
            ))
        }),
    ];

    for (index, call) in calls.into_iter().enumerate() {
        let data_path = tempdir
            .path()
            .join(format!("missing-runtime-blank-{index}"));
        let data_dir = CString::new(data_path.to_string_lossy().as_bytes()).unwrap();
        let json = call(data_dir.as_ptr());
        let value = serde_json::from_str::<Value>(&json).unwrap();

        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["code"], "workspace_id_required");
        assert!(
            !data_path.exists(),
            "blank workspace ID should be rejected before runtime open"
        );
    }
}

#[test]
fn runtime_direct_network_ffi_rejects_noncanonical_event_before_runtime_open() {
    let tempdir = tempfile::tempdir().unwrap();
    let workspace_id = CString::new("wrk_reject_before_open").unwrap();
    let event_id = CString::new("evt_NOT_CANONICAL").unwrap();
    let peer_endpoint = CString::new("direct+tcp://127.0.0.1:1").unwrap();
    let data_path = tempdir.path().join("missing-runtime-noncanonical-event");
    let data_dir = CString::new(data_path.to_string_lossy().as_bytes()).unwrap();

    let json = unsafe {
        take_ffi_string(
            chaft_runtime_publish_event_with_trust_snapshot_direct_result_json(
                data_dir.as_ptr(),
                std::ptr::null(),
                workspace_id.as_ptr(),
                event_id.as_ptr(),
                peer_endpoint.as_ptr(),
            ),
        )
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "event_id_not_canonical");
    assert!(
        !data_path.exists(),
        "non-canonical event ID should be rejected before runtime open"
    );
}

#[test]
fn runtime_direct_peer_ffi_rejects_invalid_listen_endpoint_before_runtime_open() {
    let data_file = tempfile::NamedTempFile::new().unwrap();
    let data_dir = CString::new(data_file.path().to_string_lossy().as_bytes()).unwrap();
    let unsupported_listen = CString::new("https://central.example.invalid/listen").unwrap();
    let started_json = unsafe {
        take_ffi_string(chaft_runtime_start_direct_peer_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            unsupported_listen.as_ptr(),
        ))
    };
    let started = serde_json::from_str::<Value>(&started_json).unwrap();

    assert_eq!(started["ok"], false);
    assert_eq!(started["error"]["code"], "peer_endpoint_unsupported");
    assert!(
        started["error"]["message"]
            .as_str()
            .unwrap()
            .contains("direct listen endpoint must be host:port")
    );
}

#[test]
fn runtime_direct_network_ffi_syncs_workspace() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Chaft FFI Full Sync", "general")
        .unwrap();
    alice
        .send_message(
            WorkspaceId(created.workspace_id.clone()),
            ChannelId(created.channel_id),
            "ffi sync plaintext",
        )
        .unwrap();
    drop(alice);

    let (endpoint_tx, endpoint_rx) = mpsc::channel();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let node_store_path = node_dir.path().join("events.db");
    let server_thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let node_store = EventStore::open(&node_store_path).unwrap();
            let server = DirectPeerServer::bind("127.0.0.1:0", node_store)
                .await
                .unwrap();
            endpoint_tx
                .send(server.local_addr().unwrap().to_string())
                .unwrap();
            server.serve_until_shutdown(shutdown_rx).await.unwrap();
        });
    });
    let endpoint = endpoint_rx.recv_timeout(Duration::from_secs(5)).unwrap();

    let alice_dir_c = CString::new(alice_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id_c = CString::new(created.workspace_id.clone()).unwrap();
    let endpoint_c = CString::new(endpoint).unwrap();
    let synced_json = unsafe {
        take_ffi_string(chaft_runtime_sync_workspace_direct_result_json(
            alice_dir_c.as_ptr(),
            std::ptr::null(),
            workspace_id_c.as_ptr(),
            endpoint_c.as_ptr(),
        ))
    };
    let synced = serde_json::from_str::<Value>(&synced_json).unwrap();
    assert_eq!(synced["ok"], true);
    assert_eq!(synced["value"]["workspaceId"], created.workspace_id);
    // The first sync publishes the three workspace/message events plus the
    // four spare OpenMLS key packages created during access reconciliation.
    assert_eq!(synced["value"]["published"]["publishedEventCount"], 7);
    assert_eq!(
        synced["value"]["published"]["publishedEventIds"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    assert_eq!(synced["value"]["pulled"]["fetchedEventCount"], 0);
    assert_eq!(
        synced["value"]["pulled"]["fetchedEventIds"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    shutdown_tx.send(()).unwrap();
    server_thread.join().unwrap();
}

#[test]
fn runtime_action_ffi_reports_authorization_errors() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Chaft", "general").unwrap();
    let exported = alice
        .export_workspace_key(WorkspaceId(created.workspace_id.clone()))
        .unwrap();
    bob.import_workspace_key(exported).unwrap();
    drop(alice);
    drop(bob);

    let bob_dir = CString::new(bob_dir.path().to_string_lossy().as_bytes()).unwrap();
    let workspace_id = CString::new(created.workspace_id).unwrap();
    let channel_id = CString::new(created.channel_id).unwrap();
    let text = CString::new("should fail").unwrap();
    let json = unsafe {
        take_ffi_string(chaft_runtime_send_message_result_json(
            bob_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            channel_id.as_ptr(),
            text.as_ptr(),
        ))
    };
    let value = serde_json::from_str::<Value>(&json).unwrap();

    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "runtime_send_message_failed");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no local events")
    );
}

#[test]
fn runtime_action_ffi_rejects_oversized_message_markdown() {
    let tempdir = tempfile::tempdir().unwrap();
    let data_dir = CString::new(tempdir.path().to_string_lossy().as_bytes()).unwrap();
    let name = CString::new("Chaft FFI Message Limit").unwrap();
    let channel_name = CString::new("general").unwrap();
    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            name.as_ptr(),
            channel_name.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    let workspace_id = CString::new(created["value"]["workspaceId"].as_str().unwrap()).unwrap();
    let channel_id = CString::new(created["value"]["channelId"].as_str().unwrap()).unwrap();
    let oversized_text = CString::new("x".repeat(70 * 1024)).unwrap();

    let sent_json = unsafe {
        take_ffi_string(chaft_runtime_send_message_result_json(
            data_dir.as_ptr(),
            std::ptr::null(),
            workspace_id.as_ptr(),
            channel_id.as_ptr(),
            oversized_text.as_ptr(),
        ))
    };
    let sent = serde_json::from_str::<Value>(&sent_json).unwrap();

    assert_eq!(sent["ok"], false);
    assert_eq!(sent["error"]["code"], "message_markdown_too_large");
    assert!(
        sent["error"]["message"]
            .as_str()
            .unwrap()
            .contains("message markdown is too large")
    );
}

#[test]
fn ffi_abi_version_and_upgradeability_exports_roundtrip() {
    assert_eq!(chaft_ffi_abi_version(), CHAFT_FFI_ABI_VERSION);

    let source_dir = tempfile::tempdir().unwrap();
    let backup_dir = tempfile::tempdir().unwrap();
    let restore_dir = tempfile::tempdir().unwrap();
    let data_dir_c = CString::new(source_dir.path().to_string_lossy().as_bytes()).unwrap();
    let name_c = CString::new("Upgradeability FFI Test").unwrap();
    let channel_c = CString::new("general").unwrap();

    let created_json = unsafe {
        take_ffi_string(chaft_runtime_create_workspace_result_json(
            data_dir_c.as_ptr(),
            std::ptr::null(),
            name_c.as_ptr(),
            channel_c.as_ptr(),
        ))
    };
    let created = serde_json::from_str::<Value>(&created_json).unwrap();
    assert_eq!(created["ok"], true);
    let workspace_id = created["value"]["workspaceId"].as_str().unwrap().to_owned();

    let status_json = unsafe {
        take_ffi_string(chaft_runtime_storage_format_status_result_json(
            data_dir_c.as_ptr(),
            std::ptr::null(),
        ))
    };
    let status = serde_json::from_str::<Value>(&status_json).unwrap();
    assert_eq!(status["ok"], true);
    assert_eq!(
        status["value"]["storageFormatVersion"],
        u64::from(chaft_runtime::CURRENT_STORAGE_FORMAT_VERSION)
    );

    let prep_json = unsafe {
        take_ffi_string(chaft_runtime_prepare_for_upgrade_shutdown_result_json(
            data_dir_c.as_ptr(),
            std::ptr::null(),
        ))
    };
    let prep = serde_json::from_str::<Value>(&prep_json).unwrap();
    assert_eq!(prep["ok"], true);
    assert_eq!(prep["value"]["checkpointed"], true);

    let backup_path = backup_dir.path().join("full-backup.chaft-backup");
    let backup_path_c = CString::new(backup_path.to_string_lossy().as_bytes()).unwrap();
    let passphrase_c = CString::new("strong-backup-passphrase-for-ffi").unwrap();
    let export_json = unsafe {
        take_ffi_string(chaft_runtime_export_encrypted_backup_result_json(
            data_dir_c.as_ptr(),
            std::ptr::null(),
            backup_path_c.as_ptr(),
            passphrase_c.as_ptr(),
            false,
        ))
    };
    let exported = serde_json::from_str::<Value>(&export_json).unwrap();
    assert_eq!(exported["ok"], true);
    assert_eq!(exported["value"]["kind"], "chaft.backup.v1");

    let target_dir = restore_dir.path().join("restored");
    let target_dir_c = CString::new(target_dir.to_string_lossy().as_bytes()).unwrap();
    let restore_json = unsafe {
        take_ffi_string(chaft_runtime_restore_encrypted_backup_result_json(
            backup_path_c.as_ptr(),
            target_dir_c.as_ptr(),
            passphrase_c.as_ptr(),
        ))
    };
    let restored = serde_json::from_str::<Value>(&restore_json).unwrap();
    assert_eq!(restored["ok"], true);

    let workspaces_json = unsafe {
        take_ffi_string(chaft_runtime_list_workspaces_result_json(
            target_dir_c.as_ptr(),
            std::ptr::null(),
        ))
    };
    let workspaces = serde_json::from_str::<Value>(&workspaces_json).unwrap();
    assert_eq!(workspaces["ok"], true);
    assert_eq!(workspaces["value"][0]["workspaceId"], workspace_id);
}

#[test]
fn passphrase_registry_canonicalizes_nonexistent_and_dot_paths() {
    let tempdir = tempfile::tempdir().unwrap();
    let uncreated = tempdir.path().join("sub").join("..").join("profile-data");
    let normalized = tempdir.path().join("profile-data");
    assert_eq!(
        identity_passphrase::runtime_passphrase_key(&uncreated),
        identity_passphrase::runtime_passphrase_key(&normalized)
    );
    let data_dir_c = CString::new(uncreated.to_string_lossy().as_bytes()).unwrap();
    let pass_c = CString::new("canonical-passphrase-test").unwrap();
    assert!(unsafe { chaft_runtime_set_identity_passphrase(data_dir_c.as_ptr(), pass_c.as_ptr()) });
    std::fs::create_dir_all(&normalized).unwrap();
    let normalized_c = CString::new(normalized.to_string_lossy().as_bytes()).unwrap();
    assert!(identity_passphrase::runtime_identity_passphrase_for_path(&normalized).is_some());
    assert!(unsafe { chaft_runtime_clear_identity_passphrase(normalized_c.as_ptr()) });
    assert!(identity_passphrase::runtime_identity_passphrase_for_path(&uncreated).is_none());
}

#[test]
fn passphrase_registry_relative_path_key_is_stable_before_and_after_creation() {
    assert_eq!(
        identity_passphrase::lexical_normalize(std::path::Path::new("../foo/bar/../baz")),
        std::path::PathBuf::from("../foo/baz")
    );
    assert_eq!(
        identity_passphrase::lexical_normalize(std::path::Path::new("../../keep")),
        std::path::PathBuf::from("../../keep")
    );

    let tempdir = tempfile::tempdir().unwrap();
    let cwd = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
    let target_abs = std::fs::canonicalize(tempdir.path())
        .unwrap()
        .join("relative-profile");

    // Build a relative path from cwd to target_abs without mutating process current_dir.
    let cwd_components: Vec<_> = cwd.components().collect();
    let target_components: Vec<_> = target_abs.components().collect();
    if cwd_components.first() != target_components.first() {
        return;
    }
    let common_len = cwd_components
        .iter()
        .zip(target_components.iter())
        .take_while(|(left, right)| left == right)
        .count();
    let mut relative = std::path::PathBuf::new();
    for _ in common_len..cwd_components.len() {
        relative.push("..");
    }
    for component in &target_components[common_len..] {
        relative.push(component.as_os_str());
    }
    assert!(!relative.is_absolute());

    let key_before = identity_passphrase::runtime_passphrase_key(&relative);
    let rel_c = CString::new(relative.to_string_lossy().as_bytes()).unwrap();
    let pass_c = CString::new("relative-path-passphrase").unwrap();
    assert!(unsafe { chaft_runtime_set_identity_passphrase(rel_c.as_ptr(), pass_c.as_ptr()) });

    std::fs::create_dir_all(&target_abs).unwrap();
    let key_after = identity_passphrase::runtime_passphrase_key(&relative);
    assert_eq!(key_before, key_after);
    assert_eq!(
        key_before,
        identity_passphrase::runtime_passphrase_key(&target_abs)
    );
    assert!(identity_passphrase::runtime_identity_passphrase_for_path(&relative).is_some());
    assert!(identity_passphrase::runtime_identity_passphrase_for_path(&target_abs).is_some());

    let abs_c = CString::new(target_abs.to_string_lossy().as_bytes()).unwrap();
    assert!(unsafe { chaft_runtime_clear_identity_passphrase(abs_c.as_ptr()) });
    assert!(identity_passphrase::runtime_identity_passphrase_for_path(&relative).is_none());
}
