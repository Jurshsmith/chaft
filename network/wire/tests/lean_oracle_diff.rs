use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use chaft_types::{
    ChannelId, DeviceId, EventBody, HybridTimestamp, ReplicaStorageClass, SignableEvent,
    SignedEvent, SignedTrustSnapshot, TrustSnapshot, TrustSnapshotRole, WorkspaceId, WorkspaceRole,
};
use chaft_wire::{
    TRUST_SNAPSHOT_WIRE_MAGIC, WireError, WireEventBody, WirePeerEndpointPublished, decode_event,
    decode_trust_snapshot, encode_event_envelope, encode_trust_snapshot,
    encode_trust_snapshot_envelope, wire_event_body,
};
use proptest::prelude::*;
use prost::Message;
use serde_json::{Value, json};

struct LeanOracle {
    _child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl LeanOracle {
    fn spawn() -> Option<Mutex<Self>> {
        let bin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../formal/lean/.lake/build/bin/chaft-oracle");
        let require = std::env::var("CHAFT_REQUIRE_LEAN_ORACLE").as_deref() == Ok("1");
        if !bin.is_file() {
            assert!(
                !require,
                "CHAFT_REQUIRE_LEAN_ORACLE=1 is set, but Lean oracle binary was not found at {}",
                bin.display()
            );
            return None;
        }
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("failed to spawn chaft-oracle");
        let stdin = BufWriter::new(child.stdin.take().expect("oracle stdin"));
        let stdout = BufReader::new(child.stdout.take().expect("oracle stdout"));
        Some(Mutex::new(Self {
            _child: child,
            stdin,
            stdout,
        }))
    }

    fn call(&mut self, req: &Value) -> Value {
        let mut line = serde_json::to_string(req).expect("serialize request");
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .expect("write to oracle");
        self.stdin.flush().expect("flush oracle stdin");

        let mut resp_line = String::new();
        let read = self
            .stdout
            .read_line(&mut resp_line)
            .expect("read oracle response");
        assert!(read > 0, "chaft-oracle closed stdout unexpectedly");
        serde_json::from_str(&resp_line).expect("parse oracle JSON response")
    }
}

fn oracle() -> Option<&'static Mutex<LeanOracle>> {
    static ORACLE: OnceLock<Option<Mutex<LeanOracle>>> = OnceLock::new();
    ORACLE.get_or_init(LeanOracle::spawn).as_ref()
}

fn call_oracle(req: &Value) -> Option<Value> {
    let lock = oracle()?;
    let mut guard = lock.lock().expect("oracle mutex poisoned");
    Some(guard.call(req))
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn from_hex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    let mut out = Vec::with_capacity(hex.len() / 2);
    for i in (0..hex.len()).step_by(2) {
        let byte = u8::from_str_radix(&hex[i..i + 2], 16).expect("valid hex byte");
        out.push(byte);
    }
    out
}

fn make_signed_trust_snapshot(
    ws_id: String,
    root_name: String,
    roles: Vec<TrustSnapshotRole>,
    pk: Vec<u8>,
    sig: Vec<u8>,
) -> SignedTrustSnapshot {
    let mut signable = SignableEvent::new(
        WorkspaceId(ws_id.clone()),
        None,
        DeviceId("dev_root".to_owned()),
        EventBody::WorkspaceCreated { name: root_name },
    )
    .with_schema_version(2);
    signable.timestamp = HybridTimestamp {
        physical_ms: 1_700_000_000_000,
        logical: 0,
    };
    let root_event = SignedEvent::from_author_signature(signable, pk.clone(), sig.clone());
    let snapshot = TrustSnapshot {
        schema_version: 1,
        workspace_id: WorkspaceId(ws_id),
        root_event_id: root_event.event_id.clone(),
        root_author_device_id: DeviceId("dev_root".to_owned()),
        roles,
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
    };
    SignedTrustSnapshot {
        snapshot,
        root_event,
        author_public_key: pk,
        signature: sig,
    }
}

fn ws_role_strategy() -> impl Strategy<Value = WorkspaceRole> {
    prop_oneof![
        Just(WorkspaceRole::Owner),
        Just(WorkspaceRole::Admin),
        Just(WorkspaceRole::Member),
        Just(WorkspaceRole::Guest),
    ]
}

fn ws_id_strategy() -> impl Strategy<Value = String> {
    prop::string::string_regex("ws_[a-zA-Z0-9_-]{1,24}").expect("regex")
}

fn storage_class_strategy() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        2 => Just(None),
        2 => Just(Some("ephemeral_peer".to_owned())),
        2 => Just(Some("metadata_index".to_owned())),
        2 => Just(Some("partial_history".to_owned())),
        2 => Just(Some("full_history".to_owned())),
        2 => Just(Some("full_history_with_blobs".to_owned())),
        1 => Just(Some(String::new())),
        1 => Just(Some("   ".to_owned())),
        1 => Just(Some("full_history ".to_owned())),
        1 => Just(Some("unknown_class".to_owned())),
    ]
}

fn retention_hint_strategy() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        2 => Just(None),
        2 => Just(Some(String::new())),
        2 => Just(Some("   ".to_owned())),
        2 => Just(Some("\t\n \r".to_owned())),
        2 => Just(Some("90d".to_owned())),
        2 => any::<String>().prop_map(Some),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn proptest_trust_snapshot_magic_matches_lean_green_model(
        ws_id in ws_id_strategy(),
        root_name in "[a-zA-Z0-9 _-]{1,24}",
        role_entries in prop::collection::vec(("[a-z0-9_]{3,12}", ws_role_strategy()), 0..4),
        pk in prop::collection::vec(any::<u8>(), 1..=32),
        sig in prop::collection::vec(any::<u8>(), 1..=64),
    ) {
        let roles = role_entries
            .into_iter()
            .map(|(dev, role)| TrustSnapshotRole {
                device_id: DeviceId(dev),
                role,
            })
            .collect();
        let signed = make_signed_trust_snapshot(ws_id, root_name, roles, pk, sig);

        let wire_env = encode_trust_snapshot_envelope(&signed);
        let snap_payload = wire_env.snapshot.as_ref().expect("snapshot").encode_to_vec();
        let root_ev_bytes = wire_env.root_event.as_ref().expect("root_event").encode_to_vec();

        let Some(enc_resp) = call_oracle(&json!({
            "op": "wire_trust_snapshot_magic",
            "snapshotPayloadHex": to_hex(&snap_payload),
            "rootEventBytesHex": to_hex(&root_ev_bytes),
            "authorPublicKeyHex": to_hex(&signed.author_public_key),
            "signatureHex": to_hex(&signed.signature),
        })) else {
            return Ok(());
        };
        prop_assert_eq!(enc_resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", enc_resp);
        let lean_encoded_hex = enc_resp
            .get("encodedHex")
            .and_then(Value::as_str)
            .expect("encodedHex");
        let rust_encoded = encode_trust_snapshot(&signed);
        prop_assert!(rust_encoded.starts_with(TRUST_SNAPSHOT_WIRE_MAGIC));
        prop_assert_eq!(to_hex(&rust_encoded), lean_encoded_hex);

        // Decode Rust-encoded prefixed payload in Lean, and Lean-encoded in Rust.
        let Some(dec_resp) = call_oracle(&json!({
            "op": "wire_trust_snapshot_magic",
            "bytesHex": to_hex(&rust_encoded),
        })) else {
            return Ok(());
        };
        prop_assert_eq!(dec_resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", dec_resp);
        let snap_hex = to_hex(&snap_payload);
        let root_hex = to_hex(&root_ev_bytes);
        prop_assert_eq!(
            dec_resp.get("snapshotPayloadHex").and_then(Value::as_str),
            Some(snap_hex.as_str())
        );
        prop_assert_eq!(
            dec_resp.get("rootEventBytesHex").and_then(Value::as_str),
            Some(root_hex.as_str())
        );

        let lean_bytes = from_hex(lean_encoded_hex);
        let rust_decoded = decode_trust_snapshot(&lean_bytes).expect("rust decode");
        prop_assert_eq!(&rust_decoded, &signed);

        // Also verify unprefixed legacy protobuf payload round-trips in both Rust & Lean.
        let unprefixed = &rust_encoded[TRUST_SNAPSHOT_WIRE_MAGIC.len()..];
        let rust_unprefixed = decode_trust_snapshot(unprefixed).expect("rust unprefixed decode");
        prop_assert_eq!(&rust_unprefixed, &signed);
        let Some(lean_unprefixed) = call_oracle(&json!({
            "op": "wire_trust_snapshot_magic",
            "bytesHex": to_hex(unprefixed),
        })) else {
            return Ok(());
        };
        prop_assert_eq!(lean_unprefixed.get("ok").and_then(Value::as_bool), Some(true));
    }

    #[test]
    fn proptest_trust_snapshot_123_byte_0x7b_roundtrip_matches_lean(
        role in ws_role_strategy(),
        pk in prop::collection::vec(any::<u8>(), 1..=32),
        sig in prop::collection::vec(any::<u8>(), 1..=64),
        dev_suffix in "[a-z0-9]{4}",
    ) {
        // Construct a snapshot whose WireTrustSnapshot inner protobuf payload is EXACTLY 123 bytes (0x7B)
        // so that unprefixed wire bytes start with `0x0A 0x7B` (`\n{`), exercising the Contract C1 fix.
        let base = make_signed_trust_snapshot(
            "ws_probe".to_owned(),
            "Workspace".to_owned(),
            vec![TrustSnapshotRole {
                device_id: DeviceId(format!("dev_{dev_suffix}")),
                role,
            }],
            pk.clone(),
            sig.clone(),
        );
        let base_len = encode_trust_snapshot_envelope(&base)
            .snapshot
            .as_ref()
            .expect("snapshot")
            .encode_to_vec()
            .len();
        prop_assume!(base_len <= 123);
        let pad_len = 123 - base_len;
        let padded_ws = format!("ws_probe{}", "x".repeat(pad_len));
        let signed = make_signed_trust_snapshot(
            padded_ws,
            "Workspace".to_owned(),
            vec![TrustSnapshotRole {
                device_id: DeviceId(format!("dev_{dev_suffix}")),
                role,
            }],
            pk,
            sig,
        );
        let snap_payload = encode_trust_snapshot_envelope(&signed)
            .snapshot
            .as_ref()
            .expect("snapshot")
            .encode_to_vec();
        prop_assert_eq!(snap_payload.len(), 123);

        let prefixed = encode_trust_snapshot(&signed);
        let unprefixed = &prefixed[TRUST_SNAPSHOT_WIRE_MAGIC.len()..];
        prop_assert_eq!(unprefixed[0], 0x0A);
        prop_assert_eq!(unprefixed[1], 0x7B);

        prop_assert_eq!(decode_trust_snapshot(&prefixed).expect("prefixed"), signed.clone());
        prop_assert_eq!(decode_trust_snapshot(unprefixed).expect("unprefixed"), signed);

        let Some(resp_prefixed) = call_oracle(&json!({
            "op": "wire_trust_snapshot_magic",
            "bytesHex": to_hex(&prefixed),
        })) else {
            return Ok(());
        };
        prop_assert_eq!(resp_prefixed.get("ok").and_then(Value::as_bool), Some(true));

        let Some(resp_unprefixed) = call_oracle(&json!({
            "op": "wire_trust_snapshot_magic",
            "bytesHex": to_hex(unprefixed),
        })) else {
            return Ok(());
        };
        prop_assert_eq!(resp_unprefixed.get("ok").and_then(Value::as_bool), Some(true));
        let snap_hex = to_hex(&snap_payload);
        prop_assert_eq!(
            resp_unprefixed.get("snapshotPayloadHex").and_then(Value::as_str),
            Some(snap_hex.as_str())
        );
    }

    #[test]
    fn proptest_peer_endpoint_raw_strings_match_lean_green_model(
        ep_id in "[a-zA-Z0-9_-]{1,20}",
        ep in "[a-zA-Z0-9:/._-]{1,32}",
        tr in prop_oneof![Just("iroh-direct".to_owned()), Just("direct-tcp".to_owned())],
        is_backup in any::<bool>(),
        expires_at_ms in prop::option::of(0u64..1_000_000_000u64),
        storage_class in storage_class_strategy(),
        retention_hint in retention_hint_strategy(),
    ) {
        let parsed_class = storage_class
            .as_deref()
            .and_then(ReplicaStorageClass::from_wire);
        let mut signable = SignableEvent::new(
            WorkspaceId("ws_wire".to_owned()),
            Some(ChannelId("ch_wire".to_owned())),
            DeviceId("dev_wire".to_owned()),
            EventBody::PeerEndpointPublished {
                endpoint_id: ep_id.clone(),
                endpoint: ep.clone(),
                transport: tr.clone(),
                is_backup_peer: is_backup,
                expires_at_ms: expires_at_ms.map(|v| v as i64),
                replica_storage_class: parsed_class,
                replica_retention_hint: retention_hint.clone(),
            },
        )
        .with_schema_version(2);
        signable.timestamp = HybridTimestamp {
            physical_ms: 1_700_000_000_000,
            logical: 1,
        };
        let mut envelope = encode_event_envelope(&SignedEvent::from_author_signature(
            signable,
            vec![1u8; 32],
            vec![2u8; 64],
        ));
        if storage_class.is_some() && parsed_class.is_none() {
            envelope.body = Some(WireEventBody {
                kind: Some(wire_event_body::Kind::PeerEndpointPublished(
                    WirePeerEndpointPublished {
                        endpoint_id: ep_id.clone(),
                        endpoint: ep.clone(),
                        transport: tr.clone(),
                        is_backup_peer: is_backup,
                        expires_at_ms: expires_at_ms.map(|v| v as i64),
                        replica_storage_class: storage_class.clone(),
                        replica_retention_hint: retention_hint.clone(),
                    },
                )),
            });
        }

        let encoded = envelope.encode_to_vec();
        let rust_res = decode_event(&encoded);

        let Some(lean_resp) = call_oracle(&json!({
            "op": "wire_peer_endpoint",
            "endpointId": ep_id,
            "endpoint": ep,
            "transport": tr,
            "isBackupPeer": is_backup,
            "expiresAtMs": expires_at_ms,
            "replicaStorageClass": storage_class,
            "replicaRetentionHint": retention_hint,
        })) else {
            return Ok(());
        };
        let lean_ok = lean_resp.get("ok").and_then(Value::as_bool).expect("ok");

        match rust_res {
            Ok(decoded) => {
                prop_assert!(lean_ok, "rust succeeded but lean failed: {}", lean_resp);
                if let EventBody::PeerEndpointPublished {
                    endpoint_id,
                    endpoint,
                    transport,
                    is_backup_peer,
                    expires_at_ms: dec_exp,
                    replica_storage_class,
                    replica_retention_hint,
                } = decoded.event.body
                {
                    prop_assert_eq!(
                        lean_resp.get("endpointId").and_then(Value::as_str),
                        Some(endpoint_id.as_str())
                    );
                    prop_assert_eq!(
                        lean_resp.get("endpoint").and_then(Value::as_str),
                        Some(endpoint.as_str())
                    );
                    prop_assert_eq!(
                        lean_resp.get("transport").and_then(Value::as_str),
                        Some(transport.as_str())
                    );
                    prop_assert_eq!(
                        lean_resp.get("isBackupPeer").and_then(Value::as_bool),
                        Some(is_backup_peer)
                    );
                    prop_assert_eq!(
                        lean_resp.get("expiresAtMs").and_then(Value::as_u64),
                        dec_exp.map(|v| v as u64)
                    );
                    prop_assert_eq!(
                        lean_resp.get("replicaStorageClass").and_then(Value::as_str),
                        replica_storage_class.map(|c| c.as_str())
                    );
                    prop_assert_eq!(
                        lean_resp.get("replicaRetentionHint").and_then(Value::as_str),
                        replica_retention_hint.as_deref()
                    );
                } else {
                    prop_assert!(false, "expected PeerEndpointPublished");
                }
            }
            Err(WireError::ReplicaStorageClass(_)) => {
                prop_assert!(!lean_ok, "rust failed but lean succeeded: {}", lean_resp);
            }
            Err(other) => {
                prop_assert!(false, "unexpected wire error: {other}");
            }
        }
    }
}
