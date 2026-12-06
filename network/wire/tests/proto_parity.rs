use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use chaft_types::{
    ChannelId, DeviceId, EventBody, EventId, HybridTimestamp, PersonId, ReplicaStorageClass,
    SignableEvent, SignedEvent, SignedTrustSnapshot, ThresholdGovernanceAction, TrustSnapshot,
    TrustSnapshotChannel, TrustSnapshotEventChannel, TrustSnapshotMessage,
    TrustSnapshotPersonDeviceLink, TrustSnapshotRole, WorkspaceId, WorkspaceRole,
};
use chaft_wire::{
    TRUST_SNAPSHOT_WIRE_MAGIC, WirePeerCapabilities, WireRbsrBound, WireRbsrRange,
    WireRbsrRangeResult, WireSyncRequest, WireSyncRequestKind, WireSyncResponse, decode_event,
    decode_sync_request, decode_sync_response, decode_trust_snapshot, encode_event,
    encode_sync_request, encode_sync_response, encode_trust_snapshot,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("network/wire manifest dir has repo root grandparent")
        .to_path_buf()
}

fn find_protoc() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("PROTOC") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("protoc");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if let Some(home) = env::var_os("HOME") {
        let candidate = PathBuf::from(home).join(".local/bin/protoc");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

fn require_or_skip_protoc() -> Option<PathBuf> {
    if let Some(protoc) = find_protoc() {
        return Some(protoc);
    }

    assert!(
        env::var_os("CHAFT_REQUIRE_PROTOC").as_deref() != Some(std::ffi::OsStr::new("1")),
        "CHAFT_REQUIRE_PROTOC=1 is set, but `protoc` was not found in PROTOC, PATH, or $HOME/.local/bin/protoc"
    );
    None
}

fn run_protoc_with_stdin(protoc: &Path, args: &[&str], stdin_bytes: &[u8]) -> Vec<u8> {
    let mut child = Command::new(protoc)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn protoc");

    {
        let mut stdin = child.stdin.take().expect("open protoc stdin");
        stdin
            .write_all(stdin_bytes)
            .expect("write payload to protoc stdin");
    }

    let output = child.wait_with_output().expect("wait for protoc");
    assert!(
        output.status.success(),
        "protoc {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn protoc_roundtrip(protoc: &Path, message: &str, wire_bytes: &[u8]) -> Vec<u8> {
    let root = repo_root();
    let proto_dir = root.join("proto");
    let proto_file = proto_dir.join("chaft/v1/event.proto");
    let proto_arg = format!("-I{}", proto_dir.display());
    let decode_arg = format!("--decode={message}");
    let encode_arg = format!("--encode={message}");
    let proto_path = proto_file.to_str().expect("UTF-8 proto path");

    let textproto =
        run_protoc_with_stdin(protoc, &[&proto_arg, &decode_arg, proto_path], wire_bytes);
    run_protoc_with_stdin(protoc, &[&proto_arg, &encode_arg, proto_path], &textproto)
}

fn sample_123_byte_snapshot() -> SignedTrustSnapshot {
    let workspace_id = WorkspaceId("wrk_1234567890123456".to_owned());
    let root_author_device_id = DeviceId("dev_12345678901234567890123".to_owned());
    let root_event = SignedEvent::from_author_signature(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            root_author_device_id.clone(),
            EventBody::WorkspaceCreated {
                name: "123 Byte Parity".to_owned(),
            },
        ),
        vec![9, 8, 7],
        vec![6, 5, 4],
    );

    SignedTrustSnapshot {
        snapshot: TrustSnapshot {
            schema_version: 1,
            workspace_id,
            root_event_id: root_event.event_id.clone(),
            root_author_device_id,
            roles: Vec::new(),
            channels: Vec::new(),
            messages: Vec::new(),
            event_channels: Vec::new(),
            person_device_links: Vec::new(),
            invites: Vec::new(),
            join_requests: Vec::new(),
            removed_device_ids: Vec::new(),
            effective_root_owner_device_id: None,
            snapshot_sequence: None,
            threshold_governance_epoch: None,
            threshold_governance_policy: None,
            threshold_governance_proposals: Vec::new(),
            threshold_recovery_authorizations: Vec::new(),
        },
        root_event,
        author_public_key: vec![9, 8, 7],
        signature: vec![3, 2, 1],
    }
}

#[test]
fn protoc_compiles_event_proto_descriptor_set() {
    let Some(protoc) = require_or_skip_protoc() else {
        return;
    };

    let root = repo_root();
    let proto_dir = root.join("proto");
    let proto_file = proto_dir.join("chaft/v1/event.proto");
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time")
        .as_nanos();
    let descriptor_path = env::temp_dir().join(format!(
        "chaft_event_descriptor_{}_{}.pb",
        std::process::id(),
        unique
    ));

    let output = Command::new(&protoc)
        .arg(format!("-I{}", proto_dir.display()))
        .arg(format!(
            "--descriptor_set_out={}",
            descriptor_path.display()
        ))
        .arg(&proto_file)
        .output()
        .expect("run protoc descriptor_set_out");

    assert!(
        output.status.success(),
        "protoc descriptor build failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let descriptor_bytes = fs::read(&descriptor_path).expect("read generated descriptor set");
    let _ = fs::remove_file(&descriptor_path);
    assert!(!descriptor_bytes.is_empty());
}

#[test]
fn protoc_event_envelope_byte_parity() {
    let Some(protoc) = require_or_skip_protoc() else {
        return;
    };

    let signed = SignedEvent::from_author_signature(
        SignableEvent {
            schema_version: 1,
            workspace_id: WorkspaceId("wrk_parity".to_owned()),
            channel_id: Some(ChannelId("chn_parity".to_owned())),
            author_device_id: DeviceId("dev_parity".to_owned()),
            timestamp: HybridTimestamp {
                physical_ms: 1_700_000_123_456,
                logical: 7,
            },
            parents: vec![EventId("evt_parent_a".to_owned())],
            author_seq: None,
            author_prev_event_id: None,
            body: EventBody::PeerEndpointPublished {
                endpoint_id: "ep_parity".to_owned(),
                endpoint: "direct+tcp://127.0.0.1:8899".to_owned(),
                transport: "direct-tcp".to_owned(),
                is_backup_peer: true,
                expires_at_ms: Some(1_700_000_999_999),
                replica_storage_class: Some(ReplicaStorageClass::FullHistoryWithBlobs),
                replica_retention_hint: Some("   ".to_owned()),
            },
        },
        vec![1, 2, 3, 4],
        vec![5, 6, 7, 8],
    );

    let wire_bytes = encode_event(&signed);
    let protoc_reencoded = protoc_roundtrip(&protoc, "chaft.v1.EventEnvelope", &wire_bytes);

    assert_eq!(protoc_reencoded, wire_bytes);
    assert_eq!(
        decode_event(&protoc_reencoded).expect("decode protoc bytes"),
        signed
    );
}

#[test]
fn protoc_workspace_lifecycle_event_byte_parity() {
    let Some(protoc) = require_or_skip_protoc() else {
        return;
    };
    for body in [
        EventBody::WorkspaceDetailsUpdated {
            name: "Studio · 更新".to_owned(),
        },
        EventBody::WorkspaceDeleted {},
    ] {
        let signed = SignedEvent::from_author_signature(
            SignableEvent {
                schema_version: 2,
                workspace_id: WorkspaceId("wrk_parity".to_owned()),
                channel_id: None,
                author_device_id: DeviceId("dev_parity".to_owned()),
                timestamp: HybridTimestamp {
                    physical_ms: 1_700_000_123_456,
                    logical: 7,
                },
                parents: vec![EventId("evt_parent_a".to_owned())],
                author_seq: Some(2),
                author_prev_event_id: Some(EventId("evt_parent_a".to_owned())),
                body,
            },
            vec![0x55; 32],
            vec![0x66; 64],
        );
        let wire_bytes = encode_event(&signed);
        let protoc_reencoded = protoc_roundtrip(&protoc, "chaft.v1.EventEnvelope", &wire_bytes);
        assert_eq!(protoc_reencoded, wire_bytes);
        assert_eq!(
            decode_event(&protoc_reencoded).expect("decode workspace lifecycle event"),
            signed
        );
    }
}

#[test]
fn protoc_signed_trust_snapshot_byte_parity_and_123_byte_regression() {
    let Some(protoc) = require_or_skip_protoc() else {
        return;
    };

    let workspace_id = WorkspaceId("wrk_snapshot_parity".to_owned());
    let root_author_device_id = DeviceId("dev_root_parity".to_owned());
    let root_event = SignedEvent::from_author_signature(
        SignableEvent::new(
            workspace_id.clone(),
            None,
            root_author_device_id.clone(),
            EventBody::WorkspaceCreated {
                name: "Parity Workspace".to_owned(),
            },
        ),
        vec![9, 8, 7],
        vec![6, 5, 4],
    );
    let full_snapshot = SignedTrustSnapshot {
        snapshot: TrustSnapshot {
            schema_version: 1,
            workspace_id,
            root_event_id: root_event.event_id.clone(),
            root_author_device_id,
            roles: vec![TrustSnapshotRole {
                device_id: DeviceId("dev_member".to_owned()),
                role: WorkspaceRole::Member,
            }],
            channels: vec![TrustSnapshotChannel {
                channel_id: ChannelId("chn_1".to_owned()),
                is_private: true,
                creator_device_id: DeviceId("dev_root_parity".to_owned()),
                member_device_ids: vec![DeviceId("dev_member".to_owned())],
            }],
            messages: vec![TrustSnapshotMessage {
                message_id: chaft_types::MessageId("msg_1".to_owned()),
                channel_id: ChannelId("chn_1".to_owned()),
                author_device_id: Some(DeviceId("dev_member".to_owned())),
            }],
            event_channels: vec![TrustSnapshotEventChannel {
                event_id: EventId("evt_1".to_owned()),
                channel_id: ChannelId("chn_1".to_owned()),
            }],
            person_device_links: vec![TrustSnapshotPersonDeviceLink {
                person_id: PersonId("person_1".to_owned()),
                device_id: DeviceId("dev_member".to_owned()),
            }],
            invites: Vec::new(),
            join_requests: Vec::new(),
            removed_device_ids: Vec::new(),
            effective_root_owner_device_id: None,
            snapshot_sequence: None,
            threshold_governance_epoch: None,
            threshold_governance_policy: None,
            threshold_governance_proposals: Vec::new(),
            threshold_recovery_authorizations: Vec::new(),
        },
        root_event,
        author_public_key: vec![9, 8, 7],
        signature: vec![3, 2, 1],
    };

    for (index, snapshot) in [full_snapshot, sample_123_byte_snapshot()]
        .into_iter()
        .enumerate()
    {
        let framed = encode_trust_snapshot(&snapshot);
        assert!(framed.starts_with(TRUST_SNAPSHOT_WIRE_MAGIC));
        let proto_payload = &framed[TRUST_SNAPSHOT_WIRE_MAGIC.len()..];
        if index == 1 {
            assert_eq!(&proto_payload[..2], &[0x0A, 0x7B]);
        }

        let protoc_reencoded =
            protoc_roundtrip(&protoc, "chaft.v1.SignedTrustSnapshot", proto_payload);
        assert_eq!(protoc_reencoded, proto_payload);

        // Both unprefixed protoc output and CHFTTS01-prefixed output decode identically.
        assert_eq!(
            decode_trust_snapshot(&protoc_reencoded).expect("decode unprefixed protoc snapshot"),
            snapshot
        );
        let mut re_framed = TRUST_SNAPSHOT_WIRE_MAGIC.to_vec();
        re_framed.extend_from_slice(&protoc_reencoded);
        assert_eq!(
            decode_trust_snapshot(&re_framed).expect("decode prefixed protoc snapshot"),
            snapshot
        );
    }
}

#[test]
fn protoc_sync_request_and_response_rbsr_byte_parity() {
    let Some(protoc) = require_or_skip_protoc() else {
        return;
    };

    let bound_low = WireRbsrBound {
        physical_ms: 1_700_000_000_000,
        event_id: "evt_0000".to_owned(),
    };
    let bound_high = WireRbsrBound {
        physical_ms: 1_700_000_050_000,
        event_id: "evt_ffff".to_owned(),
    };
    let range = WireRbsrRange {
        lower_bound: Some(bound_low.clone()),
        upper_bound: Some(bound_high.clone()),
        fingerprint: vec![0x42; 16],
        count: 17,
    };

    let request = WireSyncRequest {
        kind: WireSyncRequestKind::RbsrReconcile as i32,
        event_ids: vec!["evt_1".to_owned()],
        events: Vec::new(),
        authorization_events: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: Some("wrk_rbsr_parity".to_owned()),
        authorization_snapshots: Vec::new(),
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: Some(64),
        inventory_after_rowid: Some(512),
        rbsr_ranges: vec![range.clone()],
        peer_capabilities: None,
    };
    let req_bytes = encode_sync_request(&request);
    let protoc_req = protoc_roundtrip(&protoc, "chaft.v1.SyncRequest", &req_bytes);
    assert_eq!(protoc_req, req_bytes);
    assert_eq!(
        decode_sync_request(&protoc_req).expect("decode protoc req"),
        request
    );

    let response = WireSyncResponse {
        event_ids: vec!["evt_missing".to_owned()],
        events: Vec::new(),
        error: None,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: Some(17),
        inventory_next_cursor: Some(576),
        rbsr_results: vec![WireRbsrRangeResult {
            lower_bound: Some(bound_low),
            upper_bound: Some(bound_high),
            matched: false,
            fingerprint: vec![0x99; 16],
            count: 3,
            subranges: vec![range],
            event_ids: vec!["evt_a".to_owned(), "evt_b".to_owned(), "evt_c".to_owned()],
        }],
        peer_capabilities: None,
    };
    let resp_bytes = encode_sync_response(&response);
    let protoc_resp = protoc_roundtrip(&protoc, "chaft.v1.SyncResponse", &resp_bytes);
    assert_eq!(protoc_resp, resp_bytes);
    assert_eq!(
        decode_sync_response(&protoc_resp).expect("decode protoc resp"),
        response
    );

    let hello_caps = WirePeerCapabilities {
        protocol_version: 1,
        min_supported_protocol_version: 1,
        app_version: "0.1.0".to_owned(),
        max_event_schema_version: 2,
        storage_format_version: 2,
        capabilities: vec!["event-v2".to_owned(), "peer-hello-v1".to_owned()],
    };
    let hello_req = WireSyncRequest {
        kind: WireSyncRequestKind::PeerHello as i32,
        peer_capabilities: Some(hello_caps.clone()),
        ..Default::default()
    };
    let hello_req_bytes = encode_sync_request(&hello_req);
    let protoc_hello_req = protoc_roundtrip(&protoc, "chaft.v1.SyncRequest", &hello_req_bytes);
    assert_eq!(protoc_hello_req, hello_req_bytes);
    assert_eq!(
        decode_sync_request(&protoc_hello_req).expect("decode protoc hello req"),
        hello_req
    );

    let hello_resp = WireSyncResponse {
        peer_capabilities: Some(hello_caps),
        ..Default::default()
    };
    let hello_resp_bytes = encode_sync_response(&hello_resp);
    let protoc_hello_resp = protoc_roundtrip(&protoc, "chaft.v1.SyncResponse", &hello_resp_bytes);
    assert_eq!(protoc_hello_resp, hello_resp_bytes);
    assert_eq!(
        decode_sync_response(&protoc_hello_resp).expect("decode protoc hello resp"),
        hello_resp
    );
}

#[test]
fn protoc_threshold_governance_events_byte_parity() {
    let Some(protoc) = require_or_skip_protoc() else {
        return;
    };

    let bodies = [
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id: "pol_1".to_owned(),
            threshold: 2,
            guardian_device_ids: vec![
                DeviceId("dev_g1".to_owned()),
                DeviceId("dev_g2".to_owned()),
                DeviceId("dev_g3".to_owned()),
            ],
            group_verifying_key: vec![0x11; 32],
            guardian_public_shares: vec![vec![0x21; 32], vec![0x22; 32], vec![0x23; 32]],
            governance_epoch: 1,
        },
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: "prop_transfer".to_owned(),
            action: ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id: DeviceId("dev_g1".to_owned()),
            },
            governance_epoch: 1,
            expires_at_ms: 1_800_000_000_000,
        },
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: "prop_transfer".to_owned(),
            guardian_device_id: DeviceId("dev_g1".to_owned()),
            commitment_and_share: vec![0xAA; 128],
            governance_epoch: 1,
        },
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: "prop_recovery".to_owned(),
            action: ThresholdGovernanceAction::EmergencyGuardianRecovery {
                target_device_id: DeviceId("dev_owner".to_owned()),
                recovery_public_key: vec![0x33; 32],
            },
            aggregate_signature: vec![0x44; 64],
            governance_epoch: 1,
        },
    ];

    for (idx, body) in bodies.into_iter().enumerate() {
        let signed = SignedEvent::from_author_signature(
            SignableEvent {
                schema_version: 2,
                workspace_id: WorkspaceId("wrk_gov_parity".to_owned()),
                channel_id: None,
                author_device_id: DeviceId("dev_gov_author".to_owned()),
                timestamp: HybridTimestamp {
                    physical_ms: 1_700_000_200_000 + idx as i64,
                    logical: idx as u32,
                },
                parents: vec![EventId("evt_parent".to_owned())],
                author_seq: Some((idx + 1) as u64),
                author_prev_event_id: None,
                body,
            },
            vec![0x55; 32],
            vec![0x66; 64],
        );

        let wire_bytes = encode_event(&signed);
        let protoc_reencoded = protoc_roundtrip(&protoc, "chaft.v1.EventEnvelope", &wire_bytes);
        assert_eq!(protoc_reencoded, wire_bytes);
        assert_eq!(
            decode_event(&protoc_reencoded).expect("decode protoc threshold gov event"),
            signed
        );
    }
}
