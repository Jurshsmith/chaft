use std::collections::{BTreeMap, HashMap, HashSet};

use chaft_core::{MessageView, MissingHistoryGap, WorkspaceState};
use chaft_types::{DeviceId, EventBody, EventId, MessageId, SignedEvent};

use crate::{
    dto::{
        AttachmentSnapshot, InvalidSignatureSnapshot, MAX_GROUPED_TIMELINE_ROW_GAP_MS,
        MAX_TIMELINE_ATTACHMENT_SNAPSHOT_ROWS, MAX_TIMELINE_REACTION_SNAPSHOT_ROWS, MS_PER_UTC_DAY,
        ReplyPreviewSnapshot, THREAD_REPLY_PREVIEW_LIMIT, TimelineItem, TimelineItemKind,
    },
    helpers::profile_avatar_id,
    timeline::{
        activity::{event_timeline_message_id, message_activity_preview},
        window::TimelineRowRef,
    },
};

#[derive(Clone, Copy)]
pub(crate) struct ThreadReplyRef<'state, 'event> {
    pub(crate) message: &'state MessageView,
    pub(crate) event: &'event SignedEvent,
}

pub(crate) type ThreadReplyIndex<'state, 'event> =
    HashMap<&'state MessageId, Vec<ThreadReplyRef<'state, 'event>>>;

pub(crate) fn render_timeline_rows(
    timeline_rows: &[TimelineRowRef<'_>],
    row_before_window: Option<TimelineRowRef<'_>>,
    last_utc_day_before_window: Option<i64>,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Vec<TimelineItem> {
    let render_row = |row: TimelineRowRef<'_>| match row {
        TimelineRowRef::Applied(event_id) => timeline_item_for_applied_event(
            event_id,
            verified_events_by_id,
            thread_reply_index,
            state,
            reader_device_id,
            body_overrides_by_event_id,
        )
        .expect("selected applied timeline row should render"),
        TimelineRowRef::Gap(gap) => gap_timeline_item(gap),
        TimelineRowRef::Invalid(invalid) => invalid_signature_timeline_item(invalid),
    };
    let row_before_window = row_before_window.map(&render_row);
    let mut timeline = timeline_rows
        .iter()
        .copied()
        .map(&render_row)
        .collect::<Vec<_>>();
    annotate_timeline_row_grouping(
        &mut timeline,
        row_before_window.as_ref(),
        last_utc_day_before_window,
    );
    timeline
}

// Grouping and day boundaries must stay stable across window pages, so grouping
// uses the immediately preceding row when one exists, and day boundaries compare
// against the last UTC day seen before the window (scanning backwards past any
// timestamp-less MissingHistoryGap rows). Rows without a physical timestamp
// never carry a day boundary.
pub(crate) fn annotate_timeline_row_grouping(
    timeline: &mut [TimelineItem],
    row_before_window: Option<&TimelineItem>,
    last_utc_day_before_window: Option<i64>,
) {
    let mut previous_group_key = row_before_window.and_then(timeline_row_group_key);
    let mut previous_utc_day =
        last_utc_day_before_window.or_else(|| row_before_window.and_then(timeline_row_utc_day));
    for item in timeline {
        let group_key = timeline_row_group_key(item);
        let utc_day = timeline_row_utc_day(item);
        item.grouped_with_previous = match (&previous_group_key, &group_key) {
            (Some((previous_author, previous_physical_ms)), Some((author, physical_ms))) => {
                author == previous_author
                    && physical_ms
                        .checked_sub(*previous_physical_ms)
                        .is_some_and(|elapsed_ms| {
                            (0..=MAX_GROUPED_TIMELINE_ROW_GAP_MS).contains(&elapsed_ms)
                        })
                    && physical_ms.div_euclid(MS_PER_UTC_DAY)
                        == previous_physical_ms.div_euclid(MS_PER_UTC_DAY)
            }
            _ => false,
        };
        item.day_boundary = utc_day.is_some() && utc_day != previous_utc_day;
        previous_group_key = group_key;
        if utc_day.is_some() {
            previous_utc_day = utc_day;
        }
    }
}

pub(crate) fn timeline_row_group_key(item: &TimelineItem) -> Option<(String, i64)> {
    let message_kind = matches!(
        item.kind,
        TimelineItemKind::Message | TimelineItemKind::EncryptedMessage
    );
    if !message_kind || item.deleted {
        return None;
    }
    let author_device_id = item.author_device_id.clone()?;
    let physical_ms = item.physical_ms?;
    Some((author_device_id, physical_ms))
}

pub(crate) fn timeline_row_utc_day(item: &TimelineItem) -> Option<i64> {
    item.physical_ms
        .map(|physical_ms| physical_ms.div_euclid(MS_PER_UTC_DAY))
}

pub(crate) fn timeline_window_message_ids(
    timeline_rows: &[TimelineRowRef<'_>],
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
) -> HashSet<MessageId> {
    timeline_rows
        .iter()
        .copied()
        .filter_map(|row| match row {
            TimelineRowRef::Applied(event_id) => verified_events_by_id
                .get(event_id.0.as_str())
                .and_then(|event| event_timeline_message_id(event))
                .cloned(),
            TimelineRowRef::Gap(_) | TimelineRowRef::Invalid(_) => None,
        })
        .collect()
}

pub(crate) fn thread_reply_index<'state, 'event>(
    state: &'state WorkspaceState,
    verified_events_by_id: &HashMap<&str, &'event SignedEvent>,
    parent_message_ids: &HashSet<MessageId>,
) -> ThreadReplyIndex<'state, 'event> {
    let mut index = ThreadReplyIndex::new();
    for message in state.messages.values() {
        let Some(parent_message_id) = message.reply_to_message_id.as_ref() else {
            continue;
        };
        if !parent_message_ids.contains(parent_message_id) {
            continue;
        }
        let Some(event) = verified_events_by_id.get(message.author_event_id.0.as_str()) else {
            continue;
        };
        index
            .entry(parent_message_id)
            .or_default()
            .push(ThreadReplyRef { message, event });
    }

    for replies in index.values_mut() {
        replies.sort_by(|left, right| {
            left.event
                .event
                .timestamp
                .cmp(&right.event.event.timestamp)
                .then_with(|| left.event.event_id.0.cmp(&right.event.event_id.0))
        });
    }

    index
}

pub(crate) fn reaction_preview_map(
    reactions: &BTreeMap<String, u32>,
    my_reactions: &[String],
) -> BTreeMap<String, u32> {
    if reactions.len() <= MAX_TIMELINE_REACTION_SNAPSHOT_ROWS {
        return reactions.clone();
    }

    let my_reactions = my_reactions
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let mut ranked = reactions
        .iter()
        .map(|(reaction, count)| {
            (
                reaction.as_str(),
                *count,
                my_reactions.contains(reaction.as_str()),
            )
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| {
        right
            .2
            .cmp(&left.2)
            .then_with(|| right.1.cmp(&left.1))
            .then_with(|| left.0.cmp(right.0))
    });

    ranked
        .into_iter()
        .take(MAX_TIMELINE_REACTION_SNAPSHOT_ROWS)
        .map(|(reaction, count, _)| (reaction.to_owned(), count))
        .collect()
}

pub(crate) fn timeline_item_for_applied_event(
    event_id: &EventId,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Option<TimelineItem> {
    let event = verified_events_by_id.get(event_id.0.as_str())?;
    match &event.event.body {
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageReplyCreated { message_id, .. }
        | EventBody::MessageReplyCreatedEncrypted { message_id, .. } => {
            let message = state.messages.get(message_id)?;
            if reader_device_id.is_some_and(|reader_device_id| {
                !state.channel_accessible_to(&message.channel_id, reader_device_id)
            }) {
                return None;
            }

            let encrypted = message.sealed_markdown.is_some();
            let deleted = message.deleted;
            let body_decrypted =
                !deleted && body_overrides_by_event_id.contains_key(&event.event_id.0);
            let body = if deleted {
                "Message deleted".to_owned()
            } else if let Some(body) = body_overrides_by_event_id.get(&event.event_id.0) {
                body.clone()
            } else if encrypted {
                "Encrypted message".to_owned()
            } else {
                message.markdown.clone()
            };
            let (thread_reply_count, thread_latest_reply, thread_reply_previews) =
                thread_summary_for_message(
                    message,
                    thread_reply_index,
                    state,
                    body_overrides_by_event_id,
                );
            let (attachment_count, attachments, reaction_count, reactions, my_reactions) =
                if deleted {
                    (0, Vec::new(), 0, BTreeMap::new(), Vec::new())
                } else {
                    let my_reactions = reader_device_id
                        .map(|device_id| message.reactions_for_device(device_id))
                        .unwrap_or_default();
                    let reactions = reaction_preview_map(&message.reactions, &my_reactions);
                    let attachments = message
                        .attachments
                        .iter()
                        .take(MAX_TIMELINE_ATTACHMENT_SNAPSHOT_ROWS)
                        .map(|attachment| AttachmentSnapshot {
                            blob_hash: attachment.blob_hash.clone(),
                            attachment_id: attachment.attachment_id.clone(),
                            media_type: attachment.media_type.clone(),
                            byte_len: attachment.byte_len,
                            display_name: attachment.display_name.clone(),
                            encrypted: attachment.encryption.is_some(),
                            local_blob_available: None,
                        })
                        .collect();
                    (
                        message.attachments.len(),
                        attachments,
                        message.reactions.len(),
                        reactions,
                        my_reactions,
                    )
                };
            Some(TimelineItem {
                kind: if encrypted {
                    TimelineItemKind::EncryptedMessage
                } else {
                    TimelineItemKind::Message
                },
                event_id: event.event_id.0.clone(),
                edit_event_id: message.edit_event_id.as_ref().map(|event| event.0.clone()),
                message_id: Some(message.message_id.0.clone()),
                reply_to_message_id: message
                    .reply_to_message_id
                    .as_ref()
                    .map(|message_id| message_id.0.clone()),
                reply_preview: reply_preview_for_message(
                    message,
                    verified_events_by_id,
                    state,
                    body_overrides_by_event_id,
                ),
                thread_reply_count,
                thread_latest_reply,
                thread_reply_previews,
                channel_id: Some(message.channel_id.0.clone()),
                author_device_id: Some(event.event.author_device_id.0.clone()),
                author_display_name: state
                    .profiles
                    .get(&event.event.author_device_id)
                    .map(|profile| profile.display_name.clone()),
                author_avatar_id: profile_avatar_id(state, &event.event.author_device_id),
                physical_ms: Some(event.event.timestamp.physical_ms),
                body,
                attachment_count,
                attachments,
                reaction_count,
                reactions,
                my_reactions,
                encrypted,
                deleted,
                missing_parent_ids: Vec::new(),
                grouped_with_previous: false,
                day_boundary: false,
                body_decrypted,
                can_edit: !deleted
                    && reader_device_id
                        .is_some_and(|device_id| device_id == &event.event.author_device_id),
                can_delete: !deleted
                    && reader_device_id
                        .is_some_and(|device_id| device_id == &event.event.author_device_id),
            })
        }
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

pub(crate) fn thread_summary_for_message(
    message: &MessageView,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
    state: &WorkspaceState,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> (u32, Option<ReplyPreviewSnapshot>, Vec<ReplyPreviewSnapshot>) {
    let Some(replies) = thread_reply_index.get(&message.message_id) else {
        return (0, None, Vec::new());
    };

    let reply_count = u32::try_from(replies.len()).unwrap_or(u32::MAX);
    let preview_start = replies.len().saturating_sub(THREAD_REPLY_PREVIEW_LIMIT);
    let thread_reply_previews = replies[preview_start..]
        .iter()
        .map(|reply| {
            reply_preview_snapshot(
                reply.message,
                reply.event,
                state,
                body_overrides_by_event_id,
            )
        })
        .collect::<Vec<_>>();
    let latest_reply = thread_reply_previews.last().cloned();

    (reply_count, latest_reply, thread_reply_previews)
}

pub(crate) fn reply_preview_for_message(
    message: &MessageView,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Option<ReplyPreviewSnapshot> {
    let reply_to_message_id = message.reply_to_message_id.as_ref()?;
    let reply_to = state.messages.get(reply_to_message_id)?;
    let reply_event = verified_events_by_id.get(reply_to.author_event_id.0.as_str())?;
    Some(reply_preview_snapshot(
        reply_to,
        reply_event,
        state,
        body_overrides_by_event_id,
    ))
}

pub fn reply_preview_snapshot(
    message: &MessageView,
    event: &SignedEvent,
    state: &WorkspaceState,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> ReplyPreviewSnapshot {
    ReplyPreviewSnapshot {
        message_id: message.message_id.0.clone(),
        author_device_id: event.event.author_device_id.0.clone(),
        author_display_name: state
            .profiles
            .get(&event.event.author_device_id)
            .map(|profile| profile.display_name.clone()),
        author_avatar_id: profile_avatar_id(state, &event.event.author_device_id),
        body: message_activity_preview(message, &event.event_id, body_overrides_by_event_id),
        deleted: message.deleted,
    }
}

pub(crate) fn gap_timeline_item(gap: &MissingHistoryGap) -> TimelineItem {
    TimelineItem {
        kind: TimelineItemKind::MissingHistoryGap,
        event_id: gap.event_id.0.clone(),
        edit_event_id: None,
        message_id: None,
        reply_to_message_id: None,
        reply_preview: None,
        thread_reply_count: 0,
        thread_latest_reply: None,
        thread_reply_previews: Vec::new(),
        channel_id: None,
        author_device_id: None,
        author_display_name: None,
        author_avatar_id: String::new(),
        physical_ms: None,
        body: if gap.missing_parent_ids.is_empty() {
            "Chaft needs earlier access history before this can be shown.".to_owned()
        } else {
            let missing_count = gap.missing_parent_ids.len();
            format!(
                "Chaft needs {} earlier item{} before this can be shown.",
                missing_count,
                if missing_count == 1 { "" } else { "s" }
            )
        },
        attachment_count: 0,
        attachments: Vec::new(),
        reaction_count: 0,
        reactions: BTreeMap::new(),
        my_reactions: Vec::new(),
        encrypted: false,
        deleted: false,
        missing_parent_ids: gap
            .missing_parent_ids
            .iter()
            .map(|id| id.0.clone())
            .collect(),
        grouped_with_previous: false,
        day_boundary: false,
        body_decrypted: false,
        can_edit: false,
        can_delete: false,
    }
}

pub(crate) fn invalid_signature_timeline_item(invalid: &InvalidSignatureSnapshot) -> TimelineItem {
    TimelineItem {
        kind: TimelineItemKind::InvalidSignature,
        event_id: invalid.event_id.clone(),
        edit_event_id: None,
        message_id: None,
        reply_to_message_id: None,
        reply_preview: None,
        thread_reply_count: 0,
        thread_latest_reply: None,
        thread_reply_previews: Vec::new(),
        channel_id: invalid.channel_id.clone(),
        author_device_id: Some(invalid.author_device_id.clone()),
        author_display_name: None,
        author_avatar_id: String::new(),
        physical_ms: Some(invalid.physical_ms),
        body: "Chaft could not verify this message. Ask an admin before trusting it.".to_owned(),
        attachment_count: 0,
        attachments: Vec::new(),
        reaction_count: 0,
        reactions: BTreeMap::new(),
        my_reactions: Vec::new(),
        encrypted: false,
        deleted: false,
        missing_parent_ids: Vec::new(),
        grouped_with_previous: false,
        day_boundary: false,
        body_decrypted: false,
        can_edit: false,
        can_delete: false,
    }
}
