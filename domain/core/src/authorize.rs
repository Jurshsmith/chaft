use std::collections::{HashMap, HashSet};

use chaft_types::{
    ChannelId, ContentKeyScope, DeviceId, EventBody, EventId, MessageId, PersonId, SignedEvent,
    ThresholdGovernanceAction, TrustSnapshot, WorkspaceId,
};

use crate::{
    AuthorizationError, CoreError,
    access_index::WorkspaceAccessIndex,
    bec::{analyze_authorized_channel_conflicts, bec_materialize, canonicalize_candidates},
    state::WorkspaceState,
    validation::validate_signed_event_ids,
};

fn core_to_auth_error(err: CoreError) -> AuthorizationError {
    match err {
        CoreError::Authorization(err) => err,
        CoreError::WrongWorkspace => AuthorizationError::WrongWorkspace,
        CoreError::MissingChannel => AuthorizationError::MissingChannelContext,
        CoreError::MissingParents { .. } => AuthorizationError::MissingWorkspaceRoot,
    }
}

pub fn authorize_event_with_history(
    history: &[SignedEvent],
    event: &SignedEvent,
) -> Result<(), AuthorizationError> {
    validate_signed_event_ids(event)?;
    let mut index = WorkspaceAccessIndex::new(event.event.workspace_id.clone());
    let candidates = canonicalize_candidates(
        history
            .iter()
            .filter(|historical| historical.event.workspace_id == event.event.workspace_id),
    );

    let already_applied = HashSet::new();
    let conflict_analysis =
        analyze_authorized_channel_conflicts(&index, &candidates, &already_applied)
            .map_err(core_to_auth_error)?;

    if let Some(channel_id) = event_declared_channel_id(event)
        && conflict_analysis
            .conflicting_channel_ids
            .contains(channel_id)
    {
        return Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }
    if let Some(channel_id) = event
        .event
        .parents
        .iter()
        .filter_map(|parent_id| conflict_analysis.conflict_origin_by_event.get(parent_id))
        .min_by(|left, right| left.0.cmp(&right.0))
    {
        return Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }

    bec_materialize(
        &mut index,
        &candidates,
        &already_applied,
        &conflict_analysis.is_conflicting_definition,
        |idx, device_id| idx.role_for(device_id),
        |idx, historical| {
            idx.authorize_and_apply(historical)
                .map_err(CoreError::Authorization)
        },
    )
    .map_err(core_to_auth_error)?;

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

pub fn authorize_event_with_trust_snapshot_and_history(
    snapshot: &TrustSnapshot,
    extra_history: &[SignedEvent],
    event: &SignedEvent,
) -> Result<(), AuthorizationError> {
    validate_signed_event_ids(event)?;
    let mut index = WorkspaceAccessIndex::from_trust_snapshot(snapshot)?;
    let candidates = canonicalize_candidates(extra_history.iter().filter(|historical| {
        historical.event.workspace_id == snapshot.workspace_id
            && historical.event_id != event.event_id
    }));
    let already_applied = HashSet::new();
    let conflict_analysis =
        analyze_authorized_channel_conflicts(&index, &candidates, &already_applied)
            .map_err(core_to_auth_error)?;

    if let Some(channel_id) = event_declared_channel_id(event)
        && conflict_analysis
            .conflicting_channel_ids
            .contains(channel_id)
    {
        return Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }
    if let Some(channel_id) = event
        .event
        .parents
        .iter()
        .filter_map(|parent_id| conflict_analysis.conflict_origin_by_event.get(parent_id))
        .min_by(|left, right| left.0.cmp(&right.0))
    {
        return Err(AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }

    bec_materialize(
        &mut index,
        &candidates,
        &already_applied,
        &conflict_analysis.is_conflicting_definition,
        |idx, device_id| idx.role_for(device_id),
        |idx, historical| {
            idx.authorize_and_apply(historical)
                .map_err(CoreError::Authorization)
        },
    )
    .map_err(core_to_auth_error)?;

    index.authorize(event)
}

pub fn trust_snapshot_from_events(
    workspace_id: WorkspaceId,
    events: &[SignedEvent],
) -> Result<(TrustSnapshot, SignedEvent), CoreError> {
    let mut state = WorkspaceState::new(workspace_id);
    let _report = state.apply_batch(events)?;
    let snapshot = state.access_index().to_trust_snapshot()?;
    let root_event = events
        .iter()
        .find(|event| event.event_id == snapshot.root_event_id)
        .cloned()
        .ok_or(AuthorizationError::MissingWorkspaceRoot)?;
    Ok((snapshot, root_event))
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
    let target_id_set = target_events
        .iter()
        .filter(|event| !matches!(event.event.body, EventBody::WorkspaceCreated { .. }))
        .map(|event| event.event_id.clone())
        .collect::<HashSet<_>>();
    let events_by_id = events
        .iter()
        .map(|event| (&event.event_id, event))
        .collect::<HashMap<_, _>>();
    let mut memo = HashMap::<EventId, Vec<EventId>>::new();
    let mut visiting = HashSet::<EventId>::new();
    let mut pre_target_events = Vec::with_capacity(events.len());
    for event in events {
        if target_id_set.contains(&event.event_id) {
            continue;
        }
        let mut adjusted = event.clone();
        if adjusted
            .event
            .parents
            .iter()
            .any(|parent_id| target_id_set.contains(parent_id))
        {
            let mut flattened = Vec::new();
            let mut seen_parents = HashSet::new();
            for parent_id in &event.event.parents {
                for retained in collect_retained_parent_ancestors(
                    parent_id,
                    &target_id_set,
                    &events_by_id,
                    &mut visiting,
                    &mut memo,
                ) {
                    if seen_parents.insert(retained.clone()) {
                        flattened.push(retained);
                    }
                }
            }
            adjusted.event.parents = flattened;
        }
        pre_target_events.push(adjusted);
    }

    let mut state = WorkspaceState::new(workspace_id);
    let _report = state.apply_batch(&pre_target_events)?;
    let snapshot = state.access_index().to_trust_snapshot()?;
    let root_event = events
        .iter()
        .find(|event| event.event_id == snapshot.root_event_id)
        .cloned()
        .ok_or(AuthorizationError::MissingWorkspaceRoot)?;
    let scoped = trust_snapshot_for_events(snapshot, target_events);
    Ok((scoped, root_event))
}

fn collect_retained_parent_ancestors(
    parent_id: &EventId,
    excluded_ids: &HashSet<EventId>,
    events_by_id: &HashMap<&EventId, &SignedEvent>,
    visiting: &mut HashSet<EventId>,
    memo: &mut HashMap<EventId, Vec<EventId>>,
) -> Vec<EventId> {
    if !excluded_ids.contains(parent_id) {
        return vec![parent_id.clone()];
    }
    if let Some(cached) = memo.get(parent_id) {
        return cached.clone();
    }
    if !visiting.insert(parent_id.clone()) {
        return Vec::new();
    }
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    if let Some(parent_event) = events_by_id.get(parent_id) {
        for gp in &parent_event.event.parents {
            for ancestor in
                collect_retained_parent_ancestors(gp, excluded_ids, events_by_id, visiting, memo)
            {
                if seen.insert(ancestor.clone()) {
                    result.push(ancestor);
                }
            }
        }
    }
    visiting.remove(parent_id);
    memo.insert(parent_id.clone(), result.clone());
    result
}

#[derive(Default)]
struct SnapshotDependencyClosure {
    needed_devices: HashSet<DeviceId>,
    needed_channels: HashSet<ChannelId>,
    needed_messages: HashSet<MessageId>,
    needed_event_channels: HashSet<EventId>,
    needed_persons: HashSet<PersonId>,
    needed_invites: HashSet<String>,
    needed_join_requests: HashSet<String>,
}

pub(crate) fn trust_snapshot_for_events(
    mut snapshot: TrustSnapshot,
    target_events: &[SignedEvent],
) -> TrustSnapshot {
    let mut deps = SnapshotDependencyClosure::default();
    deps.needed_devices
        .insert(snapshot.root_author_device_id.clone());
    if let Some(effective_root_owner_device_id) = &snapshot.effective_root_owner_device_id {
        deps.needed_devices
            .insert(effective_root_owner_device_id.clone());
    }

    let mut targets_threshold_governance = false;
    for event in target_events {
        if matches!(
            event.event.body,
            EventBody::ThresholdGovernancePolicyConfigured { .. }
                | EventBody::ThresholdGovernanceProposalCreated { .. }
                | EventBody::ThresholdGovernanceShareSubmitted { .. }
                | EventBody::ThresholdGovernanceFinalized { .. }
        ) {
            targets_threshold_governance = true;
        }
        collect_trust_snapshot_dependencies(event, &mut deps);
    }
    if targets_threshold_governance {
        if let Some(policy) = &snapshot.threshold_governance_policy {
            for guardian in &policy.guardian_device_ids {
                deps.needed_devices.insert(guardian.clone());
            }
        }
        for rec in &snapshot.threshold_recovery_authorizations {
            deps.needed_devices.insert(rec.target_device_id.clone());
        }
    }

    // Close over person_device_links bidirectionally so any existing link
    // sharing either a needed device_id or a needed person_id retains its peer
    // device_id (and role) for PersonAlreadyLinked / PersonDeviceAlreadyLinked checks.
    loop {
        let mut changed = false;
        for link in &snapshot.person_device_links {
            if deps.needed_devices.contains(&link.device_id)
                || deps.needed_persons.contains(&link.person_id)
            {
                if deps.needed_devices.insert(link.device_id.clone()) {
                    changed = true;
                }
                if deps.needed_persons.insert(link.person_id.clone()) {
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    for message in &snapshot.messages {
        if deps.needed_messages.contains(&message.message_id) {
            deps.needed_channels.insert(message.channel_id.clone());
            if let Some(author_device_id) = &message.author_device_id {
                deps.needed_devices.insert(author_device_id.clone());
            }
        }
    }
    for event_channel in &snapshot.event_channels {
        if deps.needed_event_channels.contains(&event_channel.event_id) {
            deps.needed_channels
                .insert(event_channel.channel_id.clone());
        }
    }

    snapshot
        .roles
        .retain(|role| deps.needed_devices.contains(&role.device_id));
    snapshot
        .channels
        .retain(|channel| deps.needed_channels.contains(&channel.channel_id));
    for channel in &mut snapshot.channels {
        channel
            .member_device_ids
            .retain(|device_id| deps.needed_devices.contains(device_id));
    }
    snapshot
        .messages
        .retain(|message| deps.needed_messages.contains(&message.message_id));
    snapshot
        .event_channels
        .retain(|event_channel| deps.needed_event_channels.contains(&event_channel.event_id));
    snapshot.person_device_links.retain(|link| {
        deps.needed_devices.contains(&link.device_id)
            || deps.needed_persons.contains(&link.person_id)
    });
    snapshot
        .invites
        .retain(|invite| deps.needed_invites.contains(&invite.invite_id));
    snapshot
        .join_requests
        .retain(|join_request| deps.needed_join_requests.contains(&join_request.request_id));
    snapshot
        .removed_device_ids
        .retain(|device_id| deps.needed_devices.contains(device_id));

    snapshot
}

fn collect_trust_snapshot_dependencies(event: &SignedEvent, deps: &mut SnapshotDependencyClosure) {
    deps.needed_devices
        .insert(event.event.author_device_id.clone());
    if let Some(channel_id) = event.event.channel_id.as_ref() {
        deps.needed_channels.insert(channel_id.clone());
    }

    match &event.event.body {
        EventBody::WorkspaceCreated { .. }
        | EventBody::WorkspaceDetailsUpdated { .. }
        | EventBody::WorkspaceDeleted { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::DeviceKeyPackagePublished { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => {}
        EventBody::PersonProfileUpdated { person_id, .. } => {
            deps.needed_persons.insert(person_id.clone());
        }
        EventBody::WorkspaceInviteRecorded {
            invite_id,
            invitee_device_id,
            request_id,
            ..
        } => {
            deps.needed_invites.insert(invite_id.clone());
            deps.needed_devices.insert(invitee_device_id.clone());
            if let Some(request_id) = request_id {
                deps.needed_join_requests.insert(request_id.clone());
            }
        }
        EventBody::WorkspaceInviteCapabilityCreated { invite_id, .. }
        | EventBody::WorkspacePeerInviteCreated { invite_id, .. }
        | EventBody::WorkspaceInviteResolved { invite_id, .. } => {
            deps.needed_invites.insert(invite_id.clone());
        }
        EventBody::WorkspaceInviteClaimed {
            invite_id,
            invitee_device_id,
            request_id,
        }
        | EventBody::WorkspacePeerInviteRedeemed {
            invite_id,
            invitee_device_id,
            request_id,
            ..
        } => {
            deps.needed_invites.insert(invite_id.clone());
            deps.needed_devices.insert(invitee_device_id.clone());
            deps.needed_join_requests.insert(request_id.clone());
        }
        EventBody::WorkspaceJoinRequestRecorded {
            request_id,
            requester_device_id,
            ..
        } => {
            deps.needed_join_requests.insert(request_id.clone());
            deps.needed_devices.insert(requester_device_id.clone());
        }
        EventBody::WorkspaceJoinRequestResolved { request_id, .. } => {
            deps.needed_join_requests.insert(request_id.clone());
        }
        EventBody::MemberInvited {
            invitee_device_id, ..
        } => {
            deps.needed_devices.insert(invitee_device_id.clone());
        }
        EventBody::MemberRoleUpdated {
            member_device_id, ..
        } => {
            deps.needed_devices.insert(member_device_id.clone());
        }
        EventBody::MemberRemoved { removed_device_id } => {
            deps.needed_devices.insert(removed_device_id.clone());
        }
        EventBody::PersonDeviceLinked {
            person_id,
            device_id,
        } => {
            deps.needed_persons.insert(person_id.clone());
            deps.needed_devices.insert(device_id.clone());
        }
        EventBody::ChannelCreated { channel_id, .. } => {
            deps.needed_channels.insert(channel_id.clone());
        }
        EventBody::DirectMessageChannelCreated {
            channel_id,
            participant_device_ids,
            ..
        } => {
            deps.needed_channels.insert(channel_id.clone());
            for participant_device_id in participant_device_ids {
                deps.needed_devices.insert(participant_device_id.clone());
            }
        }
        EventBody::ChannelDetailsUpdated { channel_id, .. } => {
            deps.needed_channels.insert(channel_id.clone());
        }
        EventBody::ChannelMemberAdded {
            channel_id,
            member_device_id,
        }
        | EventBody::ChannelMemberRemoved {
            channel_id,
            member_device_id,
        } => {
            deps.needed_channels.insert(channel_id.clone());
            deps.needed_devices.insert(member_device_id.clone());
        }
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id, ..
        } => {
            deps.needed_devices.insert(invitee_device_id.clone());
        }
        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            removed_device_id, ..
        } => {
            deps.needed_devices.insert(removed_device_id.clone());
        }
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id,
            invitee_device_id,
            ..
        } => {
            deps.needed_channels.insert(channel_id.clone());
            deps.needed_devices.insert(invitee_device_id.clone());
        }
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id,
            removed_device_id,
            ..
        } => {
            deps.needed_channels.insert(channel_id.clone());
            deps.needed_devices.insert(removed_device_id.clone());
        }
        EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
            deps.needed_channels.insert(channel_id.clone());
        }
        EventBody::ContentKeyEpochPublished { scope, .. } => {
            if let ContentKeyScope::Channel { channel_id } = scope {
                deps.needed_channels.insert(channel_id.clone());
            }
        }
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. } => {
            deps.needed_messages.insert(message_id.clone());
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
            deps.needed_messages.insert(message_id.clone());
            deps.needed_messages.insert(reply_to_message_id.clone());
        }
        EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. }
        | EventBody::MessageDeleted { message_id }
        | EventBody::ReactionAdded { message_id, .. }
        | EventBody::ReactionRemoved { message_id, .. } => {
            deps.needed_messages.insert(message_id.clone());
        }
        EventBody::ReadMarkerUpdated {
            channel_id,
            event_id,
        } => {
            deps.needed_channels.insert(channel_id.clone());
            deps.needed_event_channels.insert(event_id.clone());
        }
        EventBody::ThresholdGovernancePolicyConfigured {
            guardian_device_ids,
            ..
        } => {
            for guardian_device_id in guardian_device_ids {
                deps.needed_devices.insert(guardian_device_id.clone());
            }
        }
        EventBody::ThresholdGovernanceProposalCreated { action, .. }
        | EventBody::ThresholdGovernanceFinalized { action, .. } => match action {
            ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id,
            } => {
                deps.needed_devices.insert(new_owner_device_id.clone());
            }
            ThresholdGovernanceAction::EmergencyGuardianRecovery {
                target_device_id, ..
            } => {
                deps.needed_devices.insert(target_device_id.clone());
            }
        },
        EventBody::ThresholdGovernanceShareSubmitted {
            guardian_device_id, ..
        } => {
            deps.needed_devices.insert(guardian_device_id.clone());
        }
    }
}
