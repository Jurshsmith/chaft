#![allow(clippy::unwrap_used, clippy::panic)]

use chaft_core::{AuthorizationError, WorkspaceState, authorize_event_with_history};
use chaft_crypto::{
    FrostCommitmentAndShare, frost_aggregate, frost_commit, frost_keygen_dealer, frost_sign_share,
    frost_verify_share, frost_verify_vss_share, threshold_governance_proposal_signing_bytes,
    verify_threshold_aggregate_signature,
};
use chaft_identity::{DeviceIdentity, verify_self_contained_event};
use chaft_runtime::LocalRuntime;
use chaft_store::EventStore;
use chaft_types::{
    DeviceId, EventBody, SIGNABLE_EVENT_SCHEMA_VERSION_V2, SignableEvent, SignedEvent,
    ThresholdGovernanceAction, WorkspaceId, WorkspaceRole,
};

fn sign_v2_event(
    identity: &DeviceIdentity,
    workspace_id: &WorkspaceId,
    parents: Vec<chaft_types::EventId>,
    body: EventBody,
) -> SignedEvent {
    let mut signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        identity.device_id().clone(),
        body,
    )
    .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
    signable.parents = parents;
    let signed = identity.sign_event(signable);
    verify_self_contained_event(&signed).unwrap();
    signed
}

#[test]
fn runtime_end_to_end_async_frost_transfer_root_ownership_and_recovery() {
    let owner_dir = tempfile::tempdir().unwrap();
    let g1_dir = tempfile::tempdir().unwrap();
    let g2_dir = tempfile::tempdir().unwrap();
    let g3_dir = tempfile::tempdir().unwrap();

    let owner_rt = LocalRuntime::open(owner_dir.path(), None).unwrap();
    let g1_rt = LocalRuntime::open(g1_dir.path(), None).unwrap();
    let g2_rt = LocalRuntime::open(g2_dir.path(), None).unwrap();
    let g3_rt = LocalRuntime::open(g3_dir.path(), None).unwrap();

    let created = owner_rt
        .create_workspace("Threshold Governance Workspace", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id.clone());

    let g1_id = g1_rt.device_id().clone();
    let g2_id = g2_rt.device_id().clone();
    let g3_id = g3_rt.device_id().clone();

    owner_rt
        .invite_member(workspace_id.clone(), g1_id.clone(), WorkspaceRole::Admin)
        .unwrap();
    owner_rt
        .invite_member(workspace_id.clone(), g2_id.clone(), WorkspaceRole::Member)
        .unwrap();
    owner_rt
        .invite_member(workspace_id.clone(), g3_id.clone(), WorkspaceRole::Member)
        .unwrap();

    let owner_identity =
        DeviceIdentity::load_or_generate_with_passphrase(&owner_rt.paths().identity_file, None)
            .unwrap();
    let g1_identity =
        DeviceIdentity::load_or_generate_with_passphrase(&g1_rt.paths().identity_file, None)
            .unwrap();
    let g2_identity =
        DeviceIdentity::load_or_generate_with_passphrase(&g2_rt.paths().identity_file, None)
            .unwrap();
    let g3_identity =
        DeviceIdentity::load_or_generate_with_passphrase(&g3_rt.paths().identity_file, None)
            .unwrap();

    let owner_store = EventStore::open(owner_rt.event_store_path()).unwrap();
    let mut history = owner_store
        .list_servable_events_for_workspace(&workspace_id.0)
        .unwrap();
    let head = vec![history.last().unwrap().event_id.clone()];

    // 1. Trusted dealer Feldman VSS keygen for 2-of-3 guardians.
    let pkg = frost_keygen_dealer(2, 3).unwrap();
    for share in &pkg.shares {
        frost_verify_vss_share(share.index, &share.public_share, &pkg.commitments).unwrap();
    }

    let guardians = vec![g1_id.clone(), g2_id.clone(), g3_id.clone()];
    let policy_event = sign_v2_event(
        &owner_identity,
        &workspace_id,
        head,
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id: "pol_2_of_3".to_owned(),
            threshold: 2,
            guardian_device_ids: guardians,
            group_verifying_key: pkg.group_verifying_key.to_vec(),
            guardian_public_shares: pkg.shares.iter().map(|s| s.public_share.to_vec()).collect(),
            governance_epoch: 1,
        },
    );
    authorize_event_with_history(&history, &policy_event).unwrap();
    owner_store.append_event(&policy_event).unwrap();
    history.push(policy_event.clone());

    // 2. Guardian 1 creates proposal for TransferRootOwnership -> g1_id.
    let transfer_action = ThresholdGovernanceAction::TransferRootOwnership {
        new_owner_device_id: g1_id.clone(),
    };
    let transfer_proposal_id = "prop_transfer_root_1";
    let proposal_event = sign_v2_event(
        &g1_identity,
        &workspace_id,
        vec![policy_event.event_id.clone()],
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: transfer_proposal_id.to_owned(),
            action: transfer_action.clone(),
            governance_epoch: 1,
            expires_at_ms: i64::MAX / 2,
        },
    );
    authorize_event_with_history(&history, &proposal_event).unwrap();
    owner_store.append_event(&proposal_event).unwrap();
    history.push(proposal_event.clone());

    // 3. Asynchronous 2-of-3 signing by offline guardians g1 and g3 (skipping g2).
    let signing_bytes = threshold_governance_proposal_signing_bytes(
        &workspace_id,
        transfer_proposal_id,
        1,
        &transfer_action,
    );
    let (n1, c1) = frost_commit(1).unwrap();
    let (n3, c3) = frost_commit(3).unwrap();
    let commitments_fwd = vec![c1.clone(), c3.clone()];
    let commitments_rev = vec![c3.clone(), c1.clone()];

    let share1 = frost_sign_share(
        &pkg.shares[0],
        n1,
        &pkg.group_verifying_key,
        &signing_bytes,
        &commitments_fwd,
    )
    .unwrap();
    let share3 = frost_sign_share(
        &pkg.shares[2],
        n3,
        &pkg.group_verifying_key,
        &signing_bytes,
        &commitments_rev,
    )
    .unwrap();

    frost_verify_share(
        1,
        &pkg.shares[0].public_share,
        &pkg.group_verifying_key,
        &signing_bytes,
        &commitments_fwd,
        &share1,
    )
    .unwrap();
    frost_verify_share(
        3,
        &pkg.shares[2].public_share,
        &pkg.group_verifying_key,
        &signing_bytes,
        &commitments_rev,
        &share3,
    )
    .unwrap();

    let payload1 = FrostCommitmentAndShare {
        commitment: c1,
        signature_share: share1.clone(),
        signing_commitments: commitments_fwd.clone(),
    }
    .to_bytes()
    .unwrap();
    let payload3 = FrostCommitmentAndShare {
        commitment: c3,
        signature_share: share3.clone(),
        signing_commitments: commitments_rev.clone(),
    }
    .to_bytes()
    .unwrap();

    // Submit share 3 FIRST (out-of-order across partition).
    let share3_ev = sign_v2_event(
        &g3_identity,
        &workspace_id,
        vec![proposal_event.event_id.clone()],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: transfer_proposal_id.to_owned(),
            guardian_device_id: g3_id,
            commitment_and_share: payload3,
            governance_epoch: 1,
        },
    );
    authorize_event_with_history(&history, &share3_ev).unwrap();
    owner_store.append_event(&share3_ev).unwrap();
    history.push(share3_ev.clone());

    // Attempting finalization with only 1 share (< 2) fails!
    let public_shares = pkg
        .shares
        .iter()
        .map(|s| (s.index, s.public_share))
        .collect::<Vec<_>>();
    let agg_sig = frost_aggregate(
        2,
        &pkg.group_verifying_key,
        &signing_bytes,
        &commitments_rev,
        &[share3, share1],
        Some(&public_shares),
    )
    .unwrap();
    verify_threshold_aggregate_signature(&pkg.group_verifying_key, &signing_bytes, &agg_sig)
        .unwrap();

    let finalize_ev = sign_v2_event(
        &g2_identity,
        &workspace_id,
        vec![share3_ev.event_id.clone()],
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: transfer_proposal_id.to_owned(),
            action: transfer_action,
            aggregate_signature: agg_sig.to_vec(),
            governance_epoch: 1,
        },
    );
    assert!(matches!(
        authorize_event_with_history(&history, &finalize_ev),
        Err(AuthorizationError::ThresholdGovernanceInsufficientShares {
            actual: 1,
            required: 2,
            ..
        })
    ));

    // Now g1's share arrives asynchronously.
    let share1_ev = sign_v2_event(
        &g1_identity,
        &workspace_id,
        vec![proposal_event.event_id.clone()],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: transfer_proposal_id.to_owned(),
            guardian_device_id: g1_id.clone(),
            commitment_and_share: payload1,
            governance_epoch: 1,
        },
    );
    authorize_event_with_history(&history, &share1_ev).unwrap();
    owner_store.append_event(&share1_ev).unwrap();
    history.push(share1_ev.clone());

    // Finalization now succeeds!
    let finalize_ev = sign_v2_event(
        &g2_identity,
        &workspace_id,
        vec![share3_ev.event_id.clone(), share1_ev.event_id.clone()],
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: transfer_proposal_id.to_owned(),
            action: ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id: g1_id.clone(),
            },
            aggregate_signature: agg_sig.to_vec(),
            governance_epoch: 1,
        },
    );
    authorize_event_with_history(&history, &finalize_ev).unwrap();
    owner_store.append_event(&finalize_ev).unwrap();
    history.push(finalize_ev.clone());

    // Verify LocalRuntime member page sees g1_id promoted to Owner!
    let member_page = owner_rt
        .list_workspace_member_page(workspace_id.clone(), 0, 16)
        .unwrap();
    let g1_member = member_page
        .members
        .iter()
        .find(|m| m.device_id == g1_id.0)
        .unwrap();
    assert_eq!(g1_member.role, WorkspaceRole::Owner);

    // 4. Stale share from epoch 1 is rejected after finalization incremented epoch to 2!
    let stale_share = sign_v2_event(
        &g2_identity,
        &workspace_id,
        vec![finalize_ev.event_id.clone()],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: transfer_proposal_id.to_owned(),
            guardian_device_id: g2_id.clone(),
            commitment_and_share: vec![1, 2, 3],
            governance_epoch: 1,
        },
    );
    assert!(matches!(
        authorize_event_with_history(&history, &stale_share),
        Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
            expected_min_or_exact: 2,
            actual: 1
        })
    ));

    // 5. Epoch 2: EmergencyGuardianRecovery with subset {g1, g2} succeeds and advances epoch to 3!
    let recovery_pk = frost_keygen_dealer(1, 1)
        .unwrap()
        .group_verifying_key
        .to_vec();
    let recovery_action = ThresholdGovernanceAction::EmergencyGuardianRecovery {
        target_device_id: DeviceId(created.owner_device_id.clone()),
        recovery_public_key: recovery_pk.clone(),
    };
    let recovery_proposal_id = "prop_recovery_2";
    let rec_prop_ev = sign_v2_event(
        &g2_identity,
        &workspace_id,
        vec![finalize_ev.event_id.clone()],
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: recovery_proposal_id.to_owned(),
            action: recovery_action.clone(),
            governance_epoch: 2,
            expires_at_ms: i64::MAX / 2,
        },
    );
    authorize_event_with_history(&history, &rec_prop_ev).unwrap();
    owner_store.append_event(&rec_prop_ev).unwrap();
    history.push(rec_prop_ev.clone());

    let rec_msg = threshold_governance_proposal_signing_bytes(
        &workspace_id,
        recovery_proposal_id,
        2,
        &recovery_action,
    );
    let (rn1, rc1) = frost_commit(1).unwrap();
    let (rn2, rc2) = frost_commit(2).unwrap();
    let r_comms = vec![rc1.clone(), rc2.clone()];
    let rs1 = frost_sign_share(
        &pkg.shares[0],
        rn1,
        &pkg.group_verifying_key,
        &rec_msg,
        &r_comms,
    )
    .unwrap();
    let rs2 = frost_sign_share(
        &pkg.shares[1],
        rn2,
        &pkg.group_verifying_key,
        &rec_msg,
        &r_comms,
    )
    .unwrap();
    let r_sig = frost_aggregate(
        2,
        &pkg.group_verifying_key,
        &rec_msg,
        &r_comms,
        &[rs1.clone(), rs2.clone()],
        Some(&public_shares),
    )
    .unwrap();

    let rs1_ev = sign_v2_event(
        &g1_identity,
        &workspace_id,
        vec![rec_prop_ev.event_id.clone()],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: recovery_proposal_id.to_owned(),
            guardian_device_id: g1_id,
            commitment_and_share: FrostCommitmentAndShare {
                commitment: rc1,
                signature_share: rs1,
                signing_commitments: r_comms.clone(),
            }
            .to_bytes()
            .unwrap(),
            governance_epoch: 2,
        },
    );
    let rs2_ev = sign_v2_event(
        &g2_identity,
        &workspace_id,
        vec![rec_prop_ev.event_id.clone()],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: recovery_proposal_id.to_owned(),
            guardian_device_id: g2_id,
            commitment_and_share: FrostCommitmentAndShare {
                commitment: rc2,
                signature_share: rs2,
                signing_commitments: r_comms,
            }
            .to_bytes()
            .unwrap(),
            governance_epoch: 2,
        },
    );
    history.push(rs1_ev.clone());
    history.push(rs2_ev.clone());
    owner_store.append_event(&rs1_ev).unwrap();
    owner_store.append_event(&rs2_ev).unwrap();

    let rec_fin_ev = sign_v2_event(
        &g3_identity,
        &workspace_id,
        vec![rs1_ev.event_id, rs2_ev.event_id],
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: recovery_proposal_id.to_owned(),
            action: recovery_action,
            aggregate_signature: r_sig.to_vec(),
            governance_epoch: 2,
        },
    );
    authorize_event_with_history(&history, &rec_fin_ev).unwrap();
    owner_store.append_event(&rec_fin_ev).unwrap();
    history.push(rec_fin_ev);

    // Permuted batch replay produces identical state with epoch = 3 and recovery key recorded.
    let mut rev_history = history.clone();
    rev_history.reverse();
    let mut state_fwd = WorkspaceState::new(workspace_id.clone());
    state_fwd.apply_batch(&history).unwrap();
    let mut state_rev = WorkspaceState::new(workspace_id);
    state_rev.apply_batch(&rev_history).unwrap();

    assert_eq!(state_fwd.applied_events, state_rev.applied_events);
    assert_eq!(state_fwd.threshold_governance_epoch, 3);
    assert_eq!(
        state_fwd
            .threshold_recovery_keys
            .get(&DeviceId(created.owner_device_id)),
        Some(&recovery_pk)
    );
    assert_eq!(owner_rt.list_workspaces().unwrap().len(), 1);
}

#[test]
fn sec_r06_malicious_share_does_not_dos_aggregation() {
    let dir = tempfile::tempdir().unwrap();
    let owner_rt = LocalRuntime::open(dir.path(), None).unwrap();
    let created = owner_rt
        .create_workspace("SEC-R06 Threshold DoS", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let g1_id = owner_rt.device_id().clone();
    let g2_identity = DeviceIdentity::generate();
    let g3_identity = DeviceIdentity::generate();
    let g2_id = g2_identity.device_id().clone();
    let g3_id = g3_identity.device_id().clone();

    owner_rt
        .invite_member(workspace_id.clone(), g2_id.clone(), WorkspaceRole::Admin)
        .unwrap();
    owner_rt
        .invite_member(workspace_id.clone(), g3_id.clone(), WorkspaceRole::Admin)
        .unwrap();

    let pkg = frost_keygen_dealer(2, 3).unwrap();
    let guardians = vec![g1_id.clone(), g2_id.clone(), g3_id.clone()];
    owner_rt
        .configure_threshold_governance_policy(
            workspace_id.clone(),
            "policy_sec_r06".to_owned(),
            2,
            guardians.clone(),
            pkg.group_verifying_key.to_vec(),
            pkg.shares.iter().map(|s| s.public_share.to_vec()).collect(),
            1,
        )
        .unwrap();

    let target_new_owner = g2_id.clone();
    let action = ThresholdGovernanceAction::TransferRootOwnership {
        new_owner_device_id: target_new_owner,
    };
    let proposal_id = "prop_sec_r06".to_owned();
    let proposal = owner_rt
        .create_threshold_governance_proposal(
            workspace_id.clone(),
            proposal_id.clone(),
            action.clone(),
            1,
            i64::MAX / 2,
        )
        .unwrap();

    // 1. Inject malformed share bytes from guardian 1 AND a competing mismatched session from guardian 2.
    let owner_store = EventStore::open(&owner_rt.paths().event_store).unwrap();
    let g1_identity = DeviceIdentity::load_from_file(&owner_rt.paths().identity_file).unwrap();
    let bad_bytes_ev = sign_v2_event(
        &g1_identity,
        &workspace_id,
        vec![chaft_types::EventId(proposal.event_id.clone())],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.clone(),
            guardian_device_id: g1_id,
            commitment_and_share: vec![1, 2, 3, 4],
            governance_epoch: 1,
        },
    );
    owner_store.append_event(&bad_bytes_ev).unwrap();

    let msg = threshold_governance_proposal_signing_bytes(&workspace_id, &proposal_id, 1, &action);
    let (rogue_n, rogue_c) = frost_commit(2).unwrap();
    let rogue_share = frost_sign_share(
        &pkg.shares[1],
        rogue_n,
        &pkg.group_verifying_key,
        &msg,
        std::slice::from_ref(&rogue_c),
    )
    .unwrap();
    let rogue_ev = sign_v2_event(
        &g2_identity,
        &workspace_id,
        vec![bad_bytes_ev.event_id.clone()],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.clone(),
            guardian_device_id: g2_id.clone(),
            commitment_and_share: FrostCommitmentAndShare {
                commitment: rogue_c.clone(),
                signature_share: rogue_share,
                signing_commitments: vec![rogue_c],
            }
            .to_bytes()
            .unwrap(),
            governance_epoch: 1,
        },
    );
    owner_store.append_event(&rogue_ev).unwrap();

    // 2. Submit two honest shares from g2 and g3 in the canonical signing session.
    let (n2, c2) = frost_commit(2).unwrap();
    let (n3, c3) = frost_commit(3).unwrap();
    let comms = vec![c2.clone(), c3.clone()];
    let s2 = frost_sign_share(&pkg.shares[1], n2, &pkg.group_verifying_key, &msg, &comms).unwrap();
    let s3 = frost_sign_share(&pkg.shares[2], n3, &pkg.group_verifying_key, &msg, &comms).unwrap();

    let s2_ev = sign_v2_event(
        &g2_identity,
        &workspace_id,
        vec![chaft_types::EventId(proposal.event_id.clone())],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.clone(),
            guardian_device_id: g2_id,
            commitment_and_share: FrostCommitmentAndShare {
                commitment: c2,
                signature_share: s2,
                signing_commitments: comms.clone(),
            }
            .to_bytes()
            .unwrap(),
            governance_epoch: 1,
        },
    );
    let s3_ev = sign_v2_event(
        &g3_identity,
        &workspace_id,
        vec![chaft_types::EventId(proposal.event_id)],
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.clone(),
            guardian_device_id: g3_id,
            commitment_and_share: FrostCommitmentAndShare {
                commitment: c3,
                signature_share: s3,
                signing_commitments: comms,
            }
            .to_bytes()
            .unwrap(),
            governance_epoch: 1,
        },
    );
    owner_store.append_event(&s2_ev).unwrap();
    owner_store.append_event(&s3_ev).unwrap();

    // Aggregation succeeds despite malformed and mismatched shares in the history.
    let sig = owner_rt
        .aggregate_threshold_governance_shares(workspace_id.clone(), &proposal_id)
        .unwrap();
    let finalized = owner_rt
        .finalize_threshold_governance_proposal(workspace_id, proposal_id, action, sig, 1)
        .unwrap();
    assert_eq!(finalized.next_governance_epoch, 2);
}
