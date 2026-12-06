use super::*;

const VALID_IROH_ENDPOINT_ID: &str =
    "ae58ff8833241ac82d6ff7611046ed67b5072d142c588d0063e942d9a75502b6";

#[test]
fn event_id_is_stable_for_same_signable_event_and_signature() {
    let event = SignableEvent {
        schema_version: 1,
        workspace_id: WorkspaceId("wrk_test".to_owned()),
        channel_id: Some(ChannelId("chn_test".to_owned())),
        author_device_id: DeviceId("dev_test".to_owned()),
        timestamp: HybridTimestamp {
            physical_ms: 10,
            logical: 1,
        },
        parents: vec![EventId("evt_parent".to_owned())],
        author_seq: None,
        author_prev_event_id: None,
        body: EventBody::MessageCreated {
            message_id: MessageId("msg_test".to_owned()),
            markdown: "hello".to_owned(),
            attachments: Vec::new(),
        },
    };

    let first = SignedEvent::from_signed_bytes(event.clone(), vec![1, 2, 3]);
    let second = SignedEvent::from_signed_bytes(event, vec![1, 2, 3]);

    assert_eq!(first.event_id, second.event_id);
}

#[test]
fn capability_invite_json_keeps_legacy_presence_while_defaulting_effective_limit() {
    assert_eq!(WORKSPACE_INVITE_MAX_CLAIMS, 100);
    assert_eq!(default_workspace_invite_max_claims(), 1);

    let legacy = serde_json::json!({
        "kind": "workspace_invite_capability_created",
        "invite_id": "inv_legacy",
        "display_name": "Team",
        "role": "member",
        "expires_at": "2026-07-14T12:00:00Z",
        "capability_public_key": "capability-key",
        "sync_expectation": "manual"
    });
    let zero = serde_json::json!({
        "kind": "workspace_invite_capability_created",
        "invite_id": "inv_zero",
        "display_name": "Team",
        "role": "member",
        "expires_at": "2026-07-14T12:00:00Z",
        "capability_public_key": "capability-key",
        "sync_expectation": "manual",
        "max_claims": 0
    });

    let legacy: EventBody = serde_json::from_value(legacy).unwrap();
    let zero: EventBody = serde_json::from_value(zero).unwrap();

    assert!(matches!(
        legacy,
        EventBody::WorkspaceInviteCapabilityCreated {
            max_claims: None,
            ..
        }
    ));
    assert!(matches!(
        zero,
        EventBody::WorkspaceInviteCapabilityCreated {
            max_claims: Some(0),
            ..
        }
    ));
    assert_eq!(effective_workspace_invite_max_claims(None), 1);
    assert_eq!(effective_workspace_invite_max_claims(Some(0)), 1);
}

#[test]
fn capability_invite_json_preserves_explicit_max_claims() {
    let body: EventBody = serde_json::from_value(serde_json::json!({
        "kind": "workspace_invite_capability_created",
        "invite_id": "inv_group",
        "display_name": "Team",
        "role": "member",
        "expires_at": "2026-07-14T12:00:00Z",
        "capability_public_key": "capability-key",
        "sync_expectation": "manual",
        "max_claims": 3
    }))
    .unwrap();

    assert!(matches!(
        body,
        EventBody::WorkspaceInviteCapabilityCreated {
            max_claims: Some(3),
            ..
        }
    ));
}

#[test]
fn legacy_capability_invite_signing_json_round_trips_without_adding_max_claims() {
    let legacy = br#"{"schema_version":1,"workspace_id":"wrk_legacy","channel_id":null,"author_device_id":"dev_owner","timestamp":{"physical_ms":10,"logical":0},"parents":[],"body":{"kind":"workspace_invite_capability_created","invite_id":"inv_legacy","display_name":"Team","role":"member","expires_at":"2026-07-14T12:00:00Z","capability_public_key":"capability-key","sync_expectation":"manual"}}"#;

    let event: SignableEvent = serde_json::from_slice(legacy).unwrap();
    let reserialized = serde_json::to_vec(&event).unwrap();

    assert_eq!(reserialized, legacy);
}

#[test]
fn legacy_profile_signing_json_round_trips_without_adding_avatar_id() {
    let legacy_device = br#"{"schema_version":1,"workspace_id":"wrk_legacy","channel_id":null,"author_device_id":"dev_owner","timestamp":{"physical_ms":10,"logical":0},"parents":[],"body":{"kind":"device_profile_updated","display_name":"Mina"}}"#;
    let legacy_person = br#"{"schema_version":1,"workspace_id":"wrk_legacy","channel_id":null,"author_device_id":"dev_owner","timestamp":{"physical_ms":10,"logical":0},"parents":[],"body":{"kind":"person_profile_updated","person_id":"person_mina","display_name":"Mina"}}"#;

    for legacy in [legacy_device.as_slice(), legacy_person.as_slice()] {
        let event: SignableEvent = serde_json::from_slice(legacy).unwrap();
        assert_eq!(serde_json::to_vec(&event).unwrap(), legacy);
        match event.body {
            EventBody::DeviceProfileUpdated { avatar_id, .. }
            | EventBody::PersonProfileUpdated { avatar_id, .. } => {
                assert!(avatar_id.is_empty());
            }
            other => panic!("unexpected profile body: {other:?}"),
        }
    }
}

#[test]
fn profile_signing_json_preserves_explicit_avatar_id() {
    let avatar_id = relay_avatar_id(7, 4, 9).unwrap();
    let body = EventBody::PersonProfileUpdated {
        person_id: PersonId("person_mina".to_owned()),
        display_name: "Mina".to_owned(),
        avatar_id: avatar_id.clone(),
    };

    let json = serde_json::to_value(&body).unwrap();

    assert_eq!(json["avatar_id"], avatar_id);
    assert_eq!(serde_json::from_value::<EventBody>(json).unwrap(), body);
}

#[test]
fn avatar_ids_are_bounded_and_relay_v1_ids_are_canonical() {
    assert_eq!(
        relay_avatar_id(7, 4, 9).as_deref(),
        Some("relay-v1:g07:p04:c09")
    );
    assert_eq!(relay_avatar_id(RELAY_AVATAR_GROUP_COUNT, 0, 0), None);
    assert_eq!(relay_avatar_id(0, RELAY_AVATAR_PATTERN_COUNT, 0), None);
    assert_eq!(relay_avatar_id(0, 0, RELAY_AVATAR_COLOR_COUNT), None);

    for valid in [
        "",
        "relay-v1:g00:p00:c00",
        "relay-v1:g15:p07:c11",
        "future-v2:shape_9:color-blue",
    ] {
        assert!(
            validate_avatar_id_str(valid).is_ok(),
            "{valid:?} should be valid"
        );
    }

    for invalid in [
        "relay-v1:g16:p00:c00",
        "relay-v1:g00:p08:c00",
        "relay-v1:g00:p00:c12",
        "relay-v1:g1:p04:c09",
        "Relay-v1:g07:p04:c09",
        "future/v2",
        "future avatar",
    ] {
        assert!(
            validate_avatar_id_str(invalid).is_err(),
            "{invalid:?} should be invalid"
        );
    }

    assert_eq!(
        validate_avatar_id_str(&"a".repeat(AVATAR_ID_MAX_BYTES + 1)),
        Err(AvatarIdValidationError::TooLarge {
            actual_bytes: AVATAR_ID_MAX_BYTES + 1,
            max_bytes: AVATAR_ID_MAX_BYTES,
        })
    );
}

#[test]
fn legacy_snapshot_message_json_round_trips_without_adding_author() {
    let legacy = br#"{"message_id":"msg_legacy","channel_id":"chn_legacy"}"#;

    let message: TrustSnapshotMessage = serde_json::from_slice(legacy).unwrap();

    assert_eq!(message.author_device_id, None);
    assert_eq!(serde_json::to_vec(&message).unwrap(), legacy);
}

#[test]
fn generated_ids_fit_declared_identifier_budgets() {
    assert!(WorkspaceId::new().0.len() <= WORKSPACE_ID_MAX_BYTES);
    assert!(ChannelId::new().0.len() <= CHANNEL_ID_MAX_BYTES);
    assert!(MessageId::new().0.len() <= MESSAGE_ID_MAX_BYTES);
    assert!(DeviceKeyPackageId::new().0.len() <= DEVICE_KEY_PACKAGE_ID_MAX_BYTES);
    assert!(DeviceId::from_public_key_bytes(b"public key").0.len() <= DEVICE_ID_MAX_BYTES);
    assert!(PersonId::new().0.len() <= PERSON_ID_MAX_BYTES);

    let signed = SignedEvent::from_signed_bytes(
        SignableEvent {
            schema_version: 1,
            workspace_id: WorkspaceId::new(),
            channel_id: Some(ChannelId::new()),
            author_device_id: DeviceId::from_public_key_bytes(b"author"),
            timestamp: HybridTimestamp {
                physical_ms: 10,
                logical: 1,
            },
            parents: Vec::new(),
            author_seq: None,
            author_prev_event_id: None,
            body: EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "hello".to_owned(),
                attachments: Vec::new(),
            },
        },
        vec![1, 2, 3],
    );
    assert_eq!(signed.event_id.0.len(), EVENT_ID_MAX_BYTES);
}

#[test]
fn canonical_event_id_validation_matches_wire_format() {
    let canonical = format!("{}{}", EVENT_ID_PREFIX, "a".repeat(EVENT_ID_HASH_HEX_BYTES));
    assert!(is_canonical_event_id_str(&canonical));
    assert!(validate_event_id_str(&canonical).is_ok());

    let signed = SignedEvent::from_signed_bytes(
        SignableEvent {
            schema_version: 1,
            workspace_id: WorkspaceId::new(),
            channel_id: Some(ChannelId::new()),
            author_device_id: DeviceId::from_public_key_bytes(b"author"),
            timestamp: HybridTimestamp {
                physical_ms: 10,
                logical: 1,
            },
            parents: Vec::new(),
            author_seq: None,
            author_prev_event_id: None,
            body: EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "hello".to_owned(),
                attachments: Vec::new(),
            },
        },
        vec![1, 2, 3],
    );
    assert!(is_canonical_event_id_str(&signed.event_id.0));

    assert!(!is_canonical_event_id_str(&format!(
        "{}{}",
        EVENT_ID_PREFIX,
        "A".repeat(EVENT_ID_HASH_HEX_BYTES)
    )));
    assert!(!is_canonical_event_id_str(&format!(
        "{}{}",
        EVENT_ID_PREFIX,
        "g".repeat(EVENT_ID_HASH_HEX_BYTES)
    )));
    assert!(!is_canonical_event_id_str(&format!(
        "ev_{}",
        "a".repeat(EVENT_ID_HASH_HEX_BYTES)
    )));
    assert!(!is_canonical_event_id_str(&format!(
        "{}{}",
        EVENT_ID_PREFIX,
        "a".repeat(EVENT_ID_HASH_HEX_BYTES - 1)
    )));
    assert!(!is_canonical_event_id_str(&format!(
        "{}{}",
        EVENT_ID_PREFIX,
        "a".repeat(EVENT_ID_HASH_HEX_BYTES + 1)
    )));
}

#[test]
fn peer_endpoint_hint_policy_accepts_default_p2p_routes_only() {
    assert_eq!(
        supported_peer_endpoint_hint_route(" direct+tcp://127.0.0.1:7777 "),
        Some(SupportedPeerEndpointHintRoute::DirectTcp)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route("tcp://127.0.0.1:7777"),
        Some(SupportedPeerEndpointHintRoute::DirectTcp)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route("127.0.0.1:7777"),
        Some(SupportedPeerEndpointHintRoute::DirectTcp)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route("localhost:7777"),
        Some(SupportedPeerEndpointHintRoute::DirectTcp)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route("[::1]:7777"),
        Some(SupportedPeerEndpointHintRoute::DirectTcp)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route(&format!(
            "iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777"
        )),
        Some(SupportedPeerEndpointHintRoute::NativeIrohDirect)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route(&format!(
            "iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777&addr=127.0.0.1:8888"
        )),
        Some(SupportedPeerEndpointHintRoute::NativeIrohDirect)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route(&format!(
            "iroh://{VALID_IROH_ENDPOINT_ID}?relay=https://relay.example.invalid&addr=127.0.0.1:7777"
        )),
        Some(SupportedPeerEndpointHintRoute::NativeIrohRelay)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route(&format!("iroh://{VALID_IROH_ENDPOINT_ID}")),
        Some(SupportedPeerEndpointHintRoute::NativeIrohDiscovery)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route(&format!(
            "iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777&v=2&alpn=dev.chaft.sync.v2&x-cap=rbsr"
        )),
        Some(SupportedPeerEndpointHintRoute::NativeIrohDirect)
    );
    assert_eq!(
        supported_peer_endpoint_hint_route(&format!("iroh://{VALID_IROH_ENDPOINT_ID}?v=2")),
        Some(SupportedPeerEndpointHintRoute::NativeIrohDiscovery)
    );

    let rejected_endpoints = vec![
        "".to_owned(),
        "direct+tcp://".to_owned(),
        "tcp:// ".to_owned(),
        "not-a-socket".to_owned(),
        "direct+tcp://127.0.0.1".to_owned(),
        "direct+tcp://127.0.0.1:0".to_owned(),
        "direct+tcp://127.0.0.1:70000".to_owned(),
        "direct+tcp://127.0.0.1:http".to_owned(),
        "direct+tcp://host name:7777".to_owned(),
        "direct+tcp://bad/path:7777".to_owned(),
        "direct+tcp://user@host:7777".to_owned(),
        "direct+tcp://[not-ip]:7777".to_owned(),
        "::1:7777".to_owned(),
        "wss://central.example.invalid/sync".to_owned(),
        "https://central.example.invalid/sync".to_owned(),
        "relay://relay.example.invalid/dev".to_owned(),
        "iroh+relay://relay.example.invalid/dev".to_owned(),
        "discovery://workspace".to_owned(),
        "iroh+discovery://workspace".to_owned(),
        "iroh://node".to_owned(),
        "iroh://node?addr=127.0.0.1:7777".to_owned(),
        "iroh://AE58FF8833241AC82D6FF7611046ED67B5072D142C588D0063E942D9A75502B6?addr=127.0.0.1:7777".to_owned(),
        format!("iroh:// {VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID} ?addr=127.0.0.1:7777"),
        "iroh://node?relay=https://relay.example.invalid&addr=127.0.0.1:7777".to_owned(),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?relay=http://relay.example.invalid"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?relay=https://"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=localhost:7777"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:0"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777&foo=bar"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777&v=0"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?v=01"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?alpn=BAD"),
        format!("iroh://{VALID_IROH_ENDPOINT_ID}?x-a=bad space"),
        format!(
            "iroh://{VALID_IROH_ENDPOINT_ID}?x-1=a&x-2=b&x-3=c&x-4=d&x-5=e&x-6=f&x-7=g&x-8=h&x-9=i"
        ),
        "iroh://?addr=127.0.0.1:7777".to_owned(),
        "unsupported://peer".to_owned(),
    ];
    for endpoint in rejected_endpoints {
        assert!(
            !peer_endpoint_hint_is_supported(&endpoint),
            "endpoint should be rejected: {endpoint}"
        );
    }
}

#[test]
fn direct_tcp_listen_address_policy_allows_ephemeral_binds_only_as_bare_addresses() {
    for address in ["127.0.0.1:0", "127.0.0.1:7777", "localhost:0", "[::1]:0"] {
        assert!(
            direct_tcp_peer_listen_address_is_valid(address),
            "listen address should be accepted: {address}"
        );
    }

    for address in [
        "",
        "direct+tcp://127.0.0.1:0",
        "tcp://127.0.0.1:0",
        "https://central.example.invalid/sync",
        "relay://relay.example.invalid/device",
        "discovery://workspace",
        "127.0.0.1",
        "127.0.0.1:not-a-port",
        "127.0.0.1:70000",
        "::1:0",
    ] {
        assert!(
            !direct_tcp_peer_listen_address_is_valid(address),
            "listen address should be rejected: {address}"
        );
    }
}

#[test]
fn peer_endpoint_hint_transport_must_match_route() {
    assert!(peer_endpoint_hint_transport_is_consistent(
        "direct+tcp://127.0.0.1:7777",
        "direct-tcp"
    ));
    assert!(peer_endpoint_hint_transport_is_consistent(
        "127.0.0.1:7777",
        "direct-tcp"
    ));
    assert!(peer_endpoint_hint_transport_is_consistent(
        &format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777"),
        "iroh"
    ));
    assert!(peer_endpoint_hint_transport_is_consistent(
        &format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777"),
        "iroh-direct"
    ));
    assert!(peer_endpoint_hint_transport_is_consistent(
        &format!("iroh://{VALID_IROH_ENDPOINT_ID}?relay=https://relay.example.invalid"),
        "iroh-relay"
    ));
    assert!(peer_endpoint_hint_transport_is_consistent(
        &format!("iroh://{VALID_IROH_ENDPOINT_ID}"),
        "iroh-discovery"
    ));

    let mismatched_transports = vec![
        ("direct+tcp://127.0.0.1:7777".to_owned(), "iroh"),
        ("direct+tcp://127.0.0.1:7777".to_owned(), "custom"),
        (
            format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777"),
            "direct-tcp",
        ),
        (
            format!("iroh://{VALID_IROH_ENDPOINT_ID}?addr=127.0.0.1:7777"),
            "iroh-discovery",
        ),
        ("wss://central.example.invalid/sync".to_owned(), "wss"),
    ];
    for (endpoint, transport) in mismatched_transports {
        assert!(
            !peer_endpoint_hint_transport_is_consistent(&endpoint, transport),
            "{endpoint} with {transport} should be rejected"
        );
    }
}

#[test]
fn replica_storage_class_wire_values_are_stable() {
    for value in ReplicaStorageClass::supported_wire_values() {
        let storage_class = ReplicaStorageClass::from_wire(value).unwrap();
        assert_eq!(storage_class.as_str(), *value);
    }
    assert_eq!(ReplicaStorageClass::from_wire("full-history"), None);
    assert_eq!(ReplicaStorageClass::from_wire("unknown"), None);
}

#[test]
fn peer_endpoint_events_decode_without_replica_capability_fields() {
    let body = serde_json::from_value::<EventBody>(serde_json::json!({
        "kind": "peer_endpoint_published",
        "endpoint_id": "desktop",
        "endpoint": "direct+tcp://127.0.0.1:7777",
        "transport": "direct-tcp",
        "is_backup_peer": true,
        "expires_at_ms": null
    }))
    .unwrap();

    match body {
        EventBody::PeerEndpointPublished {
            replica_storage_class,
            replica_retention_hint,
            ..
        } => {
            assert_eq!(replica_storage_class, None);
            assert_eq!(replica_retention_hint, None);
        }
        other => panic!("unexpected event body: {other:?}"),
    }
}

#[test]
fn identifier_validation_rejects_oversized_values() {
    let oversized = "x".repeat(WORKSPACE_ID_MAX_BYTES + 1);
    assert_eq!(
        validate_workspace_id_str(&oversized),
        Err(IdValidationError {
            field: "workspace ID",
            actual_bytes: WORKSPACE_ID_MAX_BYTES + 1,
            max_bytes: WORKSPACE_ID_MAX_BYTES,
        })
    );

    let oversized_event_id = "x".repeat(EVENT_ID_MAX_BYTES + 1);
    assert_eq!(
        validate_event_id_str(&oversized_event_id),
        Err(IdValidationError {
            field: "event ID",
            actual_bytes: EVENT_ID_MAX_BYTES + 1,
            max_bytes: EVENT_ID_MAX_BYTES,
        })
    );

    let oversized_person_id = "x".repeat(PERSON_ID_MAX_BYTES + 1);
    assert_eq!(
        validate_person_id_str(&oversized_person_id),
        Err(IdValidationError {
            field: "person ID",
            actual_bytes: PERSON_ID_MAX_BYTES + 1,
            max_bytes: PERSON_ID_MAX_BYTES,
        })
    );
}

#[test]
fn v1_signing_bytes_and_event_id_remain_exact_while_v2_is_domain_separated_and_canonical() {
    let mut v1 = SignableEvent::new(
        WorkspaceId("wrk_vec".to_owned()),
        Some(ChannelId("chn_vec".to_owned())),
        DeviceId("dev_vec".to_owned()),
        EventBody::MessageCreated {
            message_id: MessageId("msg_vec".to_owned()),
            markdown: "hello".to_owned(),
            attachments: Vec::new(),
        },
    );
    v1.timestamp = HybridTimestamp {
        physical_ms: 1700000000000,
        logical: 0,
    };

    let expected_v1_bytes = br#"{"schema_version":1,"workspace_id":"wrk_vec","channel_id":"chn_vec","author_device_id":"dev_vec","timestamp":{"physical_ms":1700000000000,"logical":0},"parents":[],"body":{"kind":"message_created","message_id":"msg_vec","markdown":"hello","attachments":[]}}"#;
    assert_eq!(v1.signing_bytes(), expected_v1_bytes);

    let signed_v1_a = SignedEvent::from_author_signature(v1.clone(), vec![1; 32], vec![9; 64]);
    let signed_v1_b = SignedEvent::from_author_signature(v1.clone(), vec![2; 32], vec![9; 64]);
    assert_eq!(signed_v1_a.event_id, signed_v1_b.event_id);

    let v2 = v1
        .clone()
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(1, Some(signed_v1_a.event_id.clone()));
    let v2_bytes = v2.signing_bytes();
    assert!(v2_bytes.starts_with(EVENT_V2_SIGNING_DOMAIN));
    let canonical_json: serde_json::Value =
        serde_json::from_slice(&v2_bytes[EVENT_V2_SIGNING_DOMAIN.len()..]).unwrap();
    assert_eq!(canonical_json["author_seq"], 1);
    assert_eq!(
        canonical_json["author_prev_event_id"],
        signed_v1_a.event_id.0
    );

    let signed_v2_a = SignedEvent::from_author_signature(v2.clone(), vec![1; 32], vec![9; 64]);
    let signed_v2_b = SignedEvent::from_author_signature(v2, vec![2; 32], vec![9; 64]);
    assert_ne!(signed_v2_a.event_id, signed_v2_b.event_id);
    assert!(is_canonical_event_id_str(&signed_v2_a.event_id.0));
}

#[test]
fn hybrid_timestamp_is_strictly_monotonic_and_advances_on_observe() {
    let mut prev = HybridTimestamp::now_monotonic();
    for _ in 0..64 {
        let next = HybridTimestamp::now();
        assert!(next > prev, "expected {next:?} > {prev:?}");
        prev = next;
    }

    let far_future = HybridTimestamp {
        physical_ms: prev.physical_ms.saturating_add(60_000),
        logical: 7,
    };
    let observed = HybridTimestamp::observe(far_future);
    assert!(observed > far_future);
    assert!(observed > prev);

    let behind = HybridTimestamp {
        physical_ms: observed.physical_ms - 10_000,
        logical: 99,
    };
    let after_behind = HybridTimestamp::observe(behind);
    assert!(after_behind > observed);
}

#[test]
fn strict_id_validation_rejects_empty_whitespace_control_colons_and_channel_path() {
    assert!(validate_strict_id_str("channel ID", "chn_abc123", CHANNEL_ID_MAX_BYTES).is_ok());

    for invalid in [
        "",
        "chn with space",
        "chn\nnewline",
        "chn\0ctrl",
        "chn:colon",
        "wrk/channel/chn_1",
    ] {
        assert!(
            validate_strict_id_str("channel ID", invalid, CHANNEL_ID_MAX_BYTES).is_err(),
            "should reject {invalid:?}"
        );
    }

    let valid_v2 = SignedEvent::from_author_signature(
        SignableEvent::new(
            WorkspaceId::new(),
            Some(ChannelId::new()),
            DeviceId::from_public_key_bytes(b"pk"),
            EventBody::MessageCreated {
                message_id: MessageId::new(),
                markdown: "hi".to_owned(),
                attachments: Vec::new(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2)
        .with_author_chain(1, None),
        vec![1; 32],
        vec![2; 64],
    );
    assert!(validate_strict_signed_event_ids(&valid_v2).is_ok());

    let invalid_v2 = SignedEvent::from_author_signature(
        SignableEvent::new(
            WorkspaceId("wrk:bad".to_owned()),
            None,
            DeviceId("dev_ok".to_owned()),
            EventBody::WorkspaceCreated {
                name: "Test".to_owned(),
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2),
        vec![1; 32],
        vec![2; 64],
    );
    assert!(validate_strict_signed_event_ids(&invalid_v2).is_err());
}

#[test]
fn trust_snapshot_skips_empty_v2_fields_and_round_trips_populated_ones() {
    let legacy_json = serde_json::json!({
        "schema_version": 1,
        "workspace_id": "wrk_1",
        "root_event_id": "evt_root",
        "root_author_device_id": "dev_owner",
        "roles": [],
        "channels": [],
        "messages": [],
        "event_channels": [],
        "person_device_links": []
    });
    let mut snapshot: TrustSnapshot = serde_json::from_value(legacy_json.clone()).unwrap();
    assert!(snapshot.invites.is_empty());
    assert!(snapshot.join_requests.is_empty());
    assert!(snapshot.removed_device_ids.is_empty());
    assert_eq!(serde_json::to_value(&snapshot).unwrap(), legacy_json);

    snapshot.invites.push(TrustSnapshotInvite {
        invite_id: "inv_1".to_owned(),
        max_claims: 2,
        claim_count: 1,
        revoked: false,
        invitee_device_id: None,
        claimed_device_ids: vec![DeviceId("dev_a".to_owned())],
        claimed_request_ids: vec!["req_1".to_owned()],
    });
    snapshot.join_requests.push(TrustSnapshotJoinRequest {
        request_id: "req_1".to_owned(),
        requester_device_id: DeviceId("dev_a".to_owned()),
        resolved: Some(WorkspaceJoinRequestResolution::Approved),
    });
    snapshot
        .removed_device_ids
        .push(DeviceId("dev_removed".to_owned()));

    let encoded = serde_json::to_vec(&snapshot).unwrap();
    let decoded: TrustSnapshot = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(decoded, snapshot);
}

#[test]
fn hybrid_timestamp_clamps_forward_drift_and_saturates_extremes() {
    let wall_ms = 1_700_000_000_000i64;
    let bogus_future = HybridTimestamp {
        physical_ms: wall_ms.saturating_add(10 * 24 * 60 * 60 * 1000),
        logical: 42,
    };
    let observed = HybridTimestamp::step_hlc(wall_ms, 0, wall_ms, Some(bogus_future));
    assert_eq!(observed.physical_ms, wall_ms + HLC_MAX_FORWARD_DRIFT_MS);
    assert_eq!(observed.logical, 0);

    let max_ts = HybridTimestamp {
        physical_ms: i64::MAX,
        logical: u32::MAX,
    };
    let next_local = HybridTimestamp::step_hlc(i64::MAX, u32::MAX, i64::MAX, None);
    assert_eq!(next_local, max_ts);
    let next_remote = HybridTimestamp::step_hlc(i64::MAX, u32::MAX, i64::MAX, Some(max_ts));
    assert_eq!(next_remote, max_ts);
}
