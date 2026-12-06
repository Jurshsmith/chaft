use super::*;

#[tokio::test]
async fn fetch_blobs_splits_batch_after_bounded_oversized_response_error() {
    let first = b"first bounded blob".to_vec();
    let second = b"second bounded blob".to_vec();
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
        peer_id: PeerId("split-blob-fetch-bounded-error".to_owned()),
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

            let response = if request.blob_hashes.len() > 1 {
                sync_error_response(oversized_sync_response_error(
                    "fetch-blobs",
                    MAX_FRAME_LEN + 1,
                ))
            } else {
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
                WireSyncResponse {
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
                }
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

#[tokio::test]
async fn fetch_blobs_rejects_non_canonical_hash_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("non-canonical-blob-fetch".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .fetch_blobs(&peer, vec!["A".repeat(64)])
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer requested non-canonical blob hash"));
    assert!(!error.contains("Connection refused"));
}

#[tokio::test]
async fn fetch_blob_availability_rejects_non_canonical_hash_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("non-canonical-blob-availability".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .fetch_blob_availabilities(&peer, vec!["A".repeat(64)])
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer requested non-canonical blob hash"));
    assert!(!error.contains("Connection refused"));
}

#[tokio::test]
async fn fetch_blob_chunked_rejects_non_canonical_hash_before_network() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap().to_string();
    drop(listener);
    let peer = PeerAddress {
        peer_id: PeerId("non-canonical-chunked-blob-fetch".to_owned()),
        endpoint,
    };

    let error = DirectTransport
        .fetch_blob_chunked(&peer, &"A".repeat(64))
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer requested non-canonical blob hash"));
    assert!(!error.contains("Connection refused"));
}

#[tokio::test]
async fn read_frame_times_out_when_peer_stalls_before_length() {
    let (_client, mut server) = duplex(8);

    let error = read_frame_with_timeout(&mut server, Duration::from_millis(10))
        .await
        .unwrap_err();

    assert!(error.to_string().contains("length read timed out"));
}

#[tokio::test]
async fn read_frame_times_out_when_peer_stalls_during_body() {
    let (mut client, mut server) = duplex(8);
    client.write_u32(4).await.unwrap();

    let error = read_frame_with_timeout(&mut server, Duration::from_millis(10))
        .await
        .unwrap_err();

    assert!(error.to_string().contains("body read timed out"));
}

#[tokio::test]
async fn read_frame_rejects_oversized_length_before_body_read() {
    let (mut client, mut server) = duplex(8);
    client.write_u32((MAX_FRAME_LEN + 1) as u32).await.unwrap();

    let error = read_frame_with_timeout(&mut server, Duration::from_millis(10))
        .await
        .unwrap_err()
        .to_string();

    assert!(error.contains("frame length"));
    assert!(error.contains("exceeds max"));
}

#[tokio::test]
async fn direct_server_enforces_active_connection_limit() {
    let store = EventStore::open_in_memory().unwrap();
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let root = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Limited".to_owned(),
        },
    ));
    store.append_event(&root).unwrap();

    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let addr = server.local_addr().unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("limited".to_owned()),
        endpoint: addr.to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move {
        server
            .serve_until_shutdown_with_max_connections(shutdown_rx, 1)
            .await
    });

    let idle_stream = TcpStream::connect(addr).await.unwrap();
    sleep(Duration::from_millis(20)).await;

    let transport = DirectTransport;
    let blocked = timeout(
        Duration::from_millis(100),
        transport.fetch_workspace_inventory(&peer, &workspace_id),
    )
    .await;
    assert!(blocked.is_err());

    drop(idle_stream);
    let scoped_inventory = timeout(
        Duration::from_secs(2),
        transport.fetch_workspace_inventory(&peer, &workspace_id),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(scoped_inventory, vec![root.event_id]);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn direct_server_rejects_zero_active_connection_limit() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let (_shutdown_tx, shutdown_rx) = oneshot::channel();

    let error = server
        .serve_until_shutdown_with_max_connections(shutdown_rx, 0)
        .await
        .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("connection limit must be greater than zero")
    );
}

#[test]
fn inventory_request_rejects_unexpected_payload_fields_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::Inventory);
    request.event_ids = vec!["evt_unexpected".to_owned()];
    request.workspace_id = Some("wrk_allowed".to_owned());

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("unexpected inventory request fields: event_ids"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn inventory_request_rejects_blank_workspace_id_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::Inventory);
    request.workspace_id = Some("   ".to_owned());

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("inventory workspace ID is blank"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn inventory_request_rejects_oversized_workspace_id_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::Inventory);
    request.workspace_id = Some("w".repeat(WORKSPACE_ID_MAX_BYTES + 1));

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("workspace ID is too large"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn submit_join_request_requires_configured_inbox_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::SubmitJoinRequest);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.events = vec![br#"{"kind":"chaft.workspace-join-request.v1"}"#.to_vec()];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("join request inbox unavailable"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn submit_join_request_rejects_oversized_payload_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::SubmitJoinRequest);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.events = vec![vec![b'x'; MAX_JOIN_REQUEST_SUBMISSION_BYTES + 1]];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("submit-join-request payload byte length"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn submit_join_response_requires_configured_inbox_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::SubmitJoinResponse);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.events = vec![br#"{"kind":"chaft.workspace-invite.v1","requestId":"req"}"#.to_vec()];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("join response inbox unavailable"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn submit_join_response_rejects_oversized_payload_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::SubmitJoinResponse);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.events = vec![vec![b'x'; MAX_JOIN_RESPONSE_SUBMISSION_BYTES + 1]];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("submit-join-response payload byte length"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_join_requests_remote_listing_is_disabled() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchJoinRequests);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.inventory_limit = Some(1);
    let private_request =
        br#"{"kind":"chaft.workspace-join-request.v1","requestId":"req_private","inviteeDeviceId":"device_private"}"#.to_vec();
    let inbox = Arc::new(MemoryAccessInbox::with_join_requests(vec![(
        "wrk_allowed".to_owned(),
        private_request,
    )]));

    let error = handle_request_with_join_request_inbox(
        request,
        poisoned_event_store(),
        None,
        Some(inbox),
        None,
    )
    .unwrap_err()
    .to_string();

    assert_eq!(
        error,
        "protocol error: remote join request listing is disabled"
    );
    assert!(!error.contains("req_private"));
    assert!(!error.contains("device_private"));
}

#[test]
fn fetch_join_responses_requires_configured_inbox_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchJoinResponses);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.event_ids = vec!["req_allowed".to_owned()];
    request.inventory_limit = Some(1);

    let error =
        handle_request_with_join_request_inbox(request, poisoned_event_store(), None, None, None)
            .unwrap_err()
            .to_string();

    assert!(error.contains("join response inbox unavailable"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_join_responses_rejects_unscoped_listing() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchJoinResponses);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.inventory_limit = Some(1);
    let private_response = br#"{"kind":"chaft.workspace-join-response.v1","requestId":"req_private","workspaceId":"wrk_allowed","workspaceName":"Private Workspace Metadata","inviteeDeviceId":"device_private"}"#.to_vec();
    let inbox = Arc::new(MemoryAccessInbox::with_join_responses(vec![(
        "wrk_allowed".to_owned(),
        private_response,
    )]));

    let error = handle_request_with_join_request_inbox(
        request,
        poisoned_event_store(),
        None,
        None,
        Some(inbox),
    )
    .unwrap_err()
    .to_string();

    assert_eq!(
        error,
        "protocol error: fetch-join-responses requires at least one request id"
    );
    assert!(!error.contains("Private Workspace Metadata"));
    assert!(!error.contains("device_private"));
}

#[test]
fn fetch_join_responses_returns_only_requested_payloads() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchJoinResponses);
    request.workspace_id = Some("wrk_shared".to_owned());
    request.event_ids = vec!["req_allowed".to_owned()];
    request.inventory_limit = Some(20);
    let allowed_response = br#"{"kind":"chaft.workspace-invite-response.v1","requestId":"req_allowed","workspaceId":"wrk_shared","workspaceName":"Expected Workspace","inviteeDeviceId":"device_allowed"}"#.to_vec();
    let unrequested_response = br#"{"kind":"chaft.workspace-invite-response.v1","requestId":"req_other","workspaceId":"wrk_shared","workspaceName":"Private Other Workspace Metadata","inviteeDeviceId":"device_other"}"#.to_vec();
    let inbox = Arc::new(MemoryAccessInbox::with_join_responses(vec![
        ("wrk_shared".to_owned(), unrequested_response),
        ("wrk_shared".to_owned(), allowed_response.clone()),
    ]));

    let response = handle_request_with_join_request_inbox(
        request,
        poisoned_event_store(),
        None,
        None,
        Some(inbox),
    )
    .unwrap();

    assert_eq!(response.events, vec![allowed_response]);
    let encoded = encode_sync_response(&response);
    assert!(
        !encoded
            .windows(b"Private Other Workspace Metadata".len())
            .any(|window| window == b"Private Other Workspace Metadata")
    );
    assert!(
        !encoded
            .windows(b"device_other".len())
            .any(|window| window == b"device_other")
    );
}

#[test]
fn fetch_join_responses_rejects_duplicate_request_ids() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchJoinResponses);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.event_ids = vec!["req_duplicate".to_owned(), "req_duplicate".to_owned()];
    request.inventory_limit = Some(2);
    let inbox = Arc::new(MemoryAccessInbox::default());

    let error = handle_request_with_join_request_inbox(
        request,
        poisoned_event_store(),
        None,
        None,
        Some(inbox),
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("fetch-join-responses request id duplicate value"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_join_responses_rejects_non_opaque_request_id() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchJoinResponses);
    request.workspace_id = Some("wrk_allowed".to_owned());
    request.event_ids = vec!["request id with spaces".to_owned()];
    request.inventory_limit = Some(1);
    let inbox = Arc::new(MemoryAccessInbox::default());

    let error = handle_request_with_join_request_inbox(
        request,
        poisoned_event_store(),
        None,
        None,
        Some(inbox),
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("request id contains unsupported characters"));
    assert!(!error.contains("request id with spaces"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_join_response_request_id_enforces_length_bounds() {
    assert!(validate_join_response_request_id(&"r".repeat(128)).is_ok());

    let empty_error = validate_join_response_request_id("")
        .unwrap_err()
        .to_string();
    assert!(empty_error.contains("request id is empty"));

    let oversized_error = validate_join_response_request_id(&"r".repeat(129))
        .unwrap_err()
        .to_string();
    assert!(oversized_error.contains("request id length 129 exceeds max 128"));
}

#[test]
fn fetch_events_request_rejects_unexpected_blob_fields_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchEvents);
    request.event_ids = vec!["evt_allowed".to_owned()];
    request.blobs = vec![WireBlobEnvelope {
        hash: blob_hash(b"unexpected fetch-events blob"),
        bytes: b"unexpected fetch-events blob".to_vec(),
    }];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("unexpected fetch-events request fields: blobs"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_events_request_rejects_too_many_ids_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchEvents);
    request.event_ids = (0..=MAX_FETCH_EVENT_IDS_PER_REQUEST)
        .map(|index| format!("evt_{index:064x}"))
        .collect();

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("fetch-events event id count 129 exceeds max 128"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_events_request_rejects_duplicate_ids_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchEvents);
    let event_id = format!("evt_{}", "1".repeat(64));
    request.event_ids = vec![event_id.clone(), event_id];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("fetch-events event id duplicate value"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_events_request_duplicate_error_does_not_echo_unvalidated_id() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchEvents);
    let event_id = "UNTRUSTED_DUPLICATE_EVENT_ID".repeat(256);
    request.event_ids = vec![event_id.clone(), event_id];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("fetch-events event id duplicate value"));
    assert!(!error.contains("UNTRUSTED_DUPLICATE_EVENT_ID"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn fetch_events_request_rejects_non_canonical_ids_before_event_store_lock() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchEvents);
    request.event_ids = vec!["evt_NOT_CANONICAL".to_owned()];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer requested non-canonical event id"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn publish_request_rejects_unexpected_blob_fields_before_event_decode() {
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.events = vec![vec![0xff]];
    request.blobs = vec![WireBlobEnvelope {
        hash: blob_hash(b"unexpected publish blob"),
        bytes: b"unexpected publish blob".to_vec(),
    }];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("unexpected publish-events request fields: blobs"));
    assert!(!error.contains("protobuf decode failed"));
}

#[test]
fn publish_request_rejects_too_many_events_before_event_decode() {
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.events = vec![vec![0xff]; MAX_PUBLISH_EVENTS_PER_REQUEST + 1];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("publish-events event count 129 exceeds max 128"));
    assert!(!error.contains("protobuf decode failed"));
}

#[test]
fn publish_request_rejects_too_many_authorization_events_before_event_decode() {
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.authorization_events = vec![vec![0xff]; MAX_AUTHORIZATION_EVENTS_PER_REQUEST + 1];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("publish-events authorization event count 129 exceeds max 128"));
    assert!(!error.contains("protobuf decode failed"));
}

#[test]
fn publish_request_rejects_too_many_authorization_snapshots_before_decode() {
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.authorization_snapshots = vec![vec![0xff]; MAX_AUTHORIZATION_SNAPSHOTS_PER_REQUEST + 1];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("publish-events authorization snapshot count 33 exceeds max 32"));
    assert!(!error.contains("trust snapshot"));
}

#[test]
fn publish_request_rejects_blank_workspace_id_before_event_decode() {
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.workspace_id = Some(" ".to_owned());
    request.events = vec![vec![0xff]];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("publish-events workspace ID is blank"));
    assert!(!error.contains("protobuf decode failed"));
}

#[test]
fn publish_request_rejects_oversized_workspace_id_before_event_decode() {
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.workspace_id = Some("w".repeat(WORKSPACE_ID_MAX_BYTES + 1));
    request.events = vec![vec![0xff]];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("workspace ID is too large"));
    assert!(!error.contains("protobuf decode failed"));
}

#[test]
fn publish_request_rejects_duplicate_events_before_event_store_lock() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let event = identity.sign_event(SignableEvent::new(
        workspace_id,
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Duplicate Target".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.event_envelopes = vec![encode_event_envelope(&event), encode_event_envelope(&event)];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("publish-events event duplicate value"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn publish_request_rejects_duplicate_proof_events_before_event_store_lock() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let event = identity.sign_event(SignableEvent::new(
        workspace_id,
        None,
        identity.device_id().clone(),
        EventBody::DeviceProfileUpdated {
            display_name: "Duplicate Proof".to_owned(),
            avatar_id: String::new(),
        },
    ));
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.authorization_event_envelopes =
        vec![encode_event_envelope(&event), encode_event_envelope(&event)];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("publish-events proof event duplicate value"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn publish_request_rejects_duplicate_trust_snapshots_before_event_store_lock() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let snapshot = small_signed_trust_snapshot(&identity, &workspace_id);
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.authorization_snapshot_envelopes = vec![
        encode_trust_snapshot_envelope(&snapshot),
        encode_trust_snapshot_envelope(&snapshot),
    ];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("publish-events trust snapshot duplicate value"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn publish_request_rejects_oversized_typed_event_before_event_store_lock() {
    let oversized = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            WorkspaceId::new(),
            Some(ChannelId::new()),
            DeviceId("dev_test".to_owned()),
            EventBody::MessageCreated {
                message_id: chaft_types::MessageId::new(),
                markdown: "x".repeat(EVENT_JSON_MAX_BYTES),
                attachments: Vec::new(),
            },
        ),
        vec![1, 2, 3],
    );
    let mut request = empty_sync_request(WireSyncRequestKind::PublishEvents);
    request.event_envelopes = vec![encode_event_envelope(&oversized)];

    let error = handle_request(request, poisoned_event_store(), None)
        .unwrap_err()
        .to_string();

    assert!(error.contains("event JSON is too large"));
    assert!(!error.contains("event store lock poisoned"));
}

#[test]
fn put_blobs_request_rejects_unexpected_event_fields_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.event_ids = vec!["evt_unexpected".to_owned()];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("unexpected put-blobs request fields: event_ids"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_too_many_blobs_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blobs = (0..=MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST)
        .map(|index| WireBlobEnvelope {
            hash: format!("{index:064x}"),
            bytes: Vec::new(),
        })
        .collect();

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs blob count 129 exceeds max 128"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_too_many_descriptors_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blob_descriptors = (0..=MAX_BLOB_UPLOAD_DESCRIPTORS_PER_REQUEST)
        .map(|index| WireBlobDescriptor {
            hash: format!("{index:064x}"),
            byte_len: 0,
            chunk_size: 0,
            chunk_hashes: Vec::new(),
        })
        .collect();

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs descriptor count 129 exceeds max 128"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_duplicate_whole_blob_hashes_before_blob_store_lookup() {
    let bytes = b"duplicate whole blob upload".to_vec();
    let hash = blob_hash(&bytes);
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blobs = vec![
        WireBlobEnvelope {
            hash: hash.clone(),
            bytes: bytes.clone(),
        },
        WireBlobEnvelope { hash, bytes },
    ];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs blob duplicate value"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_duplicate_error_does_not_echo_unvalidated_hash() {
    let hash = "UNTRUSTED_DUPLICATE_BLOB_HASH".repeat(256);
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blobs = vec![
        WireBlobEnvelope {
            hash: hash.clone(),
            bytes: Vec::new(),
        },
        WireBlobEnvelope {
            hash,
            bytes: Vec::new(),
        },
    ];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs blob duplicate value"));
    assert!(!error.contains("UNTRUSTED_DUPLICATE_BLOB_HASH"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_duplicate_descriptors_before_blob_store_lookup() {
    let descriptor = describe_blob(b"duplicate descriptor upload", 8);
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blob_descriptors = vec![
        descriptor_to_wire(&descriptor),
        descriptor_to_wire(&descriptor),
    ];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs descriptor duplicate value"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_duplicate_chunk_hashes_before_blob_store_lookup() {
    let bytes = b"duplicate chunk upload".to_vec();
    let descriptor = describe_blob(&bytes, 8);
    let first_chunk = bytes[..descriptor.chunk_size].to_vec();
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blob_descriptors = vec![descriptor_to_wire(&descriptor)];
    request.blobs = vec![
        WireBlobEnvelope {
            hash: descriptor.chunk_hashes[0].clone(),
            bytes: first_chunk.clone(),
        },
        WireBlobEnvelope {
            hash: descriptor.chunk_hashes[0].clone(),
            bytes: first_chunk,
        },
    ];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs chunk duplicate value"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_noncanonical_whole_blob_hash_before_blob_store_lookup() {
    let bytes = b"noncanonical whole blob upload".to_vec();
    let mut hash = blob_hash(&bytes);
    hash.make_ascii_uppercase();
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blobs = vec![WireBlobEnvelope { hash, bytes }];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs blob non-canonical blob hash"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_whole_blob_hash_mismatch_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blobs = vec![WireBlobEnvelope {
        hash: blob_hash(b"declared whole blob"),
        bytes: b"different whole blob".to_vec(),
    }];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs blob hash mismatch"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_noncanonical_descriptor_hash_before_blob_store_lookup() {
    let descriptor = describe_blob(b"noncanonical descriptor upload", 8);
    let mut wire_descriptor = descriptor_to_wire(&descriptor);
    wire_descriptor.chunk_hashes[0].make_ascii_uppercase();
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blob_descriptors = vec![wire_descriptor];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("blob descriptor chunk non-canonical blob hash"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn put_blobs_request_rejects_chunk_hash_mismatch_before_storage() {
    let blob_dir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(blob_dir.path().join("blobs")).unwrap();
    let descriptor = describe_blob(b"declared chunks", 4);
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blob_descriptors = vec![descriptor_to_wire(&descriptor)];
    request.blobs = vec![WireBlobEnvelope {
        hash: descriptor.chunk_hashes[0].clone(),
        bytes: b"nope".to_vec(),
    }];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        Some(Arc::new(blob_store.clone())),
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("put-blobs chunk hash mismatch"));
    assert!(blob_store.get_manifest(&descriptor.hash).unwrap().is_none());
    assert!(
        blob_store
            .get_chunk(&descriptor.chunk_hashes[0])
            .unwrap()
            .is_none()
    );
}

#[test]
fn put_blobs_request_rejects_chunk_not_declared_by_descriptor_before_storage() {
    let blob_dir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(blob_dir.path().join("blobs")).unwrap();
    let descriptor = describe_blob(b"declared chunks", 4);
    let stray_chunk = b"stray chunk".to_vec();
    let stray_hash = blob_hash(&stray_chunk);
    let mut request = empty_sync_request(WireSyncRequestKind::PutBlobs);
    request.blob_descriptors = vec![descriptor_to_wire(&descriptor)];
    request.blobs = vec![WireBlobEnvelope {
        hash: stray_hash.clone(),
        bytes: stray_chunk,
    }];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        Some(Arc::new(blob_store.clone())),
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("not declared by descriptor"));
    assert!(blob_store.get_manifest(&descriptor.hash).unwrap().is_none());
    assert!(blob_store.get_chunk(&stray_hash).unwrap().is_none());
}

#[test]
fn fetch_blobs_request_rejects_unexpected_event_fields_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchBlobs);
    request.blob_hashes = vec![blob_hash(b"allowed fetch hash")];
    request.event_ids = vec!["evt_unexpected".to_owned()];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("unexpected fetch-blobs request fields: event_ids"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn fetch_blobs_request_rejects_too_many_hashes_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchBlobs);
    request.blob_hashes = (0..=MAX_FETCH_BLOB_HASHES_PER_REQUEST)
        .map(|index| format!("{index:064x}"))
        .collect();

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("fetch-blobs blob hash count 129 exceeds max 128"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn fetch_blobs_request_rejects_duplicate_hashes_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchBlobs);
    let hash = blob_hash(b"duplicate fetch hash");
    request.blob_hashes = vec![hash.clone(), hash];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("fetch-blobs blob hash duplicate value"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn fetch_blobs_duplicate_error_does_not_echo_unvalidated_hash() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchBlobs);
    let hash = "UNTRUSTED_DUPLICATE_FETCH_HASH".repeat(256);
    request.blob_hashes = vec![hash.clone(), hash];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("fetch-blobs blob hash duplicate value"));
    assert!(!error.contains("UNTRUSTED_DUPLICATE_FETCH_HASH"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn fetch_blobs_request_rejects_noncanonical_hash_before_blob_store_lookup() {
    let mut request = empty_sync_request(WireSyncRequestKind::FetchBlobs);
    request.blob_hashes = vec!["A".repeat(64)];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        None,
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("peer requested non-canonical blob hash"));
    assert!(!error.contains("blob store unavailable"));
}

#[test]
fn fetch_blobs_request_rejects_oversized_response_before_write() {
    let blob_dir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(blob_dir.path().join("blobs")).unwrap();
    let bytes = vec![9; MAX_FRAME_LEN];
    let hash = blob_hash(&bytes);
    blob_store.put_bytes_with_hash(&hash, &bytes).unwrap();

    let mut request = empty_sync_request(WireSyncRequestKind::FetchBlobs);
    request.blob_hashes = vec![hash];

    let error = handle_request(
        request,
        Arc::new(Mutex::new(EventStore::open_in_memory().unwrap())),
        Some(Arc::new(blob_store)),
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("fetch-blobs response frame length"));
    assert!(error.contains("exceeds max"));
}

#[test]
fn fetch_blobs_response_rejects_noncanonical_descriptor_hash() {
    let hash = "A".repeat(64);
    let requested = BTreeSet::from([hash.clone()]);
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: vec![WireBlobDescriptor {
            hash,
            byte_len: 0,
            chunk_size: 1,
            chunk_hashes: Vec::new(),
        }],
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blobs_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer returned non-canonical blob descriptor hash"));
}

#[test]
fn fetch_blobs_response_rejects_duplicate_blob_entries() {
    let bytes = b"duplicate returned blob".to_vec();
    let hash = blob_hash(&bytes);
    let requested = BTreeSet::from([hash.clone(), blob_hash(b"other requested blob")]);
    let response = WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: None,
        blobs: vec![
            WireBlobEnvelope {
                hash: hash.clone(),
                bytes: bytes.clone(),
            },
            WireBlobEnvelope {
                hash: hash.clone(),
                bytes,
            },
        ],
        blob_descriptors: Vec::new(),
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    };

    let error = validate_fetch_blobs_response(&response, &requested)
        .unwrap_err()
        .to_string();

    assert!(error.contains("peer returned duplicate blob"));
}
