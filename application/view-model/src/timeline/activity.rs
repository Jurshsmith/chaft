use std::collections::{BTreeSet, HashMap, VecDeque};

use chaft_core::{MaterializationReport, MessageView, WorkspaceState};
use chaft_types::{ChannelId, DeviceId, EventBody, EventId, SignedEvent};

use crate::{
    dto::{
        ChannelActivitySnapshot, MAX_UNREAD_NOTIFICATION_EVENTS, THREAD_REPLY_PREVIEW_LIMIT,
        UnreadNotificationEvent, WorkspaceSnapshotOptions,
    },
    helpers::profile_avatar_id,
    timeline::{
        render::{ThreadReplyIndex, thread_reply_index, timeline_window_message_ids},
        signatures::{invalid_signatures_for_snapshot, verified_events_by_id},
        window::{TimelineRowRef, timeline_rows_for_window},
    },
};

pub fn body_override_event_ids_for_snapshot_window(
    state: &WorkspaceState,
    report: &MaterializationReport,
    events: &[SignedEvent],
    reader_device_id: &DeviceId,
    options: &WorkspaceSnapshotOptions,
) -> BTreeSet<EventId> {
    let all_events_by_id = events
        .iter()
        .map(|event| (event.event_id.0.as_str(), event))
        .collect::<HashMap<_, _>>();
    let verified_events_by_id = verified_events_by_id(events);
    let invalid_signatures = invalid_signatures_for_snapshot(events);
    let timeline_rows = timeline_rows_for_window(
        report,
        &verified_events_by_id,
        &all_events_by_id,
        state,
        Some(reader_device_id),
        &invalid_signatures,
        options.timeline_channel_id.as_ref(),
        options,
    );
    let thread_parent_message_ids =
        timeline_window_message_ids(&timeline_rows.rows, &verified_events_by_id);
    let thread_reply_index =
        thread_reply_index(state, &verified_events_by_id, &thread_parent_message_ids);
    let mut event_ids = latest_activity_body_override_event_ids(
        state,
        report,
        &verified_events_by_id,
        Some(reader_device_id),
    );

    for row in timeline_rows.rows.iter().copied() {
        let TimelineRowRef::Applied(event_id) = row else {
            continue;
        };
        collect_applied_timeline_body_override_event_ids(
            event_id,
            &verified_events_by_id,
            &thread_reply_index,
            state,
            Some(reader_device_id),
            &mut event_ids,
        );
    }

    event_ids
}

pub(crate) fn event_timeline_message_id(event: &SignedEvent) -> Option<&chaft_types::MessageId> {
    match &event.event.body {
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageReplyCreated { message_id, .. }
        | EventBody::MessageReplyCreatedEncrypted { message_id, .. } => Some(message_id),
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
        | EventBody::OpenMlsChannelGroupMemberAdded { .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
        | EventBody::ContentKeyEpochPublished { .. }
        | EventBody::ChannelCreated { .. }
        | EventBody::DirectMessageChannelCreated { .. }
        | EventBody::ChannelDetailsUpdated { .. }
        | EventBody::ChannelMemberAdded { .. }
        | EventBody::ChannelMemberRemoved { .. }
        | EventBody::MessageEdited { .. }
        | EventBody::MessageEditedEncrypted { .. }
        | EventBody::MessageDeleted { .. }
        | EventBody::ReactionAdded { .. }
        | EventBody::ReactionRemoved { .. }
        | EventBody::ReadMarkerUpdated { .. }
        | EventBody::ThresholdGovernancePolicyConfigured { .. }
        | EventBody::ThresholdGovernanceProposalCreated { .. }
        | EventBody::ThresholdGovernanceShareSubmitted { .. }
        | EventBody::ThresholdGovernanceFinalized { .. } => None,
    }
}

pub(crate) fn latest_activity_body_override_event_ids(
    state: &WorkspaceState,
    report: &MaterializationReport,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    reader_device_id: Option<&DeviceId>,
) -> BTreeSet<EventId> {
    let mut latest_by_channel = HashMap::<ChannelId, Option<EventId>>::new();
    for event_id in &report.applied_events {
        let Some(event) = verified_events_by_id.get(event_id.0.as_str()) else {
            continue;
        };
        let Some((channel_id, event_id)) =
            channel_activity_body_override_event_id(event, state, reader_device_id)
        else {
            continue;
        };
        latest_by_channel.insert(channel_id, event_id);
    }

    latest_by_channel
        .into_values()
        .flatten()
        .collect::<BTreeSet<_>>()
}

pub(crate) fn channel_activity_body_override_event_id(
    event: &SignedEvent,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
) -> Option<(ChannelId, Option<EventId>)> {
    let (message_id, needs_message_body) = match &event.event.body {
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageReplyCreated { message_id, .. }
        | EventBody::MessageReplyCreatedEncrypted { message_id, .. }
        | EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. }
        | EventBody::ReactionAdded { message_id, .. }
        | EventBody::ReactionRemoved { message_id, .. } => (message_id, true),
        EventBody::MessageDeleted { message_id } => (message_id, false),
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
        | EventBody::OpenMlsChannelGroupMemberAdded { .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
        | EventBody::ContentKeyEpochPublished { .. }
        | EventBody::ChannelCreated { .. }
        | EventBody::DirectMessageChannelCreated { .. }
        | EventBody::ChannelDetailsUpdated { .. }
        | EventBody::ChannelMemberAdded { .. }
        | EventBody::ChannelMemberRemoved { .. }
        | EventBody::ReadMarkerUpdated { .. }
        | EventBody::ThresholdGovernancePolicyConfigured { .. }
        | EventBody::ThresholdGovernanceProposalCreated { .. }
        | EventBody::ThresholdGovernanceShareSubmitted { .. }
        | EventBody::ThresholdGovernanceFinalized { .. } => return None,
    };

    let message = state.messages.get(message_id)?;
    if reader_device_id.is_some_and(|reader_device_id| {
        !state.channel_accessible_to(&message.channel_id, reader_device_id)
    }) {
        return None;
    }

    let event_id = needs_message_body
        .then(|| body_override_event_id_for_message(message))
        .flatten();
    Some((message.channel_id.clone(), event_id))
}

pub(crate) fn collect_applied_timeline_body_override_event_ids(
    event_id: &EventId,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    event_ids: &mut BTreeSet<EventId>,
) {
    let Some(event) = verified_events_by_id.get(event_id.0.as_str()) else {
        return;
    };
    let message_id = match &event.event.body {
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageReplyCreated { message_id, .. }
        | EventBody::MessageReplyCreatedEncrypted { message_id, .. } => message_id,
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
        | EventBody::OpenMlsChannelGroupMemberAdded { .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
        | EventBody::ContentKeyEpochPublished { .. }
        | EventBody::ChannelCreated { .. }
        | EventBody::DirectMessageChannelCreated { .. }
        | EventBody::ChannelDetailsUpdated { .. }
        | EventBody::ChannelMemberAdded { .. }
        | EventBody::ChannelMemberRemoved { .. }
        | EventBody::MessageEdited { .. }
        | EventBody::MessageEditedEncrypted { .. }
        | EventBody::MessageDeleted { .. }
        | EventBody::ReactionAdded { .. }
        | EventBody::ReactionRemoved { .. }
        | EventBody::ReadMarkerUpdated { .. }
        | EventBody::ThresholdGovernancePolicyConfigured { .. }
        | EventBody::ThresholdGovernanceProposalCreated { .. }
        | EventBody::ThresholdGovernanceShareSubmitted { .. }
        | EventBody::ThresholdGovernanceFinalized { .. } => return,
    };
    let Some(message) = state.messages.get(message_id) else {
        return;
    };
    if reader_device_id.is_some_and(|reader_device_id| {
        !state.channel_accessible_to(&message.channel_id, reader_device_id)
    }) {
        return;
    }

    if let Some(event_id) = body_override_event_id_for_message(message) {
        event_ids.insert(event_id);
    }
    if let Some(reply_to_message_id) = message.reply_to_message_id.as_ref()
        && let Some(reply_to) = state.messages.get(reply_to_message_id)
        && let Some(event_id) = body_override_event_id_for_message(reply_to)
    {
        event_ids.insert(event_id);
    }
    for event_id in thread_reply_preview_body_override_event_ids(message, thread_reply_index) {
        event_ids.insert(event_id);
    }
}

pub(crate) fn thread_reply_preview_body_override_event_ids(
    message: &MessageView,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
) -> Vec<EventId> {
    let Some(replies) = thread_reply_index.get(&message.message_id) else {
        return Vec::new();
    };

    let preview_start = replies.len().saturating_sub(THREAD_REPLY_PREVIEW_LIMIT);
    replies[preview_start..]
        .iter()
        .filter_map(|reply| body_override_event_id_for_message(reply.message))
        .collect()
}

pub(crate) fn body_override_event_id_for_message(message: &MessageView) -> Option<EventId> {
    (!message.deleted && message.sealed_markdown.is_some()).then(|| message.author_event_id.clone())
}

pub(crate) struct ChannelProjection {
    pub(crate) latest_activity: HashMap<ChannelId, ChannelActivitySnapshot>,
    pub(crate) unread_counts: HashMap<ChannelId, u32>,
    pub(crate) unread_notification_events: HashMap<ChannelId, VecDeque<UnreadNotificationEvent>>,
}

pub(crate) fn channel_projection_by_channel(
    state: &WorkspaceState,
    report: &MaterializationReport,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    reader_device_id: Option<&DeviceId>,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> ChannelProjection {
    let marker_index_by_channel = reader_device_id
        .map(|reader_device_id| {
            let applied_index_by_event_id = report
                .applied_events
                .iter()
                .enumerate()
                .map(|(index, event_id)| (event_id, index))
                .collect::<HashMap<_, _>>();
            state
                .read_markers
                .get(reader_device_id)
                .into_iter()
                .flat_map(|channels| channels.iter())
                .filter_map(|(channel_id, marker_event_id)| {
                    applied_index_by_event_id
                        .get(marker_event_id)
                        .copied()
                        .map(|index| (channel_id, index))
                })
                .collect::<HashMap<_, _>>()
        })
        .unwrap_or_default();

    let mut projection = ChannelProjection {
        latest_activity: HashMap::new(),
        unread_counts: HashMap::new(),
        unread_notification_events: HashMap::new(),
    };
    for (index, event_id) in report.applied_events.iter().enumerate() {
        let Some(event) = verified_events_by_id.get(event_id.0.as_str()) else {
            continue;
        };

        if let Some((channel_id, activity)) =
            channel_activity_for_event(event, state, reader_device_id, body_overrides_by_event_id)
        {
            projection.latest_activity.insert(channel_id, activity);
        }

        let Some(reader_device_id) = reader_device_id else {
            continue;
        };
        if &event.event.author_device_id == reader_device_id {
            continue;
        }
        if !matches!(
            &event.event.body,
            EventBody::MessageCreated { .. }
                | EventBody::MessageCreatedEncrypted { .. }
                | EventBody::MessageReplyCreated { .. }
                | EventBody::MessageReplyCreatedEncrypted { .. }
        ) {
            continue;
        }
        let Some(channel_id) = event.event.channel_id.as_ref() else {
            continue;
        };
        if !state.channel_accessible_to(channel_id, reader_device_id) {
            continue;
        }
        if marker_index_by_channel
            .get(channel_id)
            .is_some_and(|read_index| index <= *read_index)
        {
            continue;
        }
        let count = projection
            .unread_counts
            .entry(channel_id.clone())
            .or_default();
        *count = count.saturating_add(1);
        let Some(message_id) = event_timeline_message_id(event) else {
            continue;
        };
        if state
            .messages
            .get(message_id)
            .is_none_or(|message| message.deleted)
        {
            continue;
        }
        let recent_events = projection
            .unread_notification_events
            .entry(channel_id.clone())
            .or_default();
        if recent_events.len() == MAX_UNREAD_NOTIFICATION_EVENTS {
            recent_events.pop_front();
        }
        recent_events.push_back(UnreadNotificationEvent {
            event_id: event_id.0.clone(),
            message_id: message_id.0.clone(),
            author_display_name: state
                .profiles
                .get(&event.event.author_device_id)
                .map(|profile| profile.display_name.clone()),
            physical_ms: event.event.timestamp.physical_ms,
        });
    }

    projection
}

pub(crate) fn channel_activity_for_event(
    event: &SignedEvent,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Option<(ChannelId, ChannelActivitySnapshot)> {
    let (message_id, preview) = match &event.event.body {
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageReplyCreated { message_id, .. }
        | EventBody::MessageReplyCreatedEncrypted { message_id, .. } => {
            let message = state.messages.get(message_id)?;
            (
                message_id,
                message_activity_preview(message, &event.event_id, body_overrides_by_event_id),
            )
        }
        EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. } => {
            let message = state.messages.get(message_id)?;
            (
                message_id,
                format!(
                    "Edited: {}",
                    message_activity_preview(message, &event.event_id, body_overrides_by_event_id)
                ),
            )
        }
        EventBody::MessageDeleted { message_id } => (message_id, "Message deleted".to_owned()),
        EventBody::ReactionAdded {
            message_id,
            reaction,
        } => (message_id, format!("Reacted {}", compact_preview(reaction))),
        EventBody::ReactionRemoved {
            message_id,
            reaction,
        } => (
            message_id,
            format!("Removed reaction {}", compact_preview(reaction)),
        ),
        _ => return None,
    };

    let message = state.messages.get(message_id)?;
    if reader_device_id.is_some_and(|reader_device_id| {
        !state.channel_accessible_to(&message.channel_id, reader_device_id)
    }) {
        return None;
    }

    Some((
        message.channel_id.clone(),
        ChannelActivitySnapshot {
            event_id: event.event_id.0.clone(),
            message_id: Some(message.message_id.0.clone()),
            author_device_id: event.event.author_device_id.0.clone(),
            author_display_name: state
                .profiles
                .get(&event.event.author_device_id)
                .map(|profile| profile.display_name.clone()),
            author_avatar_id: profile_avatar_id(state, &event.event.author_device_id),
            physical_ms: event.event.timestamp.physical_ms,
            preview,
        },
    ))
}

pub(crate) fn message_activity_preview(
    message: &MessageView,
    event_id: &EventId,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> String {
    if message.deleted {
        return "Message deleted".to_owned();
    }

    if let Some(body) = body_overrides_by_event_id
        .get(&event_id.0)
        .or_else(|| body_overrides_by_event_id.get(&message.author_event_id.0))
    {
        return compact_preview(body);
    }

    if message.sealed_markdown.is_some() {
        return "Encrypted message".to_owned();
    }

    if !message.markdown.trim().is_empty() {
        return compact_preview(&message.markdown);
    }

    match message.attachments.len() {
        0 => "Message".to_owned(),
        1 => format!(
            "Attachment: {}",
            compact_preview(&message.attachments[0].display_name)
        ),
        count => format!("{count} attachments"),
    }
}

pub(crate) fn compact_preview(value: &str) -> String {
    const MAX_PREVIEW_CHARS: usize = 96;
    let compact = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() <= MAX_PREVIEW_CHARS {
        return compact;
    }

    let mut preview = compact
        .chars()
        .take(MAX_PREVIEW_CHARS.saturating_sub(3))
        .collect::<String>();
    preview.push_str("...");
    preview
}
