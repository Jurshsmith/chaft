use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
};

use chaft_core::{
    MaterializationReport, MessageView, MissingHistoryGap, WorkspaceInviteStatus,
    WorkspaceJoinRequestStatus, WorkspaceState,
};
use chaft_identity::verify_self_contained_event;
use chaft_types::{ChannelId, DeviceId, EventBody, EventId, MessageId, SignedEvent, WorkspaceRole};

use crate::dto::*;

pub fn body_override_event_ids_for_snapshot_window(
    state: &WorkspaceState,
    report: &MaterializationReport,
    events: &[SignedEvent],
    reader_device_id: &DeviceId,
    options: &WorkspaceSnapshotOptions,
) -> BTreeSet<EventId> {
    let events_by_id = events
        .iter()
        .map(|event| (event.event_id.0.as_str(), event))
        .collect::<HashMap<_, _>>();
    let invalid_signatures = invalid_signatures_for_snapshot(events);
    let timeline_rows = timeline_rows_for_window(
        report,
        &events_by_id,
        state,
        Some(reader_device_id),
        &invalid_signatures,
        options.timeline_channel_id.as_ref(),
        options,
    );
    let thread_parent_message_ids = timeline_window_message_ids(&timeline_rows.rows, &events_by_id);
    let thread_reply_index = thread_reply_index(state, &events_by_id, &thread_parent_message_ids);
    let mut event_ids = latest_activity_body_override_event_ids(
        state,
        report,
        &events_by_id,
        Some(reader_device_id),
    );

    for row in timeline_rows.rows.iter().copied() {
        let TimelineRowRef::Applied(event_id) = row else {
            continue;
        };
        collect_applied_timeline_body_override_event_ids(
            event_id,
            &events_by_id,
            &thread_reply_index,
            state,
            Some(reader_device_id),
            &mut event_ids,
        );
    }

    event_ids
}

#[derive(Clone, Copy)]
pub(crate) enum TimelineRowRef<'a> {
    Applied(&'a EventId),
    Gap(&'a MissingHistoryGap),
    Invalid(&'a InvalidSignatureSnapshot),
}

#[derive(Clone, Copy)]
pub(crate) struct ThreadReplyRef<'state, 'event> {
    message: &'state MessageView,
    event: &'event SignedEvent,
}

pub(crate) type ThreadReplyIndex<'state, 'event> =
    HashMap<&'state MessageId, Vec<ThreadReplyRef<'state, 'event>>>;

pub(crate) struct TimelineRowsWindow<'a> {
    pub(crate) window: TimelineWindowSnapshot,
    pub(crate) rows: Vec<TimelineRowRef<'a>>,
    pub(crate) row_before_window: Option<TimelineRowRef<'a>>,
}

pub(crate) fn verified_events_for_snapshot(
    events: &[SignedEvent],
) -> (Cow<'_, [SignedEvent]>, Vec<InvalidSignatureSnapshot>) {
    let mut verified_events = Vec::new();
    let mut invalid_signatures = Vec::new();
    let mut found_invalid = false;

    for (index, event) in events.iter().enumerate() {
        if let Some(invalid_signature) = invalid_signature_for_snapshot(event) {
            if !found_invalid {
                verified_events.extend_from_slice(&events[..index]);
                found_invalid = true;
            }
            invalid_signatures.push(invalid_signature);
        } else if found_invalid {
            verified_events.push(event.clone());
        }
    }

    if found_invalid {
        (Cow::Owned(verified_events), invalid_signatures)
    } else {
        (Cow::Borrowed(events), invalid_signatures)
    }
}

pub(crate) fn invalid_signatures_for_snapshot(
    events: &[SignedEvent],
) -> Vec<InvalidSignatureSnapshot> {
    events
        .iter()
        .filter_map(invalid_signature_for_snapshot)
        .collect()
}

pub(crate) fn invalid_signature_for_snapshot(
    event: &SignedEvent,
) -> Option<InvalidSignatureSnapshot> {
    self_contained_signature_failure(event).map(|reason| InvalidSignatureSnapshot {
        event_id: event.event_id.0.clone(),
        channel_id: event
            .event
            .channel_id
            .as_ref()
            .map(|channel_id| channel_id.0.clone()),
        author_device_id: event.event.author_device_id.0.clone(),
        physical_ms: event.event.timestamp.physical_ms,
        reason,
    })
}

pub(crate) fn self_contained_signature_failure(event: &SignedEvent) -> Option<String> {
    if event.author_public_key.is_empty() {
        return None;
    }
    verify_self_contained_event(event)
        .err()
        .map(|error| error.to_string())
}

pub(crate) fn for_each_timeline_row_ref<'a>(
    report: &'a MaterializationReport,
    events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    invalid_signatures: &'a [InvalidSignatureSnapshot],
    timeline_channel_id: Option<&ChannelId>,
    mut visit: impl FnMut(TimelineRowRef<'a>),
) {
    for event_id in &report.applied_events {
        if applied_event_has_timeline_item(
            event_id,
            events_by_id,
            state,
            reader_device_id,
            timeline_channel_id,
        ) {
            visit(TimelineRowRef::Applied(event_id));
        }
    }
    for gap in &report.gaps {
        if gap_matches_timeline_channel(gap, events_by_id, timeline_channel_id) {
            visit(TimelineRowRef::Gap(gap));
        }
    }
    for invalid in invalid_signatures {
        if invalid_signature_matches_timeline_channel(invalid, timeline_channel_id) {
            visit(TimelineRowRef::Invalid(invalid));
        }
    }
}

pub(crate) fn timeline_rows_for_window<'a>(
    report: &'a MaterializationReport,
    events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    invalid_signatures: &'a [InvalidSignatureSnapshot],
    timeline_channel_id: Option<&ChannelId>,
    options: &WorkspaceSnapshotOptions,
) -> TimelineRowsWindow<'a> {
    let Some(timeline_limit) = options.timeline_limit else {
        let mut rows = Vec::with_capacity(
            report.applied_events.len() + report.gaps.len() + invalid_signatures.len(),
        );
        for_each_timeline_row_ref(
            report,
            events_by_id,
            state,
            reader_device_id,
            invalid_signatures,
            timeline_channel_id,
            |row| rows.push(row),
        );
        let window = timeline_window_for_count(rows.len(), options);
        return TimelineRowsWindow {
            window,
            rows,
            row_before_window: None,
        };
    };

    if let Some(timeline_start) = options.timeline_start {
        let mut rows = Vec::new();
        let mut row_before_window = None;
        let mut total_count = 0usize;
        let end_index = timeline_start.saturating_add(timeline_limit);
        for_each_timeline_row_ref(
            report,
            events_by_id,
            state,
            reader_device_id,
            invalid_signatures,
            timeline_channel_id,
            |row| {
                if total_count < timeline_start {
                    row_before_window = Some(row);
                } else if total_count < end_index {
                    rows.push(row);
                }
                total_count = total_count.saturating_add(1);
            },
        );
        let window = timeline_window_for_count(total_count, options);
        rows.truncate(window.item_count);
        return TimelineRowsWindow {
            window,
            rows,
            row_before_window,
        };
    }

    let max_possible_rows = report
        .applied_events
        .len()
        .saturating_add(report.gaps.len())
        .saturating_add(invalid_signatures.len());
    let mut rows = VecDeque::with_capacity(timeline_limit.min(max_possible_rows));
    let mut row_before_window = None;
    let mut total_count = 0usize;
    for_each_timeline_row_ref(
        report,
        events_by_id,
        state,
        reader_device_id,
        invalid_signatures,
        timeline_channel_id,
        |row| {
            if timeline_limit > 0 {
                if rows.len() == timeline_limit {
                    row_before_window = rows.pop_front();
                }
                rows.push_back(row);
            }
            total_count = total_count.saturating_add(1);
        },
    );
    let window = timeline_window_for_count(total_count, options);
    TimelineRowsWindow {
        window,
        rows: rows.into_iter().collect(),
        row_before_window,
    }
}

pub(crate) fn applied_event_has_timeline_item(
    event_id: &EventId,
    events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    timeline_channel_id: Option<&ChannelId>,
) -> bool {
    let Some(event) = events_by_id.get(event_id.0.as_str()) else {
        return false;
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
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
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
        | EventBody::ReadMarkerUpdated { .. } => return false,
    };
    let Some(message) = state.messages.get(message_id) else {
        return false;
    };
    if timeline_channel_id.is_some_and(|channel_id| &message.channel_id != channel_id) {
        return false;
    }
    !reader_device_id.is_some_and(|reader_device_id| {
        !state.channel_accessible_to(&message.channel_id, reader_device_id)
    })
}

pub(crate) fn gap_matches_timeline_channel(
    gap: &MissingHistoryGap,
    events_by_id: &HashMap<&str, &SignedEvent>,
    timeline_channel_id: Option<&ChannelId>,
) -> bool {
    let Some(timeline_channel_id) = timeline_channel_id else {
        return true;
    };
    events_by_id
        .get(gap.event_id.0.as_str())
        .and_then(|event| event.event.channel_id.as_ref())
        .is_none_or(|channel_id| channel_id == timeline_channel_id)
}

pub(crate) fn invalid_signature_matches_timeline_channel(
    invalid: &InvalidSignatureSnapshot,
    timeline_channel_id: Option<&ChannelId>,
) -> bool {
    let Some(timeline_channel_id) = timeline_channel_id else {
        return true;
    };
    invalid
        .channel_id
        .as_ref()
        .is_none_or(|channel_id| channel_id == &timeline_channel_id.0)
}

pub(crate) fn timeline_window_for_count(
    total_count: usize,
    options: &WorkspaceSnapshotOptions,
) -> TimelineWindowSnapshot {
    let Some(timeline_limit) = options.timeline_limit else {
        return TimelineWindowSnapshot {
            start_index: 0,
            item_count: total_count,
            total_count,
            has_more_before: false,
            has_more_after: false,
        };
    };

    if let Some(timeline_start) = options.timeline_start {
        let start_index = timeline_start.min(total_count);
        let end_index = start_index.saturating_add(timeline_limit).min(total_count);
        return TimelineWindowSnapshot {
            start_index,
            item_count: end_index - start_index,
            total_count,
            has_more_before: start_index > 0,
            has_more_after: end_index < total_count,
        };
    }

    if timeline_limit >= total_count {
        return TimelineWindowSnapshot {
            start_index: 0,
            item_count: total_count,
            total_count,
            has_more_before: false,
            has_more_after: false,
        };
    }

    let start_index = total_count - timeline_limit;
    TimelineWindowSnapshot {
        start_index,
        item_count: timeline_limit,
        total_count,
        has_more_before: start_index > 0,
        has_more_after: false,
    }
}

pub(crate) fn render_timeline_rows(
    timeline_rows: &[TimelineRowRef<'_>],
    row_before_window: Option<TimelineRowRef<'_>>,
    events_by_id: &HashMap<&str, &SignedEvent>,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Vec<TimelineItem> {
    let render_row = |row: TimelineRowRef<'_>| match row {
        TimelineRowRef::Applied(event_id) => timeline_item_for_applied_event(
            event_id,
            events_by_id,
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
    annotate_timeline_row_grouping(&mut timeline, row_before_window.as_ref());
    timeline
}

// Grouping and day boundaries must stay stable across window pages, so they
// are computed against the row immediately before the window when one exists;
// only a window that truly starts the timeline treats its first row as first.
// Day comparisons use UTC day indexes (physical_ms / MS_PER_UTC_DAY), not the
// viewer's local calendar, and rows without a physical timestamp carry the
// previous known UTC day forward instead of forcing a boundary.
pub(crate) fn annotate_timeline_row_grouping(
    timeline: &mut [TimelineItem],
    row_before_window: Option<&TimelineItem>,
) {
    let mut previous_group_key = row_before_window.and_then(timeline_row_group_key);
    let mut previous_utc_day = row_before_window.and_then(timeline_row_utc_day);
    let mut first_visible_row = row_before_window.is_none();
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
        item.day_boundary = first_visible_row || (utc_day.is_some() && utc_day != previous_utc_day);
        previous_group_key = group_key;
        if utc_day.is_some() {
            previous_utc_day = utc_day;
        }
        first_visible_row = false;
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
    events_by_id: &HashMap<&str, &SignedEvent>,
) -> HashSet<MessageId> {
    timeline_rows
        .iter()
        .copied()
        .filter_map(|row| match row {
            TimelineRowRef::Applied(event_id) => events_by_id
                .get(event_id.0.as_str())
                .and_then(|event| event_timeline_message_id(event))
                .cloned(),
            TimelineRowRef::Gap(_) | TimelineRowRef::Invalid(_) => None,
        })
        .collect()
}

pub(crate) fn thread_reply_index<'state, 'event>(
    state: &'state WorkspaceState,
    events_by_id: &HashMap<&str, &'event SignedEvent>,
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
        let Some(event) = events_by_id.get(message.author_event_id.0.as_str()) else {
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

pub(crate) fn event_timeline_message_id(event: &SignedEvent) -> Option<&MessageId> {
    match &event.event.body {
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageReplyCreated { message_id, .. }
        | EventBody::MessageReplyCreatedEncrypted { message_id, .. } => Some(message_id),
        EventBody::WorkspaceCreated { .. }
        | EventBody::MemberInvited { .. }
        | EventBody::MemberRoleUpdated { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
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
        | EventBody::ReadMarkerUpdated { .. } => None,
    }
}

pub(crate) fn latest_activity_body_override_event_ids(
    state: &WorkspaceState,
    report: &MaterializationReport,
    events_by_id: &HashMap<&str, &SignedEvent>,
    reader_device_id: Option<&DeviceId>,
) -> BTreeSet<EventId> {
    let mut latest_by_channel = HashMap::<ChannelId, Option<EventId>>::new();
    for event_id in &report.applied_events {
        let Some(event) = events_by_id.get(event_id.0.as_str()) else {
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
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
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
        | EventBody::ReadMarkerUpdated { .. } => return None,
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
    events_by_id: &HashMap<&str, &SignedEvent>,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    event_ids: &mut BTreeSet<EventId>,
) {
    let Some(event) = events_by_id.get(event_id.0.as_str()) else {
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
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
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
        | EventBody::ReadMarkerUpdated { .. } => return,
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

pub(crate) struct ChannelProjection {
    pub(crate) latest_activity: HashMap<ChannelId, ChannelActivitySnapshot>,
    pub(crate) unread_counts: HashMap<ChannelId, u32>,
}

pub(crate) fn channel_projection_by_channel(
    state: &WorkspaceState,
    report: &MaterializationReport,
    events_by_id: &HashMap<&str, &SignedEvent>,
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
    };
    for (index, event_id) in report.applied_events.iter().enumerate() {
        let Some(event) = events_by_id.get(event_id.0.as_str()) else {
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
    events_by_id: &HashMap<&str, &SignedEvent>,
    thread_reply_index: &ThreadReplyIndex<'_, '_>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Option<TimelineItem> {
    let event = events_by_id.get(event_id.0.as_str())?;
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
            let my_reactions = reader_device_id
                .map(|device_id| message.reactions_for_device(device_id))
                .unwrap_or_default();
            let reactions = reaction_preview_map(&message.reactions, &my_reactions);
            Some(TimelineItem {
                kind: if encrypted {
                    TimelineItemKind::EncryptedMessage
                } else {
                    TimelineItemKind::Message
                },
                event_id: event.event_id.0.clone(),
                message_id: Some(message.message_id.0.clone()),
                reply_to_message_id: message
                    .reply_to_message_id
                    .as_ref()
                    .map(|message_id| message_id.0.clone()),
                reply_preview: reply_preview_for_message(
                    message,
                    events_by_id,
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
                attachment_count: message.attachments.len(),
                attachments: message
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
                    .collect(),
                reaction_count: message.reactions.len(),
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
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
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
        | EventBody::ReadMarkerUpdated { .. } => None,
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
    events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Option<ReplyPreviewSnapshot> {
    let reply_to_message_id = message.reply_to_message_id.as_ref()?;
    let reply_to = state.messages.get(reply_to_message_id)?;
    let reply_event = events_by_id.get(reply_to.author_event_id.0.as_str())?;
    Some(reply_preview_snapshot(
        reply_to,
        reply_event,
        state,
        body_overrides_by_event_id,
    ))
}

pub(crate) fn reply_preview_snapshot(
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

pub(crate) fn gap_snapshot(gap: &MissingHistoryGap) -> MissingHistorySnapshot {
    MissingHistorySnapshot {
        event_id: gap.event_id.0.clone(),
        missing_parent_ids: gap
            .missing_parent_ids
            .iter()
            .map(|id| id.0.clone())
            .collect(),
    }
}

pub(crate) fn bounded_gap_snapshots(
    report: &MaterializationReport,
    events_by_id: &HashMap<&str, &SignedEvent>,
) -> Vec<MissingHistorySnapshot> {
    let mut gaps = report.gaps.iter().collect::<Vec<_>>();
    gaps.sort_by(|left, right| {
        gap_physical_ms(right, events_by_id)
            .cmp(&gap_physical_ms(left, events_by_id))
            .then_with(|| left.event_id.0.cmp(&right.event_id.0))
    });
    gaps.into_iter()
        .take(MAX_MISSING_HISTORY_SNAPSHOT_ROWS)
        .map(gap_snapshot)
        .collect()
}

pub(crate) fn gap_physical_ms(
    gap: &MissingHistoryGap,
    events_by_id: &HashMap<&str, &SignedEvent>,
) -> i64 {
    events_by_id
        .get(gap.event_id.0.as_str())
        .map(|event| event.event.timestamp.physical_ms)
        .unwrap_or(i64::MIN)
}

pub(crate) fn bounded_invalid_signatures(
    invalid_signatures: &[InvalidSignatureSnapshot],
) -> Vec<InvalidSignatureSnapshot> {
    let mut invalid_signatures = invalid_signatures.to_vec();
    invalid_signatures.sort_by(|left, right| {
        right
            .physical_ms
            .cmp(&left.physical_ms)
            .then_with(|| left.event_id.cmp(&right.event_id))
    });
    invalid_signatures.truncate(MAX_INVALID_SIGNATURE_SNAPSHOT_ROWS);
    invalid_signatures
}

pub(crate) fn gap_timeline_item(gap: &MissingHistoryGap) -> TimelineItem {
    TimelineItem {
        kind: TimelineItemKind::MissingHistoryGap,
        event_id: gap.event_id.0.clone(),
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
