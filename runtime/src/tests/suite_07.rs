use super::*;

#[tokio::test]
async fn runtime_rejects_oversized_direct_peer_endpoint_before_network() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Direct Endpoint Limits", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "direct endpoint validation",
        )
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("oversized-node".to_owned()),
        endpoint: "e".repeat(PEER_ENDPOINT_MAX_BYTES + 1),
    };
    let transport = DirectTransport;

    assert_oversized_peer_endpoint_error(
        runtime
            .publish_workspace_direct(&transport, &peer, workspace_id.clone())
            .await,
    );
    assert_oversized_peer_endpoint_error(
        runtime
            .publish_event_direct_with_trust_snapshot(
                &transport,
                &peer,
                workspace_id.clone(),
                EventId(sent.event_id),
            )
            .await,
    );
    assert_oversized_peer_endpoint_error(
        runtime
            .backup_workspace_direct_with_trust_snapshot(&transport, &peer, workspace_id.clone())
            .await,
    );
    assert_oversized_peer_endpoint_error(
        runtime
            .pull_workspace_direct(&transport, &peer, workspace_id.clone())
            .await,
    );
    assert_oversized_peer_endpoint_error(
        runtime
            .sync_workspace_direct(&transport, &peer, workspace_id)
            .await,
    );
}

#[tokio::test]
async fn runtime_rejects_unsupported_direct_peer_endpoint_before_network() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Direct Endpoint Policy", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "direct endpoint policy",
        )
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("central-node".to_owned()),
        endpoint: "https://central.example.invalid/sync".to_owned(),
    };
    let transport = DirectTransport;

    assert_unsupported_peer_endpoint_error(
        runtime
            .publish_workspace_direct(&transport, &peer, workspace_id.clone())
            .await,
    );
    assert_unsupported_peer_endpoint_error(
        runtime
            .publish_event_direct_with_trust_snapshot(
                &transport,
                &peer,
                workspace_id.clone(),
                EventId(sent.event_id),
            )
            .await,
    );
    assert_unsupported_peer_endpoint_error(
        runtime
            .backup_workspace_direct_with_trust_snapshot(&transport, &peer, workspace_id.clone())
            .await,
    );
    assert_unsupported_peer_endpoint_error(
        runtime
            .pull_workspace_direct(&transport, &peer, workspace_id.clone())
            .await,
    );
    assert_unsupported_peer_endpoint_error(
        runtime
            .sync_workspace_direct(&transport, &peer, workspace_id.clone())
            .await,
    );
    assert_unsupported_peer_endpoint_error(
        runtime
            .retry_pending_blob_transfers_direct(&transport, workspace_id, &[peer])
            .await,
    );
}

#[tokio::test]
async fn runtime_direct_publish_and_backup_reject_malformed_remote_inventory_before_publish() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("Direct Inventory Validation", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let sent = runtime
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id),
            "remote inventory must be canonical",
        )
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("scripted-inventory".to_owned()),
        endpoint: "127.0.0.1:7777".to_owned(),
    };
    let non_canonical =
        RemoteInventoryPublishTransport::new(vec![EventId("evt_NOT_CANONICAL".to_owned())]);

    assert_peer_protocol_error_contains(
        runtime
            .publish_workspace_direct(&non_canonical, &peer, workspace_id.clone())
            .await,
        "non-canonical inventory event id",
    );
    assert_eq!(non_canonical.publish_count(), 0);

    let duplicate_event_id = EventId(sent.event_id);
    let duplicate =
        RemoteInventoryPublishTransport::new(vec![duplicate_event_id.clone(), duplicate_event_id]);

    assert_peer_protocol_error_contains(
        runtime
            .backup_workspace_direct_with_trust_snapshot(&duplicate, &peer, workspace_id)
            .await,
        "duplicate inventory event id",
    );
    assert_eq!(duplicate.publish_count(), 0);
}

#[tokio::test]
async fn runtime_rejects_oversized_direct_event_id_before_network() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let transport = DirectTransport;
    let peer = PeerAddress {
        peer_id: PeerId("peer".to_owned()),
        endpoint: "127.0.0.1:9".to_owned(),
    };

    assert_oversized_identifier_error(
        runtime
            .publish_event_direct_with_trust_snapshot(
                &transport,
                &peer,
                WorkspaceId("wrk_missing".to_owned()),
                EventId("e".repeat(chaft_types::EVENT_ID_MAX_BYTES + 1)),
            )
            .await,
        "event ID",
        chaft_types::EVENT_ID_MAX_BYTES,
    );
}

#[tokio::test]
async fn runtime_rejects_oversized_direct_retry_peer_list_before_workspace_read() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let peers = (0..=PEER_ENDPOINT_LIST_MAX_ITEMS)
        .map(|index| {
            let endpoint = format!("direct+tcp://127.0.0.1:{}", 10_000 + index);
            PeerAddress {
                peer_id: PeerId(endpoint.clone()),
                endpoint,
            }
        })
        .collect::<Vec<_>>();
    let transport = DirectTransport;

    match runtime
        .retry_pending_blob_transfers_direct(
            &transport,
            WorkspaceId("wrk_missing_retry_limit".to_owned()),
            &peers,
        )
        .await
    {
        Err(RuntimeError::PeerEndpointListTooLarge {
            actual_count,
            max_count,
        }) => {
            assert_eq!(actual_count, PEER_ENDPOINT_LIST_MAX_ITEMS + 1);
            assert_eq!(max_count, PEER_ENDPOINT_LIST_MAX_ITEMS);
        }
        Ok(_) => panic!("expected oversized peer endpoint list error, got ok"),
        Err(error) => panic!("expected oversized peer endpoint list error, got {error}"),
    }
}

#[tokio::test]
async fn runtime_direct_pull_skips_unmaterialized_gap_event_blobs() {
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let author = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let message_id = MessageId::new();
    let missing_parent_id = EventId("evt_missing_pull_parent".to_owned());
    let gap_blob_bytes = b"gap attachment bytes".to_vec();

    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let gap_blob_hash = node_blob_store.put_bytes(&gap_blob_bytes).unwrap().hash;
    let mut gap_event = SignableEvent::new(
        workspace_id.clone(),
        Some(channel_id),
        author.device_id().clone(),
        EventBody::MessageCreatedEncrypted {
            message_id,
            sealed_markdown: SealedPayload {
                mode: PayloadEncryption::DevelopmentPlaintext,
                key_id: "gap-key".to_owned(),
                nonce: Vec::new(),
                aad: Vec::new(),
                bytes: b"gap message".to_vec(),
            },
            attachments: vec![AttachmentRef {
                blob_hash: gap_blob_hash.clone(),
                media_type: "text/plain".to_owned(),
                byte_len: gap_blob_bytes.len() as u64,
                display_name: "gap.txt".to_owned(),
                attachment_id: String::new(),
                encryption: None,
            }],
        },
    );
    gap_event.parents = vec![missing_parent_id.clone()];
    let gap_event = author.sign_event(gap_event);
    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    node_store.append_event(&gap_event).unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("partial-node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let transport = DirectTransport;
    let pulled = bob
        .pull_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let bob_blob_store = BlobStore::open(bob.paths().blob_store.clone()).unwrap();

    assert_eq!(pulled.fetched_event_ids, vec![gap_event.event_id.0.clone()]);
    assert_eq!(pulled.gaps.len(), 1);
    assert_eq!(pulled.gaps[0].event_id, gap_event.event_id.0);
    assert_eq!(pulled.gaps[0].missing_parent_ids, vec![missing_parent_id.0]);
    assert!(pulled.fetched_blob_hashes.is_empty());
    assert!(pulled.missing_blob_hashes.is_empty());
    assert!(!bob_blob_store.has_blob(&gap_blob_hash).unwrap());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn imported_workspace_key_allows_pulled_profile_to_decrypt() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice.create_workspace("Shared", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    alice
        .send_message(
            workspace_id.clone(),
            ChannelId(created.channel_id.clone()),
            "shared secret body",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    assert_eq!(
        exported_key.schema_version,
        CONTENT_KEY_EXPORT_SCHEMA_VERSION
    );
    assert_eq!(exported_key.epoch, 1);
    assert_eq!(exported_key.workspace_id, created.workspace_id);
    assert_eq!(exported_key.aes_256_gcm_siv_key.len(), WORKSPACE_KEY_LEN);
    assert!(exported_key.previous_keys.is_empty());
    drop(alice);

    let alice_store = EventStore::open(alice_dir.path().join("events.db")).unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", alice_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("alice".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let transport = DirectTransport;
    bob.pull_workspace_from_peer(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();

    let raw_snapshot = bob.workspace_snapshot(workspace_id.clone()).unwrap();
    assert_eq!(raw_snapshot.timeline[0].body, "Encrypted message");
    assert!(
        bob.decrypted_workspace_snapshot(workspace_id.clone())
            .is_err()
    );

    let imported = bob.import_workspace_key(exported_key).unwrap();
    assert_eq!(imported.workspace_id, created.workspace_id);
    let decrypted = bob
        .decrypted_workspace_snapshot(workspace_id.clone())
        .unwrap();
    let search = bob
        .search_workspace_messages(workspace_id.clone(), "shared secret")
        .unwrap();
    let bob_events_json =
        serde_json::to_string(&bob.workspace_events(&workspace_id).unwrap()).unwrap();

    assert_eq!(decrypted.timeline[0].body, "shared secret body");
    assert!(decrypted.timeline[0].encrypted);
    assert_eq!(search.hits.len(), 1);
    assert_eq!(search.hits[0].body, "shared secret body");
    assert!(!bob_events_json.contains("shared secret body"));

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn direct_publish_and_pull_replicates_attachment_blobs() {
    const ATTACHMENT_TEXT: &str = "replicated attachment secret";
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let attachment_path = alice_dir.path().join("secret.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice.create_workspace("Blob Sync", "general").unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "attachment sync",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &alice_events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();

    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let second_publish = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(
        published.published_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(published.missing_blob_hashes.is_empty());
    assert!(second_publish.published_event_ids.is_empty());
    assert!(second_publish.published_blob_hashes.is_empty());
    assert!(second_publish.missing_blob_hashes.is_empty());
    assert!(
        transport
            .fetch_blob(&peer, &attachment.blob_hash)
            .await
            .unwrap()
            .is_some()
    );

    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let pulled = bob
        .pull_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(
        pulled.fetched_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(pulled.missing_blob_hashes.is_empty());
    bob.import_workspace_key(exported_key).unwrap();
    let bob_blob_store = BlobStore::open(bob.paths().blob_store.clone()).unwrap();
    let ciphertext = bob_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let workspace_key = WorkspaceKey::load(&bob.workspace_key_path(&workspace_id)).unwrap();
    let sealed =
        sealed_payload_from_encrypted_blob_ref(attachment.encryption.as_ref().unwrap(), ciphertext);
    let opened = open_attachment_blob(
        workspace_key.content_key(),
        &sealed,
        &workspace_id,
        &channel_id,
        &MessageId(sent.message_id),
        0,
    )
    .unwrap();

    assert_eq!(opened, ATTACHMENT_TEXT.as_bytes());
    assert!(
        !serde_json::to_string(&bob.workspace_events(&workspace_id).unwrap())
            .unwrap()
            .contains(ATTACHMENT_TEXT)
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn direct_pull_repairs_missing_blob_for_existing_local_event() {
    const ATTACHMENT_TEXT: &str = "locally missing replicated attachment";
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let attachment_path = alice_dir.path().join("repair-pull.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Pull Blob Repair", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "pull should repair this attachment",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &alice_events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    for event in &alice_events {
        bob.store.append_event(event).unwrap();
    }
    assert!(
        BlobStore::open(bob.paths().blob_store.clone())
            .unwrap()
            .get_bytes(&attachment.blob_hash)
            .unwrap()
            .is_none()
    );

    let alice_store = EventStore::open(alice.paths().event_store.clone()).unwrap();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", alice_store, alice_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("alice-source".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let pulled = bob
        .pull_workspace_direct(&transport, &peer, workspace_id)
        .await
        .unwrap();

    assert!(pulled.requested_event_ids.is_empty());
    assert!(pulled.fetched_event_ids.is_empty());
    assert_eq!(
        pulled.fetched_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(pulled.missing_blob_hashes.is_empty());
    assert_eq!(
        BlobStore::open(bob.paths().blob_store.clone())
            .unwrap()
            .get_bytes(&attachment.blob_hash)
            .unwrap(),
        BlobStore::open(alice.paths().blob_store.clone())
            .unwrap()
            .get_bytes(&attachment.blob_hash)
            .unwrap()
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn iroh_bridge_publish_and_pull_replicates_attachment_blobs() {
    const ATTACHMENT_TEXT: &str = "iroh bridge attachment secret";
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let attachment_path = alice_dir.path().join("secret.txt");
    fs::write(&attachment_path, ATTACHMENT_TEXT).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Iroh Bridge Blob Sync", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "bridge attachment sync",
            &attachment_path,
            "text/plain",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &alice_events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("iroh-bridge-node".to_owned()),
        endpoint: format!("direct+tcp://{}", server.local_addr().unwrap()),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = IrohTransport::default();

    let published = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(
        published.published_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(published.missing_blob_hashes.is_empty());

    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let pulled = bob
        .pull_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(
        pulled.fetched_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(pulled.missing_blob_hashes.is_empty());

    bob.import_workspace_key(exported_key).unwrap();
    let bob_blob_store = BlobStore::open(bob.paths().blob_store.clone()).unwrap();
    let ciphertext = bob_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let workspace_key = WorkspaceKey::load(&bob.workspace_key_path(&workspace_id)).unwrap();
    let sealed =
        sealed_payload_from_encrypted_blob_ref(attachment.encryption.as_ref().unwrap(), ciphertext);
    let opened = open_attachment_blob(
        workspace_key.content_key(),
        &sealed,
        &workspace_id,
        &channel_id,
        &MessageId(sent.message_id),
        0,
    )
    .unwrap();

    assert_eq!(opened, ATTACHMENT_TEXT.as_bytes());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn direct_publish_and_pull_replicates_large_attachment_as_chunks() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let large_attachment = vec![42; DIRECT_WHOLE_BLOB_SYNC_LIMIT + 1024];
    let attachment_path = alice_dir.path().join("large.bin");
    fs::write(&attachment_path, &large_attachment).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Large Blob Sync", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "large attachment sync",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &alice_events[2].event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();

    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let second_publish = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let replica_blobs = BlobStore::open(&node_blob_path).unwrap();
    let replica_availability = replica_blobs
        .availability(&attachment.blob_hash)
        .unwrap()
        .unwrap();

    assert_eq!(
        published.published_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(second_publish.published_event_ids.is_empty());
    assert!(second_publish.published_blob_hashes.is_empty());
    assert!(second_publish.missing_blob_hashes.is_empty());
    assert!(!replica_blobs.has_blob(&attachment.blob_hash).unwrap());
    assert!(replica_availability.is_complete());

    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let pulled = bob
        .pull_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    assert_eq!(
        pulled.fetched_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(pulled.missing_blob_hashes.is_empty());

    bob.import_workspace_key(exported_key).unwrap();
    let bob_blob_store = BlobStore::open(bob.paths().blob_store.clone()).unwrap();
    let ciphertext = bob_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let workspace_key = WorkspaceKey::load(&bob.workspace_key_path(&workspace_id)).unwrap();
    let sealed =
        sealed_payload_from_encrypted_blob_ref(attachment.encryption.as_ref().unwrap(), ciphertext);
    let opened = open_attachment_blob(
        workspace_key.content_key(),
        &sealed,
        &workspace_id,
        &channel_id,
        &MessageId(sent.message_id),
        0,
    )
    .unwrap();

    assert_eq!(opened, large_attachment);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn direct_publish_resumes_partial_chunked_attachment_upload() {
    let alice_dir = tempfile::tempdir().unwrap();
    let bob_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let large_attachment = vec![7; DIRECT_WHOLE_BLOB_SYNC_LIMIT + 1024];
    let attachment_path = alice_dir.path().join("resume-large.bin");
    fs::write(&attachment_path, &large_attachment).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let bob = LocalRuntime::open(bob_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Resumable Blob Publish", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    alice
        .invite_member(
            workspace_id.clone(),
            bob.device_id().clone(),
            WorkspaceRole::Member,
        )
        .unwrap();
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id.clone(),
            "resume large attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let exported_key = alice.export_workspace_key(workspace_id.clone()).unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let descriptor = describe_blob(&ciphertext, DIRECT_BLOB_CHUNK_SIZE);

    let node_store_path = node_dir.path().join("events.db");
    let node_blob_path = node_dir.path().join("blobs");
    let node_store = EventStore::open(&node_store_path).unwrap();
    let node_blob_store = BlobStore::open(&node_blob_path).unwrap();
    node_blob_store.put_manifest(&descriptor).unwrap();
    node_blob_store
        .put_chunk_with_hash(
            &descriptor.chunk_hashes[0],
            &ciphertext[..descriptor.chunk_size],
        )
        .unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    let replica_blobs = BlobStore::open(&node_blob_path).unwrap();
    let replica_availability = replica_blobs
        .availability(&attachment.blob_hash)
        .unwrap()
        .unwrap();

    assert_eq!(
        published.published_blob_hashes,
        vec![attachment.blob_hash.clone()]
    );
    assert!(published.missing_blob_hashes.is_empty());
    assert_eq!(published.blob_transfer_attempts.len(), 1);
    let transfer_attempt = &published.blob_transfer_attempts[0];
    assert_eq!(transfer_attempt.workspace_id, workspace_id.0);
    assert_eq!(transfer_attempt.peer_endpoint, peer.endpoint);
    assert_eq!(transfer_attempt.blob_hash, attachment.blob_hash);
    assert_eq!(transfer_attempt.mode, BlobTransferMode::ChunkedBlob);
    assert_eq!(transfer_attempt.status, BlobTransferStatus::Succeeded);
    assert_eq!(transfer_attempt.attempt_count, 1);
    assert_eq!(
        transfer_attempt.chunk_size,
        Some(DIRECT_BLOB_CHUNK_SIZE as u64)
    );
    assert_eq!(transfer_attempt.chunk_count, descriptor.chunk_hashes.len());
    assert_eq!(transfer_attempt.chunk_hashes, descriptor.chunk_hashes);
    assert_eq!(transfer_attempt.remote_available_chunk_count, 1);
    assert_eq!(
        transfer_attempt.remote_available_chunk_hashes,
        vec![descriptor.chunk_hashes[0].clone()]
    );
    assert_eq!(
        transfer_attempt.planned_chunk_count,
        descriptor.chunk_hashes.len() - 1
    );
    assert_eq!(
        transfer_attempt.planned_chunk_hashes,
        descriptor.chunk_hashes[1..].to_vec()
    );
    assert!(transfer_attempt.finished_at_unix_ms.is_some());
    assert!(transfer_attempt.error.is_none());
    assert!(!replica_blobs.has_blob(&attachment.blob_hash).unwrap());
    assert!(replica_availability.is_complete());
    assert_eq!(
        replica_blobs
            .get_bytes_chunked(&attachment.blob_hash)
            .unwrap(),
        Some(ciphertext)
    );
    let reopened_alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let transfer_ledger = reopened_alice.blob_transfer_ledger().unwrap();
    assert_eq!(
        transfer_ledger.schema_version,
        BLOB_TRANSFER_LEDGER_SCHEMA_VERSION
    );
    assert_eq!(transfer_ledger.entries, published.blob_transfer_attempts);

    let pulled = bob
        .pull_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();
    bob.import_workspace_key(exported_key).unwrap();
    let saved_path = bob_dir.path().join("restored-large.bin");
    bob.save_attachment_to_file(
        workspace_id,
        MessageId(sent.message_id),
        attachment.blob_hash.clone(),
        &saved_path,
    )
    .unwrap();

    assert_eq!(pulled.fetched_blob_hashes, vec![attachment.blob_hash]);
    assert_eq!(fs::read(saved_path).unwrap(), large_attachment);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn direct_publish_reconciles_completed_stale_chunked_blob_transfer() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let large_attachment = vec![9; DIRECT_WHOLE_BLOB_SYNC_LIMIT + 1024];
    let attachment_path = alice_dir.path().join("already-uploaded-large.bin");
    fs::write(&attachment_path, &large_attachment).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Reconcile Blob Publish", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "already uploaded large attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let descriptor = describe_blob(&ciphertext, DIRECT_BLOB_CHUNK_SIZE);

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    node_blob_store
        .put_bytes_chunked(&ciphertext, DIRECT_BLOB_CHUNK_SIZE)
        .unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let stale_attempt = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &peer,
            &attachment.blob_hash,
            BlobTransferMode::ChunkedBlob,
            ciphertext.len() as u64,
            Some(DIRECT_BLOB_CHUNK_SIZE as u64),
            descriptor.chunk_hashes.clone(),
            descriptor.chunk_hashes.clone(),
            Vec::new(),
        )
        .unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let published = alice
        .publish_workspace_direct(&transport, &peer, workspace_id.clone())
        .await
        .unwrap();

    assert!(published.published_blob_hashes.is_empty());
    assert!(published.missing_blob_hashes.is_empty());
    assert_eq!(published.blob_transfer_attempts.len(), 1);
    let reconciled = &published.blob_transfer_attempts[0];
    assert_eq!(reconciled.attempt_id, stale_attempt.attempt_id);
    assert_eq!(reconciled.status, BlobTransferStatus::Succeeded);
    assert!(reconciled.finished_at_unix_ms.is_some());
    assert!(reconciled.error.is_none());
    assert_eq!(
        alice.blob_transfer_ledger().unwrap().entries,
        vec![reconciled.clone()]
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn retry_pending_blob_transfers_reconciles_failed_attempt_when_peer_has_blob() {
    let alice_dir = tempfile::tempdir().unwrap();
    let node_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"already recovered blob".to_vec();
    let attachment_path = alice_dir.path().join("already-recovered.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Reconcile Failed Blob Retry", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry already recovered attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();

    let node_store = EventStore::open(node_dir.path().join("events.db")).unwrap();
    let node_blob_store = BlobStore::open(node_dir.path().join("blobs")).unwrap();
    node_blob_store
        .put_bytes_with_hash(&attachment.blob_hash, &ciphertext)
        .unwrap();
    let server = DirectPeerServer::bind_with_blobs("127.0.0.1:0", node_store, node_blob_store)
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let failed = alice
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some("connection reset before ack".to_owned()),
        )
        .unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let retry = alice
        .retry_pending_blob_transfers_direct(
            &transport,
            workspace_id.clone(),
            std::slice::from_ref(&peer),
        )
        .await
        .unwrap();

    assert_eq!(retry.pending_attempt_ids, vec![failed.attempt_id.clone()]);
    assert!(retry.retried_blob_hashes.is_empty());
    assert_eq!(retry.reconciled_blob_hashes, vec![attachment.blob_hash]);
    assert!(retry.missing_blob_hashes.is_empty());
    assert!(retry.skipped_blob_hashes.is_empty());
    assert!(retry.peer_errors.is_empty());
    assert_eq!(retry.blob_transfer_attempts.len(), 1);
    let reconciled = &retry.blob_transfer_attempts[0];
    assert_eq!(reconciled.attempt_id, failed.attempt_id);
    assert_eq!(reconciled.status, BlobTransferStatus::Succeeded);
    assert!(reconciled.finished_at_unix_ms.is_some());
    assert!(reconciled.error.is_none());
    assert_eq!(
        alice.blob_transfer_ledger().unwrap().entries,
        vec![reconciled.clone()]
    );

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn retry_pending_blob_transfers_marks_protocol_peer_errors() {
    let alice_dir = tempfile::tempdir().unwrap();
    let attachment_bytes = b"protocol failed retry blob".to_vec();
    let attachment_path = alice_dir.path().join("protocol-retry.bin");
    fs::write(&attachment_path, &attachment_bytes).unwrap();
    let alice = LocalRuntime::open(alice_dir.path(), None).unwrap();
    let created = alice
        .create_workspace("Protocol Retry Peer", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());
    let channel_id = ChannelId(created.channel_id.clone());
    let sent = alice
        .send_message_with_attachment_file(
            workspace_id.clone(),
            channel_id,
            "retry protocol error attachment",
            &attachment_path,
            "application/octet-stream",
        )
        .unwrap();
    let alice_events = alice.workspace_events(&workspace_id).unwrap();
    let sent_event = alice_events
        .iter()
        .find(|event| event.event_id.0 == sent.event_id)
        .unwrap();
    let EventBody::MessageCreatedEncrypted { attachments, .. } = &sent_event.event.body else {
        panic!("expected encrypted message event");
    };
    let attachment = attachments[0].clone();
    let alice_blob_store = BlobStore::open(alice.paths().blob_store.clone()).unwrap();
    let ciphertext = alice_blob_store
        .get_bytes(&attachment.blob_hash)
        .unwrap()
        .unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", EventStore::open_in_memory().unwrap())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("protocol-error-node".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let started = alice
        .record_blob_transfer_started(
            &workspace_id.0,
            &peer,
            &attachment.blob_hash,
            BlobTransferMode::WholeBlob,
            ciphertext.len() as u64,
            None,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    alice
        .record_blob_transfer_finished(
            &started,
            BlobTransferStatus::Failed,
            Some("needs retry".to_owned()),
        )
        .unwrap();
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = DirectTransport;

    let retry = alice
        .retry_pending_blob_transfers_direct(&transport, workspace_id, std::slice::from_ref(&peer))
        .await
        .unwrap();

    assert_eq!(retry.peer_errors.len(), 1);
    let peer_error = &retry.peer_errors[0];
    assert_eq!(peer_error.peer_endpoint, peer.endpoint);
    assert_eq!(peer_error.blob_hash, attachment.blob_hash);
    assert!(peer_error.message.contains("blob store unavailable"));
    assert!(peer_error.suspect_protocol_error);
    assert!(retry.retried_blob_hashes.is_empty());
    assert!(retry.reconciled_blob_hashes.is_empty());

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}
