use std::collections::{HashMap, HashSet};

use chaft_crypto::validate_ed25519_verifying_key;
use chaft_types::{
    ChannelId, ContentKeyScope, DeviceId, EventBody, EventId, MessageId, PersonId, SignedEvent,
    THRESHOLD_GOVERNANCE_MAX_GUARDIANS, TrustSnapshot, TrustSnapshotChannel,
    TrustSnapshotEventChannel, TrustSnapshotInvite, TrustSnapshotJoinRequest,
    TrustSnapshotMessage, TrustSnapshotPersonDeviceLink, TrustSnapshotRole,
    TrustSnapshotThresholdPolicy, TrustSnapshotThresholdProposal, TrustSnapshotThresholdRecovery,
    TrustSnapshotThresholdShare, WORKSPACE_INVITE_MAX_CLAIMS, WorkspaceId,
    WorkspaceJoinRequestResolution, WorkspaceRole, effective_workspace_invite_max_claims,
};

use crate::{
    AuthorizationError,
    threshold_governance::{
        GovernanceValidationContext, ThresholdGovernanceIndex, ThresholdGovernancePolicyState,
        ThresholdGovernanceProposalState, apply_authorized_threshold_governance,
        apply_member_removed_to_governance, authorize_threshold_governance_event,
    },
    validation::*,
};

#[derive(Debug, Clone)]
pub struct WorkspaceAccessIndex {
    workspace_id: WorkspaceId,
    roles: HashMap<DeviceId, WorkspaceRole>,
    channels: HashMap<ChannelId, ChannelAccess>,
    messages: HashMap<MessageId, MessageAccess>,
    event_channels: HashMap<EventId, ChannelId>,
    invites: HashMap<String, WorkspaceInviteAccess>,
    join_requests: HashMap<String, WorkspaceJoinRequestAccess>,
    person_links: HashMap<DeviceId, PersonId>,
    removed_device_ids: HashSet<DeviceId>,
    root_device_id: Option<DeviceId>,
    root_event_id: Option<EventId>,
    root_seen: bool,
    snapshot_sequence: u64,
    threshold_governance: ThresholdGovernanceIndex,
}

#[derive(Debug, Clone)]
pub(crate) struct ChannelAccess {
    is_private: bool,
    creator_device_id: DeviceId,
    members: HashSet<DeviceId>,
}

#[derive(Debug, Clone)]
pub(crate) struct MessageAccess {
    channel_id: ChannelId,
    author_device_id: Option<DeviceId>,
}

#[derive(Debug, Clone)]
pub(crate) struct WorkspaceInviteAccess {
    max_claims: u32,
    claim_count: u32,
    revoked: bool,
    invitee_device_id: Option<DeviceId>,
    claimed_device_ids: HashSet<DeviceId>,
    claimed_request_ids: HashSet<String>,
    approved_device_request_pairs: HashSet<(DeviceId, String)>,
}

#[derive(Debug, Clone)]
pub(crate) struct WorkspaceJoinRequestAccess {
    requester_device_id: DeviceId,
    resolved: Option<WorkspaceJoinRequestResolution>,
}

impl WorkspaceAccessIndex {
    pub fn new(workspace_id: WorkspaceId) -> Self {
        Self {
            workspace_id,
            roles: HashMap::new(),
            channels: HashMap::new(),
            messages: HashMap::new(),
            event_channels: HashMap::new(),
            invites: HashMap::new(),
            join_requests: HashMap::new(),
            person_links: HashMap::new(),
            removed_device_ids: HashSet::new(),
            root_device_id: None,
            root_event_id: None,
            root_seen: false,
            snapshot_sequence: 0,
            threshold_governance: ThresholdGovernanceIndex::default(),
        }
    }

    pub fn to_trust_snapshot(&self) -> Result<TrustSnapshot, AuthorizationError> {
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
        let threshold_governance_policy =
            self.threshold_governance.policy.as_ref().map(|policy| {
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
                    .map(|(guardian_device_id, commitment_and_share)| TrustSnapshotThresholdShare {
                        guardian_device_id: guardian_device_id.clone(),
                        commitment_and_share: commitment_and_share.clone(),
                    })
                    .collect::<Vec<_>>();
                submitted_shares.sort_by(|l, r| l.guardian_device_id.0.cmp(&r.guardian_device_id.0));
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
            .map(|(target_device_id, recovery_public_key)| TrustSnapshotThresholdRecovery {
                target_device_id: target_device_id.clone(),
                recovery_public_key: recovery_public_key.clone(),
            })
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
                let guardian_index = u16::try_from(pos + 1)
                    .map_err(|_| AuthorizationError::InvalidTrustSnapshot)?;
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

    pub fn snapshot_sequence(&self) -> u64 {
        self.snapshot_sequence
    }

    pub fn role_for(&self, device_id: &DeviceId) -> Option<WorkspaceRole> {
        self.roles.get(device_id).copied()
    }

    pub fn root_event_id(&self) -> Option<&EventId> {
        self.root_event_id.as_ref()
    }

    pub fn is_removed_device(&self, device_id: &DeviceId) -> bool {
        self.removed_device_ids.contains(device_id)
    }

    pub fn threshold_governance_epoch(&self) -> u64 {
        self.threshold_governance.active_epoch
    }

    pub fn threshold_governance_policy_id(&self) -> Option<&str> {
        self.threshold_governance
            .policy
            .as_ref()
            .map(|policy| policy.policy_id.as_str())
    }

    pub fn recovery_authorization_for(&self, device_id: &DeviceId) -> Option<&[u8]> {
        self.threshold_governance
            .recovery_authorizations
            .get(device_id)
            .map(Vec::as_slice)
    }

    pub fn effective_root_owner_device_id(&self) -> Option<&DeviceId> {
        self.threshold_governance
            .effective_root_owner_device_id
            .as_ref()
            .or(self.root_device_id.as_ref())
    }

    pub fn channel_accessible_to(&self, channel_id: &ChannelId, device_id: &DeviceId) -> bool {
        if !self.root_seen || !self.roles.contains_key(device_id) {
            return false;
        }

        self.channels
            .get(channel_id)
            .is_some_and(|channel| !channel.is_private || channel.members.contains(device_id))
    }

    pub fn authorize_and_apply(&mut self, event: &SignedEvent) -> Result<(), AuthorizationError> {
        self.authorize(event)?;
        self.apply_authorized(event);
        Ok(())
    }

    pub fn authorize(&self, event: &SignedEvent) -> Result<(), AuthorizationError> {
        validate_signed_event_ids(event)?;
        if event.event.workspace_id != self.workspace_id {
            return Err(AuthorizationError::WrongWorkspace);
        }
        validate_event_body_payload_sizes(&event.event.body)?;

        match &event.event.body {
            EventBody::WorkspaceCreated { .. } => {
                if self.root_seen {
                    return Err(AuthorizationError::WorkspaceAlreadyCreated);
                }
                Ok(())
            }
            EventBody::MemberInvited {
                invitee_device_id,
                role,
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                if self.roles.contains_key(invitee_device_id) {
                    return Err(AuthorizationError::MemberAlreadyExists {
                        device_id: invitee_device_id.clone(),
                    });
                }
                if matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin) {
                    require_role(author_role, Action::ManagePrivilegedRoles)
                } else {
                    require_role(author_role, Action::InviteMember)
                }
            }
            EventBody::MemberRoleUpdated {
                member_device_id,
                role,
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                let existing_role = self.require_rooted_member(member_device_id)?;
                if self.effective_root_owner_device_id() == Some(member_device_id) {
                    return Err(AuthorizationError::WorkspaceRootRoleCannotBeChanged {
                        device_id: member_device_id.clone(),
                    });
                }
                if matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin)
                    || matches!(existing_role, WorkspaceRole::Owner | WorkspaceRole::Admin)
                {
                    require_role(author_role, Action::ManagePrivilegedRoles)
                } else {
                    require_role(author_role, Action::UpdateMemberRole)
                }
            }
            EventBody::WorkspaceAccessPolicyUpdated { .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::ManageWorkspaceSettings)
            }
            EventBody::WorkspaceInviteRecorded {
                invite_id,
                invitee_device_id,
                role,
                request_id,
                ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                if self.invites.contains_key(invite_id) {
                    return Err(AuthorizationError::InviteAlreadyCreated {
                        invite_id: invite_id.clone(),
                    });
                }
                if let Some(req_id) = request_id
                    && let Some(req) = self.join_requests.get(req_id)
                    && &req.requester_device_id != invitee_device_id
                {
                    return Err(AuthorizationError::InviteTargetMismatch {
                        invite_id: invite_id.clone(),
                        expected_device_id: req.requester_device_id.clone(),
                        actual_device_id: invitee_device_id.clone(),
                    });
                }
                if matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin) {
                    require_role(author_role, Action::ManagePrivilegedRoles)
                } else {
                    require_role(author_role, Action::InviteMember)
                }
            }
            EventBody::WorkspaceInviteCapabilityCreated {
                invite_id, role, ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                if self.invites.contains_key(invite_id) {
                    return Err(AuthorizationError::InviteAlreadyCreated {
                        invite_id: invite_id.clone(),
                    });
                }
                if matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin) {
                    require_role(author_role, Action::ManagePrivilegedRoles)
                } else {
                    require_role(author_role, Action::InviteMember)
                }
            }
            EventBody::WorkspaceInviteClaimed {
                invite_id,
                invitee_device_id,
                request_id,
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::InviteMember)?;
                let invite = self.invites.get(invite_id).ok_or_else(|| {
                    AuthorizationError::InviteNotFound {
                        invite_id: invite_id.clone(),
                    }
                })?;
                if invite.revoked {
                    return Err(AuthorizationError::InviteRevoked {
                        invite_id: invite_id.clone(),
                    });
                }
                if invite.claim_count >= invite.max_claims {
                    return Err(AuthorizationError::InviteExhausted {
                        invite_id: invite_id.clone(),
                    });
                }
                if let Some(expected_device_id) = &invite.invitee_device_id
                    && expected_device_id != invitee_device_id
                {
                    return Err(AuthorizationError::InviteTargetMismatch {
                        invite_id: invite_id.clone(),
                        expected_device_id: expected_device_id.clone(),
                        actual_device_id: invitee_device_id.clone(),
                    });
                }
                if invite.claimed_device_ids.contains(invitee_device_id)
                    || invite.claimed_request_ids.contains(request_id)
                {
                    return Err(AuthorizationError::InviteAlreadyClaimed {
                        invite_id: invite_id.clone(),
                        invitee_device_id: invitee_device_id.clone(),
                        request_id: request_id.clone(),
                    });
                }
                if let Some(req) = self.join_requests.get(request_id)
                    && &req.requester_device_id != invitee_device_id
                {
                    return Err(AuthorizationError::InviteTargetMismatch {
                        invite_id: invite_id.clone(),
                        expected_device_id: req.requester_device_id.clone(),
                        actual_device_id: invitee_device_id.clone(),
                    });
                }
                Ok(())
            }
            EventBody::WorkspaceInviteResolved { invite_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::InviteMember)?;
                let invite = self.invites.get(invite_id).ok_or_else(|| {
                    AuthorizationError::InviteNotFound {
                        invite_id: invite_id.clone(),
                    }
                })?;
                if invite.revoked {
                    return Err(AuthorizationError::InviteRevoked {
                        invite_id: invite_id.clone(),
                    });
                }
                if invite.claim_count >= invite.max_claims {
                    return Err(AuthorizationError::InviteAlreadyAccepted {
                        invite_id: invite_id.clone(),
                    });
                }
                Ok(())
            }
            EventBody::WorkspaceJoinRequestRecorded { request_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::ManageJoinRequests)?;
                if self.join_requests.contains_key(request_id) {
                    return Err(AuthorizationError::JoinRequestAlreadyCreated {
                        request_id: request_id.clone(),
                    });
                }
                Ok(())
            }
            EventBody::WorkspaceJoinRequestResolved { request_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::ManageJoinRequests)?;
                let join_request = self.join_requests.get(request_id).ok_or_else(|| {
                    AuthorizationError::JoinRequestNotFound {
                        request_id: request_id.clone(),
                    }
                })?;
                if join_request.resolved.is_some() {
                    return Err(AuthorizationError::JoinRequestAlreadyResolved {
                        request_id: request_id.clone(),
                    });
                }
                Ok(())
            }
            EventBody::MemberRemoved { removed_device_id } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                let removed_role = self.require_rooted_member(removed_device_id)?;
                if self.effective_root_owner_device_id() == Some(removed_device_id) {
                    return Err(AuthorizationError::WorkspaceRootCannotBeRemoved {
                        device_id: removed_device_id.clone(),
                    });
                }
                if matches!(removed_role, WorkspaceRole::Owner | WorkspaceRole::Admin) {
                    require_role(author_role, Action::ManagePrivilegedRoles)
                } else {
                    require_role(author_role, Action::RemoveMember)
                }
            }
            EventBody::ChannelCreated { channel_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::CreateChannel)?;
                self.require_new_channel_id(channel_id)
            }
            EventBody::DirectMessageChannelCreated {
                channel_id,
                participant_device_ids,
                ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::CreateChannel)?;
                if participant_device_ids.len() != 2 {
                    return Err(AuthorizationError::EventItemCountTooLarge {
                        label: "direct message participants",
                        actual_count: participant_device_ids.len(),
                        max_count: 2,
                    });
                }
                if !participant_device_ids.contains(&event.event.author_device_id) {
                    return Err(AuthorizationError::EventPayloadRequired {
                        label: "direct message author participant",
                    });
                }
                for participant_device_id in participant_device_ids {
                    self.require_rooted_member(participant_device_id)?;
                }
                self.require_new_channel_id(channel_id)
            }
            EventBody::ChannelDetailsUpdated { channel_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::CreateChannel)?;
                self.require_channel_access(channel_id, &event.event.author_device_id)
            }
            EventBody::DeviceProfileUpdated { .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                Ok(())
            }
            EventBody::PersonDeviceLinked {
                person_id,
                device_id,
            } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                self.require_person_device_link(person_id, device_id, &event.event.author_device_id)
            }
            EventBody::PersonProfileUpdated { person_id, .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                self.require_person_profile_update(person_id, &event.event.author_device_id)
            }
            EventBody::DeviceKeyPackagePublished { .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                Ok(())
            }
            EventBody::PeerEndpointPublished { .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                Ok(())
            }
            EventBody::OpenMlsWorkspaceGroupMemberAdded {
                invitee_device_id, ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(invitee_device_id)?;
                require_role(author_role, Action::ManageOpenMlsGroup)
            }
            EventBody::OpenMlsWorkspaceGroupMemberRemoved {
                removed_device_id, ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                let removed_role = self.require_rooted_member(removed_device_id)?;
                if self.effective_root_owner_device_id() == Some(removed_device_id) {
                    return Err(AuthorizationError::WorkspaceRootCannotBeRemoved {
                        device_id: removed_device_id.clone(),
                    });
                }
                if matches!(removed_role, WorkspaceRole::Owner | WorkspaceRole::Admin) {
                    require_role(author_role, Action::ManagePrivilegedRoles)
                } else {
                    require_role(author_role, Action::ManageOpenMlsGroup)
                }
            }
            EventBody::OpenMlsChannelGroupMemberAdded {
                channel_id,
                invitee_device_id,
                ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(invitee_device_id)?;
                let actual_channel_id = require_event_channel(event)?;
                if actual_channel_id != channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                require_role(author_role, Action::ManageOpenMlsGroup)?;
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
                self.require_channel_access(channel_id, invitee_device_id)?;
                Ok(())
            }
            EventBody::OpenMlsChannelGroupMemberRemoved {
                channel_id,
                removed_device_id,
                ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(removed_device_id)?;
                let actual_channel_id = require_event_channel(event)?;
                if actual_channel_id != channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                require_role(author_role, Action::ManageOpenMlsGroup)?;
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
                self.require_channel_access(channel_id, removed_device_id)?;
                Ok(())
            }
            EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                Ok(())
            }
            EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                let actual_channel_id = require_event_channel(event)?;
                if actual_channel_id != channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
                Ok(())
            }
            EventBody::ContentKeyEpochPublished { scope, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                match scope {
                    ContentKeyScope::Workspace => {
                        require_role(author_role, Action::RotateContentKey)
                    }
                    ContentKeyScope::Channel { channel_id } => {
                        let actual_channel_id = require_event_channel(event)?;
                        if actual_channel_id != channel_id {
                            return Err(AuthorizationError::ChannelMismatch {
                                expected: channel_id.clone(),
                                actual: actual_channel_id.clone(),
                            });
                        }
                        self.require_channel_member_grant(
                            channel_id,
                            &event.event.author_device_id,
                            author_role,
                        )
                    }
                }
            }
            EventBody::ChannelMemberAdded {
                channel_id,
                member_device_id,
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(member_device_id)?;
                if let Some(actual_channel_id) = &event.event.channel_id
                    && actual_channel_id != channel_id
                {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                self.require_channel_member_grant(
                    channel_id,
                    &event.event.author_device_id,
                    author_role,
                )
            }
            EventBody::ChannelMemberRemoved {
                channel_id,
                member_device_id,
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(member_device_id)?;
                if let Some(actual_channel_id) = &event.event.channel_id
                    && actual_channel_id != channel_id
                {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                if &event.event.author_device_id != member_device_id {
                    self.require_channel_member_grant(
                        channel_id,
                        &event.event.author_device_id,
                        author_role,
                    )?;
                }
                self.require_channel_access(channel_id, member_device_id)
            }
            EventBody::MessageCreated { message_id, .. }
            | EventBody::MessageCreatedEncrypted { message_id, .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                let channel_id = require_event_channel(event)?;
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
                if self.messages.contains_key(message_id) {
                    return Err(AuthorizationError::MessageAlreadyCreated {
                        message_id: message_id.clone(),
                    });
                }
                Ok(())
            }
            EventBody::MessageReplyCreated {
                message_id,
                reply_to_message_id,
                ..
            }
            | EventBody::MessageReplyCreatedEncrypted {
                message_id,
                reply_to_message_id,
                ..
            } => {
                if message_id == reply_to_message_id {
                    return Err(AuthorizationError::SelfReplyNotAllowed {
                        message_id: message_id.clone(),
                    });
                }
                self.require_rooted_member(&event.event.author_device_id)?;
                let channel_id = require_event_channel(event)?;
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
                if self.messages.contains_key(message_id) {
                    return Err(AuthorizationError::MessageAlreadyCreated {
                        message_id: message_id.clone(),
                    });
                }
                let reply = self.require_message(reply_to_message_id)?;
                if channel_id != &reply.channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: reply.channel_id.clone(),
                        actual: channel_id.clone(),
                    });
                }
                Ok(())
            }
            EventBody::MessageEdited { message_id, .. }
            | EventBody::MessageEditedEncrypted { message_id, .. }
            | EventBody::MessageDeleted { message_id } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                let message = self.require_message(message_id)?;
                let actual_channel_id = require_event_channel(event)?;
                if actual_channel_id != &message.channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: message.channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                self.require_channel_access(&message.channel_id, &event.event.author_device_id)?;
                match &message.author_device_id {
                    Some(author_device_id) if &event.event.author_device_id == author_device_id => {
                    }
                    Some(author_device_id) => {
                        return Err(AuthorizationError::MessageMutationDenied {
                            message_id: message_id.clone(),
                            device_id: event.event.author_device_id.clone(),
                            author_device_id: author_device_id.clone(),
                        });
                    }
                    None => {
                        return Err(AuthorizationError::MessageAuthorUnknown {
                            message_id: message_id.clone(),
                        });
                    }
                }
                Ok(())
            }
            EventBody::ReactionAdded { message_id, .. }
            | EventBody::ReactionRemoved { message_id, .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                let message = self.require_message(message_id)?;
                let actual_channel_id = require_event_channel(event)?;
                if actual_channel_id != &message.channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: message.channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                self.require_channel_access(&message.channel_id, &event.event.author_device_id)?;
                Ok(())
            }
            EventBody::ReadMarkerUpdated {
                channel_id,
                event_id,
            } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                let actual_channel_id = require_event_channel(event)?;
                if actual_channel_id != channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: channel_id.clone(),
                        actual: actual_channel_id.clone(),
                    });
                }
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
                let target_channel_id = self.event_channels.get(event_id).ok_or_else(|| {
                    AuthorizationError::ReadMarkerTargetNotFound {
                        event_id: event_id.clone(),
                    }
                })?;
                if target_channel_id != channel_id {
                    return Err(AuthorizationError::ChannelMismatch {
                        expected: channel_id.clone(),
                        actual: target_channel_id.clone(),
                    });
                }
                Ok(())
            }
            EventBody::ThresholdGovernancePolicyConfigured { .. }
            | EventBody::ThresholdGovernanceProposalCreated { .. }
            | EventBody::ThresholdGovernanceShareSubmitted { .. }
            | EventBody::ThresholdGovernanceFinalized { .. } => {
                authorize_threshold_governance_event(
                    &self.threshold_governance,
                    &GovernanceValidationContext {
                        workspace_id: &self.workspace_id,
                        roles: &self.roles,
                        root_seen: self.root_seen,
                    },
                    event,
                )
            }
        }
    }

    fn apply_authorized(&mut self, event: &SignedEvent) {
        self.snapshot_sequence = self.snapshot_sequence.saturating_add(1);
        match &event.event.body {
            EventBody::WorkspaceCreated { .. } => {
                self.root_seen = true;
                self.root_device_id = Some(event.event.author_device_id.clone());
                self.root_event_id = Some(event.event_id.clone());
                self.threshold_governance.effective_root_owner_device_id =
                    Some(event.event.author_device_id.clone());
                self.roles
                    .insert(event.event.author_device_id.clone(), WorkspaceRole::Owner);
            }
            EventBody::MemberInvited {
                invitee_device_id,
                role,
            } => {
                self.removed_device_ids.remove(invitee_device_id);
                self.roles.insert(invitee_device_id.clone(), *role);
                for req in self.join_requests.values_mut() {
                    if req.requester_device_id == *invitee_device_id && req.resolved.is_none() {
                        req.resolved = Some(WorkspaceJoinRequestResolution::Approved);
                    }
                }
            }
            EventBody::MemberRoleUpdated {
                member_device_id,
                role,
            } => {
                self.roles.insert(member_device_id.clone(), *role);
            }
            EventBody::WorkspaceAccessPolicyUpdated { .. } => {}
            EventBody::WorkspaceInviteRecorded {
                invite_id,
                invitee_device_id,
                request_id,
                ..
            } => {
                let mut approved_device_request_pairs = HashSet::new();
                if let Some(req_id) = request_id {
                    approved_device_request_pairs
                        .insert((invitee_device_id.clone(), req_id.clone()));
                }
                self.invites.insert(
                    invite_id.clone(),
                    WorkspaceInviteAccess {
                        max_claims: 1,
                        claim_count: 0,
                        revoked: false,
                        invitee_device_id: Some(invitee_device_id.clone()),
                        claimed_device_ids: HashSet::new(),
                        claimed_request_ids: HashSet::new(),
                        approved_device_request_pairs,
                    },
                );
                if let Some(req_id) = request_id
                    && let Some(req) = self.join_requests.get_mut(req_id)
                    && req.requester_device_id == *invitee_device_id
                    && req.resolved.is_none()
                {
                    req.resolved = Some(WorkspaceJoinRequestResolution::Approved);
                }
            }
            EventBody::WorkspaceInviteCapabilityCreated {
                invite_id,
                max_claims,
                ..
            } => {
                self.invites.insert(
                    invite_id.clone(),
                    WorkspaceInviteAccess {
                        max_claims: effective_workspace_invite_max_claims(*max_claims),
                        claim_count: 0,
                        revoked: false,
                        invitee_device_id: None,
                        claimed_device_ids: HashSet::new(),
                        claimed_request_ids: HashSet::new(),
                        approved_device_request_pairs: HashSet::new(),
                    },
                );
            }
            EventBody::WorkspaceInviteClaimed {
                invite_id,
                invitee_device_id,
                request_id,
            } => {
                if let Some(invite) = self.invites.get_mut(invite_id) {
                    invite.claim_count = invite.claim_count.saturating_add(1);
                    invite.claimed_device_ids.insert(invitee_device_id.clone());
                    invite.claimed_request_ids.insert(request_id.clone());
                    invite
                        .approved_device_request_pairs
                        .insert((invitee_device_id.clone(), request_id.clone()));
                }
                if let Some(req) = self.join_requests.get_mut(request_id)
                    && req.requester_device_id == *invitee_device_id
                    && req.resolved.is_none()
                {
                    req.resolved = Some(WorkspaceJoinRequestResolution::Approved);
                }
            }
            EventBody::WorkspaceInviteResolved { invite_id, .. } => {
                if let Some(invite) = self.invites.get_mut(invite_id)
                    && !invite.revoked
                    && invite.claim_count < invite.max_claims
                {
                    invite.revoked = true;
                }
            }
            EventBody::WorkspaceJoinRequestRecorded {
                request_id,
                requester_device_id,
                ..
            } => {
                let already_approved = self.roles.contains_key(requester_device_id)
                    || self.invites.values().any(|invite| {
                        invite
                            .approved_device_request_pairs
                            .contains(&(requester_device_id.clone(), request_id.clone()))
                    });
                self.join_requests.insert(
                    request_id.clone(),
                    WorkspaceJoinRequestAccess {
                        requester_device_id: requester_device_id.clone(),
                        resolved: already_approved
                            .then_some(WorkspaceJoinRequestResolution::Approved),
                    },
                );
            }
            EventBody::WorkspaceJoinRequestResolved {
                request_id,
                resolution,
            } => {
                if let Some(req) = self.join_requests.get_mut(request_id)
                    && req.resolved.is_none()
                {
                    req.resolved = Some(*resolution);
                }
            }
            EventBody::MemberRemoved { removed_device_id } => {
                self.roles.remove(removed_device_id);
                self.removed_device_ids.insert(removed_device_id.clone());
                self.person_links.remove(removed_device_id);
                for channel in self.channels.values_mut() {
                    channel.members.remove(removed_device_id);
                }
                apply_member_removed_to_governance(
                    &mut self.threshold_governance,
                    removed_device_id,
                );
            }
            EventBody::ChannelCreated {
                channel_id,
                is_private,
                ..
            } => {
                let mut members = HashSet::new();
                if *is_private {
                    members.insert(event.event.author_device_id.clone());
                }
                self.channels.insert(
                    channel_id.clone(),
                    ChannelAccess {
                        is_private: *is_private,
                        creator_device_id: event.event.author_device_id.clone(),
                        members,
                    },
                );
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::DirectMessageChannelCreated {
                channel_id,
                participant_device_ids,
                ..
            } => {
                let mut members = participant_device_ids
                    .iter()
                    .cloned()
                    .collect::<HashSet<_>>();
                members.insert(event.event.author_device_id.clone());
                self.channels.insert(
                    channel_id.clone(),
                    ChannelAccess {
                        is_private: true,
                        creator_device_id: event.event.author_device_id.clone(),
                        members,
                    },
                );
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ChannelDetailsUpdated { channel_id, .. } => {
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ChannelMemberAdded {
                channel_id,
                member_device_id,
            } => {
                if let Some(channel) = self.channels.get_mut(channel_id) {
                    channel.members.insert(member_device_id.clone());
                }
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ChannelMemberRemoved {
                channel_id,
                member_device_id,
            } => {
                if let Some(channel) = self.channels.get_mut(channel_id) {
                    channel.members.remove(member_device_id);
                }
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::DeviceProfileUpdated { .. }
            | EventBody::PersonProfileUpdated { .. }
            | EventBody::DeviceKeyPackagePublished { .. }
            | EventBody::PeerEndpointPublished { .. }
            | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
            | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
            | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {}
            EventBody::PersonDeviceLinked {
                person_id,
                device_id,
            } => {
                self.person_links
                    .insert(device_id.clone(), person_id.clone());
            }
            EventBody::OpenMlsChannelGroupMemberAdded { channel_id, .. } => {
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::OpenMlsChannelGroupMemberRemoved { channel_id, .. } => {
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ContentKeyEpochPublished { scope, .. } => {
                if let ContentKeyScope::Channel { channel_id } = scope {
                    self.event_channels
                        .insert(event.event_id.clone(), channel_id.clone());
                }
            }
            EventBody::MessageCreated { message_id, .. }
            | EventBody::MessageCreatedEncrypted { message_id, .. }
            | EventBody::MessageReplyCreated { message_id, .. }
            | EventBody::MessageReplyCreatedEncrypted { message_id, .. } => {
                if let Some(channel_id) = event.event.channel_id.as_ref() {
                    self.messages.insert(
                        message_id.clone(),
                        MessageAccess {
                            channel_id: channel_id.clone(),
                            author_device_id: Some(event.event.author_device_id.clone()),
                        },
                    );
                    self.event_channels
                        .insert(event.event_id.clone(), channel_id.clone());
                }
            }
            EventBody::MessageEdited { message_id, .. }
            | EventBody::MessageEditedEncrypted { message_id, .. }
            | EventBody::MessageDeleted { message_id }
            | EventBody::ReactionAdded { message_id, .. }
            | EventBody::ReactionRemoved { message_id, .. } => {
                if let Some(message) = self.messages.get(message_id) {
                    self.event_channels
                        .insert(event.event_id.clone(), message.channel_id.clone());
                }
            }
            EventBody::ReadMarkerUpdated { channel_id, .. } => {
                self.event_channels
                    .insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ThresholdGovernancePolicyConfigured { .. }
            | EventBody::ThresholdGovernanceProposalCreated { .. }
            | EventBody::ThresholdGovernanceShareSubmitted { .. }
            | EventBody::ThresholdGovernanceFinalized { .. } => {
                apply_authorized_threshold_governance(
                    &mut self.threshold_governance,
                    &mut self.roles,
                    event,
                );
            }
        }

        if !matches!(
            event.event.body,
            EventBody::WorkspaceInviteRecorded { .. }
                | EventBody::WorkspaceInviteCapabilityCreated { .. }
                | EventBody::WorkspaceInviteClaimed { .. }
                | EventBody::WorkspaceInviteResolved { .. }
        ) {
            for invite in self.invites.values_mut() {
                if invite.invitee_device_id.as_ref() == Some(&event.event.author_device_id) {
                    invite.claim_count = invite.max_claims;
                }
            }
        }
    }

    fn require_channel_access(
        &self,
        channel_id: &ChannelId,
        device_id: &DeviceId,
    ) -> Result<(), AuthorizationError> {
        let channel =
            self.channels
                .get(channel_id)
                .ok_or_else(|| AuthorizationError::ChannelNotFound {
                    channel_id: channel_id.clone(),
                })?;

        if !channel.is_private || channel.members.contains(device_id) {
            Ok(())
        } else {
            Err(AuthorizationError::PrivateChannelAccessDenied {
                channel_id: channel_id.clone(),
                device_id: device_id.clone(),
            })
        }
    }

    fn require_channel_member_grant(
        &self,
        channel_id: &ChannelId,
        device_id: &DeviceId,
        role: WorkspaceRole,
    ) -> Result<(), AuthorizationError> {
        let channel =
            self.channels
                .get(channel_id)
                .ok_or_else(|| AuthorizationError::ChannelNotFound {
                    channel_id: channel_id.clone(),
                })?;

        if !channel.is_private {
            if !matches!(role, WorkspaceRole::Guest) {
                return Ok(());
            }
        } else if channel.creator_device_id == *device_id
            || matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin)
        {
            return Ok(());
        }

        Err(AuthorizationError::ChannelMemberGrantDenied {
            channel_id: channel_id.clone(),
            device_id: device_id.clone(),
        })
    }

    fn require_message(
        &self,
        message_id: &MessageId,
    ) -> Result<&MessageAccess, AuthorizationError> {
        self.messages
            .get(message_id)
            .ok_or_else(|| AuthorizationError::MessageNotFound {
                message_id: message_id.clone(),
            })
    }

    fn require_new_channel_id(&self, channel_id: &ChannelId) -> Result<(), AuthorizationError> {
        if self.channels.contains_key(channel_id) {
            Err(AuthorizationError::ChannelAlreadyCreated {
                channel_id: channel_id.clone(),
            })
        } else {
            Ok(())
        }
    }

    fn require_person_profile_update(
        &self,
        person_id: &PersonId,
        device_id: &DeviceId,
    ) -> Result<(), AuthorizationError> {
        if self.person_links.get(device_id) == Some(person_id) {
            Ok(())
        } else {
            Err(AuthorizationError::PersonProfileUpdateDenied {
                person_id: person_id.clone(),
                device_id: device_id.clone(),
            })
        }
    }

    fn require_person_device_link(
        &self,
        person_id: &PersonId,
        device_id: &DeviceId,
        author_device_id: &DeviceId,
    ) -> Result<(), AuthorizationError> {
        if device_id != author_device_id {
            return Err(AuthorizationError::PersonDeviceLinkDenied {
                device_id: author_device_id.clone(),
                linked_device_id: device_id.clone(),
            });
        }
        if let Some(existing_person_id) = self.person_links.get(device_id) {
            if existing_person_id == person_id {
                return Ok(());
            }
            return Err(AuthorizationError::PersonDeviceAlreadyLinked {
                device_id: device_id.clone(),
                existing_person_id: existing_person_id.clone(),
                requested_person_id: person_id.clone(),
            });
        }
        if let Some(existing_device_id) =
            self.person_links
                .iter()
                .find_map(|(linked_device_id, linked_person_id)| {
                    (linked_person_id == person_id).then_some(linked_device_id)
                })
        {
            return Err(AuthorizationError::PersonAlreadyLinked {
                person_id: person_id.clone(),
                existing_device_id: existing_device_id.clone(),
                requested_device_id: device_id.clone(),
            });
        }
        Ok(())
    }

    fn require_rooted_member(
        &self,
        device_id: &DeviceId,
    ) -> Result<WorkspaceRole, AuthorizationError> {
        if !self.root_seen {
            return Err(AuthorizationError::MissingWorkspaceRoot);
        }

        self.role_for(device_id)
            .ok_or_else(|| AuthorizationError::NotAMember {
                device_id: device_id.clone(),
            })
    }
}
