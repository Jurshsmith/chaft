use std::collections::{HashMap, HashSet};

use chaft_crypto::validate_ed25519_verifying_key;
use chaft_types::{
    DeviceId, PersonId, THRESHOLD_GOVERNANCE_MAX_GUARDIANS, TrustSnapshot, TrustSnapshotChannel,
    TrustSnapshotEventChannel, TrustSnapshotInvite, TrustSnapshotJoinRequest, TrustSnapshotMessage,
    TrustSnapshotPersonDeviceLink, TrustSnapshotRole, TrustSnapshotThresholdPolicy,
    TrustSnapshotThresholdProposal, TrustSnapshotThresholdRecovery, TrustSnapshotThresholdShare,
    WORKSPACE_INVITE_MAX_CLAIMS, WorkspaceRole,
};

use super::{
    ChannelAccess, MessageAccess, WorkspaceAccessIndex, WorkspaceInviteAccess,
    WorkspaceJoinRequestAccess,
};
use crate::{
    AuthorizationError,
    threshold_governance::{ThresholdGovernancePolicyState, ThresholdGovernanceProposalState},
    validation::validate_trust_snapshot_ids,
};

impl WorkspaceAccessIndex {
    pub fn to_trust_snapshot(&self) -> Result<TrustSnapshot, AuthorizationError> {
        if self.is_workspace_deleted() {
            return Err(AuthorizationError::WorkspaceDeleted);
        }
        let root_author_device_id = self
            .root_device_id
            .clone()
            .filter(|_| self.root_seen)
            .ok_or(AuthorizationError::MissingWorkspaceRoot)?;
        let root_event_id = self
            .root_event_id
            .clone()
            .ok_or(AuthorizationError::MissingWorkspaceRoot)?;

        let effective_root = self
            .effective_root_owner_device_id()
            .cloned()
            .unwrap_or_else(|| root_author_device_id.clone());
        let omit_legacy_root_role = effective_root == root_author_device_id
            && self.roles.get(&root_author_device_id) == Some(&WorkspaceRole::Owner);

        let mut roles = self
            .roles
            .iter()
            .filter(|(device_id, _)| !omit_legacy_root_role || *device_id != &root_author_device_id)
            .map(|(device_id, role)| TrustSnapshotRole {
                device_id: device_id.clone(),
                role: *role,
            })
            .collect::<Vec<_>>();
        roles.sort_by(|left, right| left.device_id.0.cmp(&right.device_id.0));

        let mut channels = self
            .channels
            .iter()
            .map(|(channel_id, access)| {
                let mut member_device_ids = access.members.iter().cloned().collect::<Vec<_>>();
                member_device_ids.sort_by(|left, right| left.0.cmp(&right.0));
                TrustSnapshotChannel {
                    channel_id: channel_id.clone(),
                    is_private: access.is_private,
                    creator_device_id: access.creator_device_id.clone(),
                    member_device_ids,
                }
            })
            .collect::<Vec<_>>();
        channels.sort_by(|left, right| left.channel_id.0.cmp(&right.channel_id.0));

        let mut messages = self
            .messages
            .iter()
            .map(|(message_id, access)| TrustSnapshotMessage {
                message_id: message_id.clone(),
                channel_id: access.channel_id.clone(),
                author_device_id: access.author_device_id.clone(),
            })
            .collect::<Vec<_>>();
        messages.sort_by(|left, right| left.message_id.0.cmp(&right.message_id.0));

        let mut event_channels = self
            .event_channels
            .iter()
            .map(|(event_id, channel_id)| TrustSnapshotEventChannel {
                event_id: event_id.clone(),
                channel_id: channel_id.clone(),
            })
            .collect::<Vec<_>>();
        event_channels.sort_by(|left, right| left.event_id.0.cmp(&right.event_id.0));

        let mut person_device_links = self
            .person_links
            .iter()
            .map(|(device_id, person_id)| TrustSnapshotPersonDeviceLink {
                person_id: person_id.clone(),
                device_id: device_id.clone(),
            })
            .collect::<Vec<_>>();
        person_device_links.sort_by(|left, right| left.device_id.0.cmp(&right.device_id.0));

        let mut invites = self
            .invites
            .iter()
            // A compact role snapshot carries no original invitation authority.
            .filter(|(_, access)| access.peer_terms.is_none())
            .map(|(invite_id, access)| {
                let mut claimed_device_ids = access
                    .claimed_device_ids
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>();
                claimed_device_ids.sort_by(|left, right| left.0.cmp(&right.0));
                let mut claimed_request_ids = access
                    .claimed_request_ids
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>();
                claimed_request_ids.sort();
                TrustSnapshotInvite {
                    invite_id: invite_id.clone(),
                    max_claims: access.max_claims,
                    claim_count: access.claim_count,
                    revoked: access.revoked,
                    invitee_device_id: access.invitee_device_id.clone(),
                    claimed_device_ids,
                    claimed_request_ids,
                }
            })
            .collect::<Vec<_>>();
        invites.sort_by(|left, right| left.invite_id.cmp(&right.invite_id));

        let mut join_requests = self
            .join_requests
            .iter()
            .map(|(request_id, access)| TrustSnapshotJoinRequest {
                request_id: request_id.clone(),
                requester_device_id: access.requester_device_id.clone(),
                resolved: access.resolved,
            })
            .collect::<Vec<_>>();
        join_requests.sort_by(|left, right| left.request_id.cmp(&right.request_id));

        let mut removed_device_ids = self.removed_device_ids.iter().cloned().collect::<Vec<_>>();
        removed_device_ids.sort_by(|left, right| left.0.cmp(&right.0));

        let effective_root_owner_device_id =
            (effective_root != root_author_device_id).then_some(effective_root);
        let threshold_governance_epoch = (self.threshold_governance.active_epoch > 0)
            .then_some(self.threshold_governance.active_epoch);
        let threshold_governance_policy = self.threshold_governance.policy.as_ref().map(|policy| {
            let guardian_public_shares = policy
                .guardian_device_ids
                .iter()
                .map(|guardian_id| {
                    policy
                        .guardian_public_shares
                        .get(guardian_id)
                        .map(|(_, share)| share.to_vec())
                        .unwrap_or_default()
                })
                .collect();
            TrustSnapshotThresholdPolicy {
                policy_id: policy.policy_id.clone(),
                threshold: policy.threshold,
                guardian_device_ids: policy.guardian_device_ids.clone(),
                group_verifying_key: policy.group_verifying_key.to_vec(),
                guardian_public_shares,
            }
        });
        let mut threshold_governance_proposals = self
            .threshold_governance
            .proposals
            .iter()
            .map(|(proposal_id, proposal)| {
                let mut submitted_shares = proposal
                    .submitted_shares
                    .iter()
                    .map(
                        |(guardian_device_id, commitment_and_share)| TrustSnapshotThresholdShare {
                            guardian_device_id: guardian_device_id.clone(),
                            commitment_and_share: commitment_and_share.clone(),
                        },
                    )
                    .collect::<Vec<_>>();
                submitted_shares
                    .sort_by(|l, r| l.guardian_device_id.0.cmp(&r.guardian_device_id.0));
                TrustSnapshotThresholdProposal {
                    proposal_id: proposal_id.clone(),
                    action: proposal.action.clone(),
                    governance_epoch: proposal.governance_epoch,
                    expires_at_ms: proposal.expires_at_ms,
                    submitted_shares,
                    finalized: proposal.finalized,
                }
            })
            .collect::<Vec<_>>();
        threshold_governance_proposals.sort_by(|l, r| l.proposal_id.cmp(&r.proposal_id));

        let mut threshold_recovery_authorizations = self
            .threshold_governance
            .recovery_authorizations
            .iter()
            .map(
                |(target_device_id, recovery_public_key)| TrustSnapshotThresholdRecovery {
                    target_device_id: target_device_id.clone(),
                    recovery_public_key: recovery_public_key.clone(),
                },
            )
            .collect::<Vec<_>>();
        threshold_recovery_authorizations
            .sort_by(|l, r| l.target_device_id.0.cmp(&r.target_device_id.0));

        Ok(TrustSnapshot {
            schema_version: 1,
            workspace_id: self.workspace_id.clone(),
            root_event_id,
            root_author_device_id,
            roles,
            channels,
            messages,
            event_channels,
            person_device_links,
            invites,
            join_requests,
            removed_device_ids,
            effective_root_owner_device_id,
            snapshot_sequence: (self.snapshot_sequence > 0).then_some(self.snapshot_sequence),
            threshold_governance_epoch,
            threshold_governance_policy,
            threshold_governance_proposals,
            threshold_recovery_authorizations,
        })
    }

    pub fn from_trust_snapshot(snapshot: &TrustSnapshot) -> Result<Self, AuthorizationError> {
        if snapshot.schema_version != 1 {
            return Err(AuthorizationError::InvalidTrustSnapshot);
        }
        validate_trust_snapshot_ids(snapshot)?;

        let mut index = Self::new(snapshot.workspace_id.clone());
        index.has_full_history = false;
        index.root_seen = true;
        index.root_device_id = Some(snapshot.root_author_device_id.clone());
        index.root_event_id = Some(snapshot.root_event_id.clone());
        index.snapshot_sequence = snapshot.snapshot_sequence.unwrap_or(0);
        let effective_root = snapshot
            .effective_root_owner_device_id
            .clone()
            .unwrap_or_else(|| snapshot.root_author_device_id.clone());
        index.threshold_governance.effective_root_owner_device_id = Some(effective_root.clone());

        for role in &snapshot.roles {
            if index.roles.contains_key(&role.device_id) {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            index.roles.insert(role.device_id.clone(), role.role);
        }
        if effective_root == snapshot.root_author_device_id
            && !snapshot
                .removed_device_ids
                .contains(&snapshot.root_author_device_id)
            && !index.roles.contains_key(&snapshot.root_author_device_id)
        {
            index
                .roles
                .insert(snapshot.root_author_device_id.clone(), WorkspaceRole::Owner);
        }
        if index.roles.get(&effective_root) != Some(&WorkspaceRole::Owner) {
            return Err(AuthorizationError::InvalidTrustSnapshot);
        }
        for channel in &snapshot.channels {
            if index.channels.contains_key(&channel.channel_id) {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            let mut members = HashSet::new();
            for member_device_id in &channel.member_device_ids {
                if !index.roles.contains_key(member_device_id)
                    || !members.insert(member_device_id.clone())
                {
                    return Err(AuthorizationError::InvalidTrustSnapshot);
                }
            }
            index.channels.insert(
                channel.channel_id.clone(),
                ChannelAccess {
                    is_private: channel.is_private,
                    creator_device_id: channel.creator_device_id.clone(),
                    members,
                },
            );
        }
        let mut linked_person_ids = HashMap::<PersonId, DeviceId>::new();
        for link in &snapshot.person_device_links {
            if !index.roles.contains_key(&link.device_id)
                || index
                    .person_links
                    .insert(link.device_id.clone(), link.person_id.clone())
                    .is_some()
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            if linked_person_ids
                .insert(link.person_id.clone(), link.device_id.clone())
                .is_some()
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
        }
        for message in &snapshot.messages {
            if !index.channels.contains_key(&message.channel_id)
                || index.messages.contains_key(&message.message_id)
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            index.messages.insert(
                message.message_id.clone(),
                MessageAccess {
                    channel_id: message.channel_id.clone(),
                    author_device_id: message.author_device_id.clone(),
                },
            );
        }
        for event_channel in &snapshot.event_channels {
            if !index.channels.contains_key(&event_channel.channel_id)
                || index.event_channels.contains_key(&event_channel.event_id)
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            index.event_channels.insert(
                event_channel.event_id.clone(),
                event_channel.channel_id.clone(),
            );
        }
        for invite in &snapshot.invites {
            if index.invites.contains_key(&invite.invite_id)
                || invite.max_claims == 0
                || invite.max_claims > WORKSPACE_INVITE_MAX_CLAIMS
                || invite.claim_count > invite.max_claims
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            let claimed_device_ids: HashSet<DeviceId> =
                invite.claimed_device_ids.iter().cloned().collect();
            let claimed_request_ids: HashSet<String> =
                invite.claimed_request_ids.iter().cloned().collect();
            let mut approved_device_request_pairs = HashSet::new();
            if let Some(invitee) = &invite.invitee_device_id {
                for req_id in &claimed_request_ids {
                    approved_device_request_pairs.insert((invitee.clone(), req_id.clone()));
                }
            } else if claimed_device_ids.len() == 1
                && let Some(only_device) = claimed_device_ids.iter().next()
            {
                for req_id in &claimed_request_ids {
                    approved_device_request_pairs.insert((only_device.clone(), req_id.clone()));
                }
            }
            index.invites.insert(
                invite.invite_id.clone(),
                WorkspaceInviteAccess {
                    max_claims: invite.max_claims,
                    claim_count: invite.claim_count,
                    revoked: invite.revoked,
                    invitee_device_id: invite.invitee_device_id.clone(),
                    claimed_device_ids,
                    claimed_request_ids,
                    approved_device_request_pairs,
                    peer_terms: None,
                },
            );
        }
        for join_request in &snapshot.join_requests {
            if index.join_requests.contains_key(&join_request.request_id) {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            index.join_requests.insert(
                join_request.request_id.clone(),
                WorkspaceJoinRequestAccess {
                    requester_device_id: join_request.requester_device_id.clone(),
                    resolved: join_request.resolved,
                },
            );
        }
        for removed_device_id in &snapshot.removed_device_ids {
            if index.roles.contains_key(removed_device_id)
                || !index.removed_device_ids.insert(removed_device_id.clone())
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
        }
        if let Some(policy) = &snapshot.threshold_governance_policy {
            let threshold_usize = usize::try_from(policy.threshold).unwrap_or(usize::MAX);
            if policy.guardian_device_ids.is_empty()
                || policy.threshold == 0
                || threshold_usize > policy.guardian_device_ids.len()
                || policy.guardian_device_ids.len() > THRESHOLD_GOVERNANCE_MAX_GUARDIANS
                || policy.guardian_public_shares.len() != policy.guardian_device_ids.len()
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            let group_vk = validate_ed25519_verifying_key(&policy.group_verifying_key)
                .map_err(|_| AuthorizationError::InvalidTrustSnapshot)?;
            let mut guardian_set = HashSet::with_capacity(policy.guardian_device_ids.len());
            let mut share_map = HashMap::with_capacity(policy.guardian_device_ids.len());
            for (pos, (guardian_id, raw_share)) in policy
                .guardian_device_ids
                .iter()
                .zip(policy.guardian_public_shares.iter())
                .enumerate()
            {
                if !guardian_set.insert(guardian_id.clone()) {
                    return Err(AuthorizationError::InvalidTrustSnapshot);
                }
                let share_vk = validate_ed25519_verifying_key(raw_share)
                    .map_err(|_| AuthorizationError::InvalidTrustSnapshot)?;
                let guardian_index =
                    u16::try_from(pos + 1).map_err(|_| AuthorizationError::InvalidTrustSnapshot)?;
                share_map.insert(guardian_id.clone(), (guardian_index, share_vk));
            }
            index.threshold_governance.policy = Some(ThresholdGovernancePolicyState {
                policy_id: policy.policy_id.clone(),
                threshold: policy.threshold,
                guardian_device_ids: policy.guardian_device_ids.clone(),
                guardian_set,
                group_verifying_key: group_vk,
                guardian_public_shares: share_map,
            });
        }
        let max_prop_epoch = snapshot
            .threshold_governance_proposals
            .iter()
            .map(|p| p.governance_epoch)
            .max()
            .unwrap_or(0);
        index.threshold_governance.active_epoch = snapshot
            .threshold_governance_epoch
            .unwrap_or(0)
            .max(max_prop_epoch);
        for proposal in &snapshot.threshold_governance_proposals {
            if index
                .threshold_governance
                .proposals
                .contains_key(&proposal.proposal_id)
            {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            let mut shares = HashMap::with_capacity(proposal.submitted_shares.len());
            for share in &proposal.submitted_shares {
                shares.insert(
                    share.guardian_device_id.clone(),
                    share.commitment_and_share.clone(),
                );
            }
            index.threshold_governance.proposals.insert(
                proposal.proposal_id.clone(),
                ThresholdGovernanceProposalState {
                    action: proposal.action.clone(),
                    governance_epoch: proposal.governance_epoch,
                    expires_at_ms: proposal.expires_at_ms,
                    submitted_shares: shares,
                    finalized: proposal.finalized,
                },
            );
        }
        for recovery in &snapshot.threshold_recovery_authorizations {
            index.threshold_governance.recovery_authorizations.insert(
                recovery.target_device_id.clone(),
                recovery.recovery_public_key.clone(),
            );
        }
        Ok(index)
    }
}
