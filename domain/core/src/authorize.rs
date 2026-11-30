use std::collections::{HashMap, HashSet, VecDeque};

use chaft_types::{
    ChannelId, ContentKeyScope, DeviceId, EventBody, EventId, MessageId, PersonId, SignedEvent,
    TrustSnapshot, TrustSnapshotChannel, TrustSnapshotEventChannel, TrustSnapshotMessage,
    TrustSnapshotPersonDeviceLink, TrustSnapshotRole, WorkspaceId, WorkspaceRole,
};

use crate::{AuthorizationError, CoreError, access_index::*, state::*, validation::*};

pub fn authorize_event_with_history(
    history: &[SignedEvent],
    event: &SignedEvent,
) -> Result<(), AuthorizationError> {
    validate_signed_event_ids(event)?;
    let mut index = WorkspaceAccessIndex::new(event.event.workspace_id.clone());
    let mut pending = history
        .iter()
        .filter(|historical| historical.event.workspace_id == event.event.workspace_id)
        .collect::<Vec<_>>();

    // Isolate channel identity conflicts before replay. Applying whichever
    // definition happens to arrive first can change a channel's privacy, while
    // rejecting the whole history lets one conflict deny service to unrelated
    // workspace and channel activity. Taint only the colliding definitions and
    // their causal descendants, matching WorkspaceState::apply_batch.
    let mut channel_creation_event_ids = HashMap::<ChannelId, EventId>::new();
    let mut conflicting_channel_ids = HashSet::<ChannelId>::new();
    for historical in &pending {
        let channel_id = match &historical.event.body {
            EventBody::ChannelCreated { channel_id, .. }
            | EventBody::DirectMessageChannelCreated { channel_id, .. } => channel_id,
            _ => continue,
        };
        if let Some(existing_event_id) = channel_creation_event_ids.get(channel_id) {
            if existing_event_id != &historical.event_id {
                conflicting_channel_ids.insert(channel_id.clone());
            }
        } else {
            channel_creation_event_ids.insert(channel_id.clone(), historical.event_id.clone());
        }
    }

    let mut children_by_parent = HashMap::<EventId, Vec<EventId>>::new();
    let mut conflict_origin_by_event = HashMap::<EventId, ChannelId>::new();
    for historical in &pending {
        for parent_id in &historical.event.parents {
            children_by_parent
                .entry(parent_id.clone())
                .or_default()
                .push(historical.event_id.clone());
        }
        let channel_id = match &historical.event.body {
            EventBody::ChannelCreated { channel_id, .. }
            | EventBody::DirectMessageChannelCreated { channel_id, .. }
                if conflicting_channel_ids.contains(channel_id) =>
            {
                channel_id
            }
            _ => continue,
        };
        conflict_origin_by_event
            .entry(historical.event_id.clone())
            .and_modify(|existing| {
                if channel_id.0 < existing.0 {
                    *existing = channel_id.clone();
                }
            })
            .or_insert_with(|| channel_id.clone());
    }
    let mut conflict_queue = conflict_origin_by_event
        .keys()
        .cloned()
        .collect::<VecDeque<_>>();
    while let Some(parent_id) = conflict_queue.pop_front() {
        let Some(origin_channel_id) = conflict_origin_by_event.get(&parent_id).cloned() else {
            continue;
        };
        for child_id in children_by_parent.get(&parent_id).into_iter().flatten() {
            let should_propagate = match conflict_origin_by_event.get(child_id) {
                Some(existing) => origin_channel_id.0 < existing.0,
                None => true,
            };
            if should_propagate {
                conflict_origin_by_event.insert(child_id.clone(), origin_channel_id.clone());
                conflict_queue.push_back(child_id.clone());
            }
        }
    }

    if let Some(channel_id) = event_declared_channel_id(event)
        && conflicting_channel_ids.contains(channel_id)
    {
        return Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }
    if let Some(channel_id) = event
        .event
        .parents
        .iter()
        .filter_map(|parent_id| conflict_origin_by_event.get(parent_id))
        .min_by(|left, right| left.0.cmp(&right.0))
    {
        return Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }

    let historical_event_ids = pending
        .iter()
        .map(|historical| &historical.event_id)
        .collect::<HashSet<_>>();
    let mut applied_historical_event_ids = HashSet::<EventId>::new();
    let mut deferred = Vec::with_capacity(pending.len());

    loop {
        let mut progressed = false;

        for historical in pending.drain(..) {
            if conflict_origin_by_event.contains_key(&historical.event_id) {
                continue;
            }
            // Exact event-ID replays are idempotent. A different creation event
            // that collides with an already-applied workspace/channel identity
            // is not a replay and must remain an authorization failure.
            if applied_historical_event_ids.contains(&historical.event_id) {
                continue;
            }
            if historical.event.parents.iter().any(|parent_id| {
                historical_event_ids.contains(parent_id)
                    && !applied_historical_event_ids.contains(parent_id)
            }) {
                deferred.push(historical);
                continue;
            }
            match index.authorize_and_apply(historical) {
                Ok(()) => {
                    applied_historical_event_ids.insert(historical.event_id.clone());
                    progressed = true;
                }
                Err(
                    error @ (AuthorizationError::WorkspaceAlreadyCreated
                    | AuthorizationError::ChannelAlreadyCreated { .. }),
                ) => return Err(error),
                Err(
                    AuthorizationError::MissingWorkspaceRoot
                    | AuthorizationError::ChannelNotFound { .. }
                    | AuthorizationError::MessageNotFound { .. }
                    | AuthorizationError::ReadMarkerTargetNotFound { .. }
                    | AuthorizationError::InviteNotFound { .. }
                    | AuthorizationError::InviteRevoked { .. }
                    | AuthorizationError::InviteExhausted { .. }
                    | AuthorizationError::JoinRequestNotFound { .. }
                    | AuthorizationError::NotAMember { .. }
                    | AuthorizationError::WorkspaceRootCannotBeRemoved { .. }
                    | AuthorizationError::WorkspaceRootRoleCannotBeChanged { .. }
                    | AuthorizationError::PrivateChannelAccessDenied { .. }
                    | AuthorizationError::ChannelMemberGrantDenied { .. }
                    | AuthorizationError::WorkspaceOpenMlsCommitterDenied { .. }
                    | AuthorizationError::ChannelOpenMlsCommitterDenied { .. }
                    | AuthorizationError::MessageMutationDenied { .. }
                    | AuthorizationError::MessageAuthorUnknown { .. }
                    | AuthorizationError::PersonProfileUpdateDenied { .. }
                    | AuthorizationError::PersonDeviceAlreadyLinked { .. }
                    | AuthorizationError::PersonAlreadyLinked { .. }
                    | AuthorizationError::InsufficientRole { .. },
                ) => {
                    deferred.push(historical);
                }
                Err(
                    AuthorizationError::WrongWorkspace
                    | AuthorizationError::MissingChannelContext
                    | AuthorizationError::ChannelMismatch { .. }
                    | AuthorizationError::InvalidTrustSnapshot,
                ) => {
                    deferred.push(historical);
                }
                Err(
                    error @ (AuthorizationError::EventPayloadTooLarge { .. }
                    | AuthorizationError::EventPayloadRequired { .. }
                    | AuthorizationError::InvalidAvatarId
                    | AuthorizationError::EventItemCountTooLarge { .. }
                    | AuthorizationError::UnsupportedPeerEndpoint
                    | AuthorizationError::PeerEndpointTransportMismatch
                    | AuthorizationError::PersonDeviceLinkDenied { .. }
                    | AuthorizationError::ReplicaCapabilityRequiresBackupPeer),
                ) => return Err(error),
            }
        }

        if !progressed {
            break;
        }
        std::mem::swap(&mut pending, &mut deferred);
    }

    index.authorize(event)
}

pub(crate) fn event_declared_channel_id(event: &SignedEvent) -> Option<&ChannelId> {
    let body_channel_id = match &event.event.body {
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
        _ => None,
    };
    body_channel_id.or(event.event.channel_id.as_ref())
}

pub fn authorize_event_with_trust_snapshot(
    snapshot: &TrustSnapshot,
    event: &SignedEvent,
) -> Result<(), AuthorizationError> {
    let index = WorkspaceAccessIndex::from_trust_snapshot(snapshot)?;
    index.authorize(event)
}

pub fn trust_snapshot_from_events(
    workspace_id: WorkspaceId,
    events: &[SignedEvent],
) -> Result<(TrustSnapshot, SignedEvent), CoreError> {
    let mut state = WorkspaceState::new(workspace_id.clone());
    let report = state.apply_batch(events)?;
    let applied_event_ids = report.applied_events.into_iter().collect::<HashSet<_>>();
    let applied_events = events
        .iter()
        .filter(|event| applied_event_ids.contains(&event.event_id))
        .collect::<Vec<_>>();
    let root_event = applied_events
        .iter()
        .find(|event| matches!(event.event.body, EventBody::WorkspaceCreated { .. }))
        .map(|event| (*event).clone())
        .ok_or(AuthorizationError::MissingWorkspaceRoot)?;

    let mut roles = HashMap::<DeviceId, WorkspaceRole>::new();
    let mut channels = HashMap::<ChannelId, TrustSnapshotChannel>::new();
    let mut messages = HashMap::<MessageId, (ChannelId, DeviceId)>::new();
    let mut event_channels = HashMap::<EventId, ChannelId>::new();
    let mut person_device_links = HashMap::<DeviceId, PersonId>::new();

    for event in applied_events {
        match &event.event.body {
            EventBody::WorkspaceCreated { .. } => {}
            EventBody::WorkspaceAccessPolicyUpdated { .. } => {}
            EventBody::DeviceProfileUpdated { .. } => {}
            EventBody::PersonProfileUpdated { .. } => {}
            EventBody::DeviceKeyPackagePublished { .. } => {}
            EventBody::PeerEndpointPublished { .. } => {}
            EventBody::WorkspaceInviteRecorded { .. } => {}
            EventBody::WorkspaceInviteCapabilityCreated { .. } => {}
            EventBody::WorkspaceInviteClaimed { .. } => {}
            EventBody::WorkspaceInviteResolved { .. } => {}
            EventBody::WorkspaceJoinRequestRecorded { .. } => {}
            EventBody::WorkspaceJoinRequestResolved { .. } => {}
            EventBody::OpenMlsWorkspaceGroupMemberAdded { .. } => {}
            EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. } => {}
            EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {}
            EventBody::OpenMlsChannelGroupMemberAdded { channel_id, .. } => {
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::OpenMlsChannelGroupMemberRemoved { channel_id, .. } => {
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ContentKeyEpochPublished { scope, .. } => {
                if let ContentKeyScope::Channel { channel_id } = scope {
                    event_channels.insert(event.event_id.clone(), channel_id.clone());
                }
            }
            EventBody::MemberInvited {
                invitee_device_id,
                role,
            } => {
                roles.insert(invitee_device_id.clone(), *role);
            }
            EventBody::MemberRoleUpdated {
                member_device_id,
                role,
            } => {
                roles.insert(member_device_id.clone(), *role);
            }
            EventBody::MemberRemoved { removed_device_id } => {
                roles.remove(removed_device_id);
                person_device_links.remove(removed_device_id);
                for channel in channels.values_mut() {
                    channel
                        .member_device_ids
                        .retain(|device_id| device_id != removed_device_id);
                }
            }
            EventBody::ChannelCreated {
                channel_id,
                is_private,
                ..
            } => {
                let mut member_device_ids = Vec::new();
                if *is_private {
                    member_device_ids.push(event.event.author_device_id.clone());
                }
                channels.insert(
                    channel_id.clone(),
                    TrustSnapshotChannel {
                        channel_id: channel_id.clone(),
                        is_private: *is_private,
                        creator_device_id: event.event.author_device_id.clone(),
                        member_device_ids,
                    },
                );
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::DirectMessageChannelCreated {
                channel_id,
                participant_device_ids,
                ..
            } => {
                let mut member_device_ids = participant_device_ids.clone();
                if !member_device_ids.contains(&event.event.author_device_id) {
                    member_device_ids.push(event.event.author_device_id.clone());
                }
                member_device_ids.sort_by(|left, right| left.0.cmp(&right.0));
                member_device_ids.dedup();
                channels.insert(
                    channel_id.clone(),
                    TrustSnapshotChannel {
                        channel_id: channel_id.clone(),
                        is_private: true,
                        creator_device_id: event.event.author_device_id.clone(),
                        member_device_ids,
                    },
                );
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ChannelDetailsUpdated { channel_id, .. } => {
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ChannelMemberAdded {
                channel_id,
                member_device_id,
            } => {
                if let Some(channel) = channels.get_mut(channel_id)
                    && !channel.member_device_ids.contains(member_device_id)
                {
                    channel.member_device_ids.push(member_device_id.clone());
                }
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::ChannelMemberRemoved {
                channel_id,
                member_device_id,
            } => {
                if let Some(channel) = channels.get_mut(channel_id) {
                    channel
                        .member_device_ids
                        .retain(|device_id| device_id != member_device_id);
                }
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
            EventBody::PersonDeviceLinked {
                person_id,
                device_id,
            } => {
                person_device_links.insert(device_id.clone(), person_id.clone());
            }
            EventBody::MessageCreated { message_id, .. }
            | EventBody::MessageCreatedEncrypted { message_id, .. }
            | EventBody::MessageReplyCreated { message_id, .. }
            | EventBody::MessageReplyCreatedEncrypted { message_id, .. } => {
                if let Some(channel_id) = event.event.channel_id.as_ref() {
                    messages.insert(
                        message_id.clone(),
                        (channel_id.clone(), event.event.author_device_id.clone()),
                    );
                    event_channels.insert(event.event_id.clone(), channel_id.clone());
                }
            }
            EventBody::MessageEdited { message_id, .. }
            | EventBody::MessageEditedEncrypted { message_id, .. }
            | EventBody::MessageDeleted { message_id }
            | EventBody::ReactionAdded { message_id, .. }
            | EventBody::ReactionRemoved { message_id, .. } => {
                if let Some((channel_id, _)) = messages.get(message_id) {
                    event_channels.insert(event.event_id.clone(), channel_id.clone());
                }
            }
            EventBody::ReadMarkerUpdated { channel_id, .. } => {
                event_channels.insert(event.event_id.clone(), channel_id.clone());
            }
        }
    }

    let root_author_device_id = root_event.event.author_device_id.clone();
    roles.remove(&root_author_device_id);
    let mut roles = roles
        .into_iter()
        .map(|(device_id, role)| TrustSnapshotRole { device_id, role })
        .collect::<Vec<_>>();
    roles.sort_by(|left, right| left.device_id.0.cmp(&right.device_id.0));

    let mut channels = channels.into_values().collect::<Vec<_>>();
    for channel in &mut channels {
        channel
            .member_device_ids
            .sort_by(|left, right| left.0.cmp(&right.0));
        channel.member_device_ids.dedup();
    }
    channels.sort_by(|left, right| left.channel_id.0.cmp(&right.channel_id.0));

    let mut messages = messages
        .into_iter()
        .map(
            |(message_id, (channel_id, author_device_id))| TrustSnapshotMessage {
                message_id,
                channel_id,
                author_device_id: Some(author_device_id),
            },
        )
        .collect::<Vec<_>>();
    messages.sort_by(|left, right| left.message_id.0.cmp(&right.message_id.0));

    let mut event_channels = event_channels
        .into_iter()
        .map(|(event_id, channel_id)| TrustSnapshotEventChannel {
            event_id,
            channel_id,
        })
        .collect::<Vec<_>>();
    event_channels.sort_by(|left, right| left.event_id.0.cmp(&right.event_id.0));

    let mut person_device_links = person_device_links
        .into_iter()
        .map(|(device_id, person_id)| TrustSnapshotPersonDeviceLink {
            person_id,
            device_id,
        })
        .collect::<Vec<_>>();
    person_device_links.sort_by(|left, right| left.device_id.0.cmp(&right.device_id.0));

    Ok((
        TrustSnapshot {
            schema_version: 1,
            workspace_id,
            root_event_id: root_event.event_id.clone(),
            root_author_device_id,
            roles,
            channels,
            messages,
            event_channels,
            person_device_links,
        },
        root_event.clone(),
    ))
}

pub fn trust_snapshot_for_event_from_events(
    workspace_id: WorkspaceId,
    events: &[SignedEvent],
    event: &SignedEvent,
) -> Result<(TrustSnapshot, SignedEvent), CoreError> {
    trust_snapshot_for_events_from_events(workspace_id, events, std::slice::from_ref(event))
}

pub fn trust_snapshot_for_events_from_events(
    workspace_id: WorkspaceId,
    events: &[SignedEvent],
    target_events: &[SignedEvent],
) -> Result<(TrustSnapshot, SignedEvent), CoreError> {
    let (snapshot, root_event) = trust_snapshot_from_events(workspace_id, events)?;
    Ok((
        trust_snapshot_for_events(snapshot, target_events),
        root_event,
    ))
}

pub(crate) fn trust_snapshot_for_events(
    mut snapshot: TrustSnapshot,
    target_events: &[SignedEvent],
) -> TrustSnapshot {
    let mut needed_devices = HashSet::<DeviceId>::new();
    let mut needed_channels = HashSet::<ChannelId>::new();
    let mut needed_messages = HashSet::<MessageId>::new();
    let mut needed_event_channels = HashSet::<EventId>::new();

    needed_devices.insert(snapshot.root_author_device_id.clone());

    for event in target_events {
        collect_trust_snapshot_dependencies(
            event,
            &mut needed_devices,
            &mut needed_channels,
            &mut needed_messages,
            &mut needed_event_channels,
        );
    }

    for message in &snapshot.messages {
        if needed_messages.contains(&message.message_id) {
            needed_channels.insert(message.channel_id.clone());
            if let Some(author_device_id) = &message.author_device_id {
                needed_devices.insert(author_device_id.clone());
            }
        }
    }
    for event_channel in &snapshot.event_channels {
        if needed_event_channels.contains(&event_channel.event_id) {
            needed_channels.insert(event_channel.channel_id.clone());
        }
    }

    snapshot
        .roles
        .retain(|role| needed_devices.contains(&role.device_id));
    snapshot
        .channels
        .retain(|channel| needed_channels.contains(&channel.channel_id));
    for channel in &mut snapshot.channels {
        channel
            .member_device_ids
            .retain(|device_id| needed_devices.contains(device_id));
    }
    snapshot
        .messages
        .retain(|message| needed_messages.contains(&message.message_id));
    snapshot
        .event_channels
        .retain(|event_channel| needed_event_channels.contains(&event_channel.event_id));
    snapshot
        .person_device_links
        .retain(|link| needed_devices.contains(&link.device_id));

    snapshot
}

pub(crate) fn collect_trust_snapshot_dependencies(
    event: &SignedEvent,
    needed_devices: &mut HashSet<DeviceId>,
    needed_channels: &mut HashSet<ChannelId>,
    needed_messages: &mut HashSet<MessageId>,
    needed_event_channels: &mut HashSet<EventId>,
) {
    needed_devices.insert(event.event.author_device_id.clone());
    if let Some(channel_id) = event.event.channel_id.as_ref() {
        needed_channels.insert(channel_id.clone());
    }

    match &event.event.body {
        EventBody::WorkspaceCreated { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PersonProfileUpdated { .. }
        | EventBody::DeviceKeyPackagePublished { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteResolved { .. }
        | EventBody::WorkspaceJoinRequestResolved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {}
        EventBody::WorkspaceInviteRecorded {
            invitee_device_id, ..
        } => {
            needed_devices.insert(invitee_device_id.clone());
        }
        EventBody::WorkspaceInviteClaimed {
            invitee_device_id, ..
        } => {
            needed_devices.insert(invitee_device_id.clone());
        }
        EventBody::WorkspaceJoinRequestRecorded {
            requester_device_id,
            ..
        } => {
            needed_devices.insert(requester_device_id.clone());
        }
        EventBody::MemberInvited { .. } => {}
        EventBody::MemberRoleUpdated {
            member_device_id, ..
        } => {
            needed_devices.insert(member_device_id.clone());
        }
        EventBody::MemberRemoved { removed_device_id } => {
            needed_devices.insert(removed_device_id.clone());
        }
        EventBody::PersonDeviceLinked { device_id, .. } => {
            needed_devices.insert(device_id.clone());
        }
        EventBody::ChannelCreated { .. } => {}
        EventBody::DirectMessageChannelCreated {
            channel_id,
            participant_device_ids,
            ..
        } => {
            needed_channels.insert(channel_id.clone());
            for participant_device_id in participant_device_ids {
                needed_devices.insert(participant_device_id.clone());
            }
        }
        EventBody::ChannelDetailsUpdated { channel_id, .. } => {
            needed_channels.insert(channel_id.clone());
        }
        EventBody::ChannelMemberAdded {
            channel_id,
            member_device_id,
        }
        | EventBody::ChannelMemberRemoved {
            channel_id,
            member_device_id,
        } => {
            needed_channels.insert(channel_id.clone());
            needed_devices.insert(member_device_id.clone());
        }
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id, ..
        } => {
            needed_devices.insert(invitee_device_id.clone());
        }
        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            removed_device_id, ..
        } => {
            needed_devices.insert(removed_device_id.clone());
        }
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id,
            invitee_device_id,
            ..
        } => {
            needed_channels.insert(channel_id.clone());
            needed_devices.insert(invitee_device_id.clone());
        }
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id,
            removed_device_id,
            ..
        } => {
            needed_channels.insert(channel_id.clone());
            needed_devices.insert(removed_device_id.clone());
        }
        EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
            needed_channels.insert(channel_id.clone());
        }
        EventBody::ContentKeyEpochPublished { scope, .. } => {
            if let ContentKeyScope::Channel { channel_id } = scope {
                needed_channels.insert(channel_id.clone());
            }
        }
        EventBody::MessageCreated { .. } | EventBody::MessageCreatedEncrypted { .. } => {}
        EventBody::MessageReplyCreated {
            reply_to_message_id,
            ..
        }
        | EventBody::MessageReplyCreatedEncrypted {
            reply_to_message_id,
            ..
        } => {
            needed_messages.insert(reply_to_message_id.clone());
        }
        EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. }
        | EventBody::MessageDeleted { message_id }
        | EventBody::ReactionAdded { message_id, .. }
        | EventBody::ReactionRemoved { message_id, .. } => {
            needed_messages.insert(message_id.clone());
        }
        EventBody::ReadMarkerUpdated {
            channel_id,
            event_id,
        } => {
            needed_channels.insert(channel_id.clone());
            needed_event_channels.insert(event_id.clone());
        }
    }
}
