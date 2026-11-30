use std::collections::{HashMap, HashSet};

use chaft_types::{
    ChannelId, ContentKeyScope, DeviceId, EventBody, EventId, MessageId, PersonId, SignedEvent,
    TrustSnapshot, WorkspaceId, WorkspaceRole, effective_workspace_invite_max_claims,
};

use crate::{AuthorizationError, validation::*};

#[derive(Debug, Clone)]
pub struct WorkspaceAccessIndex {
    workspace_id: WorkspaceId,
    roles: HashMap<DeviceId, WorkspaceRole>,
    channels: HashMap<ChannelId, ChannelAccess>,
    messages: HashMap<MessageId, MessageAccess>,
    event_channels: HashMap<EventId, ChannelId>,
    invites: HashMap<String, WorkspaceInviteAccess>,
    join_requests: HashSet<String>,
    person_links: HashMap<DeviceId, PersonId>,
    root_device_id: Option<DeviceId>,
    root_seen: bool,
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
            join_requests: HashSet::new(),
            person_links: HashMap::new(),
            root_device_id: None,
            root_seen: false,
        }
    }

    pub fn from_trust_snapshot(snapshot: &TrustSnapshot) -> Result<Self, AuthorizationError> {
        if snapshot.schema_version != 1 {
            return Err(AuthorizationError::InvalidTrustSnapshot);
        }
        validate_trust_snapshot_ids(snapshot)?;

        let mut index = Self::new(snapshot.workspace_id.clone());
        index.root_seen = true;
        index.root_device_id = Some(snapshot.root_author_device_id.clone());
        index
            .roles
            .insert(snapshot.root_author_device_id.clone(), WorkspaceRole::Owner);
        for role in &snapshot.roles {
            if index.roles.contains_key(&role.device_id) {
                return Err(AuthorizationError::InvalidTrustSnapshot);
            }
            index.roles.insert(role.device_id.clone(), role.role);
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
        Ok(index)
    }

    pub fn role_for(&self, device_id: &DeviceId) -> Option<WorkspaceRole> {
        self.roles.get(device_id).copied()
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
            EventBody::MemberInvited { role, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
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
                if self.root_device_id.as_ref() == Some(member_device_id) {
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
            EventBody::WorkspaceInviteRecorded { role, .. }
            | EventBody::WorkspaceInviteCapabilityCreated { role, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                if matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin) {
                    require_role(author_role, Action::ManagePrivilegedRoles)
                } else {
                    require_role(author_role, Action::InviteMember)
                }
            }
            EventBody::WorkspaceInviteClaimed { invite_id, .. } => {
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
                Ok(())
            }
            EventBody::WorkspaceInviteResolved { invite_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::InviteMember)?;
                if self.invites.contains_key(invite_id) {
                    Ok(())
                } else {
                    Err(AuthorizationError::InviteNotFound {
                        invite_id: invite_id.clone(),
                    })
                }
            }
            EventBody::WorkspaceJoinRequestRecorded { .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::ManageJoinRequests)
            }
            EventBody::WorkspaceJoinRequestResolved { request_id, .. } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                require_role(author_role, Action::ManageJoinRequests)?;
                if self.join_requests.contains(request_id) {
                    Ok(())
                } else {
                    Err(AuthorizationError::JoinRequestNotFound {
                        request_id: request_id.clone(),
                    })
                }
            }
            EventBody::MemberRemoved { removed_device_id } => {
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                let removed_role = self.require_rooted_member(removed_device_id)?;
                if self.root_device_id.as_ref() == Some(removed_device_id) {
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
                self.require_new_channel_id(channel_id)?;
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
                Ok(())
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
                self.require_workspace_openmls_committer(&event.event.author_device_id)?;
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(invitee_device_id)?;
                require_role(author_role, Action::ManageOpenMlsGroup)
            }
            EventBody::OpenMlsWorkspaceGroupMemberRemoved {
                removed_device_id, ..
            } => {
                self.require_workspace_openmls_committer(&event.event.author_device_id)?;
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                let removed_role = self.require_rooted_member(removed_device_id)?;
                if self.root_device_id.as_ref() == Some(removed_device_id) {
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
                self.require_channel_openmls_committer(channel_id, &event.event.author_device_id)?;
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(invitee_device_id)?;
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
                )?;
                self.require_channel_access(channel_id, invitee_device_id)?;
                Ok(())
            }
            EventBody::OpenMlsChannelGroupMemberRemoved {
                channel_id,
                removed_device_id,
                ..
            } => {
                self.require_channel_openmls_committer(channel_id, &event.event.author_device_id)?;
                let author_role = self.require_rooted_member(&event.event.author_device_id)?;
                self.require_rooted_member(removed_device_id)?;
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
                )?;
                self.require_channel_access(channel_id, removed_device_id)?;
                Ok(())
            }
            EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {
                self.require_workspace_openmls_committer(&event.event.author_device_id)?;
                self.require_rooted_member(&event.event.author_device_id)?;
                Ok(())
            }
            EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
                self.require_channel_openmls_committer(channel_id, &event.event.author_device_id)?;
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
                if &event.event.author_device_id != member_device_id {
                    self.require_channel_member_grant(
                        channel_id,
                        &event.event.author_device_id,
                        author_role,
                    )?;
                }
                self.require_channel_access(channel_id, member_device_id)
            }
            EventBody::MessageCreated { .. } | EventBody::MessageCreatedEncrypted { .. } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                let channel_id = require_event_channel(event)?;
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
                Ok(())
            }
            EventBody::MessageReplyCreated {
                reply_to_message_id,
                ..
            }
            | EventBody::MessageReplyCreatedEncrypted {
                reply_to_message_id,
                ..
            } => {
                self.require_rooted_member(&event.event.author_device_id)?;
                let channel_id = require_event_channel(event)?;
                self.require_channel_access(channel_id, &event.event.author_device_id)?;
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
        }
    }

    fn apply_authorized(&mut self, event: &SignedEvent) {
        match &event.event.body {
            EventBody::WorkspaceCreated { .. } => {
                self.root_seen = true;
                self.root_device_id = Some(event.event.author_device_id.clone());
                self.roles
                    .insert(event.event.author_device_id.clone(), WorkspaceRole::Owner);
            }
            EventBody::MemberInvited {
                invitee_device_id,
                role,
            } => {
                self.roles.insert(invitee_device_id.clone(), *role);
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
                ..
            } => {
                self.invites.insert(
                    invite_id.clone(),
                    WorkspaceInviteAccess {
                        max_claims: 1,
                        claim_count: 0,
                        revoked: false,
                        invitee_device_id: Some(invitee_device_id.clone()),
                    },
                );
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
                    },
                );
            }
            EventBody::WorkspaceInviteClaimed { invite_id, .. } => {
                if let Some(invite) = self.invites.get_mut(invite_id) {
                    invite.claim_count = invite.claim_count.saturating_add(1);
                }
            }
            EventBody::WorkspaceInviteResolved { invite_id, .. } => {
                if let Some(invite) = self.invites.get_mut(invite_id) {
                    invite.revoked = true;
                }
            }
            EventBody::WorkspaceJoinRequestRecorded { request_id, .. } => {
                self.join_requests.insert(request_id.clone());
            }
            EventBody::WorkspaceJoinRequestResolved { .. } => {}
            EventBody::MemberRemoved { removed_device_id } => {
                self.roles.remove(removed_device_id);
                self.person_links.remove(removed_device_id);
                for channel in self.channels.values_mut() {
                    channel.members.remove(removed_device_id);
                }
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

        if !channel.is_private
            || channel.creator_device_id == *device_id
            || matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin)
        {
            Ok(())
        } else {
            Err(AuthorizationError::ChannelMemberGrantDenied {
                channel_id: channel_id.clone(),
                device_id: device_id.clone(),
            })
        }
    }

    fn require_workspace_openmls_committer(
        &self,
        device_id: &DeviceId,
    ) -> Result<(), AuthorizationError> {
        let creator_device_id = self
            .root_device_id
            .as_ref()
            .ok_or(AuthorizationError::MissingWorkspaceRoot)?;
        if creator_device_id == device_id {
            Ok(())
        } else {
            Err(AuthorizationError::WorkspaceOpenMlsCommitterDenied {
                device_id: device_id.clone(),
                creator_device_id: creator_device_id.clone(),
            })
        }
    }

    fn require_channel_openmls_committer(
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
        if channel.creator_device_id == *device_id {
            Ok(())
        } else {
            Err(AuthorizationError::ChannelOpenMlsCommitterDenied {
                channel_id: channel_id.clone(),
                device_id: device_id.clone(),
                creator_device_id: channel.creator_device_id.clone(),
            })
        }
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
