use std::collections::{HashMap, HashSet};

use chaft_core::{WorkspaceAccessIndex, WorkspaceState};
use chaft_net::NetError;
use chaft_types::{
    ChannelId, DeviceId, EventBody, EventId, SignedEvent, SignedTrustSnapshot, WorkspaceId,
};

use super::validate_replica_event_privacy_policy;

pub(crate) fn authorize_publish_batch_in_memory(
    workspace_id: &WorkspaceId,
    history: &[SignedEvent],
    proof_events: Vec<SignedEvent>,
    trust_snapshots: &[SignedTrustSnapshot],
    publish_events: Vec<SignedEvent>,
    initial_revoked: &HashSet<DeviceId>,
) -> Result<(Vec<SignedEvent>, HashSet<DeviceId>), NetError> {
    if proof_events.is_empty() && publish_events.is_empty() {
        return Ok((Vec::new(), initial_revoked.clone()));
    }

    let mut seen_event_ids = history
        .iter()
        .map(|event| event.event_id.clone())
        .collect::<HashSet<_>>();

    let mut history_state = WorkspaceState::new(workspace_id.clone());
    let history_report = history_state
        .apply_batch(history)
        .map_err(|error| NetError::Protocol(error.to_string()))?;
    let mut history_index = history_state.access_index().clone();
    if history_index.is_workspace_deleted()
        && publish_events
            .iter()
            .all(|event| seen_event_ids.contains(&event.event_id))
    {
        return Ok((Vec::new(), initial_revoked.clone()));
    }
    if proof_events.iter().any(|event| {
        matches!(event.event.body, EventBody::WorkspaceDeleted { .. })
            && !history_report.applied_events.contains(&event.event_id)
    }) {
        return Err(NetError::Protocol(
            "workspace deletion must be published with its history".to_owned(),
        ));
    }
    let publishing_deletion = publish_events
        .iter()
        .any(|event| matches!(event.event.body, EventBody::WorkspaceDeleted { .. }));
    let mut deletion_proof_candidates = Vec::new();
    let history_gap_ids = history_report
        .gaps
        .iter()
        .map(|gap| gap.event_id.clone())
        .collect::<HashSet<_>>();

    let mut channel_creations = HashMap::<ChannelId, EventId>::new();
    let mut conflicting_channels = HashSet::<ChannelId>::new();
    let mut conflict_origin_events = HashSet::<EventId>::new();
    for event in history {
        #[cfg(feature = "formal-trace")]
        if matches!(event.event.body, EventBody::WorkspaceCreated { .. }) {
            crate::formal_trace::record_workspace_root(&workspace_id.0, &event.event_id.0);
        }
        record_channel_creation_conflict(
            event,
            &mut channel_creations,
            &mut conflicting_channels,
            &mut conflict_origin_events,
        );
    }

    let mut sorted_history = history.iter().collect::<Vec<_>>();
    sorted_history.sort_by(|left, right| bec_sort_key(left).cmp(&bec_sort_key(right)));

    let mut snapshot_indices = Vec::with_capacity(trust_snapshots.len());
    for snapshot in trust_snapshots {
        let mut idx = WorkspaceAccessIndex::from_trust_snapshot(&snapshot.snapshot)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        if !sorted_history.is_empty() {
            let mut applied = vec![false; sorted_history.len()];
            loop {
                let mut progressed = false;
                for (slot, candidate) in sorted_history.iter().enumerate() {
                    if applied[slot] {
                        continue;
                    }
                    if idx.authorize_and_apply(candidate).is_ok() {
                        applied[slot] = true;
                        progressed = true;
                    }
                }
                if !progressed {
                    break;
                }
            }
        }
        snapshot_indices.push(idx);
    }

    let mut batch_revoked = initial_revoked.clone();
    let mut pending_proof = proof_events;
    pending_proof.sort_by(|left, right| bec_sort_key(left).cmp(&bec_sort_key(right)));
    let proof_removed_later = crate::trust_pins::max_removal_chronological_keys(&pending_proof);
    let mut root_added_by_proof = false;
    let history_has_root = history
        .iter()
        .any(|event| matches!(event.event.body, EventBody::WorkspaceCreated { .. }));

    loop {
        let mut progressed = false;
        let mut next_pending = Vec::new();
        for event in pending_proof {
            if seen_event_ids.contains(&event.event_id) {
                progressed = true;
                continue;
            }
            let allow_reinvite = history_has_root
                && crate::trust_pins::event_is_reinvite_for_authorized_check(
                    &event,
                    &batch_revoked,
                );
            let allow_pre_removal_proof =
                crate::trust_pins::event_targets_device_before_proof_removal(
                    &event,
                    &batch_revoked,
                    &proof_removed_later,
                );
            if !(allow_reinvite || allow_pre_removal_proof) {
                crate::trust_pins::reject_if_event_uses_revoked_device(&event, &batch_revoked)?;
            }
            if check_channel_conflict(&event, &conflicting_channels, &conflict_origin_events)
                .is_ok()
                && history_index.authorize(&event).is_ok()
            {
                validate_replica_event_privacy_policy(&event)?;
                if matches!(event.event.body, EventBody::WorkspaceCreated { .. }) {
                    root_added_by_proof = true;
                }
                let _ = history_index.authorize_and_apply(&event);
                if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
                    batch_revoked.insert(removed_device_id.clone());
                } else if allow_reinvite
                    && let Some(reinvited) = crate::trust_pins::reinvited_device_id(&event)
                    && !history_index.is_removed_device(reinvited)
                {
                    batch_revoked.remove(reinvited);
                }
                for snap_idx in &mut snapshot_indices {
                    let _ = snap_idx.authorize_and_apply(&event);
                }
                record_channel_creation_conflict(
                    &event,
                    &mut channel_creations,
                    &mut conflicting_channels,
                    &mut conflict_origin_events,
                );
                seen_event_ids.insert(event.event_id.clone());
                if publishing_deletion {
                    deletion_proof_candidates.push(event);
                }
                progressed = true;
            } else {
                next_pending.push(event);
            }
        }
        pending_proof = next_pending;
        if pending_proof.is_empty() {
            break;
        }
        if !progressed {
            let event = &pending_proof[0];
            let err_msg =
                match check_channel_conflict(event, &conflicting_channels, &conflict_origin_events)
                {
                    Err(err) => err.to_string(),
                    Ok(()) => {
                        let snap_err = snapshot_indices
                            .first()
                            .and_then(|snap_idx| snap_idx.authorize(event).err());
                        match (history_has_root, snap_err, history_index.authorize(event)) {
                            (false, Some(err), _) => format!("snapshot: {err}"),
                            (_, _, Err(err)) => err.to_string(),
                            (_, _, Ok(())) => "authorization failed".to_owned(),
                        }
                    }
                };
            return Err(NetError::Protocol(format!(
                "event {} is not authorized by workspace history: {}",
                event.event_id, err_msg
            )));
        }
    }

    if root_added_by_proof && !history_gap_ids.is_empty() {
        let mut applied_gaps = HashSet::new();
        loop {
            let mut progressed = false;
            for candidate in &sorted_history {
                if history_gap_ids.contains(&candidate.event_id)
                    && !applied_gaps.contains(&candidate.event_id)
                    && history_index.authorize_and_apply(candidate).is_ok()
                {
                    applied_gaps.insert(candidate.event_id.clone());
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
    }

    let mut pending_publish = publish_events;
    // Prioritize root, removals, role/policy updates, and governance (classes 0..=2)
    // before general events while preserving topological/input order within class 3+.
    pending_publish.sort_by_key(|event| match event.event.body {
        EventBody::WorkspaceDeleted { .. } => 5,
        ref body => bec_priority_class(body).min(3),
    });
    let publish_removed_later = crate::trust_pins::max_removal_chronological_keys(&pending_publish);
    let mut authorized_to_store = Vec::with_capacity(pending_publish.len());

    loop {
        let mut progressed = false;
        let mut next_pending = Vec::new();
        for event in pending_publish {
            if seen_event_ids.contains(&event.event_id) {
                progressed = true;
                continue;
            }
            let allow_reinvite = history_has_root
                && crate::trust_pins::event_is_reinvite_for_authorized_check(
                    &event,
                    &batch_revoked,
                );
            let allow_pre_removal_invite = !history_has_root
                && crate::trust_pins::reinvited_device_id(&event).is_some_and(|target| {
                    !initial_revoked.contains(target)
                        && crate::trust_pins::event_targets_device_before_proof_removal(
                            &event,
                            &batch_revoked,
                            &publish_removed_later,
                        )
                });
            if !(allow_reinvite || allow_pre_removal_invite) {
                crate::trust_pins::reject_if_event_uses_revoked_device(&event, &batch_revoked)?;
            }
            let authorized =
                check_channel_conflict(&event, &conflicting_channels, &conflict_origin_events)
                    .is_ok()
                    && (history_index.authorize(&event).is_ok()
                        || (!history_index.is_workspace_deleted()
                            && snapshot_indices
                                .iter()
                                .any(|snap_idx| snap_idx.authorize(&event).is_ok())));

            if authorized {
                validate_replica_event_privacy_policy(&event)?;
                if matches!(event.event.body, EventBody::WorkspaceDeleted { .. }) {
                    let deletion_proofs = workspace_deletion_proofs(
                        workspace_id,
                        history,
                        &history_report.applied_events,
                        &deletion_proof_candidates,
                        &authorized_to_store,
                        &event,
                    )?;
                    authorized_to_store.extend(deletion_proofs);
                }
                #[cfg(feature = "formal-trace")]
                if matches!(event.event.body, EventBody::WorkspaceCreated { .. }) {
                    crate::formal_trace::record_workspace_root(&workspace_id.0, &event.event_id.0);
                }
                let _ = history_index.authorize_and_apply(&event);
                if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
                    #[cfg(feature = "formal-trace")]
                    crate::formal_trace::emit(&serde_json::json!({
                        "action": "OwnerRevokesMemberM",
                        "revoked": "MemberM",
                    }));
                    batch_revoked.insert(removed_device_id.clone());
                } else if allow_reinvite
                    && let Some(reinvited) = crate::trust_pins::reinvited_device_id(&event)
                    && !history_index.is_removed_device(reinvited)
                {
                    batch_revoked.remove(reinvited);
                }
                for snap_idx in &mut snapshot_indices {
                    let _ = snap_idx.authorize_and_apply(&event);
                }
                record_channel_creation_conflict(
                    &event,
                    &mut channel_creations,
                    &mut conflicting_channels,
                    &mut conflict_origin_events,
                );
                seen_event_ids.insert(event.event_id.clone());
                authorized_to_store.push(event);
                progressed = true;
            } else {
                next_pending.push(event);
            }
        }
        pending_publish = next_pending;
        if pending_publish.is_empty() {
            break;
        }
        if !progressed {
            let event = &pending_publish[0];
            let err_msg =
                match check_channel_conflict(event, &conflicting_channels, &conflict_origin_events)
                {
                    Err(err) => err.to_string(),
                    Ok(()) => {
                        let snap_err = snapshot_indices
                            .first()
                            .and_then(|snap_idx| snap_idx.authorize(event).err());
                        match (history_has_root, snap_err, history_index.authorize(event)) {
                            (false, Some(err), _) => format!("snapshot: {err}"),
                            (_, _, Err(err)) => err.to_string(),
                            (_, _, Ok(())) => "authorization failed".to_owned(),
                        }
                    }
                };
            return Err(NetError::Protocol(format!(
                "event {} is not authorized by workspace history: {}",
                event.event_id, err_msg
            )));
        }
    }

    Ok((authorized_to_store, batch_revoked))
}

fn workspace_deletion_proofs(
    workspace_id: &WorkspaceId,
    history: &[SignedEvent],
    applied_event_ids: &[EventId],
    ephemeral_proofs: &[SignedEvent],
    staged_publish: &[SignedEvent],
    deletion: &SignedEvent,
) -> Result<Vec<SignedEvent>, NetError> {
    let durable_ids = applied_event_ids.iter().collect::<HashSet<_>>();
    let candidates = ephemeral_proofs
        .iter()
        .chain(staged_publish)
        .map(|event| (&event.event_id, event))
        .collect::<HashMap<_, _>>();
    let mut required_ids = HashSet::new();
    let mut parents = deletion.event.parents.iter().collect::<Vec<_>>();
    while let Some(parent_id) = parents.pop() {
        if !durable_ids.contains(parent_id) && required_ids.insert(parent_id) {
            let parent = candidates.get(parent_id).ok_or_else(|| {
                NetError::Protocol(
                    "workspace deletion requires complete rooted event history".to_owned(),
                )
            })?;
            parents.extend(&parent.event.parents);
        }
    }
    let proofs_to_store = ephemeral_proofs
        .iter()
        .filter(|proof| required_ids.contains(&proof.event_id))
        .cloned()
        .collect::<Vec<_>>();

    let candidate_history = history
        .iter()
        .chain(&proofs_to_store)
        .chain(staged_publish)
        .chain(std::iter::once(deletion))
        .cloned()
        .collect::<Vec<_>>();
    let mut state = WorkspaceState::new(workspace_id.clone());
    let report = state
        .apply_batch(&candidate_history)
        .map_err(|error| NetError::Protocol(error.to_string()))?;
    let applied = report.applied_events.iter().collect::<HashSet<_>>();
    if state.deleted_event_id.as_ref() != Some(&deletion.event_id)
        || staged_publish
            .iter()
            .any(|event| !applied.contains(&event.event_id))
    {
        return Err(NetError::Protocol(
            "workspace deletion and its batch must be authorized by complete rooted history"
                .to_owned(),
        ));
    }
    Ok(proofs_to_store)
}

fn bec_priority_class(body: &EventBody) -> u8 {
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
        EventBody::WorkspaceDeleted { .. } => 5,
        _ => 4,
    }
}

pub(crate) fn bec_sort_key(event: &SignedEvent) -> (u8, i64, u32, &EventId) {
    (
        bec_priority_class(&event.event.body),
        event.event.timestamp.physical_ms,
        event.event.timestamp.logical,
        &event.event_id,
    )
}

fn event_declared_channel_id(event: &SignedEvent) -> Option<&ChannelId> {
    let body_channel = match &event.event.body {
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
            scope: chaft_types::ContentKeyScope::Channel { channel_id },
            ..
        } => Some(channel_id),
        _ => None,
    };
    body_channel.or(event.event.channel_id.as_ref())
}

fn record_channel_creation_conflict(
    event: &SignedEvent,
    channel_creations: &mut HashMap<ChannelId, EventId>,
    conflicting_channels: &mut HashSet<ChannelId>,
    conflict_origin_events: &mut HashSet<EventId>,
) {
    if let EventBody::ChannelCreated { channel_id, .. }
    | EventBody::DirectMessageChannelCreated { channel_id, .. } = &event.event.body
    {
        if let Some(existing_event_id) = channel_creations.get(channel_id) {
            if existing_event_id != &event.event_id {
                conflicting_channels.insert(channel_id.clone());
                conflict_origin_events.insert(existing_event_id.clone());
                conflict_origin_events.insert(event.event_id.clone());
            }
        } else {
            channel_creations.insert(channel_id.clone(), event.event_id.clone());
        }
    } else if event
        .event
        .parents
        .iter()
        .any(|parent| conflict_origin_events.contains(parent))
    {
        conflict_origin_events.insert(event.event_id.clone());
    }
}

fn check_channel_conflict(
    event: &SignedEvent,
    conflicting_channels: &HashSet<ChannelId>,
    conflict_origin_events: &HashSet<EventId>,
) -> Result<(), chaft_core::AuthorizationError> {
    if let Some(channel_id) = event_declared_channel_id(event)
        && conflicting_channels.contains(channel_id)
    {
        return Err(chaft_core::AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }
    if event
        .event
        .parents
        .iter()
        .any(|parent_id| conflict_origin_events.contains(parent_id))
    {
        return Err(chaft_core::AuthorizationError::ChannelAlreadyCreated {
            channel_id: event_declared_channel_id(event)
                .cloned()
                .unwrap_or_else(|| ChannelId("conflicting_channel".to_owned())),
        });
    }
    Ok(())
}
