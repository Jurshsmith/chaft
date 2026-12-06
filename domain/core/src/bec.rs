use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet, VecDeque},
};

use chaft_types::{ChannelId, DeviceId, EventBody, EventId, SignedEvent, WorkspaceRole};

use crate::{
    AuthorizationError, CoreError, access_index::WorkspaceAccessIndex,
    validation::is_fatal_batch_authorization_error,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BecKey {
    pub action_priority_class: u8,
    pub actor_privilege_rank: u8,
    pub physical_ms: i64,
    pub logical: u32,
    pub event_id: EventId,
}

pub(crate) fn action_priority_class(body: &EventBody) -> u8 {
    match body {
        EventBody::WorkspaceCreated { .. } => 0,
        EventBody::MemberRemoved { .. } => 1,
        EventBody::MemberRoleUpdated { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::WorkspaceInviteResolved { .. }
        | EventBody::WorkspaceJoinRequestResolved { .. }
        | EventBody::ChannelMemberRemoved { .. }
        | EventBody::ThresholdGovernancePolicyConfigured { .. }
        | EventBody::ThresholdGovernanceProposalCreated { .. }
        | EventBody::ThresholdGovernanceShareSubmitted { .. }
        | EventBody::ThresholdGovernanceFinalized { .. } => 2,
        EventBody::MemberInvited { .. }
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
        | EventBody::WorkspacePeerInviteCreated { .. }
        | EventBody::WorkspacePeerInviteRedeemed { .. }
        | EventBody::WorkspaceJoinRequestRecorded { .. }
        | EventBody::ChannelCreated { .. }
        | EventBody::DirectMessageChannelCreated { .. }
        | EventBody::ChannelMemberAdded { .. }
        | EventBody::PersonDeviceLinked { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
        | EventBody::OpenMlsChannelGroupMemberAdded { .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
        | EventBody::ContentKeyEpochPublished { .. } => 3,
        EventBody::MessageCreated { .. }
        | EventBody::MessageReplyCreated { .. }
        | EventBody::MessageCreatedEncrypted { .. }
        | EventBody::MessageReplyCreatedEncrypted { .. }
        | EventBody::MessageEdited { .. }
        | EventBody::MessageEditedEncrypted { .. }
        | EventBody::MessageDeleted { .. }
        | EventBody::ReactionAdded { .. }
        | EventBody::ReactionRemoved { .. }
        | EventBody::ReadMarkerUpdated { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PersonProfileUpdated { .. }
        | EventBody::DeviceKeyPackagePublished { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::WorkspaceDetailsUpdated { .. }
        | EventBody::ChannelDetailsUpdated { .. } => 4,
        EventBody::WorkspaceDeleted { .. } => 5,
    }
}

pub(crate) fn actor_privilege_rank(role: Option<WorkspaceRole>) -> u8 {
    match role {
        Some(WorkspaceRole::Owner) => 0,
        Some(WorkspaceRole::Admin) => 1,
        Some(WorkspaceRole::Member) => 2,
        Some(WorkspaceRole::Guest) => 3,
        None => 4,
    }
}

pub(crate) fn bec_key(event: &SignedEvent, author_role: Option<WorkspaceRole>) -> BecKey {
    BecKey {
        action_priority_class: action_priority_class(&event.event.body),
        actor_privilege_rank: actor_privilege_rank(author_role),
        physical_ms: event.event.timestamp.physical_ms,
        logical: event.event.timestamp.logical,
        event_id: event.event_id.clone(),
    }
}

pub(crate) fn canonicalize_candidates<'a>(
    events: impl IntoIterator<Item = &'a SignedEvent>,
) -> Vec<&'a SignedEvent> {
    let mut sorted = events.into_iter().collect::<Vec<_>>();
    sorted.sort_by(|left, right| left.event_id.cmp(&right.event_id));
    sorted.dedup_by(|left, right| left.event_id == right.event_id);
    sorted
}

pub(crate) struct ChannelConflictAnalysis {
    pub conflicting_channel_ids: HashSet<ChannelId>,
    pub conflict_origin_by_event: HashMap<EventId, ChannelId>,
    pub is_conflicting_definition: Vec<bool>,
}

pub(crate) fn analyze_authorized_channel_conflicts(
    base_index: &WorkspaceAccessIndex,
    candidates: &[&SignedEvent],
    already_applied: &HashSet<EventId>,
) -> Result<ChannelConflictAnalysis, CoreError> {
    let mut sim_index = base_index.clone();
    let mut authorized_creations = HashMap::<ChannelId, HashSet<EventId>>::new();
    let skip_none = vec![false; candidates.len()];

    bec_materialize(
        &mut sim_index,
        candidates,
        already_applied,
        &skip_none,
        |idx, device_id| idx.role_for(device_id),
        |idx, event| match idx.authorize_and_apply(event) {
            Ok(()) => {
                if let EventBody::ChannelCreated { channel_id, .. }
                | EventBody::DirectMessageChannelCreated { channel_id, .. } = &event.event.body
                {
                    authorized_creations
                        .entry(channel_id.clone())
                        .or_default()
                        .insert(event.event_id.clone());
                }
                Ok(())
            }
            Err(AuthorizationError::ChannelAlreadyCreated { channel_id }) => {
                if matches!(
                    event.event.body,
                    EventBody::ChannelCreated { .. }
                        | EventBody::DirectMessageChannelCreated { .. }
                ) {
                    authorized_creations
                        .entry(channel_id.clone())
                        .or_default()
                        .insert(event.event_id.clone());
                }
                Err(CoreError::Authorization(
                    AuthorizationError::ChannelAlreadyCreated { channel_id },
                ))
            }
            Err(err) => Err(CoreError::Authorization(err)),
        },
    )?;

    let conflicting_channel_ids = authorized_creations
        .into_iter()
        .filter(|(_, event_ids)| event_ids.len() > 1)
        .map(|(channel_id, _)| channel_id)
        .collect::<HashSet<_>>();

    Ok(analyze_channel_conflicts_for_set(
        candidates,
        conflicting_channel_ids,
    ))
}

fn analyze_channel_conflicts_for_set(
    candidates: &[&SignedEvent],
    conflicting_channel_ids: HashSet<ChannelId>,
) -> ChannelConflictAnalysis {
    let is_conflicting_definition = candidates
        .iter()
        .map(|event| match &event.event.body {
            EventBody::ChannelCreated { channel_id, .. }
            | EventBody::DirectMessageChannelCreated { channel_id, .. } => {
                conflicting_channel_ids.contains(channel_id)
            }
            _ => false,
        })
        .collect::<Vec<_>>();

    let mut children_by_parent = HashMap::<EventId, Vec<EventId>>::new();
    let mut conflict_origin_by_event = HashMap::<EventId, ChannelId>::new();
    for event in candidates {
        for parent_id in &event.event.parents {
            children_by_parent
                .entry(parent_id.clone())
                .or_default()
                .push(event.event_id.clone());
        }
        let channel_id = match &event.event.body {
            EventBody::ChannelCreated { channel_id, .. }
            | EventBody::DirectMessageChannelCreated { channel_id, .. }
                if conflicting_channel_ids.contains(channel_id) =>
            {
                channel_id
            }
            _ => continue,
        };
        conflict_origin_by_event
            .entry(event.event_id.clone())
            .and_modify(|existing| {
                if channel_id.0 < existing.0 {
                    *existing = channel_id.clone();
                }
            })
            .or_insert_with(|| channel_id.clone());
    }

    let mut queue = conflict_origin_by_event
        .keys()
        .cloned()
        .collect::<VecDeque<_>>();
    while let Some(parent_id) = queue.pop_front() {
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
                queue.push_back(child_id.clone());
            }
        }
    }

    ChannelConflictAnalysis {
        conflicting_channel_ids,
        conflict_origin_by_event,
        is_conflicting_definition,
    }
}

pub(crate) struct BecMaterializationOutput {
    pub applied_events: Vec<EventId>,
    pub pending: Vec<bool>,
}

pub(crate) fn bec_materialize<S>(
    state: &mut S,
    candidates: &[&SignedEvent],
    already_applied: &HashSet<EventId>,
    skip_definition_conflicts: &[bool],
    role_lookup: impl Fn(&S, &DeviceId) -> Option<WorkspaceRole>,
    mut try_apply: impl FnMut(&mut S, &SignedEvent) -> Result<(), CoreError>,
) -> Result<BecMaterializationOutput, CoreError> {
    let candidate_event_ids = candidates
        .iter()
        .map(|event| &event.event_id)
        .collect::<HashSet<_>>();

    let mut pending = vec![true; candidates.len()];
    let mut missing_parent_counts = vec![0_usize; candidates.len()];
    let mut waiting_by_parent = HashMap::<&EventId, Vec<usize>>::new();
    let mut ready_by_author = HashMap::<&DeviceId, Vec<usize>>::new();
    let mut ready_heap = BinaryHeap::<Reverse<(BecKey, usize)>>::new();
    let mut unique_parent_ids = HashSet::<&EventId>::new();

    for (cand_idx, event) in candidates.iter().enumerate() {
        if already_applied.contains(&event.event_id) {
            pending[cand_idx] = false;
            continue;
        }
        unique_parent_ids.clear();
        for parent_id in &event.event.parents {
            if !unique_parent_ids.insert(parent_id) || already_applied.contains(parent_id) {
                continue;
            }
            missing_parent_counts[cand_idx] += 1;
            if candidate_event_ids.contains(parent_id) {
                waiting_by_parent
                    .entry(parent_id)
                    .or_default()
                    .push(cand_idx);
            }
        }
        if missing_parent_counts[cand_idx] == 0 && !skip_definition_conflicts[cand_idx] {
            let role = role_lookup(state, &event.event.author_device_id);
            ready_by_author
                .entry(&event.event.author_device_id)
                .or_default()
                .push(cand_idx);
            ready_heap.push(Reverse((bec_key(event, role), cand_idx)));
        }
    }

    let mut applied_events = Vec::with_capacity(candidates.len());
    let mut authorization_deferred = Vec::<usize>::new();

    while let Some(Reverse((pushed_key, cand_idx))) = ready_heap.pop() {
        if !pending[cand_idx] {
            continue;
        }
        let event = candidates[cand_idx];
        let current_role = role_lookup(state, &event.event.author_device_id);
        let current_key = bec_key(event, current_role);
        if current_key != pushed_key {
            ready_heap.push(Reverse((current_key, cand_idx)));
            continue;
        }

        match try_apply(state, event) {
            Ok(()) => {
                pending[cand_idx] = false;
                applied_events.push(event.event_id.clone());

                let role_updated_device = match &event.event.body {
                    EventBody::WorkspaceCreated { .. } => Some(&event.event.author_device_id),
                    EventBody::MemberInvited {
                        invitee_device_id, ..
                    } => Some(invitee_device_id),
                    EventBody::MemberRoleUpdated {
                        member_device_id, ..
                    } => Some(member_device_id),
                    EventBody::ThresholdGovernanceFinalized {
                        action:
                            chaft_types::ThresholdGovernanceAction::TransferRootOwnership {
                                new_owner_device_id,
                            },
                        ..
                    } => Some(new_owner_device_id),
                    _ => None,
                };
                if let Some(updated_device) = role_updated_device
                    && let Some(author_candidates) = ready_by_author.get(updated_device)
                {
                    let updated_role = role_lookup(state, updated_device);
                    for &idx in author_candidates {
                        if pending[idx] {
                            ready_heap.push(Reverse((bec_key(candidates[idx], updated_role), idx)));
                        }
                    }
                }

                if let Some(waiting_children) = waiting_by_parent.remove(&event.event_id) {
                    for child_idx in waiting_children {
                        missing_parent_counts[child_idx] -= 1;
                        if missing_parent_counts[child_idx] == 0
                            && !skip_definition_conflicts[child_idx]
                        {
                            let child_event = candidates[child_idx];
                            let child_role =
                                role_lookup(state, &child_event.event.author_device_id);
                            ready_by_author
                                .entry(&child_event.event.author_device_id)
                                .or_default()
                                .push(child_idx);
                            ready_heap.push(Reverse((bec_key(child_event, child_role), child_idx)));
                        }
                    }
                }

                for deferred_idx in authorization_deferred.drain(..) {
                    if pending[deferred_idx] {
                        let deferred_event = candidates[deferred_idx];
                        let deferred_role =
                            role_lookup(state, &deferred_event.event.author_device_id);
                        ready_heap.push(Reverse((
                            bec_key(deferred_event, deferred_role),
                            deferred_idx,
                        )));
                    }
                }
            }
            Err(CoreError::Authorization(auth_err))
                if is_fatal_batch_authorization_error(&auth_err) =>
            {
                return Err(CoreError::Authorization(auth_err));
            }
            Err(CoreError::Authorization(
                crate::AuthorizationError::ThresholdGovernanceInvalidAggregateSignature { .. }
                | crate::AuthorizationError::ThresholdGovernanceInvalidCryptographicMaterial {
                    ..
                },
            )) => {}
            Err(CoreError::Authorization(_)) => {
                authorization_deferred.push(cand_idx);
            }
            Err(err) => return Err(err),
        }
    }

    Ok(BecMaterializationOutput {
        applied_events,
        pending,
    })
}
