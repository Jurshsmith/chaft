use std::collections::{BTreeMap, HashMap, HashSet};

use chaft_core::{CoreError, MaterializationReport, WorkspaceInviteStatus, WorkspaceState};
use chaft_types::{ChannelId, ContentKeyScope, DeviceId, EventBody, SignedEvent, WorkspaceId};

use crate::{dto::*, helpers::*, timeline::*};

impl WorkspaceSnapshot {
    pub fn from_events(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
    ) -> Result<Self, CoreError> {
        Self::from_events_with_body_overrides(workspace_id, events, &HashMap::new())
    }

    pub fn from_events_with_options(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        options: &WorkspaceSnapshotOptions,
    ) -> Result<Self, CoreError> {
        Self::from_events_with_optional_reader_body_overrides_and_options(
            workspace_id,
            events,
            None,
            &HashMap::new(),
            options,
        )
    }

    pub fn from_events_for_device(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
    ) -> Result<Self, CoreError> {
        Self::from_events_for_device_with_body_overrides(
            workspace_id,
            events,
            reader_device_id,
            &HashMap::new(),
        )
    }

    pub fn from_events_for_device_with_options(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        options: &WorkspaceSnapshotOptions,
    ) -> Result<Self, CoreError> {
        Self::from_events_with_optional_reader_body_overrides_and_options(
            workspace_id,
            events,
            Some(reader_device_id),
            &HashMap::new(),
            options,
        )
    }

    pub fn from_events_with_body_overrides(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        body_overrides_by_event_id: &HashMap<String, String>,
    ) -> Result<Self, CoreError> {
        Self::from_events_with_optional_reader_body_overrides_and_options(
            workspace_id,
            events,
            None,
            body_overrides_by_event_id,
            &WorkspaceSnapshotOptions::full(),
        )
    }

    pub fn from_events_for_device_with_body_overrides(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        body_overrides_by_event_id: &HashMap<String, String>,
    ) -> Result<Self, CoreError> {
        Self::from_events_with_optional_reader_body_overrides_and_options(
            workspace_id,
            events,
            Some(reader_device_id),
            body_overrides_by_event_id,
            &WorkspaceSnapshotOptions::full(),
        )
    }

    fn from_events_with_optional_reader_body_overrides_and_options(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        reader_device_id: Option<&DeviceId>,
        body_overrides_by_event_id: &HashMap<String, String>,
        options: &WorkspaceSnapshotOptions,
    ) -> Result<Self, CoreError> {
        let (verified_events, invalid_signatures) = verified_events_for_snapshot(events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&verified_events)?;
        Ok(Self::from_state_report_reader_body_overrides_and_options(
            workspace_id,
            &state,
            &report,
            events,
            SnapshotRenderOptions {
                reader_device_id,
                body_overrides_by_event_id,
                window: options,
                invalid_signatures: &invalid_signatures,
            },
        ))
    }

    pub fn from_state_and_report(
        workspace_id: WorkspaceId,
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
    ) -> Self {
        Self::from_state_report_and_body_overrides(
            workspace_id,
            state,
            report,
            events,
            &HashMap::new(),
        )
    }

    pub fn from_state_report_and_body_overrides(
        workspace_id: WorkspaceId,
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        body_overrides_by_event_id: &HashMap<String, String>,
    ) -> Self {
        let invalid_signatures = invalid_signatures_for_snapshot(events);
        Self::from_state_report_reader_body_overrides_and_options(
            workspace_id,
            state,
            report,
            events,
            SnapshotRenderOptions {
                reader_device_id: None,
                body_overrides_by_event_id,
                window: &WorkspaceSnapshotOptions::full(),
                invalid_signatures: &invalid_signatures,
            },
        )
    }

    pub fn from_state_report_for_device_and_body_overrides(
        workspace_id: WorkspaceId,
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        body_overrides_by_event_id: &HashMap<String, String>,
    ) -> Self {
        Self::from_state_report_for_device_and_body_overrides_with_options(
            workspace_id,
            state,
            report,
            events,
            reader_device_id,
            body_overrides_by_event_id,
            &WorkspaceSnapshotOptions::full(),
        )
    }

    pub fn from_state_report_for_device_and_body_overrides_with_options(
        workspace_id: WorkspaceId,
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        body_overrides_by_event_id: &HashMap<String, String>,
        options: &WorkspaceSnapshotOptions,
    ) -> Self {
        let invalid_signatures = invalid_signatures_for_snapshot(events);
        Self::from_state_report_reader_body_overrides_and_options(
            workspace_id,
            state,
            report,
            events,
            SnapshotRenderOptions {
                reader_device_id: Some(reader_device_id),
                body_overrides_by_event_id,
                window: options,
                invalid_signatures: &invalid_signatures,
            },
        )
    }

    fn from_state_report_reader_body_overrides_and_options(
        workspace_id: WorkspaceId,
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        render_options: SnapshotRenderOptions<'_>,
    ) -> Self {
        let all_events_by_id = events
            .iter()
            .map(|event| (event.event_id.0.as_str(), event))
            .collect::<HashMap<_, _>>();
        let verified_events_by_id = verified_events_by_id(events);
        let mut channels = channel_snapshots_from_state_report(
            state,
            report,
            &verified_events_by_id,
            render_options.reader_device_id,
            render_options.body_overrides_by_event_id,
        );
        let channel_count = channels.len();
        retain_bounded_channels(&mut channels);

        let mut profiles = state
            .profiles
            .values()
            .map(|profile| DeviceProfileSnapshot {
                device_id: profile.device_id.0.clone(),
                display_name: profile.display_name.clone(),
                avatar_id: profile.avatar_id.clone(),
                updated_event_id: profile.updated_event_id.0.clone(),
            })
            .collect::<Vec<_>>();
        sort_profile_snapshots(&mut profiles);
        let profile_count = profiles.len();
        retain_bounded_profiles(&mut profiles, render_options.reader_device_id);

        let mut person_profiles = state
            .person_profiles
            .values()
            .map(|profile| PersonProfileSnapshot {
                person_id: profile.person_id.0.clone(),
                display_name: profile.display_name.clone(),
                avatar_id: profile.avatar_id.clone(),
                updated_event_id: profile.updated_event_id.0.clone(),
                updated_by_device_id: profile.updated_by_device_id.0.clone(),
            })
            .collect::<Vec<_>>();
        person_profiles.sort_by(|left, right| {
            left.display_name
                .cmp(&right.display_name)
                .then_with(|| left.person_id.cmp(&right.person_id))
        });
        let person_profile_count = person_profiles.len();
        person_profiles.truncate(MAX_PROFILE_SNAPSHOT_ROWS);

        let mut person_device_links = state
            .person_device_links
            .values()
            .map(|link| PersonDeviceLinkSnapshot {
                person_id: link.person_id.0.clone(),
                person_display_name: state
                    .person_profiles
                    .get(&link.person_id)
                    .and_then(|profile| non_empty_string(profile.display_name.clone())),
                person_avatar_id: state
                    .person_profiles
                    .get(&link.person_id)
                    .map(|profile| profile.avatar_id.clone())
                    .unwrap_or_default(),
                device_id: link.device_id.0.clone(),
                device_display_name: profile_display_name(state, &link.device_id),
                device_avatar_id: state
                    .profiles
                    .get(&link.device_id)
                    .map(|profile| profile.avatar_id.clone())
                    .unwrap_or_default(),
                linked_event_id: link.linked_event_id.0.clone(),
            })
            .collect::<Vec<_>>();
        person_device_links.sort_by(|left, right| {
            left.person_display_name
                .cmp(&right.person_display_name)
                .then_with(|| left.person_id.cmp(&right.person_id))
                .then_with(|| left.device_display_name.cmp(&right.device_display_name))
                .then_with(|| left.device_id.cmp(&right.device_id))
        });
        let person_device_link_count = person_device_links.len();
        person_device_links.truncate(MAX_PROFILE_SNAPSHOT_ROWS);

        let mut members = member_snapshots_from_state(state);
        let member_count = members.len();
        retain_bounded_members(&mut members);

        let mut invites = invite_snapshots_from_state(state);
        let invite_count = invites.len();
        retain_bounded_invites(&mut invites);

        let mut join_requests = join_request_snapshots_from_state(state);
        let join_request_count = join_requests.len();
        retain_bounded_join_requests(&mut join_requests);

        let mut key_packages = state
            .key_packages
            .values()
            .map(|package| DeviceKeyPackageSnapshot {
                device_id: package.device_id.0.clone(),
                key_package_id: package.key_package_id.0.clone(),
                protocol: package.protocol.clone(),
                byte_len: package.key_package.len(),
                published_event_id: package.published_event_id.0.clone(),
                physical_ms: package.physical_ms,
            })
            .collect::<Vec<_>>();
        key_packages.sort_by(|left, right| {
            left.device_id
                .cmp(&right.device_id)
                .then_with(|| left.protocol.cmp(&right.protocol))
                .then_with(|| right.physical_ms.cmp(&left.physical_ms))
                .then_with(|| left.key_package_id.cmp(&right.key_package_id))
        });
        let key_package_count = key_packages.len();
        let mut key_package_rows_by_device_protocol = BTreeMap::new();
        key_packages.retain(|package| {
            let rows = key_package_rows_by_device_protocol
                .entry((package.device_id.clone(), package.protocol.clone()))
                .or_insert(0);
            if *rows >= MAX_KEY_PACKAGE_SNAPSHOT_ROWS_PER_DEVICE_PROTOCOL {
                return false;
            }
            *rows += 1;
            true
        });

        let mut peer_endpoints = state
            .peer_endpoints
            .values()
            .map(|endpoint| PeerEndpointSnapshot {
                device_id: endpoint.device_id.0.clone(),
                display_name: state
                    .profiles
                    .get(&endpoint.device_id)
                    .map(|profile| profile.display_name.clone()),
                avatar_id: profile_avatar_id(state, &endpoint.device_id),
                endpoint_id: endpoint.endpoint_id.clone(),
                endpoint: endpoint.endpoint.clone(),
                transport: endpoint.transport.clone(),
                is_backup_peer: endpoint.is_backup_peer,
                expires_at_ms: endpoint.expires_at_ms,
                replica_storage_class: endpoint
                    .replica_storage_class
                    .map(|storage_class| storage_class.as_str().to_owned()),
                replica_retention_hint: endpoint.replica_retention_hint.clone(),
                published_event_id: endpoint.published_event_id.0.clone(),
                physical_ms: endpoint.physical_ms,
            })
            .collect::<Vec<_>>();
        peer_endpoints.sort_by(|left, right| {
            left.is_backup_peer
                .cmp(&right.is_backup_peer)
                .then_with(|| right.physical_ms.cmp(&left.physical_ms))
                .then_with(|| left.device_id.cmp(&right.device_id))
                .then_with(|| left.endpoint_id.cmp(&right.endpoint_id))
        });
        let peer_endpoint_count = peer_endpoints.len();
        let mut member_peer_rows = 0;
        let mut backup_peer_rows = 0;
        peer_endpoints.retain(|endpoint| {
            let rows = if endpoint.is_backup_peer {
                &mut backup_peer_rows
            } else {
                &mut member_peer_rows
            };
            if *rows >= MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND {
                return false;
            }
            *rows += 1;
            true
        });

        let visible_gaps = visible_gaps_for_reader(
            report,
            &all_events_by_id,
            state,
            render_options.reader_device_id,
        );
        let gap_count = visible_gaps.len();
        let gaps = bounded_gap_snapshots(&visible_gaps, &all_events_by_id);
        let visible_invalid_signatures = visible_invalid_signatures_for_reader(
            render_options.invalid_signatures,
            &all_events_by_id,
            state,
            render_options.reader_device_id,
        );
        let invalid_signature_count = visible_invalid_signatures.len();
        let invalid_signatures = bounded_invalid_signatures(&visible_invalid_signatures);
        let timeline_rows = timeline_rows_for_window(
            report,
            &verified_events_by_id,
            &all_events_by_id,
            state,
            render_options.reader_device_id,
            render_options.invalid_signatures,
            render_options.window.timeline_channel_id.as_ref(),
            render_options.window,
        );
        let thread_parent_message_ids =
            timeline_window_message_ids(&timeline_rows.rows, &verified_events_by_id);
        let thread_reply_index =
            thread_reply_index(state, &verified_events_by_id, &thread_parent_message_ids);
        let timeline = render_timeline_rows(
            &timeline_rows.rows,
            timeline_rows.row_before_window,
            timeline_rows.last_utc_day_before_window,
            &verified_events_by_id,
            &thread_reply_index,
            state,
            render_options.reader_device_id,
            render_options.body_overrides_by_event_id,
        );

        Self {
            workspace_id: workspace_id.0,
            name: state.name.clone().unwrap_or_else(|| "Chaft".to_owned()),
            access_policy: state.access_policy,
            deleted: state.deleted,
            channels,
            profiles,
            person_profiles,
            person_device_links,
            members,
            invites,
            join_requests,
            key_packages,
            peer_endpoints,
            channel_count,
            profile_count,
            person_profile_count,
            person_device_link_count,
            member_count,
            invite_count,
            join_request_count,
            key_package_count,
            peer_endpoint_count,
            timeline_channel_id: render_options
                .window
                .timeline_channel_id
                .as_ref()
                .map(|channel_id| channel_id.0.clone()),
            timeline_window: timeline_rows.window,
            timeline,
            gap_count,
            gaps,
            invalid_signature_count,
            invalid_signatures,
        }
    }
}

impl WorkspaceChannelPage {
    pub fn from_events(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        start_index: usize,
        limit: usize,
    ) -> Result<Self, CoreError> {
        Self::from_events_with_optional_reader_body_overrides(
            workspace_id,
            events,
            None,
            &HashMap::new(),
            start_index,
            limit,
        )
    }

    pub fn from_events_for_device(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        start_index: usize,
        limit: usize,
    ) -> Result<Self, CoreError> {
        Self::from_events_with_optional_reader_body_overrides(
            workspace_id,
            events,
            Some(reader_device_id),
            &HashMap::new(),
            start_index,
            limit,
        )
    }

    pub fn from_events_containing_channel(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        channel_id: &ChannelId,
        limit: usize,
    ) -> Result<Option<Self>, CoreError> {
        let (events, _) = verified_events_for_snapshot(events);
        let mut state = WorkspaceState::new(workspace_id);
        let report = state.apply_batch(&events)?;
        Ok(
            Self::from_state_report_for_optional_reader_and_body_overrides_containing_channel(
                &state,
                &report,
                &events,
                None,
                &HashMap::new(),
                channel_id,
                limit,
            ),
        )
    }

    fn from_events_with_optional_reader_body_overrides(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        reader_device_id: Option<&DeviceId>,
        body_overrides_by_event_id: &HashMap<String, String>,
        start_index: usize,
        limit: usize,
    ) -> Result<Self, CoreError> {
        let (events, _) = verified_events_for_snapshot(events);
        let mut state = WorkspaceState::new(workspace_id);
        let report = state.apply_batch(&events)?;
        Ok(
            Self::from_state_report_for_optional_reader_and_body_overrides(
                &state,
                &report,
                &events,
                reader_device_id,
                body_overrides_by_event_id,
                start_index,
                limit,
            ),
        )
    }

    pub fn from_state_report_for_device_and_body_overrides(
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        body_overrides_by_event_id: &HashMap<String, String>,
        start_index: usize,
        limit: usize,
    ) -> Self {
        Self::from_state_report_for_optional_reader_and_body_overrides(
            state,
            report,
            events,
            Some(reader_device_id),
            body_overrides_by_event_id,
            start_index,
            limit,
        )
    }

    pub fn from_state_report_for_device_and_body_overrides_containing_channel(
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        body_overrides_by_event_id: &HashMap<String, String>,
        channel_id: &ChannelId,
        limit: usize,
    ) -> Option<Self> {
        Self::from_state_report_for_optional_reader_and_body_overrides_containing_channel(
            state,
            report,
            events,
            Some(reader_device_id),
            body_overrides_by_event_id,
            channel_id,
            limit,
        )
    }

    fn from_state_report_for_optional_reader_and_body_overrides(
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        reader_device_id: Option<&DeviceId>,
        body_overrides_by_event_id: &HashMap<String, String>,
        start_index: usize,
        limit: usize,
    ) -> Self {
        let verified_events_by_id = verified_events_by_id(events);
        channel_page_from_sorted_channels(
            channel_snapshots_from_state_report(
                state,
                report,
                &verified_events_by_id,
                reader_device_id,
                body_overrides_by_event_id,
            ),
            start_index,
            limit,
        )
    }

    fn from_state_report_for_optional_reader_and_body_overrides_containing_channel(
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        reader_device_id: Option<&DeviceId>,
        body_overrides_by_event_id: &HashMap<String, String>,
        channel_id: &ChannelId,
        limit: usize,
    ) -> Option<Self> {
        let verified_events_by_id = verified_events_by_id(events);
        channel_page_containing_channel_from_sorted_channels(
            channel_snapshots_from_state_report(
                state,
                report,
                &verified_events_by_id,
                reader_device_id,
                body_overrides_by_event_id,
            ),
            channel_id,
            limit,
        )
    }
}

impl WorkspaceChannelSearch {
    pub fn from_state_report_for_device_and_body_overrides(
        state: &WorkspaceState,
        report: &MaterializationReport,
        events: &[SignedEvent],
        reader_device_id: &DeviceId,
        body_overrides_by_event_id: &HashMap<String, String>,
        query: &str,
        limit: usize,
    ) -> Self {
        let verified_events_by_id = verified_events_by_id(events);
        Self::from_sorted_channels(
            channel_snapshots_from_state_report(
                state,
                report,
                &verified_events_by_id,
                Some(reader_device_id),
                body_overrides_by_event_id,
            ),
            query,
            limit,
        )
    }

    fn from_sorted_channels(
        sorted_channels: Vec<ChannelSnapshot>,
        query: &str,
        limit: usize,
    ) -> Self {
        let query = query.trim().to_owned();
        if !query_has_channel_search_terms(&query) {
            return Self {
                query,
                item_count: 0,
                total_count: 0,
                channels: Vec::new(),
            };
        }

        let normalized_query = query.to_lowercase();
        let mut total_count = 0usize;
        let mut channels = Vec::with_capacity(limit.min(sorted_channels.len()));
        for channel in sorted_channels {
            if !channel_matches_query(&channel, &normalized_query) {
                continue;
            }
            total_count = total_count.saturating_add(1);
            if channels.len() < limit {
                channels.push(channel);
            }
        }

        Self {
            query,
            item_count: channels.len(),
            total_count,
            channels,
        }
    }
}

pub(crate) fn channel_snapshots_from_state_report(
    state: &WorkspaceState,
    report: &MaterializationReport,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    reader_device_id: Option<&DeviceId>,
    body_overrides_by_event_id: &HashMap<String, String>,
) -> Vec<ChannelSnapshot> {
    let mut channel_projection = channel_projection_by_channel(
        state,
        report,
        verified_events_by_id,
        reader_device_id,
        body_overrides_by_event_id,
    );
    let access_history_by_channel =
        channel_access_history_by_channel(state, report, verified_events_by_id, reader_device_id);
    let mut channels = state
        .channels
        .values()
        .filter(|channel| {
            reader_device_id.is_none_or(|reader_device_id| {
                state.channel_accessible_to(&channel.channel_id, reader_device_id)
            })
        })
        .map(|channel| ChannelSnapshot {
            channel_id: channel.channel_id.0.clone(),
            name: channel.name.clone(),
            topic: channel.topic.clone(),
            archived: channel.archived,
            is_private: channel.is_private,
            member_count: if channel.is_private {
                channel.member_device_ids.len()
            } else {
                state.members.len()
            },
            member_device_ids: channel
                .member_device_ids
                .iter()
                .map(|device_id| device_id.0.clone())
                .collect(),
            direct_message: channel.is_one_to_one_direct_message(),
            direct_message_participant_device_ids: channel
                .direct_message_participant_device_ids
                .iter()
                .map(|device_id| device_id.0.clone())
                .collect(),
            personal_notes: reader_device_id
                .is_some_and(|device| channel.is_personal_notes_for(device)),
            // The pure event projection cannot inspect device-local key state.
            // Keep private access unknown/fail-closed until LocalRuntime can
            // annotate it from this device's actual key material.
            local_content_ready: !channel.is_private,
            access_state: if channel.is_private {
                "unknown".to_owned()
            } else {
                default_channel_access_state()
            },
            unread_count: channel_projection
                .unread_counts
                .get(&channel.channel_id)
                .copied()
                .unwrap_or_default(),
            unread_notification_events: channel_projection
                .unread_notification_events
                .remove(&channel.channel_id)
                .map(Vec::from)
                .unwrap_or_default(),
            latest_activity: channel_projection
                .latest_activity
                .get(&channel.channel_id)
                .cloned(),
            access_history: access_history_by_channel
                .get(&channel.channel_id)
                .cloned()
                .unwrap_or_default(),
        })
        .collect::<Vec<_>>();
    sort_channel_snapshots(&mut channels);
    channels
}

pub(crate) fn channel_access_history_by_channel(
    state: &WorkspaceState,
    report: &MaterializationReport,
    verified_events_by_id: &HashMap<&str, &SignedEvent>,
    reader_device_id: Option<&DeviceId>,
) -> HashMap<ChannelId, Vec<ChannelAccessHistorySnapshot>> {
    let mut seen_event_ids = HashSet::new();
    let mut events_by_channel: HashMap<
        ChannelId,
        Vec<(&SignedEvent, ChannelAccessHistorySnapshot)>,
    > = HashMap::new();

    for event_id in &report.applied_events {
        if !seen_event_ids.insert(event_id.0.as_str()) {
            continue;
        }
        let Some(event) = verified_events_by_id.get(event_id.0.as_str()).copied() else {
            continue;
        };
        let Some((channel_id, kind, target_device_id, title, detail)) =
            channel_access_history_row_parts(state, event)
        else {
            continue;
        };
        let Some(channel) = state.channels.get(&channel_id) else {
            continue;
        };
        if !channel.is_private && !channel.direct_message {
            continue;
        }
        if reader_device_id.is_some_and(|reader| !state.channel_accessible_to(&channel_id, reader))
        {
            continue;
        }

        let row = ChannelAccessHistorySnapshot {
            event_id: event.event_id.0.clone(),
            kind,
            actor_device_id: event.event.author_device_id.0.clone(),
            actor_display_name: profile_display_name(state, &event.event.author_device_id),
            actor_avatar_id: profile_avatar_id(state, &event.event.author_device_id),
            target_device_id: target_device_id
                .as_ref()
                .map(|device_id| device_id.0.clone()),
            target_display_name: target_device_id
                .as_ref()
                .and_then(|device_id| profile_display_name(state, device_id)),
            target_avatar_id: target_device_id
                .as_ref()
                .map(|device_id| profile_avatar_id(state, device_id))
                .unwrap_or_default(),
            physical_ms: event.event.timestamp.physical_ms,
            title,
            detail,
        };
        events_by_channel
            .entry(channel_id)
            .or_default()
            .push((event, row));
    }

    events_by_channel
        .into_iter()
        .map(|(channel_id, mut entries)| {
            entries.sort_by(|(left_event, _), (right_event, _)| {
                right_event
                    .event
                    .timestamp
                    .cmp(&left_event.event.timestamp)
                    .then_with(|| right_event.event_id.0.cmp(&left_event.event_id.0))
            });
            entries.truncate(MAX_CHANNEL_ACCESS_HISTORY_ROWS);
            (
                channel_id,
                entries.into_iter().map(|(_, row)| row).collect(),
            )
        })
        .collect()
}

pub(crate) fn channel_access_history_row_parts(
    state: &WorkspaceState,
    event: &SignedEvent,
) -> Option<(ChannelId, String, Option<DeviceId>, String, String)> {
    match &event.event.body {
        EventBody::ChannelCreated {
            channel_id,
            is_private,
            ..
        } => {
            if !is_private {
                return None;
            }
            Some((
                channel_id.clone(),
                "created".to_owned(),
                Some(event.event.author_device_id.clone()),
                "Private room created".to_owned(),
                "Initial access started with the creator.".to_owned(),
            ))
        }
        EventBody::DirectMessageChannelCreated { channel_id, .. } => Some((
            channel_id.clone(),
            "created".to_owned(),
            Some(event.event.author_device_id.clone()),
            "Direct message created".to_owned(),
            "Initial access started with the participants.".to_owned(),
        )),
        EventBody::ChannelMemberAdded {
            channel_id,
            member_device_id,
        } => Some((
            channel_id.clone(),
            "added".to_owned(),
            Some(member_device_id.clone()),
            "Room membership added".to_owned(),
            format!(
                "{} is allowed to join this room. Message access may still be preparing.",
                access_history_device_label(state, member_device_id)
            ),
        )),
        EventBody::ChannelMemberRemoved {
            channel_id,
            member_device_id,
        } => Some((
            channel_id.clone(),
            "removed".to_owned(),
            Some(member_device_id.clone()),
            "Access removed".to_owned(),
            format!(
                "{} can no longer read new messages after message protection is refreshed.",
                access_history_device_label(state, member_device_id)
            ),
        )),
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id,
            invitee_device_id,
            ..
        } => Some((
            channel_id.clone(),
            "secure_group_added".to_owned(),
            Some(invitee_device_id.clone()),
            "Room key prepared".to_owned(),
            format!(
                "A message key was prepared for {}'s device.",
                access_history_device_label(state, invitee_device_id)
            ),
        )),
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id,
            removed_device_id,
            ..
        } => Some((
            channel_id.clone(),
            "secure_group_removed".to_owned(),
            Some(removed_device_id.clone()),
            "Private-room access removed".to_owned(),
            format!(
                "{} was removed from updated private-room access.",
                access_history_device_label(state, removed_device_id)
            ),
        )),
        EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => Some((
            channel_id.clone(),
            "secure_group_refreshed".to_owned(),
            None,
            "Private-room access refreshed".to_owned(),
            "This device refreshed its private-room access.".to_owned(),
        )),
        EventBody::ContentKeyEpochPublished {
            scope: ContentKeyScope::Channel { channel_id },
            previous_key_id,
            ..
        } => Some((
            channel_id.clone(),
            "key_refreshed".to_owned(),
            None,
            "Message protection refreshed".to_owned(),
            if previous_key_id.is_some() {
                "New private messages use refreshed protection.".to_owned()
            } else {
                "Private messages are protected from here forward.".to_owned()
            },
        )),
        EventBody::ContentKeyEpochPublished { .. } => None,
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
        | EventBody::ChannelDetailsUpdated { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PersonDeviceLinked { .. }
        | EventBody::PersonProfileUpdated { .. }
        | EventBody::DeviceKeyPackagePublished { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::MessageCreated { .. }
        | EventBody::MessageReplyCreated { .. }
        | EventBody::MessageCreatedEncrypted { .. }
        | EventBody::MessageReplyCreatedEncrypted { .. }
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

pub(crate) fn access_history_device_label(state: &WorkspaceState, device_id: &DeviceId) -> String {
    profile_display_name(state, device_id).unwrap_or_else(|| format!("Device {}", device_id.0))
}

pub(crate) fn sort_channel_snapshots(channels: &mut [ChannelSnapshot]) {
    channels.sort_by(|left, right| {
        right
            .latest_activity
            .as_ref()
            .map(|activity| activity.physical_ms)
            .cmp(
                &left
                    .latest_activity
                    .as_ref()
                    .map(|activity| activity.physical_ms),
            )
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.channel_id.cmp(&right.channel_id))
    });
}

pub(crate) fn channel_matches_query(channel: &ChannelSnapshot, normalized_query: &str) -> bool {
    channel.name.to_lowercase().contains(normalized_query)
        || channel.channel_id.to_lowercase().contains(normalized_query)
}

pub(crate) fn retain_bounded_channels(channels: &mut Vec<ChannelSnapshot>) {
    channels.truncate(MAX_CHANNEL_SNAPSHOT_ROWS);
}

pub(crate) fn channel_page_from_sorted_channels(
    channels: Vec<ChannelSnapshot>,
    start_index: usize,
    limit: usize,
) -> WorkspaceChannelPage {
    let total_count = channels.len();
    let start_index = start_index.min(total_count);
    let end_index = start_index.saturating_add(limit).min(total_count);
    let page_channels = channels
        .into_iter()
        .skip(start_index)
        .take(end_index - start_index)
        .collect::<Vec<_>>();

    WorkspaceChannelPage {
        start_index,
        item_count: page_channels.len(),
        total_count,
        has_more_before: start_index > 0,
        has_more_after: end_index < total_count,
        channels: page_channels,
    }
}

pub(crate) fn channel_page_containing_channel_from_sorted_channels(
    channels: Vec<ChannelSnapshot>,
    channel_id: &ChannelId,
    limit: usize,
) -> Option<WorkspaceChannelPage> {
    let index = channels
        .iter()
        .position(|channel| channel.channel_id == channel_id.0)?;
    let limit = limit.max(1);
    let start_index = (index / limit) * limit;
    Some(channel_page_from_sorted_channels(
        channels,
        start_index,
        limit,
    ))
}

impl WorkspaceMemberPage {
    pub fn from_events(
        workspace_id: WorkspaceId,
        events: &[SignedEvent],
        start_index: usize,
        limit: usize,
    ) -> Result<Self, CoreError> {
        let (events, _) = verified_events_for_snapshot(events);
        let mut state = WorkspaceState::new(workspace_id);
        state.apply_batch(&events)?;
        Ok(Self::from_state(&state, start_index, limit))
    }

    pub fn from_state(state: &WorkspaceState, start_index: usize, limit: usize) -> Self {
        member_page_from_sorted_members(member_snapshots_from_state(state), start_index, limit)
    }

    pub fn search(state: &WorkspaceState, query: &str, limit: usize) -> Self {
        let terms = query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>();
        let mut members = member_snapshots_from_state(state);
        members.retain(|member| {
            let device_id = DeviceId(member.device_id.clone());
            let person_name = state
                .person_device_links
                .get(&device_id)
                .and_then(|link| state.person_profiles.get(&link.person_id))
                .map(|profile| profile.display_name.as_str())
                .unwrap_or_default();
            let search_text = format!(
                "{} {} {}",
                member.device_id,
                member.display_name.as_deref().unwrap_or_default(),
                person_name,
            )
            .to_lowercase();
            terms.iter().all(|term| search_text.contains(term))
        });
        member_page_from_sorted_members(members, 0, limit)
    }
}

pub(crate) fn member_snapshots_from_state(state: &WorkspaceState) -> Vec<WorkspaceMemberSnapshot> {
    let mut members = state
        .members
        .values()
        .map(|member| {
            let profile = state.profiles.get(&member.device_id);
            WorkspaceMemberSnapshot {
                device_id: member.device_id.0.clone(),
                role: member.role,
                display_name: profile.map(|profile| profile.display_name.clone()),
                avatar_id: profile_avatar_id(state, &member.device_id),
                profile_event_id: profile.map(|profile| profile.updated_event_id.0.clone()),
                membership_event_id: member.membership_event_id.0.clone(),
            }
        })
        .collect::<Vec<_>>();
    sort_member_snapshots(&mut members);
    members
}

pub(crate) fn invite_snapshots_from_state(state: &WorkspaceState) -> Vec<WorkspaceInviteSnapshot> {
    let mut invites = state
        .invites
        .values()
        .map(|invite| {
            let is_multi_claim = invite.peer_delegated
                || (!invite.capability_public_key.is_empty() && invite.max_claims > 1);
            let invitee_device_id = if is_multi_claim {
                String::new()
            } else {
                invite.invitee_device_id.0.clone()
            };
            let invitee_display_name = if is_multi_claim {
                None
            } else {
                profile_display_name(state, &invite.invitee_device_id)
                    .or_else(|| invite.invitee_display_name.clone())
            };
            WorkspaceInviteSnapshot {
                invite_id: invite.invite_id.clone(),
                invitee_device_id,
                invitee_display_name,
                invitee_avatar_id: if is_multi_claim {
                    String::new()
                } else {
                    profile_avatar_id(state, &invite.invitee_device_id)
                },
                display_name: invite.invitee_display_name.clone().unwrap_or_default(),
                invite_label: invite.invite_label.clone(),
                role: invite.role,
                request_id: if is_multi_claim {
                    None
                } else {
                    invite.request_id.clone()
                },
                expires_at: invite.expires_at.clone(),
                approval_policy: invite.approval_policy.clone(),
                sync_expectation: invite.sync_expectation.clone(),
                capability_public_key: invite.capability_public_key.clone(),
                peer_delegated: invite.peer_delegated,
                max_claims: invite.max_claims,
                claim_count: invite.claim_count,
                remaining_claims: invite.max_claims.saturating_sub(invite.claim_count),
                claimable: !invite.capability_public_key.is_empty()
                    && invite.status == WorkspaceInviteStatus::Invited
                    && (invite.peer_delegated || invite.claim_count < invite.max_claims),
                status: invite_status_label(invite.status).to_owned(),
                created_event_id: invite.created_event_id.0.clone(),
                created_by_device_id: invite.created_by_device_id.0.clone(),
                created_by_display_name: profile_display_name(state, &invite.created_by_device_id),
                created_by_avatar_id: profile_avatar_id(state, &invite.created_by_device_id),
                created_physical_ms: invite.created_physical_ms,
                accepted_event_id: invite
                    .accepted_event_id
                    .as_ref()
                    .map(|event_id| event_id.0.clone()),
                accepted_physical_ms: invite.accepted_physical_ms,
                resolved_event_id: invite
                    .resolved_event_id
                    .as_ref()
                    .map(|event_id| event_id.0.clone()),
                resolved_by_device_id: invite
                    .resolved_by_device_id
                    .as_ref()
                    .map(|device_id| device_id.0.clone()),
                resolved_by_display_name: invite
                    .resolved_by_device_id
                    .as_ref()
                    .and_then(|device_id| profile_display_name(state, device_id)),
                resolved_by_avatar_id: invite
                    .resolved_by_device_id
                    .as_ref()
                    .map(|device_id| profile_avatar_id(state, device_id))
                    .unwrap_or_default(),
                resolved_physical_ms: invite.resolved_physical_ms,
            }
        })
        .collect::<Vec<_>>();
    sort_invite_snapshots(&mut invites);
    invites
}

pub(crate) fn join_request_snapshots_from_state(
    state: &WorkspaceState,
) -> Vec<WorkspaceJoinRequestSnapshot> {
    let mut requests = state
        .join_requests
        .values()
        .map(|request| WorkspaceJoinRequestSnapshot {
            request_id: request.request_id.clone(),
            requester_device_id: request.requester_device_id.0.clone(),
            requester_display_name: profile_display_name(state, &request.requester_device_id)
                .or_else(|| non_empty_string(request.display_name.clone())),
            requester_avatar_id: profile_avatar_id(state, &request.requester_device_id),
            display_name: request.display_name.clone(),
            note: request.note.clone(),
            source_type: request.source_type.clone(),
            source_invite_id: request.source_invite_id.clone(),
            source_display_name: request.source_display_name.clone(),
            source_approval_policy: request.source_approval_policy.clone(),
            response_peer_endpoint: request.response_peer_endpoint.clone(),
            status: join_request_status_label(request.status).to_owned(),
            requested_event_id: request.requested_event_id.0.clone(),
            requested_by_device_id: request.requested_by_device_id.0.clone(),
            requested_by_display_name: profile_display_name(state, &request.requested_by_device_id),
            requested_by_avatar_id: profile_avatar_id(state, &request.requested_by_device_id),
            requested_physical_ms: request.requested_physical_ms,
            resolved_event_id: request
                .resolved_event_id
                .as_ref()
                .map(|event_id| event_id.0.clone()),
            resolved_by_device_id: request
                .resolved_by_device_id
                .as_ref()
                .map(|device_id| device_id.0.clone()),
            resolved_by_display_name: request
                .resolved_by_device_id
                .as_ref()
                .and_then(|device_id| profile_display_name(state, device_id)),
            resolved_by_avatar_id: request
                .resolved_by_device_id
                .as_ref()
                .map(|device_id| profile_avatar_id(state, device_id))
                .unwrap_or_default(),
            resolved_physical_ms: request.resolved_physical_ms,
        })
        .collect::<Vec<_>>();
    sort_join_request_snapshots(&mut requests);
    requests
}

pub(crate) fn sort_member_snapshots(members: &mut [WorkspaceMemberSnapshot]) {
    members.sort_by(|left, right| {
        role_rank(left.role)
            .cmp(&role_rank(right.role))
            .then_with(|| {
                member_sort_label(left)
                    .to_lowercase()
                    .cmp(&member_sort_label(right).to_lowercase())
            })
            .then_with(|| left.device_id.cmp(&right.device_id))
    });
}

pub(crate) fn sort_invite_snapshots(invites: &mut [WorkspaceInviteSnapshot]) {
    invites.sort_by(|left, right| {
        invite_status_rank(&left.status)
            .cmp(&invite_status_rank(&right.status))
            .then_with(|| right.created_physical_ms.cmp(&left.created_physical_ms))
            .then_with(|| left.invite_id.cmp(&right.invite_id))
    });
}

pub(crate) fn sort_join_request_snapshots(requests: &mut [WorkspaceJoinRequestSnapshot]) {
    requests.sort_by(|left, right| {
        join_request_status_rank(&left.status)
            .cmp(&join_request_status_rank(&right.status))
            .then_with(|| right.requested_physical_ms.cmp(&left.requested_physical_ms))
            .then_with(|| left.request_id.cmp(&right.request_id))
    });
}

pub(crate) fn retain_bounded_members(members: &mut Vec<WorkspaceMemberSnapshot>) {
    members.truncate(MAX_MEMBER_SNAPSHOT_ROWS);
}

pub(crate) fn retain_bounded_invites(invites: &mut Vec<WorkspaceInviteSnapshot>) {
    invites.truncate(MAX_INVITE_SNAPSHOT_ROWS);
}

pub(crate) fn retain_bounded_join_requests(requests: &mut Vec<WorkspaceJoinRequestSnapshot>) {
    requests.truncate(MAX_JOIN_REQUEST_SNAPSHOT_ROWS);
}

pub(crate) fn member_page_from_sorted_members(
    members: Vec<WorkspaceMemberSnapshot>,
    start_index: usize,
    limit: usize,
) -> WorkspaceMemberPage {
    let total_count = members.len();
    let start_index = start_index.min(total_count);
    let end_index = start_index.saturating_add(limit).min(total_count);
    let page_members = members
        .into_iter()
        .skip(start_index)
        .take(end_index - start_index)
        .collect::<Vec<_>>();

    WorkspaceMemberPage {
        start_index,
        item_count: page_members.len(),
        total_count,
        has_more_before: start_index > 0,
        has_more_after: end_index < total_count,
        members: page_members,
    }
}

pub(crate) fn sort_profile_snapshots(profiles: &mut [DeviceProfileSnapshot]) {
    profiles.sort_by(|left, right| {
        left.display_name
            .cmp(&right.display_name)
            .then_with(|| left.device_id.cmp(&right.device_id))
    });
}

pub(crate) fn retain_bounded_profiles(
    profiles: &mut Vec<DeviceProfileSnapshot>,
    reader_device_id: Option<&DeviceId>,
) {
    if profiles.len() <= MAX_PROFILE_SNAPSHOT_ROWS {
        return;
    }

    let reader_profile = reader_device_id.and_then(|reader_device_id| {
        let reader_device_id = reader_device_id.0.as_str();
        profiles
            .iter()
            .find(|profile| profile.device_id == reader_device_id)
            .cloned()
    });

    profiles.truncate(MAX_PROFILE_SNAPSHOT_ROWS);

    let Some(reader_profile) = reader_profile else {
        return;
    };
    if profiles
        .iter()
        .any(|profile| profile.device_id == reader_profile.device_id)
    {
        return;
    }

    if let Some(last_profile) = profiles.last_mut() {
        *last_profile = reader_profile;
        sort_profile_snapshots(profiles);
    }
}
