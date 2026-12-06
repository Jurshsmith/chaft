use chaft_core::{WorkspaceInviteStatus, WorkspaceJoinRequestStatus, WorkspaceState};
use chaft_types::{ChannelId, ContentKeyScope, DeviceId, EventBody, SignedEvent, WorkspaceRole};

use crate::dto::WorkspaceMemberSnapshot;

pub(crate) fn event_body_channel_id(body: &EventBody) -> Option<&ChannelId> {
    match body {
        EventBody::ChannelCreated { channel_id, .. }
        | EventBody::DirectMessageChannelCreated { channel_id, .. }
        | EventBody::ChannelDetailsUpdated { channel_id, .. }
        | EventBody::ChannelMemberAdded { channel_id, .. }
        | EventBody::ChannelMemberRemoved { channel_id, .. }
        | EventBody::OpenMlsChannelGroupMemberAdded { channel_id, .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { channel_id, .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. }
        | EventBody::ReadMarkerUpdated { channel_id, .. } => Some(channel_id),
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Channel { channel_id },
            ..
        } => Some(channel_id),
        EventBody::WorkspaceCreated { .. }
        | EventBody::MemberInvited { .. }
        | EventBody::MemberRoleUpdated { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::WorkspaceDetailsUpdated { .. }
        | EventBody::WorkspaceDeleted { .. }
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
        | EventBody::WorkspacePeerInviteCreated { .. }
        | EventBody::WorkspacePeerInviteRedeemed { .. }
        | EventBody::WorkspaceInviteResolved { .. }
        | EventBody::WorkspaceJoinRequestRecorded { .. }
        | EventBody::WorkspaceJoinRequestResolved { .. }
        | EventBody::MemberRemoved { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PersonDeviceLinked { .. }
        | EventBody::PersonProfileUpdated { .. }
        | EventBody::DeviceKeyPackagePublished { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Workspace,
            ..
        }
        | EventBody::MessageCreated { .. }
        | EventBody::MessageReplyCreated { .. }
        | EventBody::MessageCreatedEncrypted { .. }
        | EventBody::MessageReplyCreatedEncrypted { .. }
        | EventBody::MessageEdited { .. }
        | EventBody::MessageEditedEncrypted { .. }
        | EventBody::MessageDeleted { .. }
        | EventBody::ReactionAdded { .. }
        | EventBody::ReactionRemoved { .. }
        | EventBody::ThresholdGovernancePolicyConfigured { .. }
        | EventBody::ThresholdGovernanceProposalCreated { .. }
        | EventBody::ThresholdGovernanceShareSubmitted { .. }
        | EventBody::ThresholdGovernanceFinalized { .. } => None,
    }
}

pub(crate) fn event_message_channel_id<'a>(
    body: &EventBody,
    state: &'a WorkspaceState,
) -> Option<&'a ChannelId> {
    match body {
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. }
        | EventBody::MessageDeleted { message_id }
        | EventBody::ReactionAdded { message_id, .. }
        | EventBody::ReactionRemoved { message_id, .. } => state
            .messages
            .get(message_id)
            .map(|message| &message.channel_id),
        EventBody::MessageReplyCreated {
            message_id,
            reply_to_message_id,
            ..
        }
        | EventBody::MessageReplyCreatedEncrypted {
            message_id,
            reply_to_message_id,
            ..
        } => state
            .messages
            .get(message_id)
            .or_else(|| state.messages.get(reply_to_message_id))
            .map(|message| &message.channel_id),
        _ => None,
    }
}

pub(crate) fn event_all_channel_ids<'a>(
    event: &'a SignedEvent,
    state: &'a WorkspaceState,
) -> Vec<&'a ChannelId> {
    let mut channel_ids = Vec::with_capacity(3);
    if let Some(channel_id) = event.event.channel_id.as_ref() {
        channel_ids.push(channel_id);
    }
    if let Some(channel_id) = event_body_channel_id(&event.event.body)
        && !channel_ids.contains(&channel_id)
    {
        channel_ids.push(channel_id);
    }
    if let Some(channel_id) = event_message_channel_id(&event.event.body, state)
        && !channel_ids.contains(&channel_id)
    {
        channel_ids.push(channel_id);
    }
    channel_ids
}

pub(crate) fn event_primary_channel_id(event: &SignedEvent) -> Option<&ChannelId> {
    event
        .event
        .channel_id
        .as_ref()
        .or_else(|| event_body_channel_id(&event.event.body))
}

pub(crate) fn join_request_status_label(status: WorkspaceJoinRequestStatus) -> &'static str {
    match status {
        WorkspaceJoinRequestStatus::Waiting => "waiting",
        WorkspaceJoinRequestStatus::Approved => "approved",
        WorkspaceJoinRequestStatus::Declined => "declined",
        WorkspaceJoinRequestStatus::Revoked => "revoked",
    }
}

pub(crate) fn invite_status_label(status: WorkspaceInviteStatus) -> &'static str {
    match status {
        WorkspaceInviteStatus::Invited => "invited",
        WorkspaceInviteStatus::Accepted => "accepted",
        WorkspaceInviteStatus::Revoked => "revoked",
    }
}

pub(crate) fn invite_status_rank(status: &str) -> u8 {
    match status {
        "invited" => 0,
        "accepted" => 1,
        "revoked" => 2,
        _ => 3,
    }
}

pub(crate) fn join_request_status_rank(status: &str) -> u8 {
    match status {
        "waiting" => 0,
        "approved" => 1,
        "declined" => 2,
        "revoked" => 3,
        _ => 4,
    }
}

pub(crate) fn profile_display_name(state: &WorkspaceState, device_id: &DeviceId) -> Option<String> {
    state
        .profiles
        .get(device_id)
        .and_then(|profile| non_empty_string(profile.display_name.clone()))
}

pub(crate) fn profile_avatar_id(state: &WorkspaceState, device_id: &DeviceId) -> String {
    state
        .person_device_links
        .get(device_id)
        .and_then(|link| state.person_profiles.get(&link.person_id))
        .map(|profile| profile.avatar_id.trim())
        .filter(|avatar_id| !avatar_id.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            state
                .profiles
                .get(device_id)
                .map(|profile| profile.avatar_id.trim())
                .filter(|avatar_id| !avatar_id.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

pub(crate) fn non_empty_string(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

pub(crate) fn role_rank(role: WorkspaceRole) -> u8 {
    match role {
        WorkspaceRole::Owner => 0,
        WorkspaceRole::Admin => 1,
        WorkspaceRole::Member => 2,
        WorkspaceRole::Guest => 3,
    }
}

pub(crate) fn member_sort_label(member: &WorkspaceMemberSnapshot) -> &str {
    member
        .display_name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(&member.device_id)
}
