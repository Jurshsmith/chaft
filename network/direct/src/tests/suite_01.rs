use super::*;

#[test]
fn response_error_accepts_bounded_peer_error_message() {
    let message = "x".repeat(MAX_SYNC_RESPONSE_ERROR_BYTES);

    let error = response_error(Some(message.clone())).unwrap_err();

    assert_eq!(error.to_string(), format!("protocol error: {message}"));
}

#[test]
fn response_error_rejects_oversized_peer_error_without_echoing_body() {
    let message = "x".repeat(MAX_SYNC_RESPONSE_ERROR_BYTES + 1);

    let error = response_error(Some(message)).unwrap_err().to_string();

    assert!(error.contains("peer error message length"));
    assert!(error.contains(&MAX_SYNC_RESPONSE_ERROR_BYTES.to_string()));
    assert!(!error.contains(&"x".repeat(128)));
}

#[test]
fn oversized_response_classifier_accepts_frame_reader_limit_errors() {
    let error = NetError::Protocol(format!(
        "frame length {} exceeds max {}",
        MAX_FRAME_LEN + 1,
        MAX_FRAME_LEN
    ));

    assert!(response_error_may_be_oversized_response(&error));
}

#[test]
fn oversized_response_classifier_accepts_bounded_response_limit_errors() {
    let error = NetError::Protocol(format!(
        "protocol error: fetch-blobs response frame length {} exceeds max {}",
        MAX_FRAME_LEN + 1,
        MAX_FRAME_LEN
    ));

    assert!(response_error_may_be_oversized_response(&error));
}

#[test]
fn oversized_response_classifier_rejects_unrelated_protocol_errors() {
    let unrelated = [
        "peer mentioned frame length without a limit",
        "blob upload frame length 16777217 exceeds max 16777216",
        "frame length accounting failed before decoding",
        "response frame length was unavailable",
    ];

    for message in unrelated {
        assert!(
            !response_error_may_be_oversized_response(&NetError::Protocol(message.to_owned())),
            "misclassified protocol error: {message}"
        );
    }
}

#[test]
fn sync_error_response_bounds_outbound_error_message() {
    let message = "x".repeat(MAX_SYNC_RESPONSE_ERROR_BYTES + 128);

    let response = sync_error_response(NetError::Protocol(message));
    let error = response.error.unwrap();

    assert_eq!(error.len(), MAX_SYNC_RESPONSE_ERROR_BYTES);
    assert!(error.ends_with(SYNC_RESPONSE_ERROR_TRUNCATED_SUFFIX));
    assert!(response.event_ids.is_empty());
    assert!(response.event_envelopes.is_empty());
    assert!(response.blobs.is_empty());
    assert!(response.inventory_total_count.is_none());
}

#[test]
fn oversized_sync_response_is_encoded_as_bounded_error_frame() {
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: vec![WireBlobEnvelope {
            hash: "0".repeat(64),
            bytes: vec![7; MAX_FRAME_LEN],
        }],
        blob_descriptors: Vec::new(),
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let encoded = encode_sync_response_with_frame_limit(response);
    let decoded = decode_sync_response(&encoded).unwrap();
    let error = decoded.error.unwrap();

    assert!(encoded.len() <= MAX_FRAME_LEN);
    assert!(decoded.blobs.is_empty());
    assert!(error.contains("sync response frame length"));
    assert!(error.contains("exceeds max"));
    assert!(error.len() <= MAX_SYNC_RESPONSE_ERROR_BYTES);
}

#[test]
fn bounded_sync_response_error_preserves_utf8_boundaries() {
    let message =
        "protocol error: ".to_owned() + &"é".repeat(MAX_SYNC_RESPONSE_ERROR_BYTES) + "tail";

    let error = bounded_sync_response_error(&message);

    assert!(error.is_char_boundary(error.len()));
    assert!(error.len() <= MAX_SYNC_RESPONSE_ERROR_BYTES);
    assert!(error.ends_with(SYNC_RESPONSE_ERROR_TRUNCATED_SUFFIX));
}

#[test]
fn bounded_sync_response_error_leaves_bounded_message_unchanged() {
    let message = "bounded peer request failure";

    assert_eq!(bounded_sync_response_error(message), message);
}

#[tokio::test]
async fn sync_peer_store_serves_protocol_over_generic_async_stream() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let root = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Generic Stream".to_owned(),
        },
    ));
    let store = EventStore::open_in_memory().unwrap();
    store.append_event(&root).unwrap();
    let sync_store = SyncPeerStore::new(store);
    let (mut client, mut server) = duplex(4096);
    let server_task = tokio::spawn(async move { sync_store.serve_stream(&mut server).await });

    let response = request_sync_stream(
        &mut client,
        WireSyncRequest {
            kind: WireSyncRequestKind::Inventory as i32,
            event_ids: Vec::new(),
            events: Vec::new(),
            authorization_events: Vec::new(),
            authorization_snapshots: Vec::new(),
            blob_hashes: Vec::new(),
            blobs: Vec::new(),
            blob_descriptors: Vec::new(),
            workspace_id: Some(workspace_id.0),
            event_envelopes: Vec::new(),
            authorization_event_envelopes: Vec::new(),
            authorization_snapshot_envelopes: Vec::new(),
            inventory_start_index: None,
            inventory_limit: None,
            inventory_after_rowid: None,
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        },
    )
    .await
    .unwrap();

    assert_eq!(response.event_ids, vec![root.event_id.0]);
    assert!(response.error.is_none());

    server_task.await.unwrap().unwrap();
}

#[test]
fn inventory_request_returns_paged_ids_with_total_count() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let first = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Paged".to_owned(),
        },
    ));
    let second = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Second".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let third = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Third".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let store = EventStore::open_in_memory().unwrap();
    store.append_event(&first).unwrap();
    store.append_event(&second).unwrap();
    store.append_event(&third).unwrap();

    let mut request = empty_sync_request(WireSyncRequestKind::Inventory);
    request.workspace_id = Some(workspace_id.0);
    request.inventory_start_index = Some(1);
    request.inventory_limit = Some(1);

    let response = handle_request(request, Arc::new(Mutex::new(store)), None).unwrap();

    assert_eq!(response.event_ids, vec![second.event_id.0]);
    assert_eq!(response.inventory_total_count, Some(3));
}

#[test]
fn inventory_request_without_explicit_page_is_bounded_and_reports_total_count() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let store = EventStore::open_in_memory().unwrap();
    let mut event_ids = Vec::new();
    for index in 0..=MAX_INVENTORY_EVENT_IDS_PER_RESPONSE {
        let event = identity.sign_event(SignableEvent::new(
            workspace_id.clone(),
            None,
            identity.device_id().clone(),
            EventBody::DeviceProfileUpdated {
                display_name: format!("Inventory {index:04}"),
                avatar_id: String::new(),
            },
        ));
        event_ids.push(event.event_id.0.clone());
        store.append_event(&event).unwrap();
    }

    let mut request = empty_sync_request(WireSyncRequestKind::Inventory);
    request.workspace_id = Some(workspace_id.0);

    let response = handle_request(request, Arc::new(Mutex::new(store)), None).unwrap();

    assert_eq!(
        response.event_ids.len(),
        MAX_INVENTORY_EVENT_IDS_PER_RESPONSE
    );
    assert_eq!(
        response.event_ids,
        event_ids[..MAX_INVENTORY_EVENT_IDS_PER_RESPONSE]
    );
    assert_eq!(
        response.inventory_total_count,
        Some((MAX_INVENTORY_EVENT_IDS_PER_RESPONSE + 1) as u64)
    );
}

#[test]
fn inventory_total_count_accepts_pull_budget_boundary() {
    let total_count =
        validate_inventory_total_count(MAX_INVENTORY_EVENT_IDS_PER_PULL as u64).unwrap();

    assert_eq!(total_count, MAX_INVENTORY_EVENT_IDS_PER_PULL);
}

#[test]
fn inventory_total_count_rejects_over_pull_budget() {
    let error = validate_inventory_total_count(MAX_INVENTORY_EVENT_IDS_PER_PULL as u64 + 1)
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer returned inventory total count"));
    assert!(error.contains(&MAX_INVENTORY_EVENT_IDS_PER_PULL.to_string()));
}

#[tokio::test]
async fn sync_peer_store_fetches_events_as_typed_envelopes() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let root = identity.sign_event(SignableEvent::new(
        workspace_id,
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Typed Fetch".to_owned(),
        },
    ));
    let store = EventStore::open_in_memory().unwrap();
    store.append_event(&root).unwrap();
    let sync_store = SyncPeerStore::new(store);
    let (mut client, mut server) = duplex(4096);
    let server_task = tokio::spawn(async move { sync_store.serve_stream(&mut server).await });

    let response = request_sync_stream(
        &mut client,
        WireSyncRequest {
            kind: WireSyncRequestKind::FetchEvents as i32,
            event_ids: vec![root.event_id.0.clone()],
            events: Vec::new(),
            authorization_events: Vec::new(),
            authorization_snapshots: Vec::new(),
            blob_hashes: Vec::new(),
            blobs: Vec::new(),
            blob_descriptors: Vec::new(),
            workspace_id: None,
            event_envelopes: Vec::new(),
            authorization_event_envelopes: Vec::new(),
            authorization_snapshot_envelopes: Vec::new(),
            inventory_start_index: None,
            inventory_limit: None,
            inventory_after_rowid: None,
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        },
    )
    .await
    .unwrap();

    assert!(response.events.is_empty());
    assert_eq!(response.event_envelopes.len(), 1);
    let decoded =
        decode_event_envelope(response.event_envelopes.into_iter().next().unwrap()).unwrap();
    assert_eq!(decoded, root);

    server_task.await.unwrap().unwrap();
}

#[test]
fn publish_event_requests_split_large_event_sets() {
    let workspace_id = WorkspaceId::new();
    let events = (0..3)
        .map(|index| large_device_key_package_event(&workspace_id, index))
        .collect::<Vec<_>>();

    let requests = build_publish_events_requests(events, Vec::new(), Vec::new()).unwrap();

    assert!(requests.len() > 1);
    assert_eq!(
        requests
            .iter()
            .map(|request| request.event_envelopes.len())
            .sum::<usize>(),
        3
    );
    for request in requests {
        assert!(encode_sync_request(&request).len() <= MAX_FRAME_LEN);
    }
}

#[test]
fn publish_event_requests_split_large_event_counts() {
    let workspace_id = WorkspaceId::new();
    let events = (0..=MAX_PUBLISH_EVENTS_PER_REQUEST)
        .map(|index| small_device_key_package_event(&workspace_id, index))
        .collect::<Vec<_>>();

    let requests = build_publish_events_requests(events, Vec::new(), Vec::new()).unwrap();

    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests
            .iter()
            .map(|request| request.event_envelopes.len())
            .collect::<Vec<_>>(),
        vec![MAX_PUBLISH_EVENTS_PER_REQUEST, 1]
    );
}

#[test]
fn publish_event_batches_repeat_authorization_context() {
    let workspace_id = WorkspaceId::new();
    let events = (0..3)
        .map(|index| large_device_key_package_event(&workspace_id, index))
        .collect::<Vec<_>>();
    let proof_event = small_device_key_package_event(&workspace_id, 99);
    let proof_event_id = proof_event.event_id.0.clone();

    let requests = build_publish_events_requests(events, vec![proof_event], Vec::new()).unwrap();

    assert!(requests.len() > 1);
    for request in requests {
        assert_eq!(request.authorization_event_envelopes.len(), 1);
        assert_eq!(
            request.authorization_event_envelopes[0].event_id,
            proof_event_id
        );
        assert!(encode_sync_request(&request).len() <= MAX_FRAME_LEN);
    }
}

#[test]
fn publish_event_requests_reject_too_many_authorization_events() {
    let workspace_id = WorkspaceId::new();
    let event = small_device_key_package_event(&workspace_id, 0);
    let authorization_events = (0..=MAX_AUTHORIZATION_EVENTS_PER_REQUEST)
        .map(|index| small_device_key_package_event(&workspace_id, index + 1))
        .collect::<Vec<_>>();

    let error = build_publish_events_requests(vec![event], authorization_events, Vec::new())
        .unwrap_err()
        .to_string();

    assert!(error.contains("publish-events authorization event count 129 exceeds max 128"));
}

#[test]
fn publish_event_requests_reject_duplicate_target_events_before_encoding() {
    let workspace_id = WorkspaceId::new();
    let event = small_device_key_package_event(&workspace_id, 0);

    let error = build_publish_events_requests(vec![event.clone(), event], Vec::new(), Vec::new())
        .unwrap_err()
        .to_string();

    assert!(error.contains("publish-events event duplicate value"));
}

#[test]
fn publish_event_requests_reject_target_event_repeated_as_proof_before_encoding() {
    let workspace_id = WorkspaceId::new();
    let event = small_device_key_package_event(&workspace_id, 0);

    let error = build_publish_events_requests(vec![event.clone()], vec![event], Vec::new())
        .unwrap_err()
        .to_string();

    assert!(error.contains("publish-events event also appears as proof event"));
}

#[test]
fn publish_event_requests_reject_duplicate_trust_snapshots_before_encoding() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let event = small_device_key_package_event(&workspace_id, 0);
    let snapshot = small_signed_trust_snapshot(&identity, &workspace_id);

    let error =
        build_publish_events_requests(vec![event], Vec::new(), vec![snapshot.clone(), snapshot])
            .unwrap_err()
            .to_string();

    assert!(error.contains("publish-events trust snapshot duplicate value"));
}

#[test]
fn fetch_batch_inputs_deduplicate_while_preserving_order() {
    let first = EventId(format!("evt_{}", "1".repeat(64)));
    let second = EventId(format!("evt_{}", "2".repeat(64)));
    let first_blob = b"first whole blob".to_vec();
    let second_blob = b"second whole blob".to_vec();
    let first_hash = blob_hash(&first_blob);
    let second_hash = blob_hash(&second_blob);

    assert_eq!(
        deduplicate_event_ids(vec![first.clone(), second.clone(), first.clone()]),
        vec![first, second]
    );
    assert_eq!(
        deduplicate_strings(vec![
            "first".to_owned(),
            "second".to_owned(),
            "first".to_owned()
        ]),
        vec!["first".to_owned(), "second".to_owned()]
    );

    let (envelopes, hashes) = whole_blob_upload_envelopes(vec![
        first_blob.clone(),
        second_blob.clone(),
        first_blob.clone(),
    ]);
    assert_eq!(hashes, vec![first_hash.clone(), second_hash.clone()]);
    assert_eq!(envelopes.len(), 2);
    assert_eq!(envelopes[0].hash, first_hash);
    assert_eq!(envelopes[0].bytes, first_blob);
    assert_eq!(envelopes[1].hash, second_hash);
    assert_eq!(envelopes[1].bytes, second_blob);
}

#[test]
fn direct_peer_endpoint_validation_rejects_zero_port_before_dial() {
    let peer = PeerAddress {
        peer_id: PeerId("zero-port-direct-peer".to_owned()),
        endpoint: "127.0.0.1:0".to_owned(),
    };

    let error = validate_direct_peer_endpoint(&peer)
        .unwrap_err()
        .to_string();

    assert!(error.contains("direct TCP endpoint must be host:port"));
    assert!(error.contains("127.0.0.1:0"));
}

#[test]
fn fetch_events_wire_response_rejects_more_events_than_requested() {
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: vec![vec![0xff], vec![0xff]],
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_events_wire_response(&response, 1)
        .unwrap_err()
        .to_string();

    assert!(error.contains("fetch-events event count 2 exceeds requested limit 1"));
}

#[tokio::test]
async fn fetch_events_rejects_non_canonical_event_id_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("non-canonical-fetch-event-id".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .fetch_events(&peer, vec![EventId("evt_NOT_CANONICAL".to_owned())])
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer requested non-canonical event id"));
    assert!(!error.contains("Connection refused"));
}

#[tokio::test]
async fn fetch_workspace_inventory_rejects_blank_workspace_id_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("blank-workspace-inventory".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .fetch_workspace_inventory(&peer, &WorkspaceId(" ".to_owned()))
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("inventory workspace ID is blank"));
    assert!(!error.contains("Connection refused"));
}

#[tokio::test]
async fn fetch_workspace_inventory_rejects_oversized_workspace_id_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("oversized-workspace-inventory".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .fetch_workspace_inventory(&peer, &WorkspaceId("w".repeat(WORKSPACE_ID_MAX_BYTES + 1)))
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("workspace ID is too large"));
    assert!(!error.contains("Connection refused"));
}

#[tokio::test]
async fn fetch_join_responses_for_requests_sends_unique_opaque_ids() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("scoped-join-response-fetch".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let allowed_response = br#"{"kind":"chaft.workspace-invite-response.v1","requestId":"req_allowed","workspaceId":"wrk_shared"}"#.to_vec();
    let server_response = allowed_response.clone();
    let server_task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request_len = stream.read_u32().await.unwrap() as usize;
        let mut request_bytes = vec![0; request_len];
        stream.read_exact(&mut request_bytes).await.unwrap();
        let request = decode_sync_request(&request_bytes).unwrap();
        assert_eq!(request.kind, WireSyncRequestKind::FetchJoinResponses as i32);
        assert_eq!(request.workspace_id.as_deref(), Some("wrk_shared"));
        assert_eq!(request.event_ids, vec!["req_allowed", "req_second"]);
        assert_eq!(request.inventory_limit, Some(2));

        let response = WireSyncResponse {
            event_ids: Vec::new(),
            events: vec![server_response],
            error: None,
            blobs: Vec::new(),
            blob_descriptors: Vec::new(),
            blob_availability: Vec::new(),
            event_envelopes: Vec::new(),
            inventory_total_count: None,
            inventory_next_cursor: None,
            rbsr_results: Vec::new(),
            peer_capabilities: None,
        };
        let response = encode_sync_response(&response);
        stream.write_u32(response.len() as u32).await.unwrap();
        stream.write_all(&response).await.unwrap();
    });

    let responses = DirectTransport
        .fetch_join_responses_for_requests(
            &peer,
            &WorkspaceId("wrk_shared".to_owned()),
            vec![
                "req_allowed".to_owned(),
                "req_allowed".to_owned(),
                "req_second".to_owned(),
            ],
            2,
        )
        .await
        .unwrap();

    server_task.await.unwrap();
    assert_eq!(responses, vec![allowed_response]);
}

#[tokio::test]
async fn fetch_join_responses_for_requests_rejects_invalid_id_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("invalid-scoped-join-response-fetch".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .fetch_join_responses_for_requests(
            &peer,
            &WorkspaceId("wrk_shared".to_owned()),
            vec!["request id with spaces".to_owned()],
            1,
        )
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("request id contains unsupported characters"));
    assert!(!error.contains("request id with spaces"));
    assert!(!error.contains("Connection refused"));
}

#[test]
fn fetch_events_response_rejects_duplicate_returned_events() {
    let workspace_id = WorkspaceId::new();
    let event = small_device_key_package_event(&workspace_id, 1);
    let requested = BTreeSet::from([event.event_id.clone()]);

    let error = validate_fetch_events_response(&[event.clone(), event], &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer returned duplicate event"));
}

#[tokio::test]
async fn put_blob_envelopes_split_large_blob_counts() {
    let envelopes = (0..=MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST)
        .map(|index| {
            let bytes = vec![index as u8];
            WireBlobEnvelope {
                hash: blob_hash(&bytes),
                bytes,
            }
        })
        .collect::<Vec<_>>();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("split-blob-upload-count".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let request_sizes = Arc::new(Mutex::new(Vec::new()));
    let server_request_sizes = Arc::clone(&request_sizes);
    let server_task = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request_len = stream.read_u32().await.unwrap() as usize;
            let mut request_bytes = vec![0; request_len];
            stream.read_exact(&mut request_bytes).await.unwrap();
            let request = decode_sync_request(&request_bytes).unwrap();
            assert_eq!(request.kind, WireSyncRequestKind::PutBlobs as i32);
            server_request_sizes
                .lock()
                .unwrap()
                .push(request.blobs.len());

            let response = WireSyncResponse {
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
            };
            let response = encode_sync_response(&response);
            stream.write_u32(response.len() as u32).await.unwrap();
            stream.write_all(&response).await.unwrap();
        }
    });

    put_blob_envelopes_batched(&peer, envelopes).await.unwrap();

    server_task.await.unwrap();
    assert_eq!(
        *request_sizes.lock().unwrap(),
        vec![MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST, 1]
    );
}

#[tokio::test]
async fn put_blob_envelopes_flushes_before_large_valid_next_frame() {
    let envelopes = [1_u8, 2_u8]
        .into_iter()
        .map(|value| {
            let bytes = vec![value; MAX_WHOLE_BLOB_UPLOAD_BATCH_BYTES];
            WireBlobEnvelope {
                hash: blob_hash(&bytes),
                bytes,
            }
        })
        .collect::<Vec<_>>();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("split-large-blob-upload-frame".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let request_blob_counts = Arc::new(Mutex::new(Vec::new()));
    let request_frame_lengths = Arc::new(Mutex::new(Vec::new()));
    let server_request_blob_counts = Arc::clone(&request_blob_counts);
    let server_request_frame_lengths = Arc::clone(&request_frame_lengths);
    let server_task = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request_len = stream.read_u32().await.unwrap() as usize;
            assert!(request_len <= MAX_FRAME_LEN);
            let mut request_bytes = vec![0; request_len];
            stream.read_exact(&mut request_bytes).await.unwrap();
            let request = decode_sync_request(&request_bytes).unwrap();
            assert_eq!(request.kind, WireSyncRequestKind::PutBlobs as i32);
            server_request_blob_counts
                .lock()
                .unwrap()
                .push(request.blobs.len());
            server_request_frame_lengths
                .lock()
                .unwrap()
                .push(request_len);

            let response = WireSyncResponse {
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
            };
            let response = encode_sync_response(&response);
            stream.write_u32(response.len() as u32).await.unwrap();
            stream.write_all(&response).await.unwrap();
        }
    });

    put_blob_envelopes_batched(&peer, envelopes).await.unwrap();

    server_task.await.unwrap();
    assert_eq!(*request_blob_counts.lock().unwrap(), vec![1, 1]);
    assert_eq!(request_frame_lengths.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn put_blob_chunked_rejects_oversized_chunk_frame_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("oversized-chunk-preflight".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .put_blob_chunked(&peer, vec![7; MAX_FRAME_LEN], MAX_FRAME_LEN)
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("chunk upload frame length"));
    assert!(error.contains("exceeds max"));
}

#[tokio::test]
async fn put_blob_chunked_rejects_invalid_descriptor_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("invalid-chunk-descriptor-preflight".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .put_blob_chunked(
            &peer,
            b"small chunk upload".to_vec(),
            BLOB_CHUNK_FILE_MAX_BYTES + 1,
        )
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("invalid blob descriptor"));
    assert!(!error.contains("Connection refused"));
}

#[tokio::test]
async fn put_blob_chunked_uploads_repeated_chunk_hash_once() {
    let bytes = b"abcabc".to_vec();
    let descriptor = describe_blob(&bytes, 3);
    assert_eq!(descriptor.chunk_hashes.len(), 2);
    assert_eq!(descriptor.chunk_hashes[0], descriptor.chunk_hashes[1]);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("dedupe-repeated-chunk-upload".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let server_descriptor = descriptor.clone();
    let server_task = tokio::spawn(async move {
        for request_index in 0..3 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request_len = stream.read_u32().await.unwrap() as usize;
            let mut request_bytes = vec![0; request_len];
            stream.read_exact(&mut request_bytes).await.unwrap();
            let request = decode_sync_request(&request_bytes).unwrap();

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
                            descriptor: None,
                            available_chunk_hashes: Vec::new(),
                            missing_chunk_hashes: Vec::new(),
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
                    assert_eq!(request.blobs.len(), 1);
                    assert_eq!(request.blobs[0].hash, server_descriptor.chunk_hashes[0]);
                    assert_eq!(request.blobs[0].bytes, b"abc");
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
            let response = encode_sync_response(&response);
            stream.write_u32(response.len() as u32).await.unwrap();
            stream.write_all(&response).await.unwrap();
        }
    });

    let uploaded = DirectTransport
        .put_blob_chunked(&peer, bytes, 3)
        .await
        .unwrap();

    server_task.await.unwrap();
    assert_eq!(uploaded, descriptor);
}

#[tokio::test]
async fn put_blob_chunked_ignores_available_chunks_from_mismatched_descriptor() {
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
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("mismatched-descriptor-chunk-upload".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let server_descriptor = descriptor.clone();
    let server_mismatched_descriptor = mismatched_descriptor.clone();
    let server_task = tokio::spawn(async move {
        for request_index in 0..3 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request_len = stream.read_u32().await.unwrap() as usize;
            let mut request_bytes = vec![0; request_len];
            stream.read_exact(&mut request_bytes).await.unwrap();
            let request = decode_sync_request(&request_bytes).unwrap();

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
            let response = encode_sync_response(&response);
            stream.write_u32(response.len() as u32).await.unwrap();
            stream.write_all(&response).await.unwrap();
        }
    });

    let uploaded = DirectTransport
        .put_blob_chunked(&peer, bytes, 2)
        .await
        .unwrap();

    server_task.await.unwrap();
    assert_eq!(uploaded, descriptor);
}

#[tokio::test]
async fn fetch_events_splits_batch_after_closed_oversized_response() {
    let workspace_id = WorkspaceId::new();
    let first = small_device_key_package_event(&workspace_id, 1);
    let second = small_device_key_package_event(&workspace_id, 2);
    let event_by_id = HashMap::from([
        (first.event_id.0.clone(), first.clone()),
        (second.event_id.0.clone(), second.clone()),
    ]);
    let request_sizes = Arc::new(Mutex::new(Vec::new()));
    let server_request_sizes = Arc::clone(&request_sizes);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("split-fetch".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let server_task = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request_len = stream.read_u32().await.unwrap() as usize;
            let mut request_bytes = vec![0; request_len];
            stream.read_exact(&mut request_bytes).await.unwrap();
            let request = decode_sync_request(&request_bytes).unwrap();
            server_request_sizes
                .lock()
                .unwrap()
                .push(request.event_ids.len());

            if request.event_ids.len() > 1 {
                continue;
            }

            let response_events = request
                .event_ids
                .iter()
                .filter_map(|event_id| event_by_id.get(event_id))
                .map(encode_event_envelope)
                .collect::<Vec<_>>();
            let response = WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: response_events,
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: Vec::new(),
                peer_capabilities: None,
            };
            let response = encode_sync_response(&response);
            stream.write_u32(response.len() as u32).await.unwrap();
            stream.write_all(&response).await.unwrap();
        }
    });

    let fetched = DirectTransport
        .fetch_events(&peer, vec![first.event_id.clone(), second.event_id.clone()])
        .await
        .unwrap();

    server_task.await.unwrap();
    assert_eq!(fetched, vec![first, second]);
    assert_eq!(*request_sizes.lock().unwrap(), vec![2, 1, 1]);
}

#[tokio::test]
async fn fetch_events_splits_batch_after_bounded_oversized_response_error() {
    let workspace_id = WorkspaceId::new();
    let first = small_device_key_package_event(&workspace_id, 1);
    let second = small_device_key_package_event(&workspace_id, 2);
    let event_by_id = HashMap::from([
        (first.event_id.0.clone(), first.clone()),
        (second.event_id.0.clone(), second.clone()),
    ]);
    let request_sizes = Arc::new(Mutex::new(Vec::new()));
    let server_request_sizes = Arc::clone(&request_sizes);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("split-fetch-bounded-error".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let server_task = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request_len = stream.read_u32().await.unwrap() as usize;
            let mut request_bytes = vec![0; request_len];
            stream.read_exact(&mut request_bytes).await.unwrap();
            let request = decode_sync_request(&request_bytes).unwrap();
            server_request_sizes
                .lock()
                .unwrap()
                .push(request.event_ids.len());

            let response = if request.event_ids.len() > 1 {
                sync_error_response(oversized_sync_response_error(
                    "fetch-events",
                    MAX_FRAME_LEN + 1,
                ))
            } else {
                let event_envelopes = request
                    .event_ids
                    .iter()
                    .filter_map(|event_id| event_by_id.get(event_id))
                    .map(encode_event_envelope)
                    .collect::<Vec<_>>();
                WireSyncResponse {
                    event_ids: Vec::new(),
                    events: Vec::new(),
                    error: None,
                    blobs: Vec::new(),
                    blob_descriptors: Vec::new(),
                    blob_availability: Vec::new(),
                    event_envelopes,
                    inventory_total_count: None,
                    inventory_next_cursor: None,
                    rbsr_results: Vec::new(),
                    peer_capabilities: None,
                }
            };
            let response = encode_sync_response(&response);
            stream.write_u32(response.len() as u32).await.unwrap();
            stream.write_all(&response).await.unwrap();
        }
    });

    let fetched = DirectTransport
        .fetch_events(&peer, vec![first.event_id.clone(), second.event_id.clone()])
        .await
        .unwrap();

    server_task.await.unwrap();
    assert_eq!(fetched, vec![first, second]);
    assert_eq!(*request_sizes.lock().unwrap(), vec![2, 1, 1]);
}

#[tokio::test]
async fn fetch_blobs_splits_batch_after_closed_oversized_response() {
    let first = b"first blob".to_vec();
    let second = b"second blob".to_vec();
    let first_hash = blob_hash(&first);
    let second_hash = blob_hash(&second);
    let blob_by_hash = HashMap::from([
        (first_hash.clone(), first.clone()),
        (second_hash.clone(), second.clone()),
    ]);
    let request_sizes = Arc::new(Mutex::new(Vec::new()));
    let server_request_sizes = Arc::clone(&request_sizes);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("split-blob-fetch".to_owned()),
        endpoint: listener.local_addr().unwrap().to_string(),
    };
    let server_task = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request_len = stream.read_u32().await.unwrap() as usize;
            let mut request_bytes = vec![0; request_len];
            stream.read_exact(&mut request_bytes).await.unwrap();
            let request = decode_sync_request(&request_bytes).unwrap();
            server_request_sizes
                .lock()
                .unwrap()
                .push(request.blob_hashes.len());

            if request.blob_hashes.len() > 1 {
                continue;
            }

            let blobs = request
                .blob_hashes
                .iter()
                .filter_map(|hash| {
                    blob_by_hash.get(hash).map(|bytes| WireBlobEnvelope {
                        hash: hash.clone(),
                        bytes: bytes.clone(),
                    })
                })
                .collect::<Vec<_>>();
            let response = WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs,
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: Vec::new(),
                peer_capabilities: None,
            };
            let response = encode_sync_response(&response);
            stream.write_u32(response.len() as u32).await.unwrap();
            stream.write_all(&response).await.unwrap();
        }
    });

    let fetched = DirectTransport
        .fetch_blobs(&peer, vec![first_hash.clone(), second_hash.clone()])
        .await
        .unwrap();

    server_task.await.unwrap();
    assert_eq!(fetched.get(&first_hash), Some(&first));
    assert_eq!(fetched.get(&second_hash), Some(&second));
    assert_eq!(*request_sizes.lock().unwrap(), vec![2, 1, 1]);
}
