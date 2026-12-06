use super::*;

#[tokio::test]
async fn native_iroh_put_blob_chunked_ignores_available_chunks_from_mismatched_descriptor() {
    let bytes = b"abcdef".to_vec();
    let descriptor = describe_blob(&bytes, 2);
    let mismatched_descriptor = BlobDescriptor {
        hash: descriptor.hash.clone(),
        byte_len: descriptor.byte_len,
        chunk_size: descriptor.chunk_size,
        chunk_hashes: vec![
            descriptor.chunk_hashes[0].clone(),
            blob_hash(b"wrong"),
            descriptor.chunk_hashes[2].clone(),
        ],
    };
    let server_endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer_endpoint = native_endpoint_url(&server_endpoint);
    let accept_endpoint = server_endpoint.clone();
    let server_descriptor = descriptor.clone();
    let server_mismatched_descriptor = mismatched_descriptor.clone();
    let (done_tx, done_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move {
        let incoming = accept_endpoint.accept().await.unwrap();
        let mut accepting = incoming.accept().unwrap();
        let alpn = accepting.alpn().await.unwrap();
        assert_eq!(alpn, CHAFT_SYNC_ALPN);
        let connection = accepting.await.unwrap();

        for request_index in 0..3 {
            let (send, recv) = connection.accept_bi().await.unwrap();
            let mut stream = IrohBiStream::new(send, recv);
            let request = read_native_test_request(&mut stream).await;

            let response = match request_index {
                0 => {
                    assert_eq!(request.kind, WireSyncRequestKind::PutBlobs as i32);
                    assert!(request.blobs.is_empty());
                    assert_eq!(request.blob_descriptors.len(), 1);
                    assert_eq!(request.blob_descriptors[0].hash, server_descriptor.hash);
                    WireSyncResponse {
                        event_ids: Vec::new(),
                        events: Vec::new(),
                        error: None,
                        blobs: Vec::new(),
                        blob_descriptors: Vec::new(),
                        blob_availability: Vec::new(),
                        event_envelopes: Vec::new(),
                        inventory_total_count: None,
                        inventory_next_cursor: None,
                        rbsr_results: Vec::new(),
                        peer_capabilities: None,
                    }
                }
                1 => {
                    assert_eq!(
                        request.kind,
                        WireSyncRequestKind::FetchBlobAvailability as i32
                    );
                    assert_eq!(request.blob_hashes, vec![server_descriptor.hash.clone()]);
                    WireSyncResponse {
                        event_ids: Vec::new(),
                        events: Vec::new(),
                        error: None,
                        blobs: Vec::new(),
                        blob_descriptors: Vec::new(),
                        blob_availability: vec![WireBlobAvailability {
                            hash: server_descriptor.hash.clone(),
                            has_whole_blob: false,
                            descriptor: Some(descriptor_to_wire(&server_mismatched_descriptor)),
                            available_chunk_hashes: vec![
                                server_mismatched_descriptor.chunk_hashes[0].clone(),
                            ],
                            missing_chunk_hashes: server_mismatched_descriptor.chunk_hashes[1..]
                                .to_vec(),
                        }],
                        event_envelopes: Vec::new(),
                        inventory_total_count: None,
                        inventory_next_cursor: None,
                        rbsr_results: Vec::new(),
                        peer_capabilities: None,
                    }
                }
                _ => {
                    assert_eq!(request.kind, WireSyncRequestKind::PutBlobs as i32);
                    assert_eq!(request.blob_descriptors.len(), 1);
                    assert_eq!(request.blob_descriptors[0].hash, server_descriptor.hash);
                    assert_eq!(request.blobs.len(), server_descriptor.chunk_hashes.len());
                    assert_eq!(
                        request
                            .blobs
                            .iter()
                            .map(|blob| blob.hash.clone())
                            .collect::<Vec<_>>(),
                        server_descriptor.chunk_hashes
                    );
                    WireSyncResponse {
                        event_ids: Vec::new(),
                        events: Vec::new(),
                        error: None,
                        blobs: Vec::new(),
                        blob_descriptors: Vec::new(),
                        blob_availability: Vec::new(),
                        event_envelopes: Vec::new(),
                        inventory_total_count: None,
                        inventory_next_cursor: None,
                        rbsr_results: Vec::new(),
                        peer_capabilities: None,
                    }
                }
            };
            write_native_test_response(&mut stream, response).await;
        }
        let _ = done_rx.await;
    });
    let peer = PeerAddress {
        peer_id: PeerId("native-mismatched-descriptor-chunk-upload".to_owned()),
        endpoint: peer_endpoint,
    };
    let transport = IrohTransport::default();

    let uploaded = transport.put_blob_chunked(&peer, bytes, 2).await.unwrap();

    let _ = done_tx.send(());
    server_task.await.unwrap();
    server_endpoint.close().await;
    assert_eq!(uploaded, descriptor);
}

#[tokio::test]
async fn native_iroh_chunked_upload_uses_availability_probe_after_manifest() {
    let bytes = b"native iroh already backed up chunked blob".repeat(4096);
    let descriptor = describe_blob(&bytes, 1024);
    let server_endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer_endpoint = native_endpoint_url(&server_endpoint);
    let accept_endpoint = server_endpoint.clone();
    let server_descriptor = descriptor.clone();
    let (done_tx, done_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move {
        let incoming = accept_endpoint.accept().await.unwrap();
        let mut accepting = incoming.accept().unwrap();
        let alpn = accepting.alpn().await.unwrap();
        assert_eq!(alpn, CHAFT_SYNC_ALPN);
        let connection = accepting.await.unwrap();

        let (send, recv) = connection.accept_bi().await.unwrap();
        let mut stream = IrohBiStream::new(send, recv);
        let request = read_native_test_request(&mut stream).await;
        assert_eq!(request.kind, WireSyncRequestKind::PutBlobs as i32);
        assert!(request.blobs.is_empty());
        assert_eq!(request.blob_descriptors.len(), 1);
        assert_eq!(request.blob_descriptors[0].hash, server_descriptor.hash);
        write_native_test_response(
            &mut stream,
            WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: Vec::new(),
                peer_capabilities: None,
            },
        )
        .await;

        let (send, recv) = connection.accept_bi().await.unwrap();
        let mut stream = IrohBiStream::new(send, recv);
        let request = read_native_test_request(&mut stream).await;
        assert_eq!(
            request.kind,
            WireSyncRequestKind::FetchBlobAvailability as i32
        );
        assert_eq!(request.blob_hashes, vec![server_descriptor.hash.clone()]);
        write_native_test_response(
            &mut stream,
            WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: vec![WireBlobAvailability {
                    hash: server_descriptor.hash,
                    has_whole_blob: true,
                    descriptor: None,
                    available_chunk_hashes: Vec::new(),
                    missing_chunk_hashes: Vec::new(),
                }],
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: Vec::new(),
                peer_capabilities: None,
            },
        )
        .await;
        let _ = done_rx.await;
    });
    let peer = PeerAddress {
        peer_id: PeerId("native-upload-availability-probe".to_owned()),
        endpoint: peer_endpoint,
    };
    let transport = IrohTransport::default();

    let upload_result = transport.put_blob_chunked(&peer, bytes, 1024).await;
    let _ = done_tx.send(());
    let server_result = server_task.await;
    server_endpoint.close().await;

    server_result.unwrap();
    let uploaded = upload_result.unwrap();
    assert_eq!(uploaded, descriptor);
}

#[tokio::test]
async fn native_iroh_resumes_partial_chunked_blob_upload() {
    let tempdir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(tempdir.path()).unwrap();
    let bytes = b"native iroh resumable chunked blob".repeat(4096);
    let descriptor = describe_blob(&bytes, 1024);
    blob_store.put_manifest(&descriptor).unwrap();
    blob_store
        .put_chunk_with_hash(&descriptor.chunk_hashes[0], &bytes[..descriptor.chunk_size])
        .unwrap();
    let server = IrohSyncPeer::bind(
        SyncPeerStore::with_blobs(EventStore::open_in_memory().unwrap(), blob_store),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-resumable-blob-peer".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let uploaded = transport
        .put_blob_chunked(&peer, bytes.clone(), 1024)
        .await
        .unwrap();
    let replica_store = BlobStore::open(tempdir.path()).unwrap();
    let availability = replica_store
        .availability(&descriptor.hash)
        .unwrap()
        .unwrap();

    assert_eq!(uploaded, descriptor);
    assert!(availability.is_complete());
    assert_eq!(
        replica_store.get_bytes_chunked(&descriptor.hash).unwrap(),
        Some(bytes)
    );

    server.close().await.unwrap();
}

#[tokio::test]
async fn direct_tcp_bridge_can_be_disabled() {
    let transport = IrohTransport::new(IrohTransportConfig {
        allow_direct_tcp_bridge: false,
        ..IrohTransportConfig::default()
    });
    let peer = PeerAddress {
        peer_id: PeerId("direct-peer".to_owned()),
        endpoint: "direct+tcp://127.0.0.1:9".to_owned(),
    };
    let error = transport.connect(peer).await.unwrap_err();

    assert!(matches!(
        error,
        NetError::Unavailable("direct TCP bridge is disabled")
    ));
}

#[tokio::test]
async fn native_iroh_lru_eviction_and_stream_error_do_not_close_active_streams() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let root = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Eviction Safety".to_owned(),
        },
    ));
    let store1 = EventStore::open_in_memory().unwrap();
    store1.append_event(&root).unwrap();
    let server1 = IrohSyncPeer::bind(SyncPeerStore::new(store1), IrohTransportConfig::default())
        .await
        .unwrap();
    let server2 = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();

    let config = IrohTransportConfig::default();
    let parsed1 = parse_native_endpoint(&server1.endpoint_url(), &config).unwrap();
    let parsed2 = parse_native_endpoint(&server2.endpoint_url(), &config).unwrap();
    let key1 = parsed1.endpoint.clone();
    let key2 = parsed2.endpoint.clone();
    let transport = IrohTransport::default();

    let conn1 = transport
        .native_connection_with_cache_limit(parsed1, 1)
        .await
        .unwrap();
    let old_stable_id = conn1.stable_id();

    // Evict conn1 from the cache by dialing server2 with cache limit = 1.
    let conn2 = transport
        .native_connection_with_cache_limit(parsed2, 1)
        .await
        .unwrap();
    assert_ne!(conn1.stable_id(), conn2.stable_id());

    // Evicted connection must remain open for any in-flight streams!
    assert!(
        conn1.close_reason().is_none(),
        "LRU eviction must never close conn1 mid-flight"
    );
    let stream_sem = std::sync::Arc::new(tokio::sync::Semaphore::new(
        MAX_ACTIVE_IROH_STREAMS_PER_CONNECTION,
    ));
    let inv_response = transport
        .request_native_connection_stream(
            &conn1,
            &stream_sem,
            inventory_request(None, Some(0), Some(10)),
        )
        .await
        .unwrap();
    assert_eq!(inv_response.event_ids, vec![root.event_id.0.clone()]);

    // Evicted key1 gate must be cleaned up while cached key2 gate remains.
    assert!(
        !transport
            .native_connection_gates
            .lock()
            .await
            .contains_key(&key1)
    );
    assert_eq!(transport.native_connection_gates.lock().await.len(), 1);

    // CAS stale removal with a mismatched stable_id must NOT remove conn2's gate or cache.
    transport
        .remove_native_connection_if_same(&key2, old_stable_id)
        .await;
    assert_eq!(
        transport.native_connections.lock().await.connections.len(),
        1
    );
    assert_eq!(transport.native_connection_gates.lock().await.len(), 1);

    // CAS removal with matching stable_id removes entry and gate without closing conn2.
    transport
        .remove_native_connection_if_same(&key2, conn2.stable_id())
        .await;
    assert_eq!(
        transport.native_connections.lock().await.connections.len(),
        0
    );
    assert_eq!(transport.native_connection_gates.lock().await.len(), 0);
    assert!(conn2.close_reason().is_none());

    server1.close().await.unwrap();
    server2.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_async_cancel_cleans_up_gate_entry() {
    // Point to an unreachable local UDP port so local.connect() stalls briefly until dropped.
    let fake_key = iroh::SecretKey::generate();
    let fake_id = fake_key.public();
    let unreachable_url = format!("iroh://{fake_id}?addr=127.0.0.1:1");
    let config = IrohTransportConfig::default();
    let parsed = parse_native_endpoint(&unreachable_url, &config).unwrap();
    let key = parsed.endpoint.clone();
    let transport = IrohTransport::default();

    {
        let connect_fut = transport.native_connection_with_cache_limit(parsed, 4);
        tokio::pin!(connect_fut);
        tokio::select! {
            _ = &mut connect_fut => {}
            _ = tokio::time::sleep(Duration::from_millis(25)) => {}
        }
    }
    // Give any async fallback drop task a scheduling turn.
    tokio::task::yield_now().await;
    tokio::time::sleep(Duration::from_millis(10)).await;

    assert!(
        !transport
            .native_connection_gates
            .lock()
            .await
            .contains_key(&key),
        "dropped/cancelled connection future must not leak gate entry"
    );
}

#[tokio::test]
async fn native_iroh_verifies_peer_id_and_server_remote_allowlist() {
    let server = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let wrong_id = iroh::SecretKey::generate().public();
    let transport = IrohTransport::default();
    let bad_peer = PeerAddress {
        peer_id: PeerId(wrong_id.to_string()),
        endpoint: server.endpoint_url(),
    };
    let mismatch_err = transport.fetch_inventory(&bad_peer).await.unwrap_err();
    assert!(
        mismatch_err.to_string().contains("does not match"),
        "unexpected error: {mismatch_err}"
    );
    server.close().await.unwrap();

    // Server allowlist accepts matching client EndpointId and rejects another EndpointId.
    let client_transport = IrohTransport::default();
    let client_ep = client_transport.native_client_endpoint().await.unwrap();
    let allowed_id = client_ep.id();
    let allowed_server = IrohSyncPeer::bind_with_allowed_remote_peers(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
        [allowed_id],
    )
    .await
    .unwrap();
    let allowed_peer = PeerAddress {
        peer_id: PeerId(allowed_server.endpoint_url()),
        endpoint: allowed_server.endpoint_url(),
    };
    assert_eq!(
        client_transport
            .fetch_inventory(&allowed_peer)
            .await
            .unwrap(),
        Vec::<EventId>::new()
    );

    let unauthorized_transport = IrohTransport::default();
    assert!(
        unauthorized_transport
            .fetch_inventory(&allowed_peer)
            .await
            .is_err()
    );

    allowed_server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_supports_rbsr_reconciliation_and_keyset_pagination() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let root = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Iroh RBSR".to_owned(),
        },
    ));
    let mut signable_channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id: channel_id.clone(),
            name: "general".to_owned(),
            is_private: false,
        },
    );
    signable_channel.parents = vec![root.event_id.clone()];
    let channel = identity.sign_event(signable_channel);

    let remote_store = EventStore::open_in_memory().unwrap();
    remote_store.append_event(&root).unwrap();
    remote_store.append_event(&channel).unwrap();
    let mut prev_id = channel.event_id.clone();
    let mut all_msgs = Vec::new();
    for i in 0..80 {
        let mut signable = SignableEvent::new(
            workspace_id.clone(),
            None,
            identity.device_id().clone(),
            EventBody::ChannelCreated {
                channel_id: ChannelId::new(),
                name: format!("chan-{i}"),
                is_private: false,
            },
        );
        signable.parents = vec![prev_id.clone()];
        let msg = identity.sign_event(signable);
        prev_id = msg.event_id.clone();
        remote_store.append_event(&msg).unwrap();
        all_msgs.push(msg);
    }

    let local_store = EventStore::open_in_memory().unwrap();
    local_store.append_event(&root).unwrap();
    local_store.append_event(&channel).unwrap();
    for msg in all_msgs.iter().take(20) {
        local_store.append_event(msg).unwrap();
    }

    let server = IrohSyncPeer::bind(
        SyncPeerStore::new(remote_store),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("iroh-rbsr".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let local_items =
        chaft_net_direct::load_sorted_rbsr_items_from_store(&local_store, Some(&workspace_id.0))
            .unwrap();
    let diff = chaft_net_direct::reconcile_rbsr_with_transport(
        &transport,
        &peer,
        Some(&workspace_id),
        local_items,
    )
    .await
    .unwrap();

    assert!(diff.rounds >= 2);
    assert!(diff.local_only_event_ids.is_empty());
    assert_eq!(diff.remote_only_event_ids.len(), 60);
    assert_eq!(
        transport
            .fetch_workspace_inventory(&peer, &workspace_id)
            .await
            .unwrap()
            .len(),
        82
    );

    // NET-R17: NativeIroh RBSR validates request ranges client-side before sending.
    let unsortable_ranges = vec![chaft_wire::WireRbsrRange {
        lower_bound: Some(chaft_wire::WireRbsrBound {
            physical_ms: 20,
            event_id: format!("evt_{:064x}", 1),
        }),
        upper_bound: Some(chaft_wire::WireRbsrBound {
            physical_ms: 10,
            event_id: format!("evt_{:064x}", 2),
        }),
        fingerprint: vec![0; 32],
        count: 1,
    }];
    let range_err = chaft_net_direct::RbsrTransport::reconcile_rbsr_ranges(
        &transport,
        &peer,
        Some(&workspace_id),
        unsortable_ranges,
    )
    .await
    .unwrap_err();
    assert!(range_err.to_string().contains("strictly less"));

    // NET-R13: pool eviction predicate treats stream/frame timeout errors as evictable.
    let dummy_endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let parsed_addr =
        parse_native_endpoint(&server.endpoint_url(), &IrohTransportConfig::default())
            .unwrap()
            .addr;
    let conn = dummy_endpoint
        .connect(parsed_addr, CHAFT_SYNC_ALPN)
        .await
        .unwrap();
    assert!(crate::pool::should_evict_cached_connection_on_error(
        &conn,
        &crate::server::native_iroh_timeout_error("open bidirectional stream"),
    ));
    dummy_endpoint.close().await;

    server.close().await.unwrap();
}
