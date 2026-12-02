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
