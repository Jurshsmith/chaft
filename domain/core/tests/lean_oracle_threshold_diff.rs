use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use chaft_core::WorkspaceState;
use chaft_crypto::{
    FrostCommitmentAndShare, FrostKeyPackage, frost_aggregate, frost_commit, frost_keygen_dealer,
    frost_sign_share, threshold_governance_proposal_signing_bytes,
    verify_threshold_aggregate_signature,
};
use chaft_types::{
    DeviceId, EventBody, HybridTimestamp, SIGNABLE_EVENT_SCHEMA_VERSION_V2, SignableEvent,
    SignedEvent, ThresholdGovernanceAction, WorkspaceId, WorkspaceRole,
};
use proptest::prelude::*;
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

fn make_signed(
    ws: &WorkspaceId,
    author: &DeviceId,
    physical_ms: i64,
    logical: u32,
    body: EventBody,
) -> SignedEvent {
    let mut ev = SignableEvent::new(ws.clone(), None, author.clone(), body)
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
    ev.timestamp = HybridTimestamp {
        physical_ms,
        logical,
    };
    let seed = u8::try_from((physical_ms.abs() % 250) + 1).unwrap_or(1);
    SignedEvent::from_author_signature(ev, vec![seed; 32], vec![seed.wrapping_add(5); 64])
}

fn frost_sign_for_proposal(
    ws: &WorkspaceId,
    proposal_id: &str,
    epoch: u64,
    action: &ThresholdGovernanceAction,
    pkg: &FrostKeyPackage,
) -> (Vec<Vec<u8>>, Vec<u8>, Vec<u8>) {
    let msg = threshold_governance_proposal_signing_bytes(ws, proposal_id, epoch, action);
    let total = usize::from(pkg.total);
    let mut nonces = Vec::with_capacity(total);
    let mut commitments = Vec::with_capacity(total);
    for pos in 0..total {
        let (nonce, comm) = frost_commit(pkg.shares[pos].index).expect("frost_commit");
        nonces.push((pos, nonce, comm.clone()));
        commitments.push(comm);
    }

    let mut share_payloads = Vec::with_capacity(total);
    let mut sig_shares = Vec::with_capacity(total);
    for (pos, nonce, comm) in nonces {
        let sig_share = frost_sign_share(
            &pkg.shares[pos],
            nonce,
            &pkg.group_verifying_key,
            &msg,
            &commitments,
        )
        .expect("frost_sign_share");
        let encoded = FrostCommitmentAndShare {
            commitment: comm,
            signature_share: sig_share.clone(),
            signing_commitments: commitments.clone(),
        }
        .to_bytes()
        .expect("encode FrostCommitmentAndShare");
        share_payloads.push(encoded);
        sig_shares.push(sig_share);
    }

    let public_shares: Vec<(u16, [u8; 32])> = pkg
        .shares
        .iter()
        .map(|s| (s.index, s.public_share))
        .collect();
    let agg_sig = frost_aggregate(
        pkg.threshold,
        &pkg.group_verifying_key,
        &msg,
        &commitments,
        &sig_shares,
        Some(&public_shares),
    )
    .expect("frost_aggregate");

    (share_payloads, agg_sig.to_vec(), msg)
}

fn action_to_lean_json(action: &ThresholdGovernanceAction) -> Value {
    match action {
        ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id,
        } => json!({
            "kind": "TransferRootOwnership",
            "newOwner": new_owner_device_id.0,
        }),
        ThresholdGovernanceAction::EmergencyGuardianRecovery {
            target_device_id,
            recovery_public_key,
        } => json!({
            "kind": "EmergencyGuardianRecovery",
            "target": target_device_id.0,
            "recoveryKeyHex": to_hex(recovery_public_key),
        }),
    }
}

#[derive(Debug, Clone)]
enum GovStepSpec {
    Submit {
        proposal_idx: usize,
        actor_idx: usize, // 0..3 -> guardians[0..2] or outsider
        epoch_delta: i64, // 0 = active, -1 = stale, +1 = future
        expired: bool,
    },
    Finalize {
        proposal_idx: usize,
        epoch_delta: i64,
        expired: bool,
        wrong_action: bool,
        bad_sig: bool,
    },
}

fn step_strategy() -> impl Strategy<Value = GovStepSpec> {
    prop_oneof![
        4 => (
            0usize..2,
            0usize..4,
            prop_oneof![5 => Just(0i64), 1 => Just(-1i64), 1 => Just(1i64)],
            prop_oneof![6 => Just(false), 1 => Just(true)],
        ).prop_map(|(proposal_idx, actor_idx, epoch_delta, expired)| GovStepSpec::Submit {
            proposal_idx,
            actor_idx,
            epoch_delta,
            expired,
        }),
        2 => (
            0usize..2,
            prop_oneof![5 => Just(0i64), 1 => Just(-1i64), 1 => Just(1i64)],
            prop_oneof![6 => Just(false), 1 => Just(true)],
            prop_oneof![6 => Just(false), 1 => Just(true)],
            prop_oneof![5 => Just(false), 1 => Just(true)],
        ).prop_map(|(proposal_idx, epoch_delta, expired, wrong_action, bad_sig)| {
            GovStepSpec::Finalize {
                proposal_idx,
                epoch_delta,
                expired,
                wrong_action,
                bad_sig,
            }
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn proptest_threshold_governance_matches_lean_model(
        threshold in 2u16..=3u16,
        steps in prop::collection::vec(step_strategy(), 3..14),
        use_recovery_for_second in any::<bool>(),
    ) {
        let ws = WorkspaceId("ws_thresh_diff".to_owned());
        let owner = DeviceId("dev_owner".to_owned());
        let g1 = DeviceId("dev_g1".to_owned());
        let g2 = DeviceId("dev_g2".to_owned());
        let g3 = DeviceId("dev_g3".to_owned());
        let outsider = DeviceId("dev_outsider".to_owned());
        let guardians = vec![g1.clone(), g2.clone(), g3.clone()];
        let actors = [g1.clone(), g2.clone(), g3.clone(), outsider];

        let pkg = frost_keygen_dealer(threshold, 3).expect("frost_keygen_dealer");
        let rec_pkg = frost_keygen_dealer(2, 2).expect("recovery key");
        let recovery_pk = rec_pkg.group_verifying_key.to_vec();

        let mut state = WorkspaceState::new(ws.clone());
        let setup_events = vec![
            make_signed(&ws, &owner, 1_000, 0, EventBody::WorkspaceCreated {
                name: "Gov".to_owned(),
            }),
            make_signed(&ws, &owner, 1_001, 0, EventBody::MemberInvited {
                invitee_device_id: g1.clone(),
                role: WorkspaceRole::Admin,
            }),
            make_signed(&ws, &owner, 1_002, 0, EventBody::MemberInvited {
                invitee_device_id: g2.clone(),
                role: WorkspaceRole::Member,
            }),
            make_signed(&ws, &owner, 1_003, 0, EventBody::MemberInvited {
                invitee_device_id: g3.clone(),
                role: WorkspaceRole::Member,
            }),
            make_signed(&ws, &owner, 1_004, 0, EventBody::MemberInvited {
                invitee_device_id: actors[3].clone(),
                role: WorkspaceRole::Member,
            }),
            make_signed(&ws, &owner, 1_010, 0, EventBody::ThresholdGovernancePolicyConfigured {
                policy_id: "pol_1".to_owned(),
                threshold: u32::from(pkg.threshold),
                guardian_device_ids: guardians.clone(),
                group_verifying_key: pkg.group_verifying_key.to_vec(),
                guardian_public_shares: pkg.shares.iter().map(|s| s.public_share.to_vec()).collect(),
                governance_epoch: 1,
            }),
        ];
        let setup_rep = state.apply_batch(&setup_events).expect("setup batch");
        prop_assert_eq!(setup_rep.applied_events.len(), setup_events.len());

        let prop_ids = ["prop_a", "prop_b"];
        let actions = [
            ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id: g1.clone(),
            },
            if use_recovery_for_second {
                ThresholdGovernanceAction::EmergencyGuardianRecovery {
                    target_device_id: g2.clone(),
                    recovery_public_key: recovery_pk.clone(),
                }
            } else {
                ThresholdGovernanceAction::TransferRootOwnership {
                    new_owner_device_id: g2.clone(),
                }
            },
        ];
        let alt_action = ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id: g3.clone(),
        };
        let expires_at_ms = 5_000i64;

        // Create both proposals at epoch 1 so both exist in initial state (before any finalization).
        let create_events = vec![
            make_signed(&ws, &g1, 1_020, 0, EventBody::ThresholdGovernanceProposalCreated {
                proposal_id: prop_ids[0].to_owned(),
                action: actions[0].clone(),
                governance_epoch: 1,
                expires_at_ms,
            }),
            make_signed(&ws, &g2, 1_021, 0, EventBody::ThresholdGovernanceProposalCreated {
                proposal_id: prop_ids[1].to_owned(),
                action: actions[1].clone(),
                governance_epoch: 1,
                expires_at_ms,
            }),
        ];
        let create_rep = state.apply_batch(&create_events).expect("create proposals");
        prop_assert_eq!(create_rep.applied_events.len(), 2);

        let signed_bundles = [
            frost_sign_for_proposal(&ws, prop_ids[0], 1, &actions[0], &pkg),
            frost_sign_for_proposal(&ws, prop_ids[1], 1, &actions[1], &pkg),
        ];

        let mut rust_step_results = Vec::with_capacity(steps.len());
        let mut lean_steps = Vec::with_capacity(steps.len());
        let mut ts_ms = 2_000i64;

        for step in &steps {
            ts_ms += 10;
            let active_epoch = state.threshold_governance_epoch;
            match step {
                GovStepSpec::Submit {
                    proposal_idx,
                    actor_idx,
                    epoch_delta,
                    expired,
                } => {
                    let pid = prop_ids[*proposal_idx % 2];
                    let actor = &actors[*actor_idx % actors.len()];
                    let share_epoch = u64::try_from((active_epoch as i64 + *epoch_delta).max(0)).unwrap_or(0);
                    let now_ms = if *expired { expires_at_ms + 1 } else { ts_ms };
                    let share_bytes = &signed_bundles[*proposal_idx % 2].0[*actor_idx % 3];
                    let ev = make_signed(
                        &ws,
                        actor,
                        now_ms,
                        0,
                        EventBody::ThresholdGovernanceShareSubmitted {
                            proposal_id: pid.to_owned(),
                            guardian_device_id: actor.clone(),
                            commitment_and_share: share_bytes.clone(),
                            governance_epoch: share_epoch,
                        },
                    );
                    let rep = state.apply_batch(&[ev]).expect("apply submit");
                    rust_step_results.push(!rep.applied_events.is_empty());
                    lean_steps.push(json!({
                        "kind": "submit",
                        "proposalId": pid,
                        "guardian": actor.0,
                        "shareEpoch": share_epoch,
                        "nowMs": now_ms,
                    }));
                }
                GovStepSpec::Finalize {
                    proposal_idx,
                    epoch_delta,
                    expired,
                    wrong_action,
                    bad_sig,
                } => {
                    let pid = prop_ids[*proposal_idx % 2];
                    let act = if *wrong_action {
                        &alt_action
                    } else {
                        &actions[*proposal_idx % 2]
                    };
                    let fin_epoch = u64::try_from((active_epoch as i64 + *epoch_delta).max(0)).unwrap_or(0);
                    let now_ms = if *expired { expires_at_ms + 1 } else { ts_ms };
                    let (_, valid_sig, msg_bytes) = &signed_bundles[*proposal_idx % 2];
                    let mut sig = valid_sig.clone();
                    if *bad_sig {
                        sig[0] ^= 0xFF;
                    }
                    let sig_valid = verify_threshold_aggregate_signature(
                        &pkg.group_verifying_key,
                        msg_bytes,
                        &sig,
                    )
                    .is_ok();
                    let ev = make_signed(
                        &ws,
                        &g1,
                        now_ms,
                        0,
                        EventBody::ThresholdGovernanceFinalized {
                            proposal_id: pid.to_owned(),
                            action: act.clone(),
                            aggregate_signature: sig.clone(),
                            governance_epoch: fin_epoch,
                        },
                    );
                    let rep = state.apply_batch(&[ev]).expect("apply finalize");
                    rust_step_results.push(!rep.applied_events.is_empty());
                    lean_steps.push(json!({
                        "kind": "finalize",
                        "proposalId": pid,
                        "action": action_to_lean_json(act),
                        "finEpoch": fin_epoch,
                        "nowMs": now_ms,
                        "sigHex": to_hex(&sig),
                        "msgHex": to_hex(msg_bytes),
                        "sigValid": sig_valid,
                    }));
                }
            }
        }

        let Some(lean_resp) = call_oracle(&json!({
            "op": "threshold_governance",
            "activeEpoch": 1,
            "rootOwner": owner.0,
            "policy": {
                "policyId": "pol_1",
                "threshold": u32::from(pkg.threshold),
                "guardians": guardians.iter().map(|g| &g.0).collect::<Vec<_>>(),
                "groupVerifyingKeyHex": to_hex(&pkg.group_verifying_key),
                "governanceEpoch": 1,
            },
            "proposals": [
                {
                    "proposalId": prop_ids[0],
                    "action": action_to_lean_json(&actions[0]),
                    "governanceEpoch": 1,
                    "expiresAtMs": expires_at_ms,
                },
                {
                    "proposalId": prop_ids[1],
                    "action": action_to_lean_json(&actions[1]),
                    "governanceEpoch": 1,
                    "expiresAtMs": expires_at_ms,
                },
            ],
            "continueOnRejectedStep": true,
            "steps": lean_steps,
        })) else {
            return Ok(());
        };
        prop_assert_eq!(lean_resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", lean_resp);

        let lean_step_results: Vec<bool> = lean_resp
            .get("stepResults")
            .and_then(Value::as_array)
            .expect("stepResults")
            .iter()
            .map(|v| v.as_bool().expect("bool"))
            .collect();
        prop_assert_eq!(&rust_step_results, &lean_step_results, "step acceptance parity mismatch");

        let mut rust_executed: Vec<String> = state
            .threshold_governance_proposals
            .values()
            .filter(|p| p.finalized)
            .map(|p| p.proposal_id.clone())
            .collect();
        rust_executed.sort();

        let lean_executed: Vec<String> = lean_resp
            .get("executedProposals")
            .and_then(Value::as_array)
            .expect("executedProposals")
            .iter()
            .map(|v| v.as_str().expect("str").to_owned())
            .collect();

        prop_assert_eq!(rust_executed.len(), lean_resp.get("finalizedCount").and_then(Value::as_u64).expect("finalizedCount") as usize);
        prop_assert_eq!(rust_executed, lean_executed);
        prop_assert_eq!(
            state.threshold_governance_epoch,
            lean_resp.get("activeEpoch").and_then(Value::as_u64).expect("activeEpoch")
        );
    }

    #[test]
    fn proptest_threshold_governance_strict_valid_vs_rejected_sequence(
        extra_invalid_finalize in any::<bool>(),
    ) {
        let ws = WorkspaceId("ws_thresh_strict".to_owned());
        let owner = DeviceId("dev_owner".to_owned());
        let g1 = DeviceId("dev_g1".to_owned());
        let g2 = DeviceId("dev_g2".to_owned());
        let g3 = DeviceId("dev_g3".to_owned());
        let guardians = vec![g1.clone(), g2.clone(), g3.clone()];
        let pkg = frost_keygen_dealer(2, 3).expect("frost_keygen_dealer");
        let action = ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id: g1.clone(),
        };
        let (shares, agg_sig, msg) = frost_sign_for_proposal(&ws, "prop_1", 1, &action, &pkg);

        let mut steps = vec![
            json!({
                "kind": "submit",
                "proposalId": "prop_1",
                "guardian": g1.0,
                "shareEpoch": 1,
                "nowMs": 2000,
            }),
        ];
        if extra_invalid_finalize {
            // Premature finalize with only 1 share (< threshold 2) must reject!
            steps.push(json!({
                "kind": "finalize",
                "proposalId": "prop_1",
                "action": action_to_lean_json(&action),
                "finEpoch": 1,
                "nowMs": 2010,
                "sigHex": to_hex(&agg_sig),
                "msgHex": to_hex(&msg),
                "sigValid": true,
            }));
        } else {
            steps.push(json!({
                "kind": "submit",
                "proposalId": "prop_1",
                "guardian": g2.0,
                "shareEpoch": 1,
                "nowMs": 2010,
            }));
            steps.push(json!({
                "kind": "finalize",
                "proposalId": "prop_1",
                "action": action_to_lean_json(&action),
                "finEpoch": 1,
                "nowMs": 2020,
                "sigHex": to_hex(&agg_sig),
                "msgHex": to_hex(&msg),
                "sigValid": true,
            }));
        }

        let Some(lean_resp) = call_oracle(&json!({
            "op": "threshold_governance",
            "activeEpoch": 1,
            "rootOwner": owner.0,
            "policy": {
                "policyId": "pol_1",
                "threshold": 2,
                "guardians": guardians.iter().map(|g| &g.0).collect::<Vec<_>>(),
                "groupVerifyingKeyHex": to_hex(&pkg.group_verifying_key),
                "governanceEpoch": 1,
            },
            "proposals": [{
                "proposalId": "prop_1",
                "action": action_to_lean_json(&action),
                "governanceEpoch": 1,
                "expiresAtMs": 5000,
            }],
            "steps": steps,
        })) else {
            return Ok(());
        };

        // Also run in Rust WorkspaceState
        let mut state = WorkspaceState::new(ws.clone());
        let batch = vec![
            make_signed(&ws, &owner, 1_000, 0, EventBody::WorkspaceCreated { name: "G".to_owned() }),
            make_signed(&ws, &owner, 1_001, 0, EventBody::MemberInvited { invitee_device_id: g1.clone(), role: WorkspaceRole::Admin }),
            make_signed(&ws, &owner, 1_002, 0, EventBody::MemberInvited { invitee_device_id: g2.clone(), role: WorkspaceRole::Member }),
            make_signed(&ws, &owner, 1_003, 0, EventBody::MemberInvited { invitee_device_id: g3, role: WorkspaceRole::Member }),
            make_signed(&ws, &owner, 1_004, 0, EventBody::ThresholdGovernancePolicyConfigured {
                policy_id: "pol_1".to_owned(),
                threshold: 2,
                guardian_device_ids: guardians,
                group_verifying_key: pkg.group_verifying_key.to_vec(),
                guardian_public_shares: pkg.shares.iter().map(|s| s.public_share.to_vec()).collect(),
                governance_epoch: 1,
            }),
            make_signed(&ws, &g1, 1_005, 0, EventBody::ThresholdGovernanceProposalCreated {
                proposal_id: "prop_1".to_owned(),
                action: action.clone(),
                governance_epoch: 1,
                expires_at_ms: 5_000,
            }),
            make_signed(&ws, &g1, 2_000, 0, EventBody::ThresholdGovernanceShareSubmitted {
                proposal_id: "prop_1".to_owned(),
                guardian_device_id: g1.clone(),
                commitment_and_share: shares[0].clone(),
                governance_epoch: 1,
            }),
        ];
        state.apply_batch(&batch).expect("base batch");

        if extra_invalid_finalize {
            prop_assert_eq!(lean_resp.get("ok").and_then(Value::as_bool), Some(false));
            let fin_ev = make_signed(&ws, &g1, 2_010, 0, EventBody::ThresholdGovernanceFinalized {
                proposal_id: "prop_1".to_owned(),
                action,
                aggregate_signature: agg_sig,
                governance_epoch: 1,
            });
            let rep = state.apply_batch(&[fin_ev]).expect("apply");
            prop_assert!(rep.applied_events.is_empty());
            prop_assert_eq!(state.threshold_governance_epoch, 1);
        } else {
            prop_assert_eq!(lean_resp.get("ok").and_then(Value::as_bool), Some(true));
            prop_assert_eq!(lean_resp.get("finalizedCount").and_then(Value::as_u64), Some(1));
            prop_assert_eq!(lean_resp.get("activeEpoch").and_then(Value::as_u64), Some(2));
            let s2 = make_signed(&ws, &g2, 2_010, 0, EventBody::ThresholdGovernanceShareSubmitted {
                proposal_id: "prop_1".to_owned(),
                guardian_device_id: g2.clone(),
                commitment_and_share: shares[1].clone(),
                governance_epoch: 1,
            });
            let fin_ev = make_signed(&ws, &g1, 2_020, 0, EventBody::ThresholdGovernanceFinalized {
                proposal_id: "prop_1".to_owned(),
                action,
                aggregate_signature: agg_sig,
                governance_epoch: 1,
            });
            let rep = state.apply_batch(&[s2, fin_ev]).expect("apply");
            prop_assert_eq!(rep.applied_events.len(), 2);
            prop_assert_eq!(state.threshold_governance_epoch, 2);
        }
    }
}
