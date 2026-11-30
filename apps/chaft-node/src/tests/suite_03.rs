use super::*;

#[tokio::test]
async fn mirror_workspace_merges_reachable_peers_to_fill_materialization_gaps() {
    let gap_peer_store = EventStore::open_in_memory().unwrap();
    let parent_peer_store = EventStore::open_in_memory().unwrap();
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
    gap_peer_store.append_event(&message).unwrap();
    for event in [&root, &channel] {
        parent_peer_store.append_event(event).unwrap();
    }

    let gap_peer_server = DirectPeerServer::bind("127.0.0.1:0", gap_peer_store)
        .await
        .unwrap();
    let gap_peer_endpoint = gap_peer_server.local_addr().unwrap().to_string();
    let (gap_peer_shutdown_tx, gap_peer_shutdown_rx) = oneshot::channel();
    let gap_peer_task = tokio::spawn(async move {
        gap_peer_server
            .serve_until_shutdown(gap_peer_shutdown_rx)
            .await
    });
    let parent_peer_server = DirectPeerServer::bind("127.0.0.1:0", parent_peer_store)
        .await
        .unwrap();
    let parent_peer_endpoint = parent_peer_server.local_addr().unwrap().to_string();
    let (parent_peer_shutdown_tx, parent_peer_shutdown_rx) = oneshot::channel();
    let parent_peer_task = tokio::spawn(async move {
        parent_peer_server
            .serve_until_shutdown(parent_peer_shutdown_rx)
            .await
    });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let status_file = node_dir.path().join("mirror-status.json");

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id.clone(),
        vec![gap_peer_endpoint, parent_peer_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let mirrored = EventStore::open(&node_store_path)
        .unwrap()
        .list_events_for_workspace(&workspace_id.0)
        .unwrap();
    assert_eq!(mirrored.len(), 3);
    assert!(mirrored.contains(&root));
    assert!(mirrored.contains(&channel));
    assert!(mirrored.contains(&message));

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(status_file).unwrap()).unwrap();

    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(status["partial"].as_bool(), Some(false));
    assert_eq!(
        status["lastSuccessfulPeer"].as_str(),
        Some(parent_peer_endpoint.as_str())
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
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["gapCount"].as_u64(), Some(0));

    gap_peer_shutdown_tx.send(()).unwrap();
    parent_peer_shutdown_tx.send(()).unwrap();
    gap_peer_task.await.unwrap().unwrap();
    parent_peer_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_periodic_retries_after_upstream_error() {
    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let unreachable_peer = unused_direct_endpoint();
    let result = tokio::time::timeout(
        Duration::from_millis(100),
        mirror_workspace(
            node_store,
            node_blob_store,
            WorkspaceId::new(),
            vec![unreachable_peer],
            MirrorWorkspaceRunOptions::new(1, false, None),
        ),
    )
    .await;

    assert!(
        result.is_err(),
        "periodic mirror exited after a transient error"
    );
}

#[tokio::test]
async fn mirror_workspace_periodic_exits_on_shutdown() {
    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    shutdown_tx.send(()).unwrap();
    let unreachable_peer = unused_direct_endpoint();

    let result = tokio::time::timeout(
        Duration::from_millis(100),
        mirror_workspace_until_shutdown(
            node_store,
            node_blob_store,
            WorkspaceId::new(),
            vec![unreachable_peer],
            MirrorWorkspaceRunOptions::new(60, false, None),
            async {
                let _ = shutdown_rx.await;
            },
        ),
    )
    .await
    .unwrap();

    assert!(result.is_ok());
}

#[tokio::test]
async fn mirror_workspace_fetches_chunked_attachment_blobs() {
    let remote_dir = tempfile::tempdir().unwrap();
    let remote_store = EventStore::open_in_memory().unwrap();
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
        b"chunked backup attachment",
    );
    let descriptor = remote_blob_store.put_bytes_chunked(&blob_bytes, 7).unwrap();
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
    let node_blob_path = node_dir.path().join("blobs");
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();

    mirror_workspace(
        node_store,
        node_blob_store,
        workspace_id,
        vec![remote_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, None),
    )
    .await
    .unwrap();

    let mirrored_blobs = BlobStore::open(&node_blob_path).unwrap();

    assert_eq!(
        mirrored_blobs.get_bytes(&descriptor.hash).unwrap(),
        Some(blob_bytes)
    );

    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_treats_complete_local_chunks_as_available() {
    let remote_store = EventStore::open_in_memory().unwrap();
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
        b"already mirrored as chunks",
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
    let remote_server = DirectPeerServer::bind("127.0.0.1:0", remote_store)
        .await
        .unwrap();
    let remote_endpoint = remote_server.local_addr().unwrap().to_string();
    let (remote_shutdown_tx, remote_shutdown_rx) = oneshot::channel();
    let remote_task =
        tokio::spawn(async move { remote_server.serve_until_shutdown(remote_shutdown_rx).await });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_path = node_dir.path().join("blobs");
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    node_blob_store.put_bytes_chunked(&blob_bytes, 7).unwrap();
    assert!(!node_blob_store.has_blob(&descriptor.hash).unwrap());
    assert!(node_blob_store.has_complete_blob(&descriptor.hash).unwrap());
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
    let mirrored_blobs = BlobStore::open(&node_blob_path).unwrap();

    assert_eq!(status["lastResult"].as_str(), Some("success"));
    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(status["lastReport"]["fetchedBlobCount"].as_u64(), Some(0));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));
    assert!(!mirrored_blobs.has_blob(&descriptor.hash).unwrap());
    assert_eq!(
        mirrored_blobs.get_bytes_chunked(&descriptor.hash).unwrap(),
        Some(blob_bytes)
    );

    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}
