use std::collections::{BTreeMap, BTreeSet};

use chaft_core::{
    AuthorizationError, ThresholdGovernancePolicyView, ThresholdGovernanceProposalView,
    WorkspaceState,
};
use chaft_crypto::{
    FrostCommitmentAndShare, FrostNonceCommitment, FrostSignatureShare, frost_aggregate,
    frost_verify_share, threshold_governance_proposal_signing_bytes,
};
use chaft_types::{
    DeviceId, EventBody, SIGNABLE_EVENT_SCHEMA_VERSION_V2, SignableEvent,
    ThresholdGovernanceAction, WorkspaceId,
};
use serde::{Deserialize, Serialize};

use crate::{LocalRuntime, RuntimeError, WorkspaceWriteContext, validate_workspace_id_reference};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfiguredThresholdGovernancePolicy {
    pub workspace_id: String,
    pub policy_id: String,
    pub threshold: u32,
    pub guardian_device_ids: Vec<String>,
    pub governance_epoch: u64,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedThresholdGovernanceProposal {
    pub workspace_id: String,
    pub proposal_id: String,
    pub governance_epoch: u64,
    pub expires_at_ms: i64,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmittedThresholdGovernanceShare {
    pub workspace_id: String,
    pub proposal_id: String,
    pub guardian_device_id: String,
    pub governance_epoch: u64,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalizedThresholdGovernanceProposal {
    pub workspace_id: String,
    pub proposal_id: String,
    pub finalized_epoch: u64,
    pub next_governance_epoch: u64,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThresholdGovernanceStateSummary {
    pub workspace_id: WorkspaceId,
    pub active_governance_epoch: u64,
    pub policy: Option<ThresholdGovernancePolicyView>,
    pub proposals: BTreeMap<String, ThresholdGovernanceProposalView>,
    pub recovery_keys: BTreeMap<String, Vec<u8>>,
}

impl LocalRuntime {
    pub fn configure_threshold_governance_policy(
        &self,
        workspace_id: WorkspaceId,
        policy_id: String,
        threshold: u32,
        guardian_device_ids: Vec<DeviceId>,
        group_verifying_key: Vec<u8>,
        guardian_public_shares: Vec<Vec<u8>>,
        governance_epoch: u64,
    ) -> Result<ConfiguredThresholdGovernancePolicy, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ThresholdGovernancePolicyConfigured {
                policy_id: policy_id.clone(),
                threshold,
                guardian_device_ids: guardian_device_ids.clone(),
                group_verifying_key,
                guardian_public_shares,
                governance_epoch,
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
        event.parents = context.head_event_ids.clone();
        let signed = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(ConfiguredThresholdGovernancePolicy {
            workspace_id: workspace_id.0,
            policy_id,
            threshold,
            guardian_device_ids: guardian_device_ids.into_iter().map(|id| id.0).collect(),
            governance_epoch,
            event_id: signed.event_id.0,
        })
    }

    pub fn create_threshold_governance_proposal(
        &self,
        workspace_id: WorkspaceId,
        proposal_id: String,
        action: ThresholdGovernanceAction,
        governance_epoch: u64,
        expires_at_ms: i64,
    ) -> Result<CreatedThresholdGovernanceProposal, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ThresholdGovernanceProposalCreated {
                proposal_id: proposal_id.clone(),
                action,
                governance_epoch,
                expires_at_ms,
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
        event.parents = context.head_event_ids.clone();
        let signed = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(CreatedThresholdGovernanceProposal {
            workspace_id: workspace_id.0,
            proposal_id,
            governance_epoch,
            expires_at_ms,
            event_id: signed.event_id.0,
        })
    }

    pub fn submit_threshold_governance_share(
        &self,
        workspace_id: WorkspaceId,
        proposal_id: String,
        commitment_and_share: Vec<u8>,
        governance_epoch: u64,
    ) -> Result<SubmittedThresholdGovernanceShare, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let guardian_device_id = self.identity.device_id().clone();
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            guardian_device_id.clone(),
            EventBody::ThresholdGovernanceShareSubmitted {
                proposal_id: proposal_id.clone(),
                guardian_device_id: guardian_device_id.clone(),
                commitment_and_share,
                governance_epoch,
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
        event.parents = context.head_event_ids.clone();
        let signed = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(SubmittedThresholdGovernanceShare {
            workspace_id: workspace_id.0,
            proposal_id,
            guardian_device_id: guardian_device_id.0,
            governance_epoch,
            event_id: signed.event_id.0,
        })
    }

    pub fn aggregate_threshold_governance_shares(
        &self,
        workspace_id: WorkspaceId,
        proposal_id: &str,
    ) -> Result<Vec<u8>, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        Self::aggregate_threshold_governance_shares_in_context(&workspace_id, &context, proposal_id)
    }

    pub(crate) fn aggregate_threshold_governance_shares_in_context(
        workspace_id: &WorkspaceId,
        context: &WorkspaceWriteContext,
        proposal_id: &str,
    ) -> Result<Vec<u8>, RuntimeError> {
        let policy = context
            .state
            .threshold_governance_policy
            .as_ref()
            .ok_or(AuthorizationError::ThresholdGovernancePolicyMissing)?;
        let proposal = context
            .state
            .threshold_governance_proposals
            .get(proposal_id)
            .ok_or_else(|| AuthorizationError::ThresholdGovernanceProposalNotFound {
                proposal_id: proposal_id.to_owned(),
            })?;

        let message = threshold_governance_proposal_signing_bytes(
            workspace_id,
            proposal_id,
            proposal.governance_epoch,
            &proposal.action,
        );
        let group_vk: [u8; 32] =
            policy
                .group_verifying_key
                .as_slice()
                .try_into()
                .map_err(|_| {
                    AuthorizationError::ThresholdGovernanceInvalidCryptographicMaterial {
                        label: "group verifying key",
                    }
                })?;

        let mut guardian_public_shares = Vec::with_capacity(policy.guardian_device_ids.len());
        let mut guardian_index_map = BTreeMap::new();
        let mut active_guardian_indices = BTreeSet::new();
        for (pos, (guardian_id, pk_bytes)) in policy
            .guardian_device_ids
            .iter()
            .zip(policy.guardian_public_shares.iter())
            .enumerate()
        {
            let index = u16::try_from(pos + 1).map_err(|_| {
                AuthorizationError::ThresholdGovernanceInvalidThreshold {
                    threshold: policy.threshold,
                    guardian_count: policy.guardian_device_ids.len(),
                }
            })?;
            let pk_arr: [u8; 32] = pk_bytes.as_slice().try_into().map_err(|_| {
                AuthorizationError::ThresholdGovernanceInvalidCryptographicMaterial {
                    label: "guardian public share",
                }
            })?;
            guardian_public_shares.push((index, pk_arr));
            if context.state.members.contains_key(guardian_id) {
                active_guardian_indices.insert(index);
                guardian_index_map.insert(guardian_id.0.clone(), (index, pk_arr));
            }
        }

        let threshold = u16::try_from(policy.threshold).map_err(|_| {
            AuthorizationError::ThresholdGovernanceInvalidThreshold {
                threshold: policy.threshold,
                guardian_count: policy.guardian_device_ids.len(),
            }
        })?;
        let threshold_usize = usize::from(threshold);

        type SessionKey = Vec<(u16, [u8; 32], [u8; 32])>;
        type SessionBucket = (
            Vec<FrostNonceCommitment>,
            BTreeMap<u16, FrostSignatureShare>,
        );
        let mut sessions: BTreeMap<SessionKey, SessionBucket> = BTreeMap::new();

        for event in &context.events {
            let EventBody::ThresholdGovernanceShareSubmitted {
                proposal_id: event_proposal_id,
                guardian_device_id,
                commitment_and_share,
                governance_epoch,
            } = &event.event.body
            else {
                continue;
            };
            if event_proposal_id != proposal_id || *governance_epoch != proposal.governance_epoch {
                continue;
            }
            let Some(&(index, public_share)) = guardian_index_map.get(&guardian_device_id.0) else {
                continue;
            };
            let Ok(decoded) = FrostCommitmentAndShare::from_bytes(commitment_and_share) else {
                tracing::warn!(
                    proposal_id = %proposal_id,
                    guardian = %guardian_device_id.0,
                    "ignoring malformed FROST commitment/share event during aggregation"
                );
                continue;
            };
            if decoded.commitment.index != index || decoded.signature_share.index != index {
                tracing::warn!(
                    proposal_id = %proposal_id,
                    guardian = %guardian_device_id.0,
                    "ignoring FROST share with mismatched guardian index"
                );
                continue;
            }
            if !decoded
                .signing_commitments
                .iter()
                .all(|c| active_guardian_indices.contains(&c.index))
            {
                tracing::warn!(
                    proposal_id = %proposal_id,
                    guardian = %guardian_device_id.0,
                    "ignoring FROST share referencing inactive/revoked commitment index"
                );
                continue;
            }
            if frost_verify_share(
                index,
                &public_share,
                &group_vk,
                &message,
                &decoded.signing_commitments,
                &decoded.signature_share,
            )
            .is_err()
            {
                tracing::warn!(
                    proposal_id = %proposal_id,
                    guardian = %guardian_device_id.0,
                    "ignoring invalid FROST signature share during aggregation"
                );
                continue;
            }
            let mut normalized_commitments = decoded.signing_commitments;
            normalized_commitments.sort_by_key(|commitment| commitment.index);
            let session_key: SessionKey = normalized_commitments
                .iter()
                .map(|c| (c.index, c.hiding, c.binding))
                .collect();
            let bucket = sessions
                .entry(session_key)
                .or_insert_with(|| (normalized_commitments, BTreeMap::new()));
            bucket.1.entry(index).or_insert(decoded.signature_share);
        }

        let mut max_valid_shares = 0usize;
        let mut quorum_session: Option<(Vec<FrostNonceCommitment>, Vec<FrostSignatureShare>)> =
            None;
        for (_, (commitments, shares_by_index)) in sessions {
            max_valid_shares = max_valid_shares.max(shares_by_index.len());
            if quorum_session.is_none() && shares_by_index.len() >= threshold_usize {
                quorum_session = Some((commitments, shares_by_index.into_values().collect()));
            }
        }

        let Some((commitments, shares)) = quorum_session else {
            return Err(AuthorizationError::ThresholdGovernanceInsufficientShares {
                proposal_id: proposal_id.to_owned(),
                actual: max_valid_shares,
                required: policy.threshold,
            }
            .into());
        };

        let signature = frost_aggregate(
            threshold,
            &group_vk,
            &message,
            &commitments,
            &shares,
            Some(&guardian_public_shares),
        )?;
        Ok(signature.to_vec())
    }

    pub fn finalize_threshold_governance_proposal(
        &self,
        workspace_id: WorkspaceId,
        proposal_id: String,
        action: ThresholdGovernanceAction,
        aggregate_signature: Vec<u8>,
        governance_epoch: u64,
    ) -> Result<FinalizedThresholdGovernanceProposal, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let context = self.workspace_write_context(&workspace_id)?;
        let mut event = SignableEvent::new(
            workspace_id.clone(),
            None,
            self.identity.device_id().clone(),
            EventBody::ThresholdGovernanceFinalized {
                proposal_id: proposal_id.clone(),
                action,
                aggregate_signature,
                governance_epoch,
            },
        )
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
        event.parents = context.head_event_ids.clone();
        let signed = self.sign_authorize_and_append_with_history(event, &context.events)?;

        Ok(FinalizedThresholdGovernanceProposal {
            workspace_id: workspace_id.0,
            proposal_id,
            finalized_epoch: governance_epoch,
            next_governance_epoch: governance_epoch.saturating_add(1),
            event_id: signed.event_id.0,
        })
    }

    pub fn threshold_governance_state(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<ThresholdGovernanceStateSummary, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        let proposals = state
            .threshold_governance_proposals
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        let recovery_keys = state
            .threshold_recovery_keys
            .into_iter()
            .map(|(device_id, key)| (device_id.0, key))
            .collect::<BTreeMap<_, _>>();

        Ok(ThresholdGovernanceStateSummary {
            workspace_id,
            active_governance_epoch: state.threshold_governance_epoch,
            policy: state.threshold_governance_policy,
            proposals,
            recovery_keys,
        })
    }
}
