use super::*;

#[test]
fn mirror_peer_addresses_deduplicate_configured_peers_before_limit() {
    let peers = (0..=PEER_ENDPOINT_LIST_MAX_ITEMS)
        .map(|index| {
            if index % 2 == 0 {
                " direct+tcp://127.0.0.1:7001 ".to_owned()
            } else {
                "direct+tcp://127.0.0.1:7002".to_owned()
            }
        })
        .collect::<Vec<_>>();

    let peers = mirror_peer_addresses(peers).unwrap();

    assert_eq!(peers.len(), 2);
    assert_eq!(peers[0].endpoint, "direct+tcp://127.0.0.1:7001");
    assert_eq!(peers[1].endpoint, "direct+tcp://127.0.0.1:7002");
}

#[test]
fn mirror_peer_addresses_reject_oversized_configured_peer_lists() {
    let peers = (0..=PEER_ENDPOINT_LIST_MAX_ITEMS)
        .map(|index| format!("direct+tcp://127.0.0.1:{}", 10_000 + index))
        .collect::<Vec<_>>();
    let error = mirror_peer_addresses(peers).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("mirror peer endpoint list is too large")
    );
}

#[test]
fn discovered_peer_addresses_ignore_corrupt_local_event_json() {
    let node_dir = tempfile::tempdir().unwrap();
    let store_path = node_dir.path().join("events.db");
    let store = EventStore::open(&store_path).unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "node-primary".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7999".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: false,
            expires_at_ms: Some(current_unix_millis() as i64 + 60_000),
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    endpoint.parents = vec![root.event_id.clone()];
    let endpoint = owner.sign_event(endpoint);
    for event in [&root, &endpoint] {
        store.append_event(event).unwrap();
    }
    insert_corrupt_event_json(
        &store_path,
        &workspace_id,
        "evt_corrupt_node_discovery_tripwire",
    );
    assert!(store.list_events_for_workspace(&workspace_id.0).is_err());

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].endpoint, "direct+tcp://127.0.0.1:7999");
}

#[test]
fn discovered_peer_addresses_use_authorized_non_expired_endpoint_hints() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    let mut fresh_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "fresh-backup".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7001".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    fresh_endpoint.parents = vec![root.event_id.clone()];
    let fresh_endpoint = owner.sign_event(fresh_endpoint);
    let mut expired_endpoint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "expired-backup".to_owned(),
            endpoint: "direct+tcp://127.0.0.1:7002".to_owned(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: Some(1),
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    expired_endpoint.parents = vec![fresh_endpoint.event_id.clone()];
    let expired_endpoint = owner.sign_event(expired_endpoint);
    for event in [&root, &fresh_endpoint, &expired_endpoint] {
        store.append_event(event).unwrap();
    }

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].endpoint, "direct+tcp://127.0.0.1:7001");
}

#[test]
fn discovered_peer_addresses_prioritize_replica_capabilities() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    store.append_event(&root).unwrap();
    let mut parent_id = root.event_id.clone();

    let endpoints = [
        ("member-newest", 7205, false, None, 5_i64),
        (
            "partial-backup",
            7203,
            true,
            Some(ReplicaStorageClass::PartialHistory),
            4_i64,
        ),
        ("legacy-backup", 7202, true, None, 3_i64),
        (
            "full-history",
            7201,
            true,
            Some(ReplicaStorageClass::FullHistory),
            2_i64,
        ),
        (
            "full-history-with-blobs",
            7200,
            true,
            Some(ReplicaStorageClass::FullHistoryWithBlobs),
            1_i64,
        ),
    ];

    for (endpoint_id, port, is_backup_peer, replica_storage_class, physical_ms) in endpoints {
        let mut endpoint = SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.device_id().clone(),
            EventBody::PeerEndpointPublished {
                endpoint_id: endpoint_id.to_owned(),
                endpoint: format!("direct+tcp://127.0.0.1:{port}"),
                transport: "direct-tcp".to_owned(),
                is_backup_peer,
                expires_at_ms: None,
                replica_storage_class,
                replica_retention_hint: None,
            },
        );
        endpoint.timestamp = chaft_types::HybridTimestamp {
            physical_ms,
            logical: 0,
        };
        endpoint.parents = vec![parent_id];
        let endpoint = owner.sign_event(endpoint);
        parent_id = endpoint.event_id.clone();
        store.append_event(&endpoint).unwrap();
    }

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    let endpoints = peers
        .iter()
        .map(|peer| peer.endpoint.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        endpoints,
        vec![
            "direct+tcp://127.0.0.1:7200",
            "direct+tcp://127.0.0.1:7201",
            "direct+tcp://127.0.0.1:7202",
            "direct+tcp://127.0.0.1:7203",
            "direct+tcp://127.0.0.1:7205",
        ]
    );
}

#[test]
fn discovered_peer_addresses_are_capped_after_priority_sorting() {
    let store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    store.append_event(&root).unwrap();
    let total_endpoint_count = MAX_DISCOVERED_MIRROR_PEERS + 5;
    let mut parent_id = root.event_id.clone();

    for index in 0..total_endpoint_count {
        let mut endpoint = SignableEvent::new(
            workspace_id.clone(),
            None,
            owner.device_id().clone(),
            EventBody::PeerEndpointPublished {
                endpoint_id: format!("peer-{index:03}"),
                endpoint: format!("direct+tcp://127.0.0.1:{}", 7000 + index),
                transport: "direct-tcp".to_owned(),
                is_backup_peer: false,
                expires_at_ms: None,
                replica_storage_class: None,
                replica_retention_hint: None,
            },
        );
        endpoint.timestamp = chaft_types::HybridTimestamp {
            physical_ms: index as i64,
            logical: 0,
        };
        endpoint.parents = vec![parent_id];
        let endpoint = owner.sign_event(endpoint);
        parent_id = endpoint.event_id.clone();
        store.append_event(&endpoint).unwrap();
    }

    let peers = discovered_peer_addresses(&store, &workspace_id, current_unix_millis()).unwrap();

    let expected_first = format!("direct+tcp://127.0.0.1:{}", 7000 + total_endpoint_count - 1);
    let expected_last = format!(
        "direct+tcp://127.0.0.1:{}",
        7000 + total_endpoint_count - MAX_DISCOVERED_MIRROR_PEERS
    );
    assert_eq!(peers.len(), MAX_DISCOVERED_MIRROR_PEERS);
    assert_eq!(
        peers.first().map(|peer| peer.endpoint.as_str()),
        Some(expected_first.as_str())
    );
    assert_eq!(
        peers.last().map(|peer| peer.endpoint.as_str()),
        Some(expected_last.as_str())
    );
}

#[tokio::test]
async fn mirror_workspace_uses_workspace_scoped_peer_inventory() {
    let remote_store = EventStore::open_in_memory().unwrap();
    let primary_workspace_id = WorkspaceId::new();
    let other_workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let primary_root = workspace_root(&owner, primary_workspace_id.clone());
    let invalid_other_root = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            other_workspace_id.clone(),
            None,
            DeviceId("dev_invalid".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Invalid Other".to_owned(),
            },
        ),
        vec![9, 9, 9],
    );
    remote_store.append_event(&primary_root).unwrap();
    remote_store.append_event(&invalid_other_root).unwrap();

    let server = DirectPeerServer::bind("127.0.0.1:0", remote_store)
        .await
        .unwrap();
    let peer_endpoint = format!("direct+tcp://{}", server.local_addr().unwrap());
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();

    mirror_workspace(
        node_store,
        node_blob_store,
        primary_workspace_id.clone(),
        vec![peer_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, None),
    )
    .await
    .unwrap();

    let reopened = EventStore::open(&node_store_path).unwrap();
    let primary_events = reopened
        .list_events_for_workspace(&primary_workspace_id.0)
        .unwrap();
    let other_events = reopened
        .list_events_for_workspace(&other_workspace_id.0)
        .unwrap();

    assert_eq!(primary_events, vec![primary_root]);
    assert!(other_events.is_empty());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_can_serve_mirrored_data() {
    let remote_store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    remote_store.append_event(&root).unwrap();
    let remote_server = DirectPeerServer::bind("127.0.0.1:0", remote_store)
        .await
        .unwrap();
    let remote_endpoint = remote_server.local_addr().unwrap().to_string();
    let (remote_shutdown_tx, remote_shutdown_rx) = oneshot::channel();
    let remote_task =
        tokio::spawn(async move { remote_server.serve_until_shutdown(remote_shutdown_rx).await });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    let hosted = start_mirror_server(
        Some("127.0.0.1:0".to_owned()),
        false,
        &node_store_path,
        &node_blob_path,
        MAX_ACTIVE_DIRECT_CONNECTIONS,
    )
    .await
    .unwrap()
    .unwrap();
    let served_peer = PeerAddress {
        peer_id: PeerId("mirror".to_owned()),
        endpoint: hosted.endpoint.clone(),
    };

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id.clone(),
        vec![remote_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, None),
    )
    .await
    .unwrap();

    let transport = DirectTransport;
    let inventory = transport
        .fetch_workspace_inventory(&served_peer, &workspace_id)
        .await
        .unwrap();

    assert_eq!(inventory, vec![root.event_id]);

    hosted.stop().await.unwrap();
    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_can_serve_mirrored_data_over_native_iroh() {
    let remote_store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    remote_store.append_event(&root).unwrap();
    let remote_server = DirectPeerServer::bind("127.0.0.1:0", remote_store)
        .await
        .unwrap();
    let remote_endpoint = remote_server.local_addr().unwrap().to_string();
    let (remote_shutdown_tx, remote_shutdown_rx) = oneshot::channel();
    let remote_task =
        tokio::spawn(async move { remote_server.serve_until_shutdown(remote_shutdown_rx).await });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    let hosted = start_mirror_server(
        None,
        true,
        &node_store_path,
        &node_blob_path,
        MAX_ACTIVE_DIRECT_CONNECTIONS,
    )
    .await
    .unwrap()
    .unwrap();

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id.clone(),
        vec![remote_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, None),
    )
    .await
    .unwrap();

    let served_peer = PeerAddress {
        peer_id: PeerId("mirror-iroh".to_owned()),
        endpoint: hosted.endpoint.clone(),
    };
    let transport = IrohTransport::default();
    let inventory = transport
        .fetch_workspace_inventory(&served_peer, &workspace_id)
        .await
        .unwrap();

    assert_eq!(inventory, vec![root.event_id]);

    hosted.stop().await.unwrap();
    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_server_rejects_direct_and_native_iroh_listen_together() {
    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let error = match start_mirror_server(
        Some("127.0.0.1:0".to_owned()),
        true,
        &node_store_path,
        &node_blob_path,
        MAX_ACTIVE_DIRECT_CONNECTIONS,
    )
    .await
    {
        Ok(_) => panic!("expected mixed listen modes to fail"),
        Err(error) => error,
    };

    assert!(
        error
            .to_string()
            .contains("use either --listen for direct TCP or --listen-iroh")
    );
}

#[test]
fn mirror_listen_options_validate_before_storage_open() {
    assert_eq!(
        normalize_mirror_listen_options(Some(" 127.0.0.1:0 ".to_owned()), false).unwrap(),
        Some("127.0.0.1:0".to_owned())
    );
    assert_eq!(normalize_mirror_listen_options(None, true).unwrap(), None);

    let mixed = normalize_mirror_listen_options(Some("127.0.0.1:0".to_owned()), true).unwrap_err();
    assert!(
        mixed
            .to_string()
            .contains("use either --listen for direct TCP or --listen-iroh")
    );

    let unsupported = normalize_mirror_listen_options(
        Some("https://central.example.invalid/sync".to_owned()),
        false,
    )
    .unwrap_err();
    assert!(
        unsupported
            .to_string()
            .contains("mirror listen endpoint must be host:port")
    );
}

#[test]
fn max_active_connections_arg_rejects_zero() {
    assert_eq!(
        max_active_connections_arg(1, "max active connections").unwrap(),
        1
    );
    let error = max_active_connections_arg(0, "max active connections").unwrap_err();

    assert!(
        error
            .to_string()
            .contains("max active connections must be greater than zero")
    );
}

#[tokio::test]
async fn mirror_server_rejects_zero_direct_connection_limit_before_storage_open() {
    let node_dir = tempfile::tempdir().unwrap();
    let oversized_store_path = PathBuf::from("e".repeat(NODE_PATH_MAX_BYTES + 1));
    let error = match start_mirror_server(
        Some("127.0.0.1:0".to_owned()),
        false,
        &oversized_store_path,
        &node_dir.path().join("blobs"),
        0,
    )
    .await
    {
        Ok(_) => panic!("expected zero connection limit to fail"),
        Err(error) => error,
    };

    assert!(
        error
            .to_string()
            .contains("mirror max active connections must be greater than zero")
    );
    assert!(!node_dir.path().join("blobs").exists());
}

#[tokio::test]
async fn mirror_server_rejects_oversized_direct_listen_endpoint() {
    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let error = match start_mirror_server(
        Some("l".repeat(PEER_ENDPOINT_MAX_BYTES + 1)),
        false,
        &node_store_path,
        &node_blob_path,
        MAX_ACTIVE_DIRECT_CONNECTIONS,
    )
    .await
    {
        Ok(_) => panic!("expected oversized listen endpoint to fail"),
        Err(error) => error,
    };

    assert!(
        error
            .to_string()
            .contains("mirror listen endpoint is too large")
    );
}

#[tokio::test]
async fn mirror_server_rejects_oversized_store_paths_before_storage_open() {
    let node_dir = tempfile::tempdir().unwrap();
    let oversized_store_path = PathBuf::from("e".repeat(NODE_PATH_MAX_BYTES + 1));
    let oversized_blob_path = PathBuf::from("b".repeat(NODE_PATH_MAX_BYTES + 1));
    let direct_error = match start_mirror_server(
        Some("127.0.0.1:0".to_owned()),
        false,
        &oversized_store_path,
        &node_dir.path().join("blobs"),
        MAX_ACTIVE_DIRECT_CONNECTIONS,
    )
    .await
    {
        Ok(_) => panic!("expected oversized store path to fail"),
        Err(error) => error,
    };
    let iroh_error = match start_mirror_server(
        None,
        true,
        &node_dir.path().join("events.db"),
        &oversized_blob_path,
        MAX_ACTIVE_DIRECT_CONNECTIONS,
    )
    .await
    {
        Ok(_) => panic!("expected oversized blob path to fail"),
        Err(error) => error,
    };

    assert!(
        direct_error
            .to_string()
            .contains("event store path is too large")
    );
    assert!(
        iroh_error
            .to_string()
            .contains("blob store path is too large")
    );
    assert!(!node_dir.path().join("events.db").exists());
}

#[tokio::test]
async fn mirror_server_rejects_unsupported_direct_listen_endpoint() {
    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    for listen in [
        "https://central.example.invalid/sync",
        "relay://relay.example.invalid/device",
        "direct+tcp://127.0.0.1:0",
        "127.0.0.1:not-a-port",
    ] {
        let error = match start_mirror_server(
            Some(listen.to_owned()),
            false,
            &node_store_path,
            &node_blob_path,
            MAX_ACTIVE_DIRECT_CONNECTIONS,
        )
        .await
        {
            Ok(_) => panic!("expected unsupported listen endpoint to fail"),
            Err(error) => error,
        };

        assert!(
            error
                .to_string()
                .contains("mirror listen endpoint must be host:port"),
            "unexpected error for {listen}: {error}"
        );
    }
}

#[tokio::test]
async fn mirror_workspace_once_returns_upstream_errors() {
    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let unreachable_peer = unused_direct_endpoint();
    let error = mirror_workspace(
        node_store,
        node_blob_store,
        WorkspaceId::new(),
        vec![unreachable_peer.clone()],
        MirrorWorkspaceRunOptions::new(1, true, None),
    )
    .await
    .unwrap_err();

    assert!(error.to_string().contains(&unreachable_peer));
}

#[tokio::test]
async fn mirror_workspace_once_writes_failure_status_file() {
    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let status_file = node_dir.path().join("status").join("mirror.json");
    let workspace_id = WorkspaceId::new();
    let unreachable_peer = unused_direct_endpoint();
    let error = mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id.clone(),
        vec![unreachable_peer.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap_err();

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert!(error.to_string().contains(&unreachable_peer));
    assert_eq!(status["schemaVersion"].as_i64(), Some(1));
    assert_eq!(
        status["workspaceId"].as_str(),
        Some(workspace_id.0.as_str())
    );
    assert_eq!(status["lastResult"].as_str(), Some("failed"));
    assert_eq!(status["health"].as_str(), Some("unreachable"));
    assert_eq!(status["partial"].as_bool(), Some(true));
    assert!(status["checkedAtUnixMs"].as_u64().unwrap() > 0);
    assert!(
        status["lastError"]
            .as_str()
            .unwrap()
            .contains(&unreachable_peer)
    );
    assert_eq!(
        status["configuredPeers"][0].as_str(),
        Some(unreachable_peer.as_str())
    );
    assert_eq!(
        status["peerFailures"][0]["peerEndpoint"].as_str(),
        Some(unreachable_peer.as_str())
    );
    assert_eq!(status["storageHealth"]["totalEventCount"].as_u64(), Some(0));
    assert_eq!(
        status["storageHealth"]["corruptEventCount"].as_u64(),
        Some(0)
    );
    assert!(status["lastReport"].is_null());
}

#[tokio::test]
async fn mirror_workspace_once_uses_fallback_peer_after_upstream_error() {
    let remote_store = EventStore::open_in_memory().unwrap();
    let workspace_id = WorkspaceId::new();
    let owner = DeviceIdentity::generate();
    let root = workspace_root(&owner, workspace_id.clone());
    remote_store.append_event(&root).unwrap();
    let remote_server = DirectPeerServer::bind("127.0.0.1:0", remote_store)
        .await
        .unwrap();
    let remote_endpoint = remote_server.local_addr().unwrap().to_string();
    let (remote_shutdown_tx, remote_shutdown_rx) = oneshot::channel();
    let remote_task =
        tokio::spawn(async move { remote_server.serve_until_shutdown(remote_shutdown_rx).await });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let status_file = node_dir.path().join("mirror-status.json");
    let unreachable_peer = unused_direct_endpoint();

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id.clone(),
        vec![unreachable_peer.clone(), remote_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let mirrored = EventStore::open(&node_store_path)
        .unwrap()
        .list_events_for_workspace(&workspace_id.0)
        .unwrap();

    assert_eq!(mirrored, vec![root]);

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["schemaVersion"].as_i64(), Some(1));
    assert_eq!(
        status["workspaceId"].as_str(),
        Some(workspace_id.0.as_str())
    );
    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(status["partial"].as_bool(), Some(false));
    assert!(status["checkedAtUnixMs"].as_u64().unwrap() > 0);
    assert_eq!(
        status["lastSuccessfulPeer"].as_str(),
        Some(remote_endpoint.as_str())
    );
    assert_eq!(
        status["configuredPeers"][0].as_str(),
        Some(unreachable_peer.as_str())
    );
    assert_eq!(
        status["configuredPeers"][1].as_str(),
        Some(remote_endpoint.as_str())
    );
    assert_eq!(
        status["peerFailures"][0]["peerEndpoint"].as_str(),
        Some(unreachable_peer.as_str())
    );
    assert_eq!(
        status["lastReport"]["requestedEventCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        status["lastReport"]["successfulPeerCount"].as_u64(),
        Some(1)
    );
    assert_eq!(status["lastReport"]["fetchedEventCount"].as_u64(), Some(1));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["gapCount"].as_u64(), Some(0));
    assert_eq!(status["storageHealth"]["totalEventCount"].as_u64(), Some(1));
    assert_eq!(
        status["storageHealth"]["corruptEventCount"].as_u64(),
        Some(0)
    );
    assert_eq!(
        status["storageHealth"]["poisonedServableMetadataCount"].as_u64(),
        Some(0)
    );

    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_merges_reachable_peers_to_fill_missing_blobs() {
    let event_peer_store = EventStore::open_in_memory().unwrap();
    let event_peer_dir = tempfile::tempdir().unwrap();
    let event_peer_blobs = BlobStore::open(event_peer_dir.path().join("blobs")).unwrap();
    let blob_peer_store = EventStore::open_in_memory().unwrap();
    let blob_peer_dir = tempfile::tempdir().unwrap();
    let blob_peer_blobs = BlobStore::open(blob_peer_dir.path().join("blobs")).unwrap();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let (blob_bytes, blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &message_id,
        b"blob from a different backup peer",
    );
    let descriptor = blob_peer_blobs.put_bytes(&blob_bytes).unwrap();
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
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            message_id,
            Some(encrypted_attachment_ref(
                &descriptor.hash,
                blob_bytes.len() as u64,
                blob_encryption,
            )),
        ),
    );
    message.parents = vec![channel.event_id.clone()];
    let message = owner.sign_event(message);
    for event in [&root, &channel, &message] {
        event_peer_store.append_event(event).unwrap();
    }

    let event_peer_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", event_peer_store, event_peer_blobs)
            .await
            .unwrap();
    let event_peer_endpoint = event_peer_server.local_addr().unwrap().to_string();
    let (event_peer_shutdown_tx, event_peer_shutdown_rx) = oneshot::channel();
    let event_peer_task = tokio::spawn(async move {
        event_peer_server
            .serve_until_shutdown(event_peer_shutdown_rx)
            .await
    });
    let blob_peer_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", blob_peer_store, blob_peer_blobs)
            .await
            .unwrap();
    let blob_peer_endpoint = blob_peer_server.local_addr().unwrap().to_string();
    let (blob_peer_shutdown_tx, blob_peer_shutdown_rx) = oneshot::channel();
    let blob_peer_task = tokio::spawn(async move {
        blob_peer_server
            .serve_until_shutdown(blob_peer_shutdown_rx)
            .await
    });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_path = node_dir.path().join("blobs");
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    let status_file = node_dir.path().join("mirror-status.json");

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id.clone(),
        vec![event_peer_endpoint.clone(), blob_peer_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let mirrored_blobs = BlobStore::open(&node_blob_path).unwrap();
    assert_eq!(
        mirrored_blobs.get_bytes(&descriptor.hash).unwrap(),
        Some(blob_bytes)
    );

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(status["partial"].as_bool(), Some(false));
    assert_eq!(
        status["lastSuccessfulPeer"].as_str(),
        Some(blob_peer_endpoint.as_str())
    );
    assert_eq!(
        status["lastReport"]["successfulPeerCount"].as_u64(),
        Some(2)
    );
    assert_eq!(
        status["lastReport"]["requestedEventCount"].as_u64(),
        Some(3)
    );
    assert_eq!(status["lastReport"]["fetchedEventCount"].as_u64(), Some(3));
    assert_eq!(status["lastReport"]["fetchedBlobCount"].as_u64(), Some(1));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["gapCount"].as_u64(), Some(0));
    assert_eq!(status["peerFailures"].as_array().unwrap().len(), 0);

    event_peer_shutdown_tx.send(()).unwrap();
    blob_peer_shutdown_tx.send(()).unwrap();
    event_peer_task.await.unwrap().unwrap();
    blob_peer_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_discovers_backup_peer_hint_to_fill_missing_blobs() {
    let event_peer_store = EventStore::open_in_memory().unwrap();
    let event_peer_dir = tempfile::tempdir().unwrap();
    let event_peer_blobs = BlobStore::open(event_peer_dir.path().join("blobs")).unwrap();
    let blob_peer_store = EventStore::open_in_memory().unwrap();
    let blob_peer_dir = tempfile::tempdir().unwrap();
    let blob_peer_blobs = BlobStore::open(blob_peer_dir.path().join("blobs")).unwrap();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let (blob_bytes, blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &message_id,
        b"blob from a signed discovered backup peer",
    );
    let descriptor = blob_peer_blobs.put_bytes(&blob_bytes).unwrap();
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
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            message_id,
            Some(encrypted_attachment_ref(
                &descriptor.hash,
                blob_bytes.len() as u64,
                blob_encryption,
            )),
        ),
    );
    message.parents = vec![channel.event_id.clone()];
    let message = owner.sign_event(message);

    let blob_peer_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", blob_peer_store, blob_peer_blobs)
            .await
            .unwrap();
    let blob_peer_endpoint = blob_peer_server.local_addr().unwrap().to_string();
    let (blob_peer_shutdown_tx, blob_peer_shutdown_rx) = oneshot::channel();
    let blob_peer_task = tokio::spawn(async move {
        blob_peer_server
            .serve_until_shutdown(blob_peer_shutdown_rx)
            .await
    });
    let mut endpoint_hint = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.device_id().clone(),
        EventBody::PeerEndpointPublished {
            endpoint_id: "backup-node".to_owned(),
            endpoint: blob_peer_endpoint.clone(),
            transport: "direct-tcp".to_owned(),
            is_backup_peer: true,
            expires_at_ms: None,
            replica_storage_class: None,
            replica_retention_hint: None,
        },
    );
    endpoint_hint.parents = vec![root.event_id.clone()];
    let endpoint_hint = owner.sign_event(endpoint_hint);
    for event in [&root, &channel, &message, &endpoint_hint] {
        event_peer_store.append_event(event).unwrap();
    }
    let event_peer_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", event_peer_store, event_peer_blobs)
            .await
            .unwrap();
    let event_peer_endpoint = event_peer_server.local_addr().unwrap().to_string();
    let (event_peer_shutdown_tx, event_peer_shutdown_rx) = oneshot::channel();
    let event_peer_task = tokio::spawn(async move {
        event_peer_server
            .serve_until_shutdown(event_peer_shutdown_rx)
            .await
    });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_path = node_dir.path().join("blobs");
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    let status_file = node_dir.path().join("mirror-status.json");

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id.clone(),
        vec![event_peer_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let mirrored_blobs = BlobStore::open(&node_blob_path).unwrap();
    assert_eq!(
        mirrored_blobs.get_bytes(&descriptor.hash).unwrap(),
        Some(blob_bytes)
    );

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(
        status["configuredPeers"][0].as_str(),
        Some(event_peer_endpoint.as_str())
    );
    assert_eq!(
        status["discoveredPeers"][0].as_str(),
        Some(blob_peer_endpoint.as_str())
    );
    assert_eq!(status["activePeers"].as_array().unwrap().len(), 2);
    assert_eq!(
        status["lastReport"]["successfulPeerCount"].as_u64(),
        Some(2)
    );
    assert_eq!(status["lastReport"]["fetchedBlobCount"].as_u64(), Some(1));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));

    event_peer_shutdown_tx.send(()).unwrap();
    blob_peer_shutdown_tx.send(()).unwrap();
    event_peer_task.await.unwrap().unwrap();
    blob_peer_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_status_names_missing_blobs() {
    let remote_store = EventStore::open_in_memory().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    let remote_blob_store = BlobStore::open(remote_dir.path().join("blobs")).unwrap();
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
        b"attachment referenced by events but absent from the peer",
    );
    let descriptor = chaft_media::describe_blob(&blob_bytes, 7);
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            message_id,
            Some(encrypted_attachment_ref(
                &descriptor.hash,
                blob_bytes.len() as u64,
                blob_encryption,
            )),
        ),
    );
    message.parents = vec![channel.event_id.clone()];
    let message = owner.sign_event(message);
    for event in [&root, &channel, &message] {
        remote_store.append_event(event).unwrap();
    }
    let remote_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", remote_store, remote_blob_store)
            .await
            .unwrap();
    let remote_endpoint = remote_server.local_addr().unwrap().to_string();
    let (remote_shutdown_tx, remote_shutdown_rx) = oneshot::channel();
    let remote_task =
        tokio::spawn(async move { remote_server.serve_until_shutdown(remote_shutdown_rx).await });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let status_file = node_dir.path().join("mirror-status.json");

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id,
        vec![remote_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("partial"));
    assert_eq!(status["partial"].as_bool(), Some(true));
    assert_eq!(status["lastReport"]["fetchedBlobCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(1));
    assert_eq!(
        status["lastReport"]["missingBlobHashes"][0].as_str(),
        Some(descriptor.hash.as_str())
    );
    assert_eq!(status["lastReport"]["gapCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["gaps"].as_array().unwrap().len(), 0);

    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_status_names_materialization_gaps() {
    let remote_store = EventStore::open_in_memory().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    let remote_blob_store = BlobStore::open(remote_dir.path().join("blobs")).unwrap();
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
    let mut message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(&workspace_id, &channel_id, message_id, None),
    );
    message.parents = vec![channel.event_id.clone()];
    let message = owner.sign_event(message);
    remote_store.append_event(&message).unwrap();
    let remote_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", remote_store, remote_blob_store)
            .await
            .unwrap();
    let remote_endpoint = remote_server.local_addr().unwrap().to_string();
    let (remote_shutdown_tx, remote_shutdown_rx) = oneshot::channel();
    let remote_task =
        tokio::spawn(async move { remote_server.serve_until_shutdown(remote_shutdown_rx).await });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let status_file = node_dir.path().join("mirror-status.json");

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id,
        vec![remote_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("partial"));
    assert_eq!(status["partial"].as_bool(), Some(true));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["gapCount"].as_u64(), Some(1));
    assert_eq!(
        status["lastReport"]["gaps"][0]["eventId"].as_str(),
        Some(message.event_id.0.as_str())
    );
    assert_eq!(
        status["lastReport"]["gaps"][0]["missingParentIds"][0].as_str(),
        Some(channel.event_id.0.as_str())
    );

    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}
