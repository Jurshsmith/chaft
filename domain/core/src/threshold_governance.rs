use std::collections::{HashMap, HashSet};

use chaft_crypto::{
    threshold_governance_proposal_signing_bytes, validate_ed25519_verifying_key,
    verify_threshold_aggregate_signature,
};
use chaft_types::{
    DeviceId, EventBody, SignedEvent, THRESHOLD_GOVERNANCE_COMMITMENT_AND_SHARE_MAX_BYTES,
    THRESHOLD_GOVERNANCE_MAX_GUARDIANS, THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES,
    THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES, ThresholdGovernanceAction, WorkspaceId,
    WorkspaceRole,
};

use crate::{
    AuthorizationError,
    validation::{
        Action, require_role, validate_event_payload_size, validate_event_text_required,
        validate_event_text_size,
    },
};

#[derive(Debug, Clone)]
pub(crate) struct ThresholdGovernancePolicyState {
    pub policy_id: String,
    pub threshold: u32,
    pub guardian_set: HashSet<DeviceId>,
    pub group_verifying_key: [u8; 32],
}

#[derive(Debug, Clone)]
pub(crate) struct ThresholdGovernanceProposalState {
    pub action: ThresholdGovernanceAction,
    pub governance_epoch: u64,
    pub expires_at_ms: i64,
    pub submitted_shares: HashMap<DeviceId, Vec<u8>>,
    pub finalized: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ThresholdGovernanceIndex {
    pub active_epoch: u64,
    pub policy: Option<ThresholdGovernancePolicyState>,
    pub proposals: HashMap<String, ThresholdGovernanceProposalState>,
    pub recovery_authorizations: HashMap<DeviceId, Vec<u8>>,
    pub effective_root_owner_device_id: Option<DeviceId>,
}

pub(crate) struct GovernanceValidationContext<'a> {
    pub workspace_id: &'a WorkspaceId,
    pub roles: &'a HashMap<DeviceId, WorkspaceRole>,
    pub root_seen: bool,
}

impl<'a> GovernanceValidationContext<'a> {
    fn require_rooted_member(
        &self,
        device_id: &DeviceId,
    ) -> Result<WorkspaceRole, AuthorizationError> {
        if !self.root_seen {
            return Err(AuthorizationError::MissingWorkspaceRoot);
        }
        self.roles
            .get(device_id)
            .copied()
            .ok_or_else(|| AuthorizationError::NotAMember {
                device_id: device_id.clone(),
            })
    }
}

pub(crate) fn authorize_threshold_governance_event(
    gov: &ThresholdGovernanceIndex,
    ctx: &GovernanceValidationContext<'_>,
    event: &SignedEvent,
) -> Result<(), AuthorizationError> {
    match &event.event.body {
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id,
            threshold,
            guardian_device_ids,
            group_verifying_key,
            guardian_public_shares,
            governance_epoch,
        } => {
            let author_role = ctx.require_rooted_member(&event.event.author_device_id)?;
            require_role(author_role, Action::ManagePrivilegedRoles)?;

            validate_event_text_required("threshold governance policy ID", policy_id)?;
            validate_event_text_size(
                "threshold governance policy ID",
                policy_id,
                THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES,
            )?;

            if *governance_epoch <= gov.active_epoch {
                return Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
                    expected_min_or_exact: gov.active_epoch.saturating_add(1),
                    actual: *governance_epoch,
                });
            }

            if guardian_device_ids.is_empty()
                || *threshold == 0
                || (*threshold as usize) > guardian_device_ids.len()
            {
                return Err(AuthorizationError::ThresholdGovernanceInvalidThreshold {
                    threshold: *threshold,
                    guardian_count: guardian_device_ids.len(),
                });
            }
            if guardian_device_ids.len() > THRESHOLD_GOVERNANCE_MAX_GUARDIANS {
                return Err(AuthorizationError::EventItemCountTooLarge {
                    label: "threshold governance guardians",
                    actual_count: guardian_device_ids.len(),
                    max_count: THRESHOLD_GOVERNANCE_MAX_GUARDIANS,
                });
            }

            let mut seen_guardians = HashSet::with_capacity(guardian_device_ids.len());
            for guardian_device_id in guardian_device_ids {
                if !seen_guardians.insert(guardian_device_id.clone()) {
                    return Err(AuthorizationError::ThresholdGovernanceDuplicateGuardian {
                        device_id: guardian_device_id.clone(),
                    });
                }
                ctx.require_rooted_member(guardian_device_id)?;
            }

            validate_ed25519_verifying_key(group_verifying_key).map_err(|_| {
                AuthorizationError::ThresholdGovernanceInvalidCryptographicMaterial {
                    label: "group verifying key",
                }
            })?;

            if guardian_public_shares.len() != guardian_device_ids.len() {
                return Err(
                    AuthorizationError::ThresholdGovernanceInvalidCryptographicMaterial {
                        label: "guardian public shares count mismatch",
                    },
                );
            }
            for share_pk in guardian_public_shares {
                validate_ed25519_verifying_key(share_pk).map_err(|_| {
                    AuthorizationError::ThresholdGovernanceInvalidCryptographicMaterial {
                        label: "guardian public share",
                    }
                })?;
            }

            Ok(())
        }
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id,
            action,
            governance_epoch,
            expires_at_ms,
        } => {
            let author_role = ctx.require_rooted_member(&event.event.author_device_id)?;
            let policy = gov
                .policy
                .as_ref()
                .ok_or(AuthorizationError::ThresholdGovernancePolicyMissing)?;
            if *governance_epoch != gov.active_epoch {
                return Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
                    expected_min_or_exact: gov.active_epoch,
                    actual: *governance_epoch,
                });
            }
            if author_role != WorkspaceRole::Owner
                && !policy.guardian_set.contains(&event.event.author_device_id)
            {
                return Err(AuthorizationError::ThresholdGovernanceUnauthorizedActor {
                    device_id: event.event.author_device_id.clone(),
                });
            }

            validate_event_text_required("threshold governance proposal ID", proposal_id)?;
            validate_event_text_size(
                "threshold governance proposal ID",
                proposal_id,
                THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
            )?;
            if gov.proposals.contains_key(proposal_id) {
                return Err(
                    AuthorizationError::ThresholdGovernanceProposalAlreadyExists {
                        proposal_id: proposal_id.clone(),
                    },
                );
            }
            if *expires_at_ms <= 0 {
                return Err(AuthorizationError::ThresholdGovernanceProposalExpired {
                    proposal_id: proposal_id.clone(),
                });
            }
            validate_action_preconditions(ctx, action)
        }
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id,
            guardian_device_id,
            commitment_and_share,
            governance_epoch,
        } => {
            ctx.require_rooted_member(&event.event.author_device_id)?;
            if &event.event.author_device_id != guardian_device_id {
                return Err(AuthorizationError::ThresholdGovernanceUnauthorizedActor {
                    device_id: event.event.author_device_id.clone(),
                });
            }

            let policy = gov
                .policy
                .as_ref()
                .ok_or(AuthorizationError::ThresholdGovernancePolicyMissing)?;
            if *governance_epoch != gov.active_epoch {
                return Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
                    expected_min_or_exact: gov.active_epoch,
                    actual: *governance_epoch,
                });
            }
            if !policy.guardian_set.contains(guardian_device_id) {
                return Err(AuthorizationError::ThresholdGovernanceUnauthorizedActor {
                    device_id: guardian_device_id.clone(),
                });
            }

            let proposal = gov.proposals.get(proposal_id).ok_or_else(|| {
                AuthorizationError::ThresholdGovernanceProposalNotFound {
                    proposal_id: proposal_id.clone(),
                }
            })?;
            if proposal.finalized {
                return Err(
                    AuthorizationError::ThresholdGovernanceProposalAlreadyFinalized {
                        proposal_id: proposal_id.clone(),
                    },
                );
            }
            if proposal.governance_epoch != *governance_epoch {
                return Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
                    expected_min_or_exact: proposal.governance_epoch,
                    actual: *governance_epoch,
                });
            }
            if event.event.timestamp.physical_ms > proposal.expires_at_ms {
                return Err(AuthorizationError::ThresholdGovernanceProposalExpired {
                    proposal_id: proposal_id.clone(),
                });
            }
            if proposal.submitted_shares.contains_key(guardian_device_id) {
                return Err(AuthorizationError::ThresholdGovernanceDuplicateShare {
                    proposal_id: proposal_id.clone(),
                    guardian_device_id: guardian_device_id.clone(),
                });
            }
            if commitment_and_share.is_empty() {
                return Err(AuthorizationError::EventPayloadRequired {
                    label: "threshold governance commitment_and_share",
                });
            }
            validate_event_payload_size(
                "threshold governance commitment_and_share",
                commitment_and_share,
                THRESHOLD_GOVERNANCE_COMMITMENT_AND_SHARE_MAX_BYTES,
            )?;

            Ok(())
        }
        EventBody::ThresholdGovernanceFinalized {
            proposal_id,
            action,
            aggregate_signature,
            governance_epoch,
        } => {
            ctx.require_rooted_member(&event.event.author_device_id)?;
            let policy = gov
                .policy
                .as_ref()
                .ok_or(AuthorizationError::ThresholdGovernancePolicyMissing)?;
            if *governance_epoch != gov.active_epoch {
                return Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
                    expected_min_or_exact: gov.active_epoch,
                    actual: *governance_epoch,
                });
            }
            let proposal = gov.proposals.get(proposal_id).ok_or_else(|| {
                AuthorizationError::ThresholdGovernanceProposalNotFound {
                    proposal_id: proposal_id.clone(),
                }
            })?;
            if proposal.finalized {
                return Err(
                    AuthorizationError::ThresholdGovernanceProposalAlreadyFinalized {
                        proposal_id: proposal_id.clone(),
                    },
                );
            }
            if proposal.governance_epoch != *governance_epoch {
                return Err(AuthorizationError::ThresholdGovernanceEpochStaleOrInvalid {
                    expected_min_or_exact: proposal.governance_epoch,
                    actual: *governance_epoch,
                });
            }
            if &proposal.action != action {
                return Err(
                    AuthorizationError::ThresholdGovernanceProposalActionMismatch {
                        proposal_id: proposal_id.clone(),
                    },
                );
            }
            if event.event.timestamp.physical_ms > proposal.expires_at_ms {
                return Err(AuthorizationError::ThresholdGovernanceProposalExpired {
                    proposal_id: proposal_id.clone(),
                });
            }

            let active_share_count = proposal
                .submitted_shares
                .keys()
                .filter(|guardian_id| {
                    policy.guardian_set.contains(*guardian_id)
                        && ctx.roles.contains_key(*guardian_id)
                })
                .count();
            if active_share_count < policy.threshold as usize {
                return Err(AuthorizationError::ThresholdGovernanceInsufficientShares {
                    proposal_id: proposal_id.clone(),
                    actual: active_share_count,
                    required: policy.threshold,
                });
            }

            validate_action_preconditions(ctx, action)?;

            let signing_bytes = threshold_governance_proposal_signing_bytes(
                ctx.workspace_id,
                proposal_id,
                *governance_epoch,
                action,
            );
            verify_threshold_aggregate_signature(
                &policy.group_verifying_key,
                &signing_bytes,
                aggregate_signature,
            )
            .map_err(|_| {
                AuthorizationError::ThresholdGovernanceInvalidAggregateSignature {
                    proposal_id: proposal_id.clone(),
                }
            })?;

            Ok(())
        }
        _ => Ok(()),
    }
}

fn validate_action_preconditions(
    ctx: &GovernanceValidationContext<'_>,
    action: &ThresholdGovernanceAction,
) -> Result<(), AuthorizationError> {
    match action {
        ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id,
        } => {
            ctx.require_rooted_member(new_owner_device_id)?;
            Ok(())
        }
        ThresholdGovernanceAction::EmergencyGuardianRecovery {
            target_device_id,
            recovery_public_key,
        } => {
            ctx.require_rooted_member(target_device_id)?;
            validate_ed25519_verifying_key(recovery_public_key).map_err(|_| {
                AuthorizationError::ThresholdGovernanceInvalidCryptographicMaterial {
                    label: "emergency recovery public key",
                }
            })?;
            Ok(())
        }
    }
}

pub(crate) fn apply_authorized_threshold_governance(
    gov: &mut ThresholdGovernanceIndex,
    roles: &mut HashMap<DeviceId, WorkspaceRole>,
    event: &SignedEvent,
) {
    match &event.event.body {
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id,
            threshold,
            guardian_device_ids,
            group_verifying_key,
            governance_epoch,
            ..
        } => {
            let mut group_vk = [0u8; 32];
            if group_verifying_key.len() == 32 {
                group_vk.copy_from_slice(group_verifying_key);
            }
            let guardian_set = guardian_device_ids.iter().cloned().collect();
            gov.active_epoch = *governance_epoch;
            gov.policy = Some(ThresholdGovernancePolicyState {
                policy_id: policy_id.clone(),
                threshold: *threshold,
                guardian_set,
                group_verifying_key: group_vk,
            });
        }
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id,
            action,
            governance_epoch,
            expires_at_ms,
        } => {
            gov.proposals.insert(
                proposal_id.clone(),
                ThresholdGovernanceProposalState {
                    action: action.clone(),
                    governance_epoch: *governance_epoch,
                    expires_at_ms: *expires_at_ms,
                    submitted_shares: HashMap::new(),
                    finalized: false,
                },
            );
        }
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id,
            guardian_device_id,
            commitment_and_share,
            ..
        } => {
            if let Some(proposal) = gov.proposals.get_mut(proposal_id) {
                proposal
                    .submitted_shares
                    .insert(guardian_device_id.clone(), commitment_and_share.clone());
            }
        }
        EventBody::ThresholdGovernanceFinalized {
            proposal_id,
            action,
            ..
        } => {
            if let Some(proposal) = gov.proposals.get_mut(proposal_id) {
                proposal.finalized = true;
            }
            match action {
                ThresholdGovernanceAction::TransferRootOwnership {
                    new_owner_device_id,
                } => {
                    roles.insert(new_owner_device_id.clone(), WorkspaceRole::Owner);
                    gov.effective_root_owner_device_id = Some(new_owner_device_id.clone());
                }
                ThresholdGovernanceAction::EmergencyGuardianRecovery {
                    target_device_id,
                    recovery_public_key,
                } => {
                    gov.recovery_authorizations
                        .insert(target_device_id.clone(), recovery_public_key.clone());
                }
            }
            gov.active_epoch = gov.active_epoch.saturating_add(1);
        }
        _ => {}
    }
}

pub(crate) fn apply_member_removed_to_governance(
    gov: &mut ThresholdGovernanceIndex,
    removed_device_id: &DeviceId,
) {
    gov.recovery_authorizations.remove(removed_device_id);
    for proposal in gov.proposals.values_mut() {
        if !proposal.finalized {
            proposal.submitted_shares.remove(removed_device_id);
        }
    }
}
