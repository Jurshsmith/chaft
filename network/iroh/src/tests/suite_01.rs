use super::*;

#[test]
fn shared_transports_reuse_state_per_policy_and_isolate_other_policies() {
    let default_config = IrohTransportConfig::default();
    let first = IrohTransport::shared_for_config(default_config.clone());
    let second = IrohTransport::shared_for_config(default_config);
    assert!(Arc::ptr_eq(
        &first.native_client_endpoint,
        &second.native_client_endpoint
    ));
    assert!(Arc::ptr_eq(
        &first.native_connections,
        &second.native_connections
    ));
    assert!(Arc::ptr_eq(
        &first.native_connection_gates,
        &second.native_connection_gates
    ));

    let relay_config = IrohTransportConfig {
        allow_public_relays: true,
        ..IrohTransportConfig::default()
    };
    let isolated = IrohTransport::shared_for_config(relay_config);
    assert!(!Arc::ptr_eq(
        &first.native_client_endpoint,
        &isolated.native_client_endpoint
    ));
    assert!(!Arc::ptr_eq(
        &first.native_connections,
        &isolated.native_connections
    ));
}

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
fn endpoint_classifier_normalizes_direct_tcp_forms() {
    assert_eq!(
        IrohTransport::classify_endpoint(" direct+tcp://127.0.0.1:7777 ").unwrap(),
        IrohEndpointRoute::DirectTcp {
            address: "127.0.0.1:7777".to_owned()
        }
    );
    assert_eq!(
        IrohTransport::classify_endpoint("tcp://127.0.0.1:7777").unwrap(),
        IrohEndpointRoute::DirectTcp {
            address: "127.0.0.1:7777".to_owned()
        }
    );
    assert_eq!(
        IrohTransport::classify_endpoint("127.0.0.1:7777").unwrap(),
        IrohEndpointRoute::DirectTcp {
            address: "127.0.0.1:7777".to_owned()
        }
    );
}

#[test]
fn native_decode_events_rejects_oversized_typed_event() {
    let oversized = SignedEvent::from_signed_bytes(
        SignableEvent::new(
            WorkspaceId::new(),
            Some(ChannelId::new()),
            DeviceId("dev_test".to_owned()),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "x".repeat(EVENT_JSON_MAX_BYTES),
                attachments: Vec::new(),
            },
        ),
        vec![1, 2, 3],
    );

    let error = decode_events(
        vec![chaft_wire::encode_event_envelope(&oversized)],
        Vec::new(),
    )
    .unwrap_err()
    .to_string();

    assert!(error.contains("event JSON is too large"));
}

#[test]
fn endpoint_classifier_rejects_empty_direct_tcp_address() {
    let error = IrohTransport::classify_endpoint("direct+tcp://").unwrap_err();

    assert!(matches!(
        error,
        NetError::Protocol(message)
            if message == "direct TCP endpoint must be host:port with nonzero numeric port"
    ));
}

#[test]
fn endpoint_classifier_rejects_zero_port_direct_tcp_address() {
    let error = IrohTransport::classify_endpoint("direct+tcp://127.0.0.1:0").unwrap_err();

    assert!(matches!(
        error,
        NetError::Protocol(message)
            if message == "direct TCP endpoint must be host:port with nonzero numeric port"
    ));
}

#[test]
fn endpoint_classifier_reports_unsupported_scheme() {
    let error = IrohTransport::classify_endpoint("wss://peer.example.invalid").unwrap_err();

    assert!(matches!(
        error,
        NetError::Protocol(message)
            if message == "unsupported peer endpoint scheme: wss"
    ));
}

#[test]
fn native_iroh_endpoint_without_route_requires_discovery_policy() {
    let endpoint_id = SecretKey::generate().public();
    let endpoint = format!("iroh://{endpoint_id}");

    let error = match parse_native_endpoint(&endpoint, &IrohTransportConfig::default()) {
        Ok(_) => panic!("expected route-less native endpoint to require discovery policy"),
        Err(error) => error,
    };

    assert!(matches!(
        error,
        NetError::Unavailable(message)
            if message == "iroh public discovery endpoints are disabled"
    ));

    let discovery_config = IrohTransportConfig {
        allow_public_discovery: true,
        ..IrohTransportConfig::default()
    };
    let parsed = parse_native_endpoint(&endpoint, &discovery_config).unwrap();

    assert_eq!(parsed.endpoint, endpoint);
}

#[test]
fn mixed_native_iroh_endpoint_keeps_direct_addresses_when_relays_are_disabled() {
    let endpoint_id = SecretKey::generate().public();
    let direct = format!("iroh://{endpoint_id}?addr=127.0.0.1:4222");
    let mixed = format!("{direct}&relay=https://relay.example.com/");
    let relay_only = format!("iroh://{endpoint_id}?relay=https://relay.example.com/");
    let policy = IrohTransportConfig::default();

    assert_eq!(
        parse_native_endpoint(&mixed, &policy).unwrap().endpoint,
        direct
    );
    assert!(matches!(
        parse_native_endpoint(&relay_only, &policy),
        Err(NetError::Unavailable(
            "iroh public relay endpoints are disabled"
        ))
    ));

    let relay_policy = IrohTransportConfig {
        allow_public_relays: true,
        ..policy
    };
    let relay_route = parse_native_endpoint(&mixed, &relay_policy).unwrap();
    assert!(
        relay_route
            .endpoint
            .contains("relay=https://relay.example.com/")
    );
    assert!(relay_route.endpoint.contains("addr=127.0.0.1:4222"));
}

#[test]
fn native_iroh_endpoint_rejects_zero_port_direct_address() {
    let endpoint_id = SecretKey::generate().public();
    let endpoint = format!("iroh://{endpoint_id}?addr=127.0.0.1:0");

    let error = match parse_native_endpoint(&endpoint, &IrohTransportConfig::default()) {
        Ok(_) => panic!("expected zero-port native endpoint to be rejected"),
        Err(error) => error,
    };

    assert!(matches!(
        error,
        NetError::Protocol(message)
            if message == "invalid native iroh direct address: port must be greater than zero"
    ));
}

#[test]
fn native_iroh_endpoint_accepts_reserved_forward_compat_query_params_and_rejects_unknown_keys() {
    let endpoint_id = SecretKey::generate().public();
    let base = format!("iroh://{endpoint_id}");
    let with_reserved_addr =
        format!("{base}?addr=127.0.0.1:7777&v=2&alpn=dev.chaft.sync.v2&x-cap=rbsr");
    let parsed_addr =
        parse_native_endpoint(&with_reserved_addr, &IrohTransportConfig::default()).unwrap();
    assert_eq!(parsed_addr.endpoint, format!("{base}?addr=127.0.0.1:7777"));

    let discovery_only = format!("{base}?v=2");
    assert!(matches!(
        parse_native_endpoint(&discovery_only, &IrohTransportConfig::default()),
        Err(NetError::Unavailable(_))
    ));
    let discovery_config = IrohTransportConfig {
        allow_public_discovery: true,
        ..IrohTransportConfig::default()
    };
    let parsed_discovery = parse_native_endpoint(&discovery_only, &discovery_config).unwrap();
    assert_eq!(parsed_discovery.endpoint, base);

    for bad in [
        format!("{base}?addr=127.0.0.1:7777&foo=bar"),
        format!("{base}?addr=127.0.0.1:7777&v=0"),
        format!("{base}?addr=127.0.0.1:7777&x-a=bad space"),
        format!("{base}?x-1=a&x-2=b&x-3=c&x-4=d&x-5=e&x-6=f&x-7=g&x-8=h&x-9=i"),
    ] {
        assert!(
            matches!(
                parse_native_endpoint(&bad, &discovery_config),
                Err(NetError::Protocol(_))
            ),
            "expected protocol error for {bad}"
        );
    }
}

#[test]
fn iroh_transport_config_from_env_lookup_keeps_public_network_off_by_default() {
    let config = IrohTransportConfig::from_env_lookup(|_| None);

    assert!(!config.allow_public_relays);
    assert!(!config.allow_public_discovery);
    assert!(config.allow_direct_tcp_bridge);
}

#[test]
fn iroh_transport_config_from_env_lookup_honors_explicit_policy_flags() {
    let config = IrohTransportConfig::from_env_lookup(|key| match key {
        CHAFT_IROH_ALLOW_PUBLIC_RELAYS_ENV => Some("yes".to_owned()),
        CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY_ENV => Some("true".to_owned()),
        CHAFT_IROH_DISABLE_DIRECT_TCP_BRIDGE_ENV => Some("1".to_owned()),
        _ => None,
    });

    assert!(config.allow_public_relays);
    assert!(config.allow_public_discovery);
    assert!(!config.allow_direct_tcp_bridge);
}

#[test]
fn iroh_transport_config_from_env_lookup_ignores_oversized_policy_flags() {
    let config = IrohTransportConfig::from_env_lookup(|key| match key {
        CHAFT_IROH_ALLOW_PUBLIC_RELAYS_ENV => {
            Some(format!("{}1", " ".repeat(IROH_POLICY_ENV_FLAG_MAX_BYTES)))
        }
        CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY_ENV => {
            Some("true".repeat(IROH_POLICY_ENV_FLAG_MAX_BYTES))
        }
        CHAFT_IROH_DISABLE_DIRECT_TCP_BRIDGE_ENV => {
            Some("yes".repeat(IROH_POLICY_ENV_FLAG_MAX_BYTES))
        }
        _ => None,
    });

    assert!(!config.allow_public_relays);
    assert!(!config.allow_public_discovery);
    assert!(config.allow_direct_tcp_bridge);
}

#[test]
fn native_fetch_batch_inputs_deduplicate_while_preserving_order() {
    let first = EventId(format!("evt_{}", "1".repeat(64)));
    let second = EventId(format!("evt_{}", "2".repeat(64)));
    let first_blob = b"first native whole blob".to_vec();
    let second_blob = b"second native whole blob".to_vec();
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

#[tokio::test]
async fn native_iroh_transport_reuses_client_endpoint_across_clones() {
    let transport = IrohTransport::default();

    let first = transport.native_client_endpoint().await.unwrap().id();
    let second = transport.native_client_endpoint().await.unwrap().id();
    let clone = transport.clone();
    let cloned = clone.native_client_endpoint().await.unwrap().id();

    assert_eq!(first, second);
    assert_eq!(first, cloned);
}

#[tokio::test]
async fn native_iroh_transport_reuses_connection_for_multiple_streams() {
    let server = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-connection-reuse".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    transport.fetch_inventory(&peer).await.unwrap();
    transport.fetch_inventory(&peer).await.unwrap();

    assert_eq!(
        transport.native_connections.lock().await.connections.len(),
        1
    );
    server.close().await.unwrap();
}

#[tokio::test]
#[ignore = "requires the public Iroh relay and discovery services"]
async fn public_discovery_endpoint_routes_between_independent_peers() {
    let config = IrohTransportConfig {
        allow_public_relays: true,
        allow_public_discovery: true,
        allow_direct_tcp_bridge: true,
    };
    let server = IrohSyncPeer::bind_with_secret_key_bytes(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        config.clone(),
        [42; 32],
    )
    .await
    .unwrap();
    let endpoint = server.endpoint_url();
    assert!(endpoint.starts_with("iroh://"));
    assert!(!endpoint.contains('?'));

    let transport = IrohTransport::new(config);
    let peer = PeerAddress {
        peer_id: PeerId("public-discovery-peer".to_owned()),
        endpoint,
    };
    transport.fetch_inventory(&peer).await.unwrap();

    server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_transport_coalesces_concurrent_first_connection_to_peer() {
    let server_endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer_endpoint = native_endpoint_url(&server_endpoint);
    let accept_endpoint = server_endpoint.clone();
    let server_task = tokio::spawn(async move {
        serve_native_endpoint_with_limits(
            accept_endpoint,
            SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
            1,
            MAX_ACTIVE_IROH_STREAMS_PER_CONNECTION,
        )
        .await
    });
    let peer = PeerAddress {
        peer_id: PeerId("native-concurrent-first-request".to_owned()),
        endpoint: peer_endpoint,
    };
    let transport = IrohTransport::default();

    let (first, second) = tokio::join!(
        transport.fetch_inventory(&peer),
        transport.fetch_inventory(&peer)
    );

    assert_eq!(first.unwrap(), Vec::<EventId>::new());
    assert_eq!(second.unwrap(), Vec::<EventId>::new());
    assert_eq!(
        transport.native_connections.lock().await.connections.len(),
        1
    );

    server_endpoint.close().await;
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn native_iroh_transport_evicts_oldest_cached_connection_at_limit() {
    let first_server = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let second_server = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let third_server = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let config = IrohTransportConfig::default();
    let first = parse_native_endpoint(&first_server.endpoint_url(), &config).unwrap();
    let second = parse_native_endpoint(&second_server.endpoint_url(), &config).unwrap();
    let third = parse_native_endpoint(&third_server.endpoint_url(), &config).unwrap();
    let first_key = first.endpoint.clone();
    let second_key = second.endpoint.clone();
    let third_key = third.endpoint.clone();
    let transport = IrohTransport::default();

    transport
        .native_connection_with_cache_limit(first, 2)
        .await
        .unwrap();
    transport
        .native_connection_with_cache_limit(second, 2)
        .await
        .unwrap();
    transport
        .native_connection_with_cache_limit(third, 2)
        .await
        .unwrap();

    let cache = transport.native_connections.lock().await;
    assert_eq!(cache.connections.len(), 2);
    assert!(!cache.connections.contains_key(&first_key));
    assert!(cache.connections.contains_key(&second_key));
    assert!(cache.connections.contains_key(&third_key));
    drop(cache);
    let gates = transport.native_connection_gates.lock().await;
    assert_eq!(gates.len(), 2);
    assert!(!gates.contains_key(&first_key));
    assert!(gates.contains_key(&second_key));
    assert!(gates.contains_key(&third_key));
    drop(gates);

    first_server.close().await.unwrap();
    second_server.close().await.unwrap();
    third_server.close().await.unwrap();
}

#[tokio::test]
async fn direct_tcp_bridge_carries_chaft_sync_protocol() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let workspace = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Iroh Bridge".to_owned(),
        },
    ));
    let mut channel = SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id,
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel.parents = vec![workspace.event_id.clone()];
    let channel = identity.sign_event(channel);

    let server = DirectPeerServer::bind("127.0.0.1:0", EventStore::open_in_memory().unwrap())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("bootstrap-peer".to_owned()),
        endpoint: format!("direct+tcp://{}", server.local_addr().unwrap()),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });
    let transport = IrohTransport::default();

    transport
        .publish_event(&peer, workspace.clone())
        .await
        .unwrap();
    transport
        .publish_event(&peer, channel.clone())
        .await
        .unwrap();
    let inventory = transport.fetch_inventory(&peer).await.unwrap();
    let fetched = transport
        .fetch_events(&peer, inventory.clone())
        .await
        .unwrap();

    assert_eq!(
        inventory,
        vec![workspace.event_id.clone(), channel.event_id.clone()]
    );
    assert_eq!(fetched, vec![workspace, channel]);

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn direct_tcp_bridge_carries_access_envelope_protocol() {
    let inbox = Arc::new(MemoryAccessInbox::default());
    let blob_dir = tempfile::tempdir().unwrap();
    let server = DirectPeerServer::bind_with_blobs_and_access_envelope_inboxes(
        "127.0.0.1:0",
        EventStore::open_in_memory().unwrap(),
        BlobStore::open(blob_dir.path()).unwrap(),
        inbox.clone(),
        inbox.clone(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("direct-access-envelope-peer".to_owned()),
        endpoint: format!("direct+tcp://{}", server.local_addr().unwrap()),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    assert_access_envelope_transport_round_trip(&IrohTransport::default(), &peer, &inbox).await;

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn native_iroh_carries_access_envelope_protocol() {
    let inbox = Arc::new(MemoryAccessInbox::default());
    let server = IrohSyncPeer::bind(
        SyncPeerStore::with_access_envelope_inboxes(
            EventStore::open_in_memory().unwrap(),
            inbox.clone(),
            inbox.clone(),
        ),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-access-envelope-peer".to_owned()),
        endpoint: server.endpoint_url(),
    };

    assert_access_envelope_transport_round_trip(&IrohTransport::default(), &peer, &inbox).await;

    server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_server_rejects_zero_connection_limit() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let error = serve_native_endpoint_with_connection_limit(
        endpoint,
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        0,
    )
    .await
    .unwrap_err();

    assert!(matches!(
        error,
        NetError::Protocol(message)
            if message == "native Iroh connection limit must be greater than zero"
    ));
}

#[tokio::test]
async fn native_iroh_server_rejects_zero_stream_limit() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let error = serve_native_endpoint_with_limits(
        endpoint,
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        1,
        0,
    )
    .await
    .unwrap_err();

    assert!(matches!(
        error,
        NetError::Protocol(message)
            if message == "native Iroh stream limit must be greater than zero"
    ));
}

#[tokio::test]
async fn native_iroh_server_limits_active_streams_per_connection() {
    let server_endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer_endpoint = native_endpoint_url(&server_endpoint);
    let accept_endpoint = server_endpoint.clone();
    let server_task = tokio::spawn(async move {
        serve_native_endpoint_with_limits(
            accept_endpoint,
            SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
            1,
            1,
        )
        .await
    });
    let parsed = parse_native_endpoint(&peer_endpoint, &IrohTransportConfig::default()).unwrap();
    let client_endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let connection = client_endpoint
        .connect(parsed.addr, CHAFT_SYNC_ALPN)
        .await
        .unwrap();
    let (send, recv) = connection.open_bi().await.unwrap();
    let mut stalled_stream = IrohBiStream::new(send, recv);
    stalled_stream.write_all(&[0]).await.unwrap();
    stalled_stream.flush().await.unwrap();

    let (send, recv) = connection.open_bi().await.unwrap();
    let mut queued_stream = IrohBiStream::new(send, recv);
    let mut queued_request = Box::pin(request_sync_stream(
        &mut queued_stream,
        inventory_request(None, None, None),
    ));

    assert!(
        timeout(Duration::from_millis(100), &mut queued_request)
            .await
            .is_err()
    );

    stalled_stream.shutdown().await.unwrap();
    let response = timeout(Duration::from_secs(2), &mut queued_request)
        .await
        .unwrap()
        .unwrap();

    assert!(response.error.is_none());
    assert!(response.event_ids.is_empty());

    connection.close(0u8.into(), b"done");
    client_endpoint.close().await;
    server_endpoint.close().await;
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn public_relay_endpoint_is_rejected_by_default() {
    let transport = IrohTransport::default();
    let peer = PeerAddress {
        peer_id: PeerId("relay-peer".to_owned()),
        endpoint: "iroh+relay://relay.example.invalid/dev_test".to_owned(),
    };
    let error = transport.fetch_inventory(&peer).await.unwrap_err();

    assert!(matches!(error, NetError::Unavailable(message) if message.contains("disabled")));
}

#[tokio::test]
async fn allowed_public_relay_still_requires_native_backend() {
    let transport = IrohTransport::new(IrohTransportConfig {
        allow_public_relays: true,
        ..IrohTransportConfig::default()
    });
    let peer = PeerAddress {
        peer_id: PeerId("relay-peer".to_owned()),
        endpoint: "iroh+relay://relay.example.invalid/dev_test".to_owned(),
    };
    let error = transport.fetch_inventory(&peer).await.unwrap_err();

    assert!(matches!(
        error,
        NetError::Unavailable("native iroh relay backend is not linked yet")
    ));
}

#[tokio::test]
async fn native_iroh_endpoint_carries_chaft_sync_protocol() {
    let identity = DeviceIdentity::generate();
    let workspace_id = WorkspaceId::new();
    let channel_id = ChannelId::new();
    let workspace = identity.sign_event(SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Native Iroh".to_owned(),
        },
    ));
    let mut channel = SignableEvent::new(
        workspace_id,
        None,
        identity.device_id().clone(),
        EventBody::ChannelCreated {
            channel_id,
            name: "general".to_owned(),
            is_private: false,
        },
    );
    channel.parents = vec![workspace.event_id.clone()];
    let channel = identity.sign_event(channel);
    let server = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-peer".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    transport
        .publish_event(&peer, workspace.clone())
        .await
        .unwrap();
    transport
        .publish_event(&peer, channel.clone())
        .await
        .unwrap();
    let inventory = transport.fetch_inventory(&peer).await.unwrap();
    let fetched = transport
        .fetch_events(&peer, inventory.clone())
        .await
        .unwrap();

    assert_eq!(
        inventory,
        vec![workspace.event_id.clone(), channel.event_id.clone()]
    );
    assert_eq!(fetched, vec![workspace, channel]);

    server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_fetch_events_deduplicates_duplicate_selectors() {
    let identity = DeviceIdentity::generate();
    let workspace = identity.sign_event(SignableEvent::new(
        WorkspaceId::new(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Native Duplicate Fetch".to_owned(),
        },
    ));
    let store = EventStore::open_in_memory().unwrap();
    store.append_event(&workspace).unwrap();
    let server = IrohSyncPeer::bind(SyncPeerStore::new(store), IrohTransportConfig::default())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-event-dedupe".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let fetched = transport
        .fetch_events(
            &peer,
            vec![workspace.event_id.clone(), workspace.event_id.clone()],
        )
        .await
        .unwrap();

    assert_eq!(fetched, vec![workspace]);
    server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_fetch_events_rejects_non_canonical_event_id_before_stream() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-non-canonical-event-id".to_owned()),
        endpoint: native_endpoint_url(&endpoint),
    };
    let transport = IrohTransport::default();

    let error = transport
        .fetch_events(&peer, vec![EventId("evt_NOT_CANONICAL".to_owned())])
        .await
        .unwrap_err()
        .to_string();

    endpoint.close().await;
    assert!(error.contains("peer requested non-canonical event id"));
    assert!(!error.contains("open bidirectional stream"));
}

#[tokio::test]
async fn native_iroh_fetch_workspace_inventory_rejects_blank_workspace_id_before_stream() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-blank-workspace-inventory".to_owned()),
        endpoint: native_endpoint_url(&endpoint),
    };
    let transport = IrohTransport::default();

    let error = transport
        .fetch_workspace_inventory(&peer, &WorkspaceId(" ".to_owned()))
        .await
        .unwrap_err()
        .to_string();

    endpoint.close().await;
    assert!(error.contains("inventory workspace ID is blank"));
    assert!(!error.contains("open bidirectional stream"));
}

#[tokio::test]
async fn native_iroh_fetch_workspace_inventory_rejects_oversized_workspace_id_before_stream() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-oversized-workspace-inventory".to_owned()),
        endpoint: native_endpoint_url(&endpoint),
    };
    let transport = IrohTransport::default();

    let error = transport
        .fetch_workspace_inventory(&peer, &WorkspaceId("w".repeat(WORKSPACE_ID_MAX_BYTES + 1)))
        .await
        .unwrap_err()
        .to_string();

    endpoint.close().await;
    assert!(error.contains("workspace ID is too large"));
    assert!(!error.contains("open bidirectional stream"));
}

#[tokio::test]
async fn native_iroh_fetch_blobs_deduplicates_duplicate_selectors() {
    let tempdir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(tempdir.path()).unwrap();
    let bytes = b"native duplicate blob fetch".to_vec();
    let hash = blob_store.put_bytes(&bytes).unwrap().hash;
    let server = IrohSyncPeer::bind(
        SyncPeerStore::with_blobs(EventStore::open_in_memory().unwrap(), blob_store),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-blob-dedupe".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let fetched = transport
        .fetch_blobs(&peer, vec![hash.clone(), hash.clone()])
        .await
        .unwrap();

    assert_eq!(fetched.len(), 1);
    assert_eq!(fetched.get(&hash), Some(&bytes));
    server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_fetch_blobs_rejects_non_canonical_hash_before_stream() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-non-canonical-blob-hash".to_owned()),
        endpoint: native_endpoint_url(&endpoint),
    };
    let transport = IrohTransport::default();

    let error = transport
        .fetch_blobs(&peer, vec!["A".repeat(64)])
        .await
        .unwrap_err()
        .to_string();

    endpoint.close().await;
    assert!(error.contains("peer requested non-canonical blob hash"));
    assert!(!error.contains("open bidirectional stream"));
}

#[tokio::test]
async fn native_iroh_fetch_blob_availability_rejects_non_canonical_hash_before_stream() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-non-canonical-availability-hash".to_owned()),
        endpoint: native_endpoint_url(&endpoint),
    };
    let transport = IrohTransport::default();

    let error = transport
        .fetch_blob_availabilities(&peer, vec!["A".repeat(64)])
        .await
        .unwrap_err()
        .to_string();

    endpoint.close().await;
    assert!(error.contains("peer requested non-canonical blob hash"));
    assert!(!error.contains("open bidirectional stream"));
}

#[tokio::test]
async fn native_iroh_fetches_chunked_blob_from_manifest_and_chunks() {
    let tempdir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(tempdir.path()).unwrap();
    let bytes = b"native iroh chunked blob payload".repeat(4096);
    let descriptor = blob_store.put_bytes_chunked(&bytes, 1024).unwrap();
    let server = IrohSyncPeer::bind(
        SyncPeerStore::with_blobs(EventStore::open_in_memory().unwrap(), blob_store),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-blob-peer".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let fetched = transport
        .fetch_blob_chunked(&peer, &descriptor.hash)
        .await
        .unwrap();

    let fetched = fetched.unwrap();
    assert_eq!(fetched.len(), bytes.len());
    assert_eq!(blob_hash(&fetched), descriptor.hash);
    assert_eq!(fetched, bytes);

    server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_fetches_chunked_blob_in_bounded_hash_batches() {
    let tempdir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(tempdir.path()).unwrap();
    let bytes = (0..=MAX_FETCH_BLOB_HASHES_PER_REQUEST)
        .map(|index| index as u8)
        .collect::<Vec<_>>();
    let descriptor = blob_store.put_bytes_chunked(&bytes, 1).unwrap();
    assert!(descriptor.chunk_hashes.len() > MAX_FETCH_BLOB_HASHES_PER_REQUEST);
    let server = IrohSyncPeer::bind(
        SyncPeerStore::with_blobs(EventStore::open_in_memory().unwrap(), blob_store),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-batched-chunk-fetch".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let fetched = transport
        .fetch_blob_chunked(&peer, &descriptor.hash)
        .await
        .unwrap();

    assert_eq!(fetched, Some(bytes));
    server.close().await.unwrap();
}

#[tokio::test]
async fn native_iroh_fetch_blobs_splits_after_bounded_oversized_response_error() {
    let first = b"first native bounded blob".to_vec();
    let second = b"second native bounded blob".to_vec();
    let first_hash = blob_hash(&first);
    let second_hash = blob_hash(&second);
    let blob_by_hash = HashMap::from([
        (first_hash.clone(), first.clone()),
        (second_hash.clone(), second.clone()),
    ]);
    let request_sizes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let server_request_sizes = Arc::clone(&request_sizes);
    let server_endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer_endpoint = native_endpoint_url(&server_endpoint);
    let accept_endpoint = server_endpoint.clone();
    let (done_tx, done_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move {
        let incoming = accept_endpoint.accept().await.unwrap();
        let mut accepting = incoming.accept().unwrap();
        let alpn = accepting.alpn().await.unwrap();
        assert_eq!(alpn, CHAFT_SYNC_ALPN);
        let connection = accepting.await.unwrap();

        for _ in 0..3 {
            let (send, recv) = connection.accept_bi().await.unwrap();
            let mut stream = IrohBiStream::new(send, recv);
            let request = read_native_test_request(&mut stream).await;
            assert_eq!(request.kind, WireSyncRequestKind::FetchBlobs as i32);
            server_request_sizes
                .lock()
                .unwrap()
                .push(request.blob_hashes.len());

            let response = if request.blob_hashes.len() > 1 {
                WireSyncResponse {
                    event_ids: Vec::new(),
                    events: Vec::new(),
                    error: Some(format!(
                        "fetch-blobs response frame length {} exceeds max {}",
                        MAX_FRAME_LEN + 1,
                        MAX_FRAME_LEN
                    )),
                    blobs: Vec::new(),
                    blob_descriptors: Vec::new(),
                    blob_availability: Vec::new(),
                    event_envelopes: Vec::new(),
                    inventory_total_count: None,
                    inventory_next_cursor: None,
                    rbsr_results: Vec::new(),
                    peer_capabilities: None,
                }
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
            write_native_test_response(&mut stream, response).await;
        }
        let _ = done_rx.await;
    });
    let peer = PeerAddress {
        peer_id: PeerId("native-split-bounded-blob-fetch".to_owned()),
        endpoint: peer_endpoint,
    };
    let transport = IrohTransport::default();

    let fetched = transport
        .fetch_blobs(&peer, vec![first_hash.clone(), second_hash.clone()])
        .await
        .unwrap();

    let _ = done_tx.send(());
    server_task.await.unwrap();
    server_endpoint.close().await;
    assert_eq!(fetched.get(&first_hash), Some(&first));
    assert_eq!(fetched.get(&second_hash), Some(&second));
    assert_eq!(*request_sizes.lock().unwrap(), vec![2, 1, 1]);
}

#[tokio::test]
async fn native_iroh_rejects_chunked_fetch_when_manifest_lies_about_chunk_lengths() {
    let tempdir = tempfile::tempdir().unwrap();
    let blob_store = BlobStore::open(tempdir.path()).unwrap();
    let chunks = [b"abc".as_slice(), b"def".as_slice()];
    let descriptor = BlobDescriptor {
        hash: blob_hash(b"abcdef"),
        byte_len: 1000,
        chunk_size: 500,
        chunk_hashes: chunks.iter().map(|chunk| blob_hash(chunk)).collect(),
    };
    blob_store.put_manifest(&descriptor).unwrap();
    for (chunk_hash, chunk) in descriptor.chunk_hashes.iter().zip(chunks) {
        blob_store.put_chunk_with_hash(chunk_hash, chunk).unwrap();
    }
    let server = IrohSyncPeer::bind(
        SyncPeerStore::with_blobs(EventStore::open_in_memory().unwrap(), blob_store),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-lying-manifest".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let error = transport
        .fetch_blob_chunked(&peer, &descriptor.hash)
        .await
        .unwrap_err();

    assert!(error.to_string().contains("invalid blob descriptor"));
    server.close().await.unwrap();
}

#[test]
fn native_chunk_upload_preflight_rejects_oversized_chunk_frame() {
    let bytes = vec![7; MAX_FRAME_LEN];
    let descriptor = describe_blob(&bytes, MAX_FRAME_LEN);

    let error = validate_native_chunk_upload_single_frame_lengths(&descriptor, &bytes)
        .unwrap_err()
        .to_string();

    assert!(error.contains("chunk upload frame length"));
    assert!(error.contains("exceeds max"));
}

#[tokio::test]
async fn native_iroh_put_blob_chunked_rejects_invalid_descriptor_before_stream() {
    let endpoint = bind_native_endpoint(&IrohTransportConfig::default())
        .await
        .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-invalid-chunk-descriptor-preflight".to_owned()),
        endpoint: native_endpoint_url(&endpoint),
    };
    let transport = IrohTransport::default();

    let error = transport
        .put_blob_chunked(
            &peer,
            b"small native chunk upload".to_vec(),
            BLOB_CHUNK_FILE_MAX_BYTES + 1,
        )
        .await
        .unwrap_err()
        .to_string();

    endpoint.close().await;
    assert!(error.contains("invalid blob descriptor"));
    assert!(!error.contains("open bidirectional stream"));
}

#[tokio::test]
async fn native_iroh_put_blob_chunked_uploads_repeated_chunk_hash_once() {
    let bytes = b"abcabc".to_vec();
    let descriptor = describe_blob(&bytes, 3);
    assert_eq!(descriptor.chunk_hashes.len(), 2);
    assert_eq!(descriptor.chunk_hashes[0], descriptor.chunk_hashes[1]);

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
            write_native_test_response(&mut stream, response).await;
        }
        let _ = done_rx.await;
    });
    let peer = PeerAddress {
        peer_id: PeerId("native-dedupe-repeated-chunk-upload".to_owned()),
        endpoint: peer_endpoint,
    };
    let transport = IrohTransport::default();

    let uploaded = transport.put_blob_chunked(&peer, bytes, 3).await.unwrap();

    let _ = done_tx.send(());
    server_task.await.unwrap();
    server_endpoint.close().await;
    assert_eq!(uploaded, descriptor);
}
