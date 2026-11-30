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
