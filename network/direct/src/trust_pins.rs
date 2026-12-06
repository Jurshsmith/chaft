use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::validation::bec_sort_key;
use chaft_core::WorkspaceState;
use chaft_net::NetError;
use chaft_store::EventStore;
use chaft_types::{DeviceId, EventBody, EventId, SignedEvent, SignedTrustSnapshot, WorkspaceId};
use serde_json::{Value, json};

pub(crate) const TRUST_PIN_NAMESPACE: &str = "direct_trust_pins_v1";
pub(crate) const TRUST_PIN_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorkspaceTrustPin {
    pub(crate) root: Option<(EventId, DeviceId)>,
    pub(crate) revoked_device_ids: HashSet<DeviceId>,
    pub(crate) max_snapshot_sequence_by_author: BTreeMap<String, u64>,
    pub(crate) max_threshold_governance_epoch: u64,
}

#[derive(Debug, Default)]
pub(crate) struct WorkspaceTrustPinStore {
    workspaces: HashMap<WorkspaceId, WorkspaceTrustPin>,
    pub(crate) workspace_serving: crate::workspace_serving::WorkspaceServingCache,
}

impl WorkspaceTrustPinStore {
    pub(crate) fn get(&self, workspace_id: &WorkspaceId) -> Option<&WorkspaceTrustPin> {
        self.workspaces.get(workspace_id)
    }

    pub(crate) fn upsert(
        &mut self,
        workspace_id: WorkspaceId,
        pin: WorkspaceTrustPin,
        history_has_root: bool,
    ) {
        let entry = self.workspaces.entry(workspace_id).or_default();
        if entry.root.is_none() {
            entry.root = pin.root;
        }
        if history_has_root {
            entry.revoked_device_ids = pin.revoked_device_ids;
        } else {
            entry.revoked_device_ids.extend(pin.revoked_device_ids);
        }
        for (author, seq) in pin.max_snapshot_sequence_by_author {
            entry
                .max_snapshot_sequence_by_author
                .entry(author)
                .and_modify(|existing| *existing = (*existing).max(seq))
                .or_insert(seq);
        }
        entry.max_threshold_governance_epoch = entry
            .max_threshold_governance_epoch
            .max(pin.max_threshold_governance_epoch);
    }
}

pub(crate) fn load_effective_workspace_trust_pin(
    memory_pins: &WorkspaceTrustPinStore,
    store: &EventStore,
    workspace_id: &WorkspaceId,
    history: &[SignedEvent],
) -> Result<WorkspaceTrustPin, NetError> {
    let mut pin = memory_pins.get(workspace_id).cloned().unwrap_or_default();

    if let Some((schema_version, bytes)) = store
        .get_local_state_entry(TRUST_PIN_NAMESPACE, &workspace_id.0)
        .map_err(|error| NetError::Protocol(error.to_string()))?
    {
        if schema_version != TRUST_PIN_SCHEMA_VERSION {
            return Err(NetError::Protocol(format!(
                "unsupported persisted trust pin schema version {schema_version}"
            )));
        }
        let persisted = serde_json::from_slice::<Value>(&bytes).map_err(|error| {
            NetError::Protocol(format!("corrupt persisted trust pin state: {error}"))
        })?;
        let obj = persisted.as_object().ok_or_else(|| {
            NetError::Protocol("corrupt persisted trust pin state: expected JSON object".to_owned())
        })?;
        match (
            obj.get("rootEventId").and_then(Value::as_str),
            obj.get("rootAuthorDeviceId").and_then(Value::as_str),
        ) {
            (Some(root_event_id), Some(root_author_device_id)) => {
                let persisted_root = (
                    EventId(root_event_id.to_owned()),
                    DeviceId(root_author_device_id.to_owned()),
                );
                merge_pinned_root(&mut pin.root, persisted_root)?;
            }
            (None, None)
                if obj.get("rootEventId").is_none_or(Value::is_null)
                    && obj.get("rootAuthorDeviceId").is_none_or(Value::is_null) => {}
            _ => {
                return Err(NetError::Protocol(
                    "corrupt persisted trust pin state: malformed root fields".to_owned(),
                ));
            }
        }
        if let Some(revoked_val) = obj.get("revokedDeviceIds") {
            let revoked = revoked_val.as_array().ok_or_else(|| {
                NetError::Protocol(
                    "corrupt persisted trust pin state: malformed revokedDeviceIds".to_owned(),
                )
            })?;
            for value in revoked {
                let device_id = value.as_str().ok_or_else(|| {
                    NetError::Protocol(
                        "corrupt persisted trust pin state: non-string revokedDeviceIds entry"
                            .to_owned(),
                    )
                })?;
                pin.revoked_device_ids
                    .insert(DeviceId(device_id.to_owned()));
            }
        }
        if let Some(seq_map_val) = obj.get("maxSnapshotSequenceByAuthor") {
            let seq_map = seq_map_val.as_object().ok_or_else(|| {
                NetError::Protocol(
                    "corrupt persisted trust pin state: malformed maxSnapshotSequenceByAuthor"
                        .to_owned(),
                )
            })?;
            for (author, seq_val) in seq_map {
                let seq = seq_val.as_u64().ok_or_else(|| {
                    NetError::Protocol(
                        "corrupt persisted trust pin state: invalid snapshot sequence".to_owned(),
                    )
                })?;
                pin.max_snapshot_sequence_by_author
                    .entry(author.clone())
                    .and_modify(|cur| *cur = (*cur).max(seq))
                    .or_insert(seq);
            }
        }
        if let Some(epoch_val) = obj.get("maxThresholdGovernanceEpoch") {
            let epoch = epoch_val.as_u64().ok_or_else(|| {
                NetError::Protocol(
                    "corrupt persisted trust pin state: invalid threshold governance epoch"
                        .to_owned(),
                )
            })?;
            pin.max_threshold_governance_epoch = pin.max_threshold_governance_epoch.max(epoch);
        }
    }

    if let Some(history_root) = canonical_history_root(history) {
        merge_pinned_root(&mut pin.root, history_root)?;
        // On full replicas holding the authoritative root history, use BEC access state
        // so removed-then-reinvited members are restored while un-reinvited removals stay pinned.
        let mut state = WorkspaceState::new(workspace_id.clone());
        let _ = state.apply_batch(history);
        let access_index = state.access_index();
        pin.revoked_device_ids
            .retain(|device_id| access_index.role_for(device_id).is_none());
        for event in history {
            if let EventBody::MemberRemoved { removed_device_id } = &event.event.body
                && access_index.is_removed_device(removed_device_id)
            {
                pin.revoked_device_ids.insert(removed_device_id.clone());
            }
        }
        pin.max_threshold_governance_epoch = pin
            .max_threshold_governance_epoch
            .max(state.threshold_governance_epoch);
    } else {
        for event in history {
            if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
                pin.revoked_device_ids.insert(removed_device_id.clone());
            }
        }
    }

    Ok(pin)
}

pub(crate) fn encode_workspace_trust_pin_bytes(
    pin: &WorkspaceTrustPin,
) -> Result<Option<Vec<u8>>, NetError> {
    if pin.root.is_none()
        && pin.revoked_device_ids.is_empty()
        && pin.max_snapshot_sequence_by_author.is_empty()
        && pin.max_threshold_governance_epoch == 0
    {
        return Ok(None);
    }
    let sorted_revoked = pin
        .revoked_device_ids
        .iter()
        .map(|id| id.0.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let persisted = json!({
        "schemaVersion": TRUST_PIN_SCHEMA_VERSION,
        "rootEventId": pin.root.as_ref().map(|(id, _)| id.0.clone()),
        "rootAuthorDeviceId": pin.root.as_ref().map(|(_, author)| author.0.clone()),
        "revokedDeviceIds": sorted_revoked,
        "maxSnapshotSequenceByAuthor": &pin.max_snapshot_sequence_by_author,
        "maxThresholdGovernanceEpoch": pin.max_threshold_governance_epoch,
    });
    let bytes =
        serde_json::to_vec(&persisted).map_err(|error| NetError::Protocol(error.to_string()))?;
    Ok(Some(bytes))
}

pub(crate) fn validate_publish_against_trust_pin(
    pin: &WorkspaceTrustPin,
    workspace_id: &WorkspaceId,
    history_has_root: bool,
    proof_events: &[SignedEvent],
    trust_snapshots: &[SignedTrustSnapshot],
    publish_events: &[SignedEvent],
) -> Result<WorkspaceTrustPin, NetError> {
    let mut pinned_root = pin.root.clone();
    let mut max_seq_by_author = pin.max_snapshot_sequence_by_author.clone();
    let mut max_gov_epoch = pin.max_threshold_governance_epoch;

    for event in proof_events.iter().chain(publish_events.iter()) {
        if let EventBody::WorkspaceCreated { .. } = &event.event.body {
            let candidate = (event.event_id.clone(), event.event.author_device_id.clone());
            merge_pinned_root(&mut pinned_root, candidate)?;
        }
    }

    for snapshot in trust_snapshots {
        if &snapshot.snapshot.workspace_id != workspace_id
            || &snapshot.root_event.event.workspace_id != workspace_id
        {
            return Err(NetError::Protocol(
                "trust snapshot workspace does not match publish workspace".to_owned(),
            ));
        }
        let snapshot_root = (
            snapshot.snapshot.root_event_id.clone(),
            snapshot.snapshot.root_author_device_id.clone(),
        );
        merge_pinned_root(&mut pinned_root, snapshot_root)?;
        let root_event_pair = (
            snapshot.root_event.event_id.clone(),
            snapshot.root_event.event.author_device_id.clone(),
        );
        merge_pinned_root(&mut pinned_root, root_event_pair)?;

        let author_key = encode_hex(&snapshot.author_public_key);
        if let Some(&pinned_seq) = max_seq_by_author.get(&author_key)
            && pinned_seq > 0
            && snapshot
                .snapshot
                .snapshot_sequence
                .is_none_or(|seq| seq < pinned_seq)
        {
            return Err(NetError::Protocol(
                "stale trust snapshot sequence regression rejected".to_owned(),
            ));
        }
        if let Some(seq) = snapshot.snapshot.snapshot_sequence
            && seq > 0
        {
            max_seq_by_author
                .entry(author_key)
                .and_modify(|cur| *cur = (*cur).max(seq))
                .or_insert(seq);
        }
        let incoming_gov_epoch = snapshot.snapshot.threshold_governance_epoch.unwrap_or(0);
        if incoming_gov_epoch < max_gov_epoch {
            return Err(NetError::Protocol(
                "stale trust snapshot threshold governance epoch regression rejected".to_owned(),
            ));
        }
        max_gov_epoch = max_gov_epoch.max(incoming_gov_epoch);
    }

    let proof_removed_later = max_removal_chronological_keys(proof_events);

    let mut rolling_revoked = pin.revoked_device_ids.clone();
    let mut sorted_proof = proof_events.iter().collect::<Vec<_>>();
    sorted_proof.sort_by(|left, right| bec_sort_key(left).cmp(&bec_sort_key(right)));
    for event in sorted_proof {
        let allow_pre_removal_proof = event_targets_device_before_proof_removal(
            event,
            &rolling_revoked,
            &proof_removed_later,
        );
        let allow_authorized_reinvite =
            history_has_root && event_is_reinvite_for_authorized_check(event, &rolling_revoked);
        if !(allow_pre_removal_proof || allow_authorized_reinvite) {
            reject_if_event_uses_revoked_device(event, &rolling_revoked)?;
        }
        if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
            rolling_revoked.insert(removed_device_id.clone());
        }
    }

    for snapshot in trust_snapshots {
        for device_id in &snapshot.snapshot.removed_device_ids {
            rolling_revoked.insert(device_id.clone());
        }
    }

    for snapshot in trust_snapshots {
        if rolling_revoked.contains(&snapshot.snapshot.root_author_device_id)
            && snapshot.snapshot.effective_root_owner_device_id.is_none()
        {
            return Err(NetError::Protocol(
                "trust snapshot root author is revoked".to_owned(),
            ));
        }
        if let Some(effective_root) = &snapshot.snapshot.effective_root_owner_device_id
            && rolling_revoked.contains(effective_root)
        {
            return Err(NetError::Protocol(
                "trust snapshot effective root owner is revoked".to_owned(),
            ));
        }
        if snapshot
            .snapshot
            .roles
            .iter()
            .any(|role| rolling_revoked.contains(&role.device_id))
        {
            return Err(NetError::Protocol(
                "stale trust snapshot grants role to revoked device".to_owned(),
            ));
        }
        if snapshot.snapshot.channels.iter().any(|channel| {
            channel
                .member_device_ids
                .iter()
                .any(|device_id| rolling_revoked.contains(device_id))
        }) {
            return Err(NetError::Protocol(
                "stale trust snapshot grants channel access to revoked device".to_owned(),
            ));
        }
    }

    if !history_has_root {
        let publish_removed_later = max_removal_chronological_keys(publish_events);
        let mut sorted_publish = publish_events.iter().collect::<Vec<_>>();
        sorted_publish.sort_by(|left, right| bec_sort_key(left).cmp(&bec_sort_key(right)));
        for event in sorted_publish {
            let allow_pre_removal_invite = reinvited_device_id(event).is_some_and(|target| {
                !pin.revoked_device_ids.contains(target)
                    && !rolling_revoked.contains(&event.event.author_device_id)
                    && event_targets_device_before_proof_removal(
                        event,
                        &rolling_revoked,
                        &publish_removed_later,
                    )
            });
            if !allow_pre_removal_invite {
                reject_if_event_uses_revoked_device(event, &rolling_revoked)?;
            }
            if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
                rolling_revoked.insert(removed_device_id.clone());
            }
        }
    }

    Ok(WorkspaceTrustPin {
        root: pinned_root,
        revoked_device_ids: rolling_revoked,
        max_snapshot_sequence_by_author: max_seq_by_author,
        max_threshold_governance_epoch: max_gov_epoch,
    })
}

pub(crate) fn canonical_history_has_root(history: &[SignedEvent]) -> bool {
    canonical_history_root(history).is_some()
}

pub(crate) fn reinvited_device_id(event: &SignedEvent) -> Option<&DeviceId> {
    match &event.event.body {
        EventBody::MemberInvited {
            invitee_device_id, ..
        }
        | EventBody::WorkspaceInviteClaimed {
            invitee_device_id, ..
        } => Some(invitee_device_id),
        _ => None,
    }
}

pub(crate) fn max_removal_chronological_keys(
    events: &[SignedEvent],
) -> HashMap<DeviceId, (i64, u32, EventId)> {
    let mut out = HashMap::new();
    for event in events {
        if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
            let key = (
                event.event.timestamp.physical_ms,
                event.event.timestamp.logical,
                event.event_id.clone(),
            );
            out.entry(removed_device_id.clone())
                .and_modify(|existing: &mut (i64, u32, EventId)| {
                    if key > *existing {
                        *existing = key.clone();
                    }
                })
                .or_insert(key);
        }
    }
    out
}

pub(crate) fn event_targets_device_before_proof_removal(
    event: &SignedEvent,
    revoked_devices: &HashSet<DeviceId>,
    proof_removed_later: &HashMap<DeviceId, (i64, u32, EventId)>,
) -> bool {
    if revoked_devices.contains(&event.event.author_device_id) {
        return false;
    }
    let Some(target) = reinvited_device_id(event) else {
        return false;
    };
    let event_key = (
        event.event.timestamp.physical_ms,
        event.event.timestamp.logical,
        event.event_id.clone(),
    );
    proof_removed_later
        .get(target)
        .is_some_and(|removal_key| *removal_key > event_key)
}

pub(crate) fn event_is_reinvite_for_authorized_check(
    event: &SignedEvent,
    revoked_devices: &HashSet<DeviceId>,
) -> bool {
    if revoked_devices.contains(&event.event.author_device_id) {
        return false;
    }
    reinvited_device_id(event).is_some()
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0F) as usize] as char);
    }
    out
}

pub(crate) fn reject_if_event_uses_revoked_device(
    event: &SignedEvent,
    revoked_devices: &HashSet<DeviceId>,
) -> Result<(), NetError> {
    if revoked_devices.contains(&event.event.author_device_id) {
        return Err(NetError::Protocol(format!(
            "event {} authored by revoked device {}",
            event.event_id, event.event.author_device_id.0
        )));
    }
    if let EventBody::WorkspacePeerInviteRedeemed {
        invitee_device_id, ..
    } = &event.event.body
        && revoked_devices.contains(invitee_device_id)
    {
        return Err(NetError::Protocol(format!(
            "event {} attempts to authorize revoked device {}",
            event.event_id, invitee_device_id.0
        )));
    }
    let authorized_target = match &event.event.body {
        EventBody::MemberInvited {
            invitee_device_id, ..
        }
        | EventBody::WorkspaceInviteRecorded {
            invitee_device_id, ..
        }
        | EventBody::WorkspaceInviteClaimed {
            invitee_device_id, ..
        } => Some(invitee_device_id),
        EventBody::MemberRoleUpdated {
            member_device_id, ..
        }
        | EventBody::ChannelMemberAdded {
            member_device_id, ..
        } => Some(member_device_id),
        _ => None,
    };
    if let Some(target_device) = authorized_target
        && revoked_devices.contains(target_device)
    {
        return Err(NetError::Protocol(format!(
            "event {} attempts to authorize revoked device {}",
            event.event_id, target_device.0
        )));
    }
    Ok(())
}

fn canonical_history_root(history: &[SignedEvent]) -> Option<(EventId, DeviceId)> {
    history
        .iter()
        .filter(|event| matches!(event.event.body, EventBody::WorkspaceCreated { .. }))
        .min_by(|left, right| {
            (
                left.event.timestamp.physical_ms,
                left.event.timestamp.logical,
                &left.event_id,
            )
                .cmp(&(
                    right.event.timestamp.physical_ms,
                    right.event.timestamp.logical,
                    &right.event_id,
                ))
        })
        .map(|root| (root.event_id.clone(), root.event.author_device_id.clone()))
}

fn merge_pinned_root(
    slot: &mut Option<(EventId, DeviceId)>,
    candidate: (EventId, DeviceId),
) -> Result<(), NetError> {
    match slot {
        Some(existing) if *existing != candidate => Err(NetError::Protocol(format!(
            "workspace root mismatch: expected ({}, {}), got ({}, {})",
            existing.0, existing.1.0, candidate.0, candidate.1.0
        ))),
        Some(_) => Ok(()),
        None => {
            *slot = Some(candidate);
            Ok(())
        }
    }
}
