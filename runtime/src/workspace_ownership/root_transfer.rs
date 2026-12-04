use chaft_core::{ThresholdGovernancePolicyView, ThresholdGovernanceProposalView};
use chaft_types::{
    SIGNABLE_EVENT_SCHEMA_VERSION_V2, THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
    ThresholdGovernanceAction,
};

use super::*;
use crate::{now_unix_ms, runtime_validation::validate_metadata_field_size};

const MAX_REVIEW_PROPOSALS: usize = 8;
const TRANSFER_PROPOSAL_LIFETIME_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRootTransferStatus {
    pub guardian_policy_configured: bool,
    pub active_guardian_count: usize,
    pub required_guardian_count: u32,
    pub proposals: Vec<WorkspaceRootTransfer>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRootTransfer {
    pub device_id: DeviceId,
    pub grant_event_id: EventId,
    pub proposal_id: String,
    pub proposal_event_id: EventId,
    pub expires_at_ms: i64,
    pub governance_epoch: u64,
    pub approved: bool,
    pub verified_guardian_count: Option<usize>,
    pub required_guardian_count: u32,
}

pub(super) struct ExpectedPrimaryTransfer {
    pub device_id: DeviceId,
    pub grant_event_id: EventId,
    pub proposal_id: String,
    pub proposal_event_id: EventId,
}

impl LocalRuntime {
    pub(super) fn workspace_root_transfer_status(
        workspace_id: &WorkspaceId,
        context: &WorkspaceWriteContext,
        outgoing: &[WorkspaceOwnerGrant],
    ) -> WorkspaceRootTransferStatus {
        let Some(policy) = &context.state.threshold_governance_policy else {
            return WorkspaceRootTransferStatus {
                guardian_policy_configured: false,
                active_guardian_count: 0,
                required_guardian_count: 0,
                proposals: Vec::new(),
            };
        };
        let now = wall_clock_ms();
        let mut candidates = context
            .state
            .threshold_governance_proposals
            .values()
            .filter(|proposal| proposal_current(context, proposal, now))
            .filter_map(|proposal| {
                let ThresholdGovernanceAction::TransferRootOwnership {
                    new_owner_device_id,
                } = &proposal.action
                else {
                    return None;
                };
                let grant = outgoing.iter().find(|grant| {
                    grant.acknowledgement_verified && grant.device_id == *new_owner_device_id
                })?;
                Some((proposal, grant))
            })
            .collect::<Vec<_>>();
        candidates.sort_unstable_by(|(left, _), (right, _)| {
            right
                .created_physical_ms
                .cmp(&left.created_physical_ms)
                .then_with(|| left.created_event_id.0.cmp(&right.created_event_id.0))
        });
        let proposals = candidates
            .into_iter()
            .take(MAX_REVIEW_PROPOSALS)
            .map(|(proposal, grant)| {
                Self::workspace_root_transfer_view(workspace_id, context, policy, proposal, grant)
            })
            .collect();
        WorkspaceRootTransferStatus {
            guardian_policy_configured: true,
            active_guardian_count: active_guardian_count(context, policy),
            required_guardian_count: policy.threshold,
            proposals,
        }
    }

    fn workspace_root_transfer_view(
        workspace_id: &WorkspaceId,
        context: &WorkspaceWriteContext,
        policy: &ThresholdGovernancePolicyView,
        proposal: &ThresholdGovernanceProposalView,
        grant: &WorkspaceOwnerGrant,
    ) -> WorkspaceRootTransfer {
        let proof = Self::aggregate_threshold_governance_shares_in_context(
            workspace_id,
            context,
            &proposal.proposal_id,
        );
        let approved = proof.is_ok();
        let verified_guardian_count = match proof {
            Err(RuntimeError::Authorization(
                AuthorizationError::ThresholdGovernanceInsufficientShares { actual, .. },
            )) => Some(actual),
            _ => None,
        };
        WorkspaceRootTransfer {
            device_id: grant.device_id.clone(),
            grant_event_id: grant.grant_event_id.clone(),
            proposal_id: proposal.proposal_id.clone(),
            proposal_event_id: proposal.created_event_id.clone(),
            expires_at_ms: proposal.expires_at_ms,
            governance_epoch: proposal.governance_epoch,
            approved,
            verified_guardian_count,
            required_guardian_count: policy.threshold,
        }
    }

    pub(super) fn propose_workspace_root_transfer(
        &self,
        workspace_id: WorkspaceId,
        context: &WorkspaceWriteContext,
        expected_history: &[EventId],
        device_id: &DeviceId,
        grant_event_id: &EventId,
    ) -> Result<WorkspaceOwnershipResult, RuntimeError> {
        let grant = self.require_acknowledged_transfer_recipient(
            &workspace_id,
            context,
            device_id,
            grant_event_id,
        )?;
        let policy = context
            .state
            .threshold_governance_policy
            .as_ref()
            .ok_or(AuthorizationError::ThresholdGovernancePolicyMissing)?;
        let action = ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id: device_id.clone(),
        };
        let now = wall_clock_ms();
        let existing = context
            .state
            .threshold_governance_proposals
            .values()
            .filter(|proposal| {
                proposal.action == action && proposal_current(context, proposal, now)
            })
            .max_by(|left, right| {
                left.created_physical_ms
                    .cmp(&right.created_physical_ms)
                    .then_with(|| left.created_event_id.0.cmp(&right.created_event_id.0))
            });
        if let Some(proposal) = existing {
            return Ok(WorkspaceOwnershipResult::ProposePrimaryTransfer {
                proposal: Self::workspace_root_transfer_view(
                    &workspace_id,
                    context,
                    policy,
                    proposal,
                    &grant,
                ),
                created: false,
            });
        }
        if active_guardian_count(context, policy) < policy.threshold as usize {
            return Err(RuntimeError::WorkspacePrimaryTransferGuardiansUnavailable);
        }

        let mut entropy = [0u8; 32];
        getrandom::fill(&mut entropy).map_err(|error| std::io::Error::other(error.to_string()))?;
        let proposal_id = format!("prp_{}", blake3::hash(&entropy).to_hex());
        let governance_epoch = context.state.access_index().threshold_governance_epoch();
        let expires_at_ms = now.saturating_add(TRANSFER_PROPOSAL_LIFETIME_MS);
        let event = self.append_ownership_governance_event(
            workspace_id,
            context,
            expected_history,
            EventBody::ThresholdGovernanceProposalCreated {
                proposal_id: proposal_id.clone(),
                action,
                governance_epoch,
                expires_at_ms,
            },
        )?;
        Ok(WorkspaceOwnershipResult::ProposePrimaryTransfer {
            proposal: WorkspaceRootTransfer {
                device_id: grant.device_id,
                grant_event_id: grant.grant_event_id,
                proposal_id,
                proposal_event_id: event.event_id,
                expires_at_ms,
                governance_epoch,
                approved: false,
                verified_guardian_count: Some(0),
                required_guardian_count: policy.threshold,
            },
            created: true,
        })
    }

    pub(super) fn complete_workspace_root_transfer(
        &self,
        workspace_id: WorkspaceId,
        context: &WorkspaceWriteContext,
        expected_history: &[EventId],
        expected: ExpectedPrimaryTransfer,
    ) -> Result<WorkspaceOwnershipResult, RuntimeError> {
        self.require_acknowledged_transfer_recipient(
            &workspace_id,
            context,
            &expected.device_id,
            &expected.grant_event_id,
        )?;
        validate_event_id_reference(&expected.proposal_event_id)?;
        validate_metadata_field_size(
            "ownership proposal ID",
            &expected.proposal_id,
            THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
        )?;
        let action = ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id: expected.device_id.clone(),
        };
        let proposal = context
            .state
            .threshold_governance_proposals
            .get(&expected.proposal_id)
            .filter(|proposal| {
                proposal.created_event_id == expected.proposal_event_id
                    && proposal.action == action
                    && proposal_current(context, proposal, wall_clock_ms())
            })
            .ok_or(RuntimeError::WorkspacePrimaryTransferProposalUnavailable)?;
        let aggregate_signature = Self::aggregate_threshold_governance_shares_in_context(
            &workspace_id,
            context,
            &expected.proposal_id,
        )?;
        let event = self.append_ownership_governance_event(
            workspace_id,
            context,
            expected_history,
            EventBody::ThresholdGovernanceFinalized {
                proposal_id: expected.proposal_id,
                action,
                aggregate_signature,
                governance_epoch: proposal.governance_epoch,
            },
        )?;
        Ok(WorkspaceOwnershipResult::FinalizePrimaryTransfer {
            primary_owner_device_id: expected.device_id,
            event_id: event.event_id,
        })
    }

    fn require_acknowledged_transfer_recipient(
        &self,
        workspace_id: &WorkspaceId,
        context: &WorkspaceWriteContext,
        device_id: &DeviceId,
        grant_event_id: &EventId,
    ) -> Result<WorkspaceOwnerGrant, RuntimeError> {
        let local_device_id = self.identity.device_id();
        if context
            .state
            .access_index()
            .effective_root_owner_device_id()
            != Some(local_device_id)
        {
            return Err(RuntimeError::WorkspacePrimaryOwnerRequired);
        }
        validate_device_id_reference(device_id)?;
        let grant = find_owner_grant(context, grant_event_id, device_id)?;
        if grant.granted_by_device_id != *local_device_id
            || !self.saved_co_owner_acknowledgement(workspace_id, &grant)?
        {
            return Err(RuntimeError::WorkspacePrimaryTransferReceiptRequired);
        }
        Ok(grant)
    }

    fn append_ownership_governance_event(
        &self,
        workspace_id: WorkspaceId,
        context: &WorkspaceWriteContext,
        expected_history: &[EventId],
        body: EventBody,
    ) -> Result<SignedEvent, RuntimeError> {
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            body,
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
        event.parents = context.head_event_ids.clone();
        let event = self.identity.sign_event(event);
        authorize_event_with_history(&context.events, &event)?;
        self.store
            .append_events_atomically_if_workspace_history_matches(
                &workspace_id.0,
                expected_history,
                std::slice::from_ref(&event),
            )?;
        Ok(event)
    }
}

fn active_guardian_count(
    context: &WorkspaceWriteContext,
    policy: &ThresholdGovernancePolicyView,
) -> usize {
    policy
        .guardian_device_ids
        .iter()
        .filter(|device_id| context.state.access_index().role_for(device_id).is_some())
        .count()
}

fn proposal_current(
    context: &WorkspaceWriteContext,
    proposal: &ThresholdGovernanceProposalView,
    now: i64,
) -> bool {
    !proposal.finalized
        && proposal.governance_epoch == context.state.access_index().threshold_governance_epoch()
        && proposal.expires_at_ms >= now
}

fn wall_clock_ms() -> i64 {
    i64::try_from(now_unix_ms()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use chaft_crypto::{
        FrostCommitmentAndShare, frost_commit, frost_keygen_dealer, frost_sign_share,
        threshold_governance_proposal_signing_bytes,
    };

    use super::*;

    #[test]
    fn primary_owner_can_propose_once_without_holding_a_guardian_share() {
        let owner_dir = tempfile::tempdir().unwrap();
        let recipient_dir = tempfile::tempdir().unwrap();
        let guardian_dir = tempfile::tempdir().unwrap();
        let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
        let recipient = LocalRuntime::open(recipient_dir.path(), None).unwrap();
        let guardian = LocalRuntime::open(guardian_dir.path(), None).unwrap();
        let owner_id = owner.device_id().clone();
        let recipient_id = recipient.device_id().clone();
        let workspace_id = WorkspaceId(
            owner
                .create_workspace("Proposal", "general")
                .unwrap()
                .workspace_id,
        );
        let invite = owner
            .invite_member(
                workspace_id.clone(),
                recipient_id.clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
        owner
            .invite_member(
                workspace_id.clone(),
                guardian.device_id().clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
        let WorkspaceOwnershipResult::Grant { grant } = owner
            .workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::Grant {
                    device_id: recipient_id.clone(),
                    expected_membership_event_id: EventId(invite.event_id),
                },
            )
            .unwrap()
        else {
            panic!("expected co-owner grant");
        };
        let propose = || WorkspaceOwnershipCommand::ProposePrimaryTransfer {
            device_id: recipient_id.clone(),
            grant_event_id: grant.grant_event_id.clone(),
        };
        assert!(matches!(
            owner.workspace_ownership(workspace_id.clone(), propose()),
            Err(RuntimeError::WorkspacePrimaryTransferReceiptRequired)
        ));
        for event in owner.workspace_events(&workspace_id).unwrap() {
            recipient.store.append_event(&event).unwrap();
        }
        let WorkspaceOwnershipResult::Acknowledge { receipt, .. } = recipient
            .workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::Acknowledge {
                    grant_event_id: grant.grant_event_id.clone(),
                },
            )
            .unwrap()
        else {
            panic!("expected signed recipient acknowledgement");
        };
        owner
            .workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::Verify {
                    device_id: recipient_id.clone(),
                    grant_event_id: grant.grant_event_id.clone(),
                    receipt,
                },
            )
            .unwrap();
        assert!(matches!(
            owner.workspace_ownership(workspace_id.clone(), propose()),
            Err(RuntimeError::Authorization(
                AuthorizationError::ThresholdGovernancePolicyMissing
            ))
        ));
        let package = frost_keygen_dealer(2, 2).unwrap();
        owner
            .configure_threshold_governance_policy(
                workspace_id.clone(),
                "recipient_and_guardian".into(),
                2,
                vec![recipient_id.clone(), guardian.device_id().clone()],
                package.group_verifying_key.to_vec(),
                package
                    .shares
                    .iter()
                    .map(|share| share.public_share.to_vec())
                    .collect(),
                1,
            )
            .unwrap();
        assert!(matches!(
            recipient.workspace_ownership(workspace_id.clone(), propose()),
            Err(RuntimeError::WorkspacePrimaryOwnerRequired)
        ));
        let WorkspaceOwnershipResult::ProposePrimaryTransfer {
            proposal,
            created: true,
        } = owner
            .workspace_ownership(workspace_id.clone(), propose())
            .unwrap()
        else {
            panic!("expected a new proposal");
        };
        assert_eq!(proposal.device_id, recipient_id);
        assert_eq!(proposal.governance_epoch, 1);
        assert!(!proposal.approved);
        assert_eq!(proposal.verified_guardian_count, Some(0));
        let WorkspaceOwnershipResult::ProposePrimaryTransfer {
            proposal: reused,
            created: false,
        } = owner
            .workspace_ownership(workspace_id.clone(), propose())
            .unwrap()
        else {
            panic!("expected the existing proposal");
        };
        assert_eq!(reused.proposal_event_id, proposal.proposal_event_id);
        let history = owner.workspace_events(&workspace_id).unwrap();
        let proposal_event = history
            .iter()
            .find(|event| event.event_id == proposal.proposal_event_id)
            .unwrap();
        assert_eq!(proposal_event.event.author_device_id, owner_id);
        assert!(
            matches!(&proposal_event.event.body, EventBody::ThresholdGovernanceProposalCreated {
            action: ThresholdGovernanceAction::TransferRootOwnership { new_owner_device_id },
            ..
        } if new_owner_device_id == &recipient_id)
        );
        assert!(!history.iter().any(|event| matches!(
            event.event.body,
            EventBody::ThresholdGovernanceFinalized { .. }
        )));
        let WorkspaceOwnershipResult::Status {
            primary_owner_device_id,
            ..
        } = owner
            .workspace_ownership(workspace_id, WorkspaceOwnershipCommand::Status)
            .unwrap()
        else {
            panic!("expected the current primary owner");
        };
        assert_eq!(primary_owner_device_id, Some(owner_id));
    }

    #[test]
    fn primary_transfer_requires_exact_acknowledgement_and_a_synced_guardian_quorum() {
        let owner_dir = tempfile::tempdir().unwrap();
        let recipient_dir = tempfile::tempdir().unwrap();
        let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
        let recipient = LocalRuntime::open(recipient_dir.path(), None).unwrap();
        let workspace_id = WorkspaceId(
            owner
                .create_workspace("Transfer", "general")
                .unwrap()
                .workspace_id,
        );
        let owner_id = owner.device_id().clone();
        let recipient_id = recipient.device_id().clone();
        let invited = owner
            .invite_member(
                workspace_id.clone(),
                recipient_id.clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
        let WorkspaceOwnershipResult::Grant { grant } = owner
            .workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::Grant {
                    device_id: recipient_id.clone(),
                    expected_membership_event_id: EventId(invited.event_id),
                },
            )
            .unwrap()
        else {
            panic!("expected a co-owner grant");
        };

        let package = frost_keygen_dealer(2, 2).unwrap();
        owner
            .configure_threshold_governance_policy(
                workspace_id.clone(),
                "test_policy".into(),
                2,
                vec![owner_id.clone(), recipient_id.clone()],
                package.group_verifying_key.to_vec(),
                package
                    .shares
                    .iter()
                    .map(|share| share.public_share.to_vec())
                    .collect(),
                1,
            )
            .unwrap();
        let proposal_id = "test_primary_transfer";
        let action = ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id: recipient_id.clone(),
        };
        let proposal = owner
            .create_threshold_governance_proposal(
                workspace_id.clone(),
                proposal_id.into(),
                action.clone(),
                1,
                wall_clock_ms() + 60_000,
            )
            .unwrap();
        let complete = |proposal_event_id| WorkspaceOwnershipCommand::FinalizePrimaryTransfer {
            device_id: recipient_id.clone(),
            grant_event_id: grant.grant_event_id.clone(),
            proposal_id: proposal_id.into(),
            proposal_event_id,
        };
        let latest_proposal_id = EventId(proposal.event_id);
        assert!(matches!(
            owner.workspace_ownership(workspace_id.clone(), complete(latest_proposal_id.clone())),
            Err(RuntimeError::WorkspacePrimaryTransferReceiptRequired)
        ));

        for event in owner.workspace_events(&workspace_id).unwrap() {
            recipient.store.append_event(&event).unwrap();
        }
        let WorkspaceOwnershipResult::Acknowledge { receipt, .. } = recipient
            .workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::Acknowledge {
                    grant_event_id: grant.grant_event_id.clone(),
                },
            )
            .unwrap()
        else {
            panic!("expected the recipient's acknowledgement");
        };
        owner
            .workspace_ownership(
                workspace_id.clone(),
                WorkspaceOwnershipCommand::Verify {
                    device_id: recipient_id.clone(),
                    grant_event_id: grant.grant_event_id.clone(),
                    receipt,
                },
            )
            .unwrap();
        assert!(matches!(
            recipient
                .workspace_ownership(workspace_id.clone(), complete(latest_proposal_id.clone())),
            Err(RuntimeError::WorkspacePrimaryOwnerRequired)
        ));
        assert!(matches!(
            owner.workspace_ownership(
                workspace_id.clone(),
                complete(EventId("wrong-proposal".into()))
            ),
            Err(RuntimeError::WorkspacePrimaryTransferProposalUnavailable)
        ));

        let message =
            threshold_governance_proposal_signing_bytes(&workspace_id, proposal_id, 1, &action);
        let (owner_nonces, owner_commitment) = frost_commit(1).unwrap();
        let (recipient_nonces, recipient_commitment) = frost_commit(2).unwrap();
        let commitments = vec![owner_commitment.clone(), recipient_commitment.clone()];
        let owner_signature = frost_sign_share(
            &package.shares[0],
            owner_nonces,
            &package.group_verifying_key,
            &message,
            &commitments,
        )
        .unwrap();
        let recipient_signature = frost_sign_share(
            &package.shares[1],
            recipient_nonces,
            &package.group_verifying_key,
            &message,
            &commitments,
        )
        .unwrap();
        let owner_proof = FrostCommitmentAndShare {
            commitment: owner_commitment,
            signature_share: owner_signature,
            signing_commitments: commitments.clone(),
        }
        .to_bytes()
        .unwrap();
        let recipient_proof = FrostCommitmentAndShare {
            commitment: recipient_commitment,
            signature_share: recipient_signature,
            signing_commitments: commitments,
        }
        .to_bytes()
        .unwrap();
        owner
            .submit_threshold_governance_share(
                workspace_id.clone(),
                proposal_id.into(),
                owner_proof,
                1,
            )
            .unwrap();
        assert!(matches!(
            owner.workspace_ownership(workspace_id.clone(), complete(latest_proposal_id.clone())),
            Err(RuntimeError::Authorization(
                AuthorizationError::ThresholdGovernanceInsufficientShares {
                    actual: 1,
                    required: 2,
                    ..
                }
            ))
        ));
        recipient
            .submit_threshold_governance_share(
                workspace_id.clone(),
                proposal_id.into(),
                recipient_proof,
                1,
            )
            .unwrap();
        for event in recipient.workspace_events(&workspace_id).unwrap() {
            owner.store.append_event(&event).unwrap();
        }
        let WorkspaceOwnershipResult::Status {
            primary_transfer: Some(status),
            ..
        } = owner
            .workspace_ownership(workspace_id.clone(), WorkspaceOwnershipCommand::Status)
            .unwrap()
        else {
            panic!("expected primary owner transfer status");
        };
        assert!(status.proposals[0].approved);
        let completed = owner
            .workspace_ownership(workspace_id.clone(), complete(latest_proposal_id.clone()))
            .unwrap();
        assert!(matches!(
            completed,
            WorkspaceOwnershipResult::FinalizePrimaryTransfer { primary_owner_device_id, .. } if primary_owner_device_id == recipient_id
        ));
        assert!(matches!(
            owner.workspace_ownership(workspace_id.clone(), complete(latest_proposal_id)),
            Err(RuntimeError::WorkspacePrimaryOwnerRequired)
        ));
        let snapshot = owner.workspace_snapshot(workspace_id.clone()).unwrap();
        assert!(snapshot.members.iter().any(|member| member.device_id == owner_id.0 && member.role == WorkspaceRole::Owner));
        drop(owner);
        let owner = LocalRuntime::open(owner_dir.path(), None).unwrap();
        let WorkspaceOwnershipResult::Status {
            primary_owner_device_id,
            primary_transfer,
            ..
        } = owner
            .workspace_ownership(workspace_id, WorkspaceOwnershipCommand::Status)
            .unwrap()
        else {
            panic!("expected ownership status after reopening");
        };
        assert_eq!(primary_owner_device_id, Some(recipient_id));
        assert!(primary_transfer.is_none());
    }
}
