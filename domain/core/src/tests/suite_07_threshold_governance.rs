use chaft_crypto::{
    FrostCommitmentAndShare, FrostKeyPackage, frost_aggregate, frost_commit, frost_keygen_dealer,
    frost_sign_share, threshold_governance_proposal_signing_bytes,
};

use super::*;

fn event_at(
    workspace_id: &WorkspaceId,
    author: &DeviceId,
    physical_ms: i64,
    logical: u32,
    body: EventBody,
) -> SignedEvent {
    let mut ev = SignableEvent::new(workspace_id.clone(), None, author.clone(), body)
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
    ev.timestamp = HybridTimestamp {
        physical_ms,
        logical,
    };
    signed(ev)
}

fn setup_workspace_with_guardians() -> (
    WorkspaceId,
    DeviceId,
    Vec<DeviceId>,
    Vec<SignedEvent>,
    FrostKeyPackage,
) {
    let workspace_id = WorkspaceId::new();
    let owner = DeviceId("dev_owner".to_owned());
    let g1 = DeviceId("dev_g1".to_owned());
    let g2 = DeviceId("dev_g2".to_owned());
    let g3 = DeviceId("dev_g3".to_owned());
    let guardians = vec![g1.clone(), g2.clone(), g3.clone()];

    let history = vec![
        event_at(
            &workspace_id,
            &owner,
            1_000,
            0,
            EventBody::WorkspaceCreated {
                name: "Gov Workspace".to_owned(),
            },
        ),
        event_at(
            &workspace_id,
            &owner,
            1_001,
            0,
            EventBody::MemberInvited {
                invitee_device_id: g1,
                role: WorkspaceRole::Admin,
            },
        ),
        event_at(
            &workspace_id,
            &owner,
            1_002,
            0,
            EventBody::MemberInvited {
                invitee_device_id: g2,
                role: WorkspaceRole::Member,
            },
        ),
        event_at(
            &workspace_id,
            &owner,
            1_003,
            0,
            EventBody::MemberInvited {
                invitee_device_id: g3,
                role: WorkspaceRole::Member,
            },
        ),
    ];

    let pkg = frost_keygen_dealer(2, 3).unwrap();
    (workspace_id, owner, guardians, history, pkg)
}

fn configure_policy_event(
    workspace_id: &WorkspaceId,
    author: &DeviceId,
    physical_ms: i64,
    guardians: &[DeviceId],
    pkg: &FrostKeyPackage,
    governance_epoch: u64,
) -> SignedEvent {
    event_at(
        workspace_id,
        author,
        physical_ms,
        0,
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id: format!("pol_epoch_{governance_epoch}"),
            threshold: u32::from(pkg.threshold),
            guardian_device_ids: guardians.to_vec(),
            group_verifying_key: pkg.group_verifying_key.to_vec(),
            guardian_public_shares: pkg.shares.iter().map(|s| s.public_share.to_vec()).collect(),
            governance_epoch,
        },
    )
}

fn frost_sign_proposal_subset(
    workspace_id: &WorkspaceId,
    proposal_id: &str,
    governance_epoch: u64,
    action: &ThresholdGovernanceAction,
    pkg: &FrostKeyPackage,
    participant_positions: &[usize],
) -> (Vec<Vec<u8>>, Vec<u8>) {
    let msg = threshold_governance_proposal_signing_bytes(
        workspace_id,
        proposal_id,
        governance_epoch,
        action,
    );
    let mut nonces = Vec::new();
    let mut commitments = Vec::new();
    for &pos in participant_positions {
        let (nonce, commitment) = frost_commit(pkg.shares[pos].index).unwrap();
        nonces.push((pos, nonce, commitment.clone()));
        commitments.push(commitment);
    }

    let mut share_payloads = Vec::new();
    let mut sig_shares = Vec::new();
    for (pos, nonce, commitment) in nonces {
        let sig_share = frost_sign_share(
            &pkg.shares[pos],
            nonce,
            &pkg.group_verifying_key,
            &msg,
            &commitments,
        )
        .unwrap();
        let encoded = FrostCommitmentAndShare {
            commitment,
            signature_share: sig_share.clone(),
            signing_commitments: commitments.clone(),
        }
        .to_bytes()
        .unwrap();
        share_payloads.push(encoded);
        sig_shares.push(sig_share);
    }

    let public_shares = pkg
        .shares
        .iter()
        .map(|s| (s.index, s.public_share))
        .collect::<Vec<_>>();
    let aggregate_sig = frost_aggregate(
        pkg.threshold,
        &pkg.group_verifying_key,
        &msg,
        &commitments,
        &sig_shares,
        Some(&public_shares),
    )
    .unwrap();
    (share_payloads, aggregate_sig.to_vec())
}

#[test]
fn only_owner_can_configure_valid_threshold_policy() {
    let (workspace_id, owner, guardians, history, pkg) = setup_workspace_with_guardians();

    // Admin (guardians[0]) cannot configure policy.
    let admin_attempt =
        configure_policy_event(&workspace_id, &guardians[0], 1_100, &guardians, &pkg, 1);
    assert!(matches!(
        authorize_event_with_history(&history, &admin_attempt),
        Err(AuthorizationError::InsufficientRole {
            role: WorkspaceRole::Admin,
            ..
        })
    ));

    // Duplicate guardian rejected.
    let dup_guardians = vec![
        guardians[0].clone(),
        guardians[0].clone(),
        guardians[1].clone(),
    ];
    let dup_attempt = configure_policy_event(&workspace_id, &owner, 1_100, &dup_guardians, &pkg, 1);
    assert!(matches!(
        authorize_event_with_history(&history, &dup_attempt),
        Err(AuthorizationError::ThresholdGovernanceDuplicateGuardian { .. })
    ));

    // Epoch 0 rejected (must be > active_epoch = 0).
    let zero_epoch = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 0);
    assert!(matches!(
        authorize_event_with_history(&history, &zero_epoch),
        Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid { .. })
    ));

    // Valid policy by Owner succeeds.
    let valid = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);
    authorize_event_with_history(&history, &valid).unwrap();
}

#[test]
fn threshold_governance_transfer_root_ownership_enforces_quorum_and_epoch_monotonicity() {
    let (workspace_id, owner, guardians, mut history, pkg) = setup_workspace_with_guardians();
    let policy_ev = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);
    history.push(policy_ev);

    let new_owner = guardians[0].clone();
    let action = ThresholdGovernanceAction::TransferRootOwnership {
        new_owner_device_id: new_owner.clone(),
    };
    let proposal_id = "prop_transfer_1";
    let proposal_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_200,
        0,
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: proposal_id.to_owned(),
            action: action.clone(),
            governance_epoch: 1,
            expires_at_ms: 2_000,
        },
    );
    history.push(proposal_ev);

    let (share_payloads, aggregate_sig) =
        frost_sign_proposal_subset(&workspace_id, proposal_id, 1, &action, &pkg, &[0, 2]);

    // Wrong author trying to submit guardian[0]'s share is rejected.
    let spoofed_share = event_at(
        &workspace_id,
        &guardians[1],
        1_250,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[0].clone(),
            commitment_and_share: share_payloads[0].clone(),
            governance_epoch: 1,
        },
    );
    assert!(matches!(
        authorize_event_with_history(&history, &spoofed_share),
        Err(AuthorizationError::ThresholdGovernanceUnauthorizedActor { .. })
    ));

    // Submit 1st share (< threshold 2).
    let share_0 = event_at(
        &workspace_id,
        &guardians[0],
        1_300,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[0].clone(),
            commitment_and_share: share_payloads[0].clone(),
            governance_epoch: 1,
        },
    );
    history.push(share_0);

    // Duplicate share from guardians[0] is rejected.
    let dup_share_0 = event_at(
        &workspace_id,
        &guardians[0],
        1_305,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[0].clone(),
            commitment_and_share: share_payloads[0].clone(),
            governance_epoch: 1,
        },
    );
    assert!(matches!(
        authorize_event_with_history(&history, &dup_share_0),
        Err(AuthorizationError::ThresholdGovernanceDuplicateShare { .. })
    ));

    // Finalizing with only 1 share (< 2) fails!
    let finalize_ev = event_at(
        &workspace_id,
        &guardians[2],
        1_400,
        0,
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: proposal_id.to_owned(),
            action: action.clone(),
            aggregate_signature: aggregate_sig.clone(),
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

    // Submit 2nd share (guardians[2]).
    let share_2 = event_at(
        &workspace_id,
        &guardians[2],
        1_350,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[2].clone(),
            commitment_and_share: share_payloads[1].clone(),
            governance_epoch: 1,
        },
    );
    history.push(share_2);

    // Tampered aggregate signature fails!
    let mut bad_sig = aggregate_sig.clone();
    bad_sig[0] ^= 0x55;
    let bad_finalize = event_at(
        &workspace_id,
        &guardians[2],
        1_400,
        0,
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: proposal_id.to_owned(),
            action: action.clone(),
            aggregate_signature: bad_sig,
            governance_epoch: 1,
        },
    );
    assert!(matches!(
        authorize_event_with_history(&history, &bad_finalize),
        Err(AuthorizationError::ThresholdGovernanceInvalidAggregateSignature { .. })
    ));

    // Valid finalization succeeds!
    authorize_event_with_history(&history, &finalize_ev).unwrap();
    history.push(finalize_ev);

    let mut state = WorkspaceState::new(workspace_id.clone());
    state.apply_batch(&history).unwrap();
    assert_eq!(
        state.members.get(&new_owner).unwrap().role,
        WorkspaceRole::Owner
    );
    assert_eq!(state.threshold_governance_epoch, 2);
    assert_eq!(
        state.access_index().effective_root_owner_device_id(),
        Some(&new_owner)
    );

    let mut former_owner_delete = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::WorkspaceDeleted {},
    );
    former_owner_delete.parents = vec![history[0].event_id.clone()];
    let former_owner_delete = signed(former_owner_delete);
    assert_eq!(
        authorize_event_with_history(&history, &former_owner_delete),
        Err(AuthorizationError::WorkspaceDeletionPrimaryOwnerRequired)
    );
    let mut concurrent_history = history.clone();
    concurrent_history.push(former_owner_delete);
    assert!(
        !WorkspaceState::new(workspace_id.clone())
            .apply_batch(&concurrent_history)
            .unwrap()
            .applied_events
            .iter()
            .any(|id| id == &concurrent_history.last().unwrap().event_id)
    );
    let mut current_owner_delete = SignableEvent::new(
        workspace_id.clone(),
        None,
        new_owner,
        EventBody::WorkspaceDeleted {},
    );
    current_owner_delete.parents = vec![history.last().unwrap().event_id.clone()];
    authorize_event_with_history(&history, &signed(current_owner_delete)).unwrap();

    // Stale share at epoch 1 after finalization (now epoch 2) is rejected!
    let stale_share_1 = event_at(
        &workspace_id,
        &guardians[1],
        1_450,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[1].clone(),
            commitment_and_share: vec![1, 2, 3],
            governance_epoch: 1,
        },
    );
    assert!(matches!(
        authorize_event_with_history(&history, &stale_share_1),
        Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
            expected_min_or_exact: 2,
            actual: 1
        })
    ));
}

#[test]
fn emergency_recovery_and_bec_out_of_order_convergence() {
    let (workspace_id, owner, guardians, base_history, pkg) = setup_workspace_with_guardians();
    let policy_ev = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);

    let recovery_pk = frost_keygen_dealer(1, 1)
        .unwrap()
        .group_verifying_key
        .to_vec();
    let action = ThresholdGovernanceAction::EmergencyGuardianRecovery {
        target_device_id: owner.clone(),
        recovery_public_key: recovery_pk.clone(),
    };
    let proposal_id = "prop_recovery_1";
    let proposal_ev = event_at(
        &workspace_id,
        &guardians[1],
        1_200,
        0,
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: proposal_id.to_owned(),
            action: action.clone(),
            governance_epoch: 1,
            expires_at_ms: 5_000,
        },
    );

    let (share_payloads, aggregate_sig) =
        frost_sign_proposal_subset(&workspace_id, proposal_id, 1, &action, &pkg, &[1, 2]);
    let share_1 = event_at(
        &workspace_id,
        &guardians[1],
        1_300,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[1].clone(),
            commitment_and_share: share_payloads[0].clone(),
            governance_epoch: 1,
        },
    );
    let share_2 = event_at(
        &workspace_id,
        &guardians[2],
        1_310,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[2].clone(),
            commitment_and_share: share_payloads[1].clone(),
            governance_epoch: 1,
        },
    );
    let finalize_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_400,
        0,
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: proposal_id.to_owned(),
            action,
            aggregate_signature: aggregate_sig,
            governance_epoch: 1,
        },
    );

    // Forward order vs completely reversed arrival order must produce identical materialized state!
    let mut forward = base_history.clone();
    forward.extend([
        policy_ev.clone(),
        proposal_ev.clone(),
        share_1.clone(),
        share_2.clone(),
        finalize_ev.clone(),
    ]);

    let mut reversed = forward.clone();
    reversed.reverse();

    let mut s_fwd = WorkspaceState::new(workspace_id.clone());
    s_fwd.apply_batch(&forward).unwrap();
    let mut s_rev = WorkspaceState::new(workspace_id);
    s_rev.apply_batch(&reversed).unwrap();

    assert_eq!(s_fwd.applied_events, s_rev.applied_events);
    assert_eq!(s_fwd.threshold_governance_epoch, 2);
    assert_eq!(s_rev.threshold_governance_epoch, 2);
    assert_eq!(
        s_fwd.threshold_recovery_keys.get(&owner),
        Some(&recovery_pk)
    );
    assert_eq!(s_fwd.threshold_recovery_keys, s_rev.threshold_recovery_keys);
}

#[test]
fn concurrent_member_removal_dominates_threshold_share_in_bec() {
    let (workspace_id, owner, guardians, mut history, pkg) = setup_workspace_with_guardians();
    let policy_ev = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);
    history.push(policy_ev);

    let action = ThresholdGovernanceAction::TransferRootOwnership {
        new_owner_device_id: guardians[0].clone(),
    };
    let proposal_id = "prop_revoke_race";
    let proposal_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_200,
        0,
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: proposal_id.to_owned(),
            action: action.clone(),
            governance_epoch: 1,
            expires_at_ms: 5_000,
        },
    );
    history.push(proposal_ev);

    let (share_payloads, aggregate_sig) =
        frost_sign_proposal_subset(&workspace_id, proposal_id, 1, &action, &pkg, &[0, 1]);
    let share_0 = event_at(
        &workspace_id,
        &guardians[0],
        1_300,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[0].clone(),
            commitment_and_share: share_payloads[0].clone(),
            governance_epoch: 1,
        },
    );
    let share_1 = event_at(
        &workspace_id,
        &guardians[1],
        1_310,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_id.to_owned(),
            guardian_device_id: guardians[1].clone(),
            commitment_and_share: share_payloads[1].clone(),
            governance_epoch: 1,
        },
    );
    let remove_g1 = event_at(
        &workspace_id,
        &owner,
        1_320,
        0,
        EventBody::MemberRemoved {
            removed_device_id: guardians[1].clone(),
        },
    );
    let finalize_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_400,
        0,
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: proposal_id.to_owned(),
            action,
            aggregate_signature: aggregate_sig,
            governance_epoch: 1,
        },
    );

    // Apply policy & proposal first, then race concurrent shares + finalization against MemberRemoved.
    let mut state_a = WorkspaceState::new(workspace_id.clone());
    state_a.apply_batch(&history).unwrap();
    let mut state_b = state_a.clone();

    let batch_a = vec![
        share_0.clone(),
        share_1.clone(),
        finalize_ev.clone(),
        remove_g1.clone(),
    ];
    let batch_b = vec![remove_g1, finalize_ev.clone(), share_1, share_0];

    let report_a = state_a.apply_batch(&batch_a).unwrap();
    let report_b = state_b.apply_batch(&batch_b).unwrap();

    assert!(!report_a.applied_events.contains(&finalize_ev.event_id));
    assert!(!report_b.applied_events.contains(&finalize_ev.event_id));
    assert_eq!(state_a.applied_events, state_b.applied_events);
    assert_eq!(state_a.threshold_governance_epoch, 1);
    assert_eq!(state_b.threshold_governance_epoch, 1);
    assert_eq!(
        state_a.members.get(&guardians[0]).unwrap().role,
        WorkspaceRole::Admin
    );
    assert!(!state_a.members.contains_key(&guardians[1]));
}

#[test]
fn revoked_guardian_commitment_forged_share_epoch_max_v1_downgrade_and_snapshot_round_trip() {
    let (workspace_id, owner, guardians, mut history, pkg) = setup_workspace_with_guardians();

    // schema_version == 0 and v1 downgrade on ThresholdGovernancePolicyConfigured must fail.
    let mut bad_zero = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);
    bad_zero.event.schema_version = 0;
    assert_eq!(
        WorkspaceState::new(workspace_id.clone()).apply_batch(&[history[0].clone(), bad_zero]),
        Err(CoreError::Authorization(
            AuthorizationError::InvalidSchemaVersion { version: 0 }
        ))
    );

    let mut bad_v1 = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);
    bad_v1.event.schema_version = 1;
    assert_eq!(
        WorkspaceState::new(workspace_id.clone()).apply_batch(&[history[0].clone(), bad_v1]),
        Err(CoreError::Authorization(
            AuthorizationError::InvalidSchemaVersion { version: 1 }
        ))
    );

    let mut bad_v3 = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);
    bad_v3.event.schema_version = 3;
    assert_eq!(
        authorize_event_with_history(&history, &bad_v3),
        Err(AuthorizationError::InvalidSchemaVersion { version: 3 })
    );
    assert_eq!(
        WorkspaceState::new(workspace_id.clone()).apply_batch(&[history[0].clone(), bad_v3]),
        Err(CoreError::Authorization(
            AuthorizationError::InvalidSchemaVersion { version: 3 }
        ))
    );

    // governance_epoch == u64::MAX must be rejected.
    let bad_max_epoch =
        configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, u64::MAX);
    assert!(matches!(
        authorize_event_with_history(&history, &bad_max_epoch),
        Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid { .. })
    ));
    let mut max_test_history = history.clone();
    max_test_history.push(bad_max_epoch.clone());
    let mut max_state = WorkspaceState::new(workspace_id.clone());
    let max_report = max_state.apply_batch(&max_test_history).unwrap();
    assert!(!max_report.applied_events.contains(&bad_max_epoch.event_id));

    // Configure real 2-of-3 policy at epoch 1.
    let policy_ev = configure_policy_event(&workspace_id, &owner, 1_100, &guardians, &pkg, 1);
    let policy_ev_id = policy_ev.event_id.clone();
    history.push(policy_ev);

    // Invalid cryptographic share payload must fail ShareSubmitted.
    let proposal_bad = "prop_bad_share";
    let bad_action = ThresholdGovernanceAction::TransferRootOwnership {
        new_owner_device_id: guardians[0].clone(),
    };
    let prop_bad_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_200,
        0,
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: proposal_bad.to_owned(),
            action: bad_action.clone(),
            expires_at_ms: 9_000_000,
            governance_epoch: 1,
        },
    );
    let bogus_share_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_210,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_bad.to_owned(),
            guardian_device_id: guardians[0].clone(),
            commitment_and_share: vec![0xDE, 0xAD, 0xBE, 0xEF],
            governance_epoch: 1,
        },
    );
    let mut state_bad_share = WorkspaceState::new(workspace_id.clone());
    state_bad_share.apply_batch(&history).unwrap();
    let report_bad = state_bad_share
        .apply_batch(&[prop_bad_ev.clone(), bogus_share_ev.clone()])
        .unwrap();
    assert!(report_bad.applied_events.contains(&prop_bad_ev.event_id));
    assert!(!report_bad.applied_events.contains(&bogus_share_ev.event_id));

    // 3-of-3 signing session with g3 (index 3) revoked must NOT finalize with only g1+g2 shares.
    let proposal_revoked_commit = "prop_revoked_commit";
    let prop_rev_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_300,
        0,
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: proposal_revoked_commit.to_owned(),
            action: bad_action.clone(),
            expires_at_ms: 9_000_000,
            governance_epoch: 1,
        },
    );
    let (share_bytes_rev, agg_sig_rev) = frost_sign_proposal_subset(
        &workspace_id,
        proposal_revoked_commit,
        1,
        &bad_action,
        &pkg,
        &[0, 1, 2],
    );
    let submit_0 = event_at(
        &workspace_id,
        &guardians[0],
        1_310,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_revoked_commit.to_owned(),
            guardian_device_id: guardians[0].clone(),
            commitment_and_share: share_bytes_rev[0].clone(),
            governance_epoch: 1,
        },
    );
    let submit_1 = event_at(
        &workspace_id,
        &guardians[1],
        1_311,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: proposal_revoked_commit.to_owned(),
            guardian_device_id: guardians[1].clone(),
            commitment_and_share: share_bytes_rev[1].clone(),
            governance_epoch: 1,
        },
    );
    let mut remove_g3_signable = SignableEvent::new(
        workspace_id.clone(),
        None,
        owner.clone(),
        EventBody::MemberRemoved {
            removed_device_id: guardians[2].clone(),
        },
    )
    .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
    remove_g3_signable.timestamp = HybridTimestamp {
        physical_ms: 1_315,
        logical: 0,
    };
    remove_g3_signable.parents = vec![policy_ev_id];
    let remove_g3 = signed(remove_g3_signable);
    let finalize_rev = event_at(
        &workspace_id,
        &guardians[0],
        1_320,
        0,
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: proposal_revoked_commit.to_owned(),
            action: bad_action.clone(),
            aggregate_signature: agg_sig_rev,
            governance_epoch: 1,
        },
    );
    state_bad_share
        .apply_batch(&[
            prop_rev_ev,
            submit_0,
            submit_1,
            remove_g3.clone(),
            finalize_rev.clone(),
        ])
        .unwrap();
    assert!(
        !state_bad_share
            .applied_events
            .contains(&finalize_rev.event_id)
    );

    // Valid 2-of-3 transfer to g1, then remove old owner, then TrustSnapshot preserves governance + root transfer.
    let prop_ok = "prop_transfer_ok";
    let (share_bytes_ok, agg_sig_ok) =
        frost_sign_proposal_subset(&workspace_id, prop_ok, 1, &bad_action, &pkg, &[0, 1]);
    let prop_ok_ev = event_at(
        &workspace_id,
        &guardians[0],
        1_400,
        0,
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id: prop_ok.to_owned(),
            action: bad_action.clone(),
            expires_at_ms: 9_000_000,
            governance_epoch: 1,
        },
    );
    let share_ok_0 = event_at(
        &workspace_id,
        &guardians[0],
        1_410,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: prop_ok.to_owned(),
            guardian_device_id: guardians[0].clone(),
            commitment_and_share: share_bytes_ok[0].clone(),
            governance_epoch: 1,
        },
    );
    let share_ok_1 = event_at(
        &workspace_id,
        &guardians[1],
        1_411,
        0,
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id: prop_ok.to_owned(),
            guardian_device_id: guardians[1].clone(),
            commitment_and_share: share_bytes_ok[1].clone(),
            governance_epoch: 1,
        },
    );
    let finalize_ok = event_at(
        &workspace_id,
        &guardians[0],
        1_420,
        0,
        EventBody::ThresholdGovernanceFinalized {
            proposal_id: prop_ok.to_owned(),
            action: bad_action,
            aggregate_signature: agg_sig_ok,
            governance_epoch: 1,
        },
    );
    let demote_old_owner = event_at(
        &workspace_id,
        &guardians[0],
        1_430,
        0,
        EventBody::MemberRoleUpdated {
            member_device_id: owner.clone(),
            role: WorkspaceRole::Member,
        },
    );
    let remove_old_owner = event_at(
        &workspace_id,
        &guardians[0],
        1_440,
        0,
        EventBody::MemberRemoved {
            removed_device_id: owner.clone(),
        },
    );
    history.extend([
        remove_g3,
        prop_ok_ev,
        share_ok_0,
        share_ok_1,
        finalize_ok,
        demote_old_owner,
        remove_old_owner,
    ]);

    let (snapshot, _) = trust_snapshot_from_events(workspace_id.clone(), &history).unwrap();
    assert_eq!(
        snapshot.effective_root_owner_device_id.as_ref(),
        Some(&guardians[0])
    );
    assert_eq!(snapshot.threshold_governance_epoch, Some(2));
    assert!(snapshot.threshold_governance_policy.is_some());
    assert!(snapshot.removed_device_ids.contains(&owner));

    // Under snapshot auth: old owner is removed, and new owner cannot be removed.
    let stale_old_owner_invite = event_at(
        &workspace_id,
        &owner,
        1_500,
        0,
        EventBody::MemberInvited {
            invitee_device_id: DeviceId("dev_unauthorized".to_owned()),
            role: WorkspaceRole::Member,
        },
    );
    assert_eq!(
        authorize_event_with_trust_snapshot(&snapshot, &stale_old_owner_invite),
        Err(AuthorizationError::NotAMember { device_id: owner })
    );
    let remove_new_owner = event_at(
        &workspace_id,
        &guardians[0],
        1_510,
        0,
        EventBody::MemberRemoved {
            removed_device_id: guardians[0].clone(),
        },
    );
    assert_eq!(
        authorize_event_with_trust_snapshot(&snapshot, &remove_new_owner),
        Err(AuthorizationError::WorkspaceRootCannotBeRemoved {
            device_id: guardians[0].clone(),
        })
    );
}
