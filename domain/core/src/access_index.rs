use std::collections::{HashMap, HashSet};

use chaft_identity::{validate_peer_invite_capability_key, verify_peer_invite_claim};
use chaft_types::{
    ChannelId, ContentKeyScope, DeviceId, EventBody, EventId, MessageId, PeerInviteClaim, PersonId,
    SignedEvent, WorkspaceId, WorkspaceJoinRequestResolution, WorkspaceRole,
    effective_workspace_invite_max_claims,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    AuthorizationError,
    threshold_governance::{
        GovernanceValidationContext, ThresholdGovernanceIndex,
        apply_authorized_threshold_governance, apply_member_removed_to_governance,
        authorize_threshold_governance_event,
    },
    validation::*,
};

#[path = "access_index_snapshot.rs"]
mod snapshot;

#[derive(Debug, Clone)]
pub struct WorkspaceAccessIndex {
    workspace_id: WorkspaceId,
    roles: HashMap<DeviceId, WorkspaceRole>,
    channels: HashMap<ChannelId, ChannelAccess>,
    messages: HashMap<MessageId, MessageAccess>,
    event_channels: HashMap<EventId, ChannelId>,
    invites: HashMap<String, WorkspaceInviteAccess>,
    peer_invite_request_ids: HashSet<String>,
    peer_invite_event_parents: HashMap<EventId, Vec<EventId>>,
    has_full_history: bool,
    applied_event_ids: HashSet<EventId>,
    deleted: bool,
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
    peer_terms: Option<PeerInviteTerms>,
}

#[derive(Debug, Clone)]
struct PeerInviteTerms {
    creation_event_id: EventId,
    created_at_ms: u64,
    expires_at_ms: u64,
    capability_public_key: String,
    admissions: HashMap<DeviceId, PeerInviteClaim>,
    revocation_event_ids: HashSet<EventId>,
}

fn peer_invite_times(event: &SignedEvent, expires_at: &str) -> Option<(u64, u64)> {
    let created_at_ms = u64::try_from(event.event.timestamp.physical_ms).ok()?;
    let expires_at = OffsetDateTime::parse(expires_at, &Rfc3339).ok()?;
    let expires_at_ms = u64::try_from(expires_at.unix_timestamp_nanos() / 1_000_000).ok()?;
    (created_at_ms > 0 && expires_at_ms > created_at_ms).then_some((created_at_ms, expires_at_ms))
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
            peer_invite_request_ids: HashSet::new(),
            peer_invite_event_parents: HashMap::new(),
            has_full_history: true,
            applied_event_ids: HashSet::new(),
            deleted: false,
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

    pub fn snapshot_sequence(&self) -> u64 {
        self.snapshot_sequence
    }

    pub fn role_for(&self, device_id: &DeviceId) -> Option<WorkspaceRole> {
        self.roles.get(device_id).copied()
    }

    pub fn is_workspace_deleted(&self) -> bool {
        self.deleted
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

    pub fn authorize_member_removal(
        &self,
        author_device_id: &DeviceId,
        removed_device_id: &DeviceId,
    ) -> Result<(), AuthorizationError> {
        if self.deleted {
            return Err(AuthorizationError::WorkspaceDeleted);
        }
        let author_role = self.require_rooted_member(author_device_id)?;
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
        if self.deleted {
            return Err(AuthorizationError::WorkspaceDeleted);
        }
        validate_event_body_payload_sizes(&event.event.body)?;

        match &event.event.body {
            EventBody::WorkspaceCreated { .. } => {
                if self.root_seen {
                    return Err(AuthorizationError::WorkspaceAlreadyCreated);
                }
                Ok(())
            }
            EventBody::WorkspaceDeleted { .. } => {
                if !self.has_full_history
                    || !self.root_seen
                    || event
                        .event
                        .parents
                        .iter()
                        .any(|parent| !self.applied_event_ids.contains(parent))
                {
                    return Err(AuthorizationError::WorkspaceDeletionHistoryRequired);
                }
                let author = &event.event.author_device_id;
                if self.effective_root_owner_device_id() != Some(author)
                    || self.role_for(author) != Some(WorkspaceRole::Owner)
                {
                    return Err(AuthorizationError::WorkspaceDeletionPrimaryOwnerRequired);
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
            EventBody::WorkspaceAccessPolicyUpdated { .. }
            | EventBody::WorkspaceDetailsUpdated { .. } => {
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
            EventBody::WorkspacePeerInviteCreated {
                invite_id,
                expires_at,
                capability_public_key,
                ..
            } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::InviteMember)?;
                if self.invites.contains_key(invite_id) {
                    return Err(AuthorizationError::InviteAlreadyCreated {
                        invite_id: invite_id.clone(),
                    });
                }
                if !self.has_full_history {
                    return Err(AuthorizationError::PeerInviteHistoryRequired {
                        invite_id: invite_id.clone(),
                    });
                }
                if event.event.channel_id.is_some()
                    || peer_invite_times(event, expires_at).is_none()
                    || !validate_peer_invite_capability_key(capability_public_key)
                {
                    return Err(AuthorizationError::InvalidPeerInvite {
                        invite_id: invite_id.clone(),
                    });
                }
                Ok(())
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
                if invite.peer_terms.is_some() {
                    return Err(AuthorizationError::InvalidPeerInvite {
                        invite_id: invite_id.clone(),
                    });
                }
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
            EventBody::WorkspacePeerInviteRedeemed {
                invite_id,
                request_id,
                invitee_device_id,
                redeemed_at_ms,
                proof_json,
            } => self.authorize_peer_invite_redemption(
                event,
                invite_id,
                request_id,
                invitee_device_id,
                *redeemed_at_ms,
                proof_json,
            ),
            EventBody::WorkspaceInviteResolved { invite_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::InviteMember)?;
                let invite = self.invites.get(invite_id).ok_or_else(|| {
                    AuthorizationError::InviteNotFound {
                        invite_id: invite_id.clone(),
                    }
                })?;
                if let Some(terms) = &invite.peer_terms {
                    if event.event.channel_id.is_some() {
                        return Err(AuthorizationError::InvalidPeerInvite {
                            invite_id: invite_id.clone(),
                        });
                    }
                    if self.peer_invite_has_prior_revocation(event, terms) {
                        return Err(AuthorizationError::InviteRevoked {
                            invite_id: invite_id.clone(),
                        });
                    }
                    return Ok(());
                }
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
                self.authorize_member_removal(&event.event.author_device_id, removed_device_id)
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

    fn authorize_peer_invite_redemption(
        &self,
        event: &SignedEvent,
        invite_id: &str,
        request_id: &str,
        invitee_device_id: &DeviceId,
        redeemed_at_ms: u64,
        proof_json: &str,
    ) -> Result<(), AuthorizationError> {
        let author = &event.event.author_device_id;
        let author_role = self.require_rooted_member(author)?;
        require_role(author_role, Action::RedeemWorkspacePeerInvite)?;
        if !self.has_full_history {
            return Err(AuthorizationError::PeerInviteHistoryRequired {
                invite_id: invite_id.to_owned(),
            });
        }
        let invalid = || AuthorizationError::InvalidPeerInvite {
            invite_id: invite_id.to_owned(),
        };
        let invite =
            self.invites
                .get(invite_id)
                .ok_or_else(|| AuthorizationError::InviteNotFound {
                    invite_id: invite_id.to_owned(),
                })?;
        let terms = invite.peer_terms.as_ref().ok_or_else(invalid)?;
        if self.peer_invite_has_prior_revocation(event, terms) {
            return Err(AuthorizationError::InviteRevoked {
                invite_id: invite_id.to_owned(),
            });
        }
        if event.event.channel_id.is_some()
            || author == invitee_device_id
            || self.removed_device_ids.contains(invitee_device_id)
            || !event.event.parents.contains(&terms.creation_event_id)
            || u64::try_from(event.event.timestamp.physical_ms).ok() != Some(redeemed_at_ms)
            || redeemed_at_ms < terms.created_at_ms
        {
            return Err(invalid());
        }
        if redeemed_at_ms >= terms.expires_at_ms {
            return Err(AuthorizationError::PeerInviteExpired {
                invite_id: invite_id.to_owned(),
            });
        }
        let claim = serde_json::from_str::<PeerInviteClaim>(proof_json).map_err(|_| invalid())?;
        if claim.fields.workspace_id != self.workspace_id.0
            || claim.fields.invite_id != invite_id
            || claim.fields.request_id != request_id
            || claim.fields.claimant_device_id != invitee_device_id.0
            || !verify_peer_invite_claim(&terms.capability_public_key, &claim)
        {
            return Err(invalid());
        }
        if self.roles.contains_key(invitee_device_id)
            && terms.admissions.get(invitee_device_id) == Some(&claim)
        {
            // A concurrent response to the same claimant may be a parent of
            // later events. Accept its proof without granting membership again.
            return Ok(());
        }
        if self.roles.contains_key(invitee_device_id)
            || terms.admissions.contains_key(invitee_device_id)
            || self.peer_invite_request_ids.contains(request_id)
        {
            return Err(AuthorizationError::InviteAlreadyClaimed {
                invite_id: invite_id.to_owned(),
                invitee_device_id: invitee_device_id.clone(),
                request_id: request_id.to_owned(),
            });
        }
        if let Some(request) = self.join_requests.get(request_id) {
            if &request.requester_device_id != invitee_device_id {
                return Err(AuthorizationError::InviteTargetMismatch {
                    invite_id: invite_id.to_owned(),
                    expected_device_id: request.requester_device_id.clone(),
                    actual_device_id: invitee_device_id.clone(),
                });
            }
            if request.resolved.is_some() {
                return Err(AuthorizationError::JoinRequestAlreadyResolved {
                    request_id: request_id.to_owned(),
                });
            }
        }
        Ok(())
    }

    fn peer_invite_has_prior_revocation(
        &self,
        event: &SignedEvent,
        terms: &PeerInviteTerms,
    ) -> bool {
        if terms.revocation_event_ids.is_empty() {
            return false;
        }
        let mut unseen = event.event.parents.iter().collect::<Vec<_>>();
        let mut visited = HashSet::new();
        while let Some(parent_id) = unseen.pop() {
            if terms.revocation_event_ids.contains(parent_id) {
                return true;
            }
            if visited.insert(parent_id)
                && let Some(parents) = self.peer_invite_event_parents.get(parent_id)
            {
                unseen.extend(parents);
            }
        }
        false
    }

    fn apply_authorized(&mut self, event: &SignedEvent) {
        self.snapshot_sequence = self.snapshot_sequence.saturating_add(1);
        self.applied_event_ids.insert(event.event_id.clone());
        if !self.peer_invite_event_parents.is_empty()
            || matches!(
                event.event.body,
                EventBody::WorkspacePeerInviteCreated { .. }
            )
        {
            self.peer_invite_event_parents
                .insert(event.event_id.clone(), event.event.parents.clone());
        }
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
            EventBody::WorkspaceDeleted { .. } => self.deleted = true,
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
            EventBody::WorkspaceAccessPolicyUpdated { .. }
            | EventBody::WorkspaceDetailsUpdated { .. } => {}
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
                        peer_terms: None,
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
                        peer_terms: None,
                    },
                );
            }
            EventBody::WorkspacePeerInviteCreated {
                invite_id,
                expires_at,
                capability_public_key,
                ..
            } => {
                if let Some((created_at_ms, expires_at_ms)) = peer_invite_times(event, expires_at) {
                    self.invites.insert(
                        invite_id.clone(),
                        WorkspaceInviteAccess {
                            max_claims: u32::MAX,
                            claim_count: 0,
                            revoked: false,
                            invitee_device_id: None,
                            claimed_device_ids: HashSet::new(),
                            claimed_request_ids: HashSet::new(),
                            approved_device_request_pairs: HashSet::new(),
                            peer_terms: Some(PeerInviteTerms {
                                creation_event_id: event.event_id.clone(),
                                created_at_ms,
                                expires_at_ms,
                                capability_public_key: capability_public_key.clone(),
                                admissions: HashMap::new(),
                                revocation_event_ids: HashSet::new(),
                            }),
                        },
                    );
                }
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
            EventBody::WorkspacePeerInviteRedeemed {
                invite_id,
                request_id,
                invitee_device_id,
                proof_json,
                ..
            } => {
                if let Some(invite) = self.invites.get_mut(invite_id)
                    && let Some(terms) = &mut invite.peer_terms
                    && let std::collections::hash_map::Entry::Vacant(admission) =
                        terms.admissions.entry(invitee_device_id.clone())
                    && let Ok(claim) = serde_json::from_str::<PeerInviteClaim>(proof_json)
                {
                    admission.insert(claim);
                    self.roles
                        .insert(invitee_device_id.clone(), WorkspaceRole::Member);
                    self.peer_invite_request_ids.insert(request_id.clone());
                    invite.claim_count = invite.claim_count.saturating_add(1);
                    invite.claimed_device_ids.insert(invitee_device_id.clone());
                    invite.claimed_request_ids.insert(request_id.clone());
                    invite
                        .approved_device_request_pairs
                        .insert((invitee_device_id.clone(), request_id.clone()));
                    if let Some(request) = self.join_requests.get_mut(request_id) {
                        request.resolved = Some(WorkspaceJoinRequestResolution::Approved);
                    }
                }
            }
            EventBody::WorkspaceInviteResolved { invite_id, .. } => {
                if let Some(invite) = self.invites.get_mut(invite_id) {
                    if let Some(terms) = &mut invite.peer_terms {
                        terms.revocation_event_ids.insert(event.event_id.clone());
                        invite.revoked = true;
                    } else if invite.claim_count < invite.max_claims {
                        invite.revoked = true;
                    }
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
                | EventBody::WorkspacePeerInviteCreated { .. }
                | EventBody::WorkspacePeerInviteRedeemed { .. }
                | EventBody::WorkspaceInviteResolved { .. }
                | EventBody::WorkspaceDeleted { .. }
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
