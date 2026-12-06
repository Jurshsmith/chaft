use std::collections::{HashMap, VecDeque};

use chaft_core::{MaterializationReport, MissingHistoryGap, WorkspaceState};
use chaft_types::{ChannelId, DeviceId, EventBody, EventId, SignedEvent};

use crate::{
    dto::{
        InvalidSignatureSnapshot, MAX_MISSING_HISTORY_SNAPSHOT_ROWS, MS_PER_UTC_DAY,
        MissingHistorySnapshot, TimelineWindowSnapshot, WorkspaceSnapshotOptions,
    },
    helpers::event_all_channel_ids,
    timeline::signatures::{invalid_signatures_for_snapshot, verified_events_by_id},
};

pub fn channel_timeline_index_for_event(
    state: &WorkspaceState,
    report: &MaterializationReport,
    events: &[SignedEvent],
    reader: &DeviceId,
    channel_id: &ChannelId,
    target_event_id: &EventId,
) -> Option<usize> {
    let all_events = events
        .iter()
        .map(|event| (event.event_id.0.as_str(), event))
        .collect::<HashMap<_, _>>();
    let verified_events = verified_events_by_id(events);
    let invalid_signatures = invalid_signatures_for_snapshot(events);
    let mut index = 0;
    let mut found = None;
    for_each_timeline_row_ref(
        report,
        &verified_events,
        &all_events,
        state,
        Some(reader),
        &invalid_signatures,
        Some(channel_id),
        |row| {
            if matches!(row, TimelineRowRef::Applied(event_id) if event_id == target_event_id) {
                found = Some(index);
            }
            index += 1;
        },
    );
    found
}

#[derive(Clone, Copy)]
pub(crate) enum TimelineRowRef<'a> {
    Applied(&'a EventId),
    Gap(&'a MissingHistoryGap),
    Invalid(&'a InvalidSignatureSnapshot),
}

pub(crate) struct TimelineRowsWindow<'a> {
    pub(crate) window: TimelineWindowSnapshot,
    pub(crate) rows: Vec<TimelineRowRef<'a>>,
    pub(crate) row_before_window: Option<TimelineRowRef<'a>>,
    pub(crate) last_utc_day_before_window: Option<i64>,
}

fn channel_accessible_for_diagnostic_event(
    channel_id: &ChannelId,
    event: &SignedEvent,
    state: &WorkspaceState,
    reader_device_id: &DeviceId,
) -> bool {
    if state.access_index().role_for(reader_device_id).is_none() {
        return false;
    }
    if state.channels.contains_key(channel_id) {
        return state.channel_accessible_to(channel_id, reader_device_id);
    }
    matches!(
        &event.event.body,
        EventBody::ChannelCreated {
            channel_id: body_channel_id,
            is_private: false,
            ..
        } if body_channel_id == channel_id
    )
}

pub(crate) fn gap_accessible_to_reader(
    gap: &MissingHistoryGap,
    all_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
) -> bool {
    let Some(reader_device_id) = reader_device_id else {
        return true;
    };
    if state.access_index().role_for(reader_device_id).is_none() {
        return false;
    }
    let Some(event) = all_events_by_id.get(gap.event_id.0.as_str()) else {
        return false;
    };
    event_all_channel_ids(event, state)
        .into_iter()
        .all(|channel_id| {
            channel_accessible_for_diagnostic_event(channel_id, event, state, reader_device_id)
        })
}

pub(crate) fn invalid_signature_accessible_to_reader(
    invalid: &InvalidSignatureSnapshot,
    all_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
) -> bool {
    let Some(reader_device_id) = reader_device_id else {
        return true;
    };
    if state.access_index().role_for(reader_device_id).is_none() {
        return false;
    }
    let event = all_events_by_id.get(invalid.event_id.as_str()).copied();
    if let Some(channel_id) = invalid.channel_id.as_ref() {
        let outer_channel_id = ChannelId(channel_id.clone());
        let allowed = match event {
            Some(event) => channel_accessible_for_diagnostic_event(
                &outer_channel_id,
                event,
                state,
                reader_device_id,
            ),
            None => state.channel_accessible_to(&outer_channel_id, reader_device_id),
        };
        if !allowed {
            return false;
        }
    }
    if let Some(event) = event {
        return event_all_channel_ids(event, state)
            .into_iter()
            .all(|channel_id| {
                channel_accessible_for_diagnostic_event(channel_id, event, state, reader_device_id)
            });
    }
    invalid.channel_id.is_some()
}

pub(crate) fn visible_gaps_for_reader<'a>(
    report: &'a MaterializationReport,
    all_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
) -> Vec<&'a MissingHistoryGap> {
    report
        .gaps
        .iter()
        .filter(|gap| gap_accessible_to_reader(gap, all_events_by_id, state, reader_device_id))
        .collect()
}

pub(crate) fn visible_invalid_signatures_for_reader(
    invalid_signatures: &[InvalidSignatureSnapshot],
    all_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
) -> Vec<InvalidSignatureSnapshot> {
    invalid_signatures
        .iter()
        .filter(|invalid| {
            invalid_signature_accessible_to_reader(
                invalid,
                all_events_by_id,
                state,
                reader_device_id,
            )
        })
        .cloned()
        .collect()
}

pub(crate) fn for_each_timeline_row_ref<'a>(
    report: &'a MaterializationReport,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    all_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    invalid_signatures: &'a [InvalidSignatureSnapshot],
    timeline_channel_id: Option<&ChannelId>,
    mut visit: impl FnMut(TimelineRowRef<'a>),
) {
    for event_id in &report.applied_events {
        if applied_event_has_timeline_item(
            event_id,
            verified_events_by_id,
            state,
            reader_device_id,
            timeline_channel_id,
        ) {
            visit(TimelineRowRef::Applied(event_id));
        }
    }
    for gap in &report.gaps {
        if gap_matches_timeline_channel(
            gap,
            all_events_by_id,
            state,
            reader_device_id,
            timeline_channel_id,
        ) {
            visit(TimelineRowRef::Gap(gap));
        }
    }
    for invalid in invalid_signatures {
        if invalid_signature_matches_timeline_channel(
            invalid,
            all_events_by_id,
            state,
            reader_device_id,
            timeline_channel_id,
        ) {
            visit(TimelineRowRef::Invalid(invalid));
        }
    }
}

pub(crate) fn timeline_row_ref_utc_day(
    row: TimelineRowRef<'_>,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
) -> Option<i64> {
    match row {
        TimelineRowRef::Applied(event_id) => verified_events_by_id
            .get(event_id.0.as_str())
            .map(|event| event.event.timestamp.physical_ms.div_euclid(MS_PER_UTC_DAY)),
        TimelineRowRef::Gap(_) => None,
        TimelineRowRef::Invalid(invalid) => Some(invalid.physical_ms.div_euclid(MS_PER_UTC_DAY)),
    }
}

pub(crate) fn timeline_rows_for_window<'a>(
    report: &'a MaterializationReport,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    all_events_by_id: &HashMap<&str, &SignedEvent>,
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
            verified_events_by_id,
            all_events_by_id,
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
            last_utc_day_before_window: None,
        };
    };

    if let Some(timeline_start) = options.timeline_start {
        let mut rows = Vec::new();
        let mut row_before_window = None;
        let mut last_utc_day_before_window = None;
        let mut total_count = 0usize;
        let end_index = timeline_start.saturating_add(timeline_limit);
        for_each_timeline_row_ref(
            report,
            verified_events_by_id,
            all_events_by_id,
            state,
            reader_device_id,
            invalid_signatures,
            timeline_channel_id,
            |row| {
                if total_count < timeline_start {
                    row_before_window = Some(row);
                    if let Some(utc_day) = timeline_row_ref_utc_day(row, verified_events_by_id) {
                        last_utc_day_before_window = Some(utc_day);
                    }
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
            last_utc_day_before_window,
        };
    }

    let max_possible_rows = report
        .applied_events
        .len()
        .saturating_add(report.gaps.len())
        .saturating_add(invalid_signatures.len());
    let mut rows = VecDeque::with_capacity(timeline_limit.min(max_possible_rows));
    let mut row_before_window = None;
    let mut last_utc_day_before_window = None;
    let mut total_count = 0usize;
    for_each_timeline_row_ref(
        report,
        verified_events_by_id,
        all_events_by_id,
        state,
        reader_device_id,
        invalid_signatures,
        timeline_channel_id,
        |row| {
            if timeline_limit > 0 {
                if rows.len() == timeline_limit {
                    let popped = rows.pop_front();
                    row_before_window = popped;
                    if let Some(utc_day) =
                        popped.and_then(|r| timeline_row_ref_utc_day(r, verified_events_by_id))
                    {
                        last_utc_day_before_window = Some(utc_day);
                    }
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
        last_utc_day_before_window,
    }
}

pub(crate) fn applied_event_has_timeline_item(
    event_id: &EventId,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    timeline_channel_id: Option<&ChannelId>,
) -> bool {
    let Some(event) = verified_events_by_id.get(event_id.0.as_str()) else {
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
        | EventBody::ThresholdGovernanceFinalized { .. } => return false,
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
    all_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    timeline_channel_id: Option<&ChannelId>,
) -> bool {
    if !gap_accessible_to_reader(gap, all_events_by_id, state, reader_device_id) {
        return false;
    }
    let Some(timeline_channel_id) = timeline_channel_id else {
        return true;
    };
    let Some(event) = all_events_by_id.get(gap.event_id.0.as_str()) else {
        return false;
    };
    let channel_ids = event_all_channel_ids(event, state);
    !channel_ids.is_empty()
        && channel_ids
            .into_iter()
            .all(|channel_id| channel_id == timeline_channel_id)
}

pub(crate) fn invalid_signature_matches_timeline_channel(
    invalid: &InvalidSignatureSnapshot,
    all_events_by_id: &HashMap<&str, &SignedEvent>,
    state: &WorkspaceState,
    reader_device_id: Option<&DeviceId>,
    timeline_channel_id: Option<&ChannelId>,
) -> bool {
    if !invalid_signature_accessible_to_reader(invalid, all_events_by_id, state, reader_device_id) {
        return false;
    }
    let Some(timeline_channel_id) = timeline_channel_id else {
        return true;
    };
    if let Some(event) = all_events_by_id.get(invalid.event_id.as_str()) {
        let channel_ids = event_all_channel_ids(event, state);
        if channel_ids.is_empty() {
            return invalid.channel_id.as_deref() == Some(timeline_channel_id.0.as_str());
        }
        return invalid
            .channel_id
            .as_deref()
            .is_none_or(|cid| cid == timeline_channel_id.0.as_str())
            && channel_ids
                .into_iter()
                .all(|channel_id| channel_id == timeline_channel_id);
    }
    invalid.channel_id.as_deref() == Some(timeline_channel_id.0.as_str())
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
    gaps: &[&MissingHistoryGap],
    all_events_by_id: &HashMap<&str, &SignedEvent>,
) -> Vec<MissingHistorySnapshot> {
    let mut gaps = gaps.to_vec();
    gaps.sort_by(|left, right| {
        gap_physical_ms(right, all_events_by_id)
            .cmp(&gap_physical_ms(left, all_events_by_id))
            .then_with(|| left.event_id.0.cmp(&right.event_id.0))
    });
    gaps.into_iter()
        .take(MAX_MISSING_HISTORY_SNAPSHOT_ROWS)
        .map(gap_snapshot)
        .collect()
}

pub(crate) fn gap_physical_ms(
    gap: &MissingHistoryGap,
    all_events_by_id: &HashMap<&str, &SignedEvent>,
) -> i64 {
    all_events_by_id
        .get(gap.event_id.0.as_str())
        .map(|event| event.event.timestamp.physical_ms)
        .unwrap_or(i64::MIN)
}
