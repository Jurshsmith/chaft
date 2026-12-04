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

#[tokio::test]
async fn mirror_workspace_preserves_degraded_status_across_empty_delta_ticks_until_ancestors_heal()
{
    let remote_dir = tempfile::tempdir().unwrap();
    let remote_store_path = remote_dir.path().join("remote-events.db");
    let remote_store = EventStore::open(&remote_store_path).unwrap();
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
    let status_file = node_dir.path().join("mirror-status.json");

    // Tick 1: peer advertises only the leaf message (missing ancestors).
    mirror_workspace(
        EventStore::open(&node_store_path).unwrap(),
        BlobStore::open(&node_blob_path).unwrap(),
        workspace_id.clone(),
        vec![remote_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let status_tick1: serde_json::Value =
        serde_json::from_slice(&fs::read(&status_file).unwrap()).unwrap();
    assert_eq!(status_tick1["health"].as_str(), Some("partial"));
    assert_eq!(status_tick1["partial"].as_bool(), Some(true));
    assert_eq!(status_tick1["lastReport"]["gapCount"].as_u64(), Some(1));
    assert_eq!(
        status_tick1["lastReport"]["gaps"][0]["eventId"].as_str(),
        Some(message.event_id.0.as_str())
    );

    // Tick 2: empty delta (`requestedEventCount == 0`); local gap must persist!
    mirror_workspace(
        EventStore::open(&node_store_path).unwrap(),
        BlobStore::open(&node_blob_path).unwrap(),
        workspace_id.clone(),
        vec![remote_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let status_tick2: serde_json::Value =
        serde_json::from_slice(&fs::read(&status_file).unwrap()).unwrap();
    assert_eq!(status_tick2["lastResult"].as_str(), Some("success"));
    assert_eq!(
        status_tick2["lastReport"]["requestedEventCount"].as_u64(),
        Some(0)
    );
    assert_eq!(
        status_tick2["lastReport"]["fetchedEventCount"].as_u64(),
        Some(0)
    );
    assert_eq!(status_tick2["health"].as_str(), Some("partial"));
    assert_eq!(status_tick2["partial"].as_bool(), Some(true));
    assert_eq!(status_tick2["lastReport"]["gapCount"].as_u64(), Some(1));
    assert_eq!(
        status_tick2["lastReport"]["gaps"][0]["eventId"].as_str(),
        Some(message.event_id.0.as_str())
    );
    assert_eq!(
        status_tick2["lastReport"]["gaps"][0]["missingParentIds"][0].as_str(),
        Some(channel.event_id.0.as_str())
    );

    // Tick 3: missing ancestors arrive; local DAG heals to healthy.
    let remote_store_writer = EventStore::open(&remote_store_path).unwrap();
    remote_store_writer.append_event(&root).unwrap();
    remote_store_writer.append_event(&channel).unwrap();
    mirror_workspace(
        EventStore::open(&node_store_path).unwrap(),
        BlobStore::open(&node_blob_path).unwrap(),
        workspace_id,
        vec![remote_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let status_tick3: serde_json::Value =
        serde_json::from_slice(&fs::read(&status_file).unwrap()).unwrap();
    assert_eq!(status_tick3["lastResult"].as_str(), Some("success"));
    assert_eq!(
        status_tick3["lastReport"]["fetchedEventCount"].as_u64(),
        Some(2)
    );
    assert_eq!(status_tick3["lastReport"]["gapCount"].as_u64(), Some(0));
    assert_eq!(
        status_tick3["lastReport"]["gaps"].as_array().unwrap().len(),
        0
    );
    assert_eq!(status_tick3["health"].as_str(), Some("healthy"));
    assert_eq!(status_tick3["partial"].as_bool(), Some(false));

    remote_shutdown_tx.send(()).unwrap();
    remote_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_pulls_blobs_across_peers_regardless_of_peer_order_without_blob_store_errors()
 {
    let event_peer_store = EventStore::open_in_memory().unwrap();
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
        b"blob hosted before metadata-only peer",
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

    // Event-only peer has no blob store; blob peer comes first in peer list.
    let event_peer_server = DirectPeerServer::bind("127.0.0.1:0", event_peer_store)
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
        workspace_id,
        vec![blob_peer_endpoint, event_peer_endpoint],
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
    assert_eq!(status["lastReport"]["fetchedBlobCount"].as_u64(), Some(1));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));
    assert_eq!(status["peerFailures"].as_array().unwrap().len(), 0);

    event_peer_shutdown_tx.send(()).unwrap();
    blob_peer_shutdown_tx.send(()).unwrap();
    event_peer_task.await.unwrap().unwrap();
    blob_peer_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn mirror_workspace_recovers_chunked_blob_lag_across_peers_and_empty_delta_ticks() {
    let partial_peer_store = EventStore::open_in_memory().unwrap();
    let partial_peer_dir = tempfile::tempdir().unwrap();
    let partial_peer_blobs = BlobStore::open(partial_peer_dir.path().join("blobs")).unwrap();
    let fallback_peer_store = EventStore::open_in_memory().unwrap();
    let fallback_peer_dir = tempfile::tempdir().unwrap();
    let fallback_peer_blobs = BlobStore::open(fallback_peer_dir.path().join("blobs")).unwrap();

    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let (blob_bytes, blob_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &message_id,
        b"split-chunk-attachment-across-peers",
    );
    let descriptor = chaft_media::describe_blob(&blob_bytes, 16);
    assert!(descriptor.chunk_hashes.len() >= 2);
    let chunks: Vec<&[u8]> = blob_bytes.chunks(descriptor.chunk_size).collect();

    // partial_peer holds events, manifest, and only chunk 0 (lacks remaining chunks).
    partial_peer_blobs.put_manifest(&descriptor).unwrap();
    partial_peer_blobs
        .put_chunk_with_hash(&descriptor.chunk_hashes[0], chunks[0])
        .unwrap();

    // fallback_peer holds manifest and remaining chunks.
    fallback_peer_blobs.put_manifest(&descriptor).unwrap();
    for (chunk_hash, chunk_bytes) in descriptor.chunk_hashes.iter().zip(chunks.iter()).skip(1) {
        fallback_peer_blobs
            .put_chunk_with_hash(chunk_hash, chunk_bytes)
            .unwrap();
    }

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
        partial_peer_store.append_event(event).unwrap();
    }

    let partial_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", partial_peer_store, partial_peer_blobs)
            .await
            .unwrap();
    let partial_endpoint = partial_server.local_addr().unwrap().to_string();
    let (partial_shutdown_tx, partial_shutdown_rx) = oneshot::channel();
    let partial_task = tokio::spawn(async move {
        partial_server
            .serve_until_shutdown(partial_shutdown_rx)
            .await
    });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let status_file = node_dir.path().join("mirror-status.json");

    // Tick 1 against partial peer only: blob remains incomplete -> partial health, accurate lag.
    mirror_workspace(
        EventStore::open(&node_store_path).unwrap(),
        BlobStore::open(&node_blob_path).unwrap(),
        workspace_id.clone(),
        vec![partial_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();
    let status_tick1: serde_json::Value =
        serde_json::from_slice(&fs::read(&status_file).unwrap()).unwrap();
    assert_eq!(status_tick1["health"].as_str(), Some("partial"));
    assert_eq!(status_tick1["partial"].as_bool(), Some(true));
    assert_eq!(
        status_tick1["lastReport"]["missingBlobCount"].as_u64(),
        Some(1)
    );
    assert_eq!(
        status_tick1["lastReport"]["missingBlobHashes"][0].as_str(),
        Some(descriptor.hash.as_str())
    );

    // Tick 2 against partial peer only (empty event delta): still partial, never false healthy!
    mirror_workspace(
        EventStore::open(&node_store_path).unwrap(),
        BlobStore::open(&node_blob_path).unwrap(),
        workspace_id.clone(),
        vec![partial_endpoint.clone()],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();
    let status_tick2: serde_json::Value =
        serde_json::from_slice(&fs::read(&status_file).unwrap()).unwrap();
    assert_eq!(status_tick2["health"].as_str(), Some("partial"));
    assert_eq!(status_tick2["partial"].as_bool(), Some(true));
    assert_eq!(
        status_tick2["lastReport"]["missingBlobCount"].as_u64(),
        Some(1)
    );

    // Tick 3 with fallback peer providing remaining chunks: assembles complete blob & heals!
    let fallback_server =
        DirectPeerServer::bind_with_blobs("127.0.0.1:0", fallback_peer_store, fallback_peer_blobs)
            .await
            .unwrap();
    let fallback_endpoint = fallback_server.local_addr().unwrap().to_string();
    let (fallback_shutdown_tx, fallback_shutdown_rx) = oneshot::channel();
    let fallback_task = tokio::spawn(async move {
        fallback_server
            .serve_until_shutdown(fallback_shutdown_rx)
            .await
    });

    mirror_workspace(
        EventStore::open(&node_store_path).unwrap(),
        BlobStore::open(&node_blob_path).unwrap(),
        workspace_id,
        vec![partial_endpoint, fallback_endpoint],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let status_tick3: serde_json::Value =
        serde_json::from_slice(&fs::read(&status_file).unwrap()).unwrap();
    assert_eq!(status_tick3["lastResult"].as_str(), Some("success"));
    assert_eq!(status_tick3["health"].as_str(), Some("healthy"));
    assert_eq!(status_tick3["partial"].as_bool(), Some(false));
    assert_eq!(
        status_tick3["lastReport"]["missingBlobCount"].as_u64(),
        Some(0)
    );
    assert_eq!(
        status_tick3["lastReport"]["missingBlobHashes"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let mirrored_blobs = BlobStore::open(&node_blob_path).unwrap();
    assert_eq!(
        mirrored_blobs.get_complete_bytes(&descriptor.hash).unwrap(),
        Some(blob_bytes)
    );

    partial_shutdown_tx.send(()).unwrap();
    fallback_shutdown_tx.send(()).unwrap();
    partial_task.await.unwrap().unwrap();
    fallback_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn net_r06_mirror_skips_non_canonical_attachment_blob_hash_without_failing() {
    let peer_store = EventStore::open_in_memory().unwrap();
    let peer_dir = tempfile::tempdir().unwrap();
    let peer_blobs = BlobStore::open(peer_dir.path().join("blobs")).unwrap();

    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let bad_message_id = MessageId::new();
    let good_message_id = MessageId::new();
    let (_unused_bytes, bad_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &bad_message_id,
        b"bad-hash-fixture",
    );
    let (good_bytes, good_encryption) = sealed_attachment_fixture(
        &workspace_id,
        &channel_id,
        &good_message_id,
        b"good-canonical-blob",
    );
    let good_descriptor = peer_blobs.put_bytes(&good_bytes).unwrap();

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
    let mut bad_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            bad_message_id,
            Some(encrypted_attachment_ref(
                "not-a-canonical-64-hex-hash",
                16,
                bad_encryption,
            )),
        ),
    );
    bad_message.parents = vec![channel.event_id.clone()];
    let bad_message = owner.sign_event(bad_message);

    let mut good_message = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id.clone()),
        owner.device_id().clone(),
        encrypted_message_body(
            &workspace_id,
            &channel_id,
            good_message_id,
            Some(encrypted_attachment_ref(
                &good_descriptor.hash,
                good_bytes.len() as u64,
                good_encryption,
            )),
        ),
    );
    good_message.parents = vec![bad_message.event_id.clone()];
    let good_message = owner.sign_event(good_message);

    for event in [&root, &channel, &bad_message, &good_message] {
        peer_store.append_event(event).unwrap();
    }

    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", peer_store, peer_blobs)
        .await
        .unwrap();
    let endpoint = server.local_addr().unwrap().to_string();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let node_dir = tempfile::tempdir().unwrap();
    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let status_file = node_dir.path().join("mirror-status.json");

    mirror_workspace(
        EventStore::open(&node_store_path).unwrap(),
        BlobStore::open(&node_blob_path).unwrap(),
        workspace_id,
        vec![endpoint],
        MirrorWorkspaceRunOptions::new(1, true, Some(status_file.clone())),
    )
    .await
    .unwrap();

    let status: serde_json::Value =
        serde_json::from_slice(&fs::read(&status_file).unwrap()).unwrap();
    assert_eq!(status["health"].as_str(), Some("healthy"));
    assert_eq!(status["lastReport"]["fetchedBlobCount"].as_u64(), Some(1));
    assert_eq!(status["lastReport"]["missingBlobCount"].as_u64(), Some(0));

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}
