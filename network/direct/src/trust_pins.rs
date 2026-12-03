use std::collections::{BTreeSet, HashMap, HashSet};

use chaft_core::WorkspaceState;
use chaft_net::NetError;
use chaft_store::EventStore;
use chaft_types::{DeviceId, EventBody, EventId, SignedEvent, SignedTrustSnapshot, WorkspaceId};
use serde_json::{Value, json};

const TRUST_PIN_NAMESPACE: &str = "direct_trust_pins_v1";
const TRUST_PIN_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct WorkspaceTrustPin {
    pub(crate) root: Option<(EventId, DeviceId)>,
    pub(crate) revoked_device_ids: HashSet<DeviceId>,
}

#[derive(Debug, Default)]
pub(crate) struct WorkspaceTrustPinStore {
    workspaces: HashMap<WorkspaceId, WorkspaceTrustPin>,
}

impl WorkspaceTrustPinStore {
    pub(crate) fn get(&self, workspace_id: &WorkspaceId) -> Option<&WorkspaceTrustPin> {
        self.workspaces.get(workspace_id)
    }

    pub(crate) fn upsert(&mut self, workspace_id: WorkspaceId, pin: WorkspaceTrustPin) {
        let entry = self.workspaces.entry(workspace_id).or_default();
        if entry.root.is_none() {
            entry.root = pin.root;
        }
        entry.revoked_device_ids = pin.revoked_device_ids;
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
        && schema_version == TRUST_PIN_SCHEMA_VERSION
        && let Ok(persisted) = serde_json::from_slice::<Value>(&bytes)
    {
        if let (Some(root_event_id), Some(root_author_device_id)) = (
            persisted.get("rootEventId").and_then(Value::as_str),
            persisted.get("rootAuthorDeviceId").and_then(Value::as_str),
        ) {
            let persisted_root = (
                EventId(root_event_id.to_owned()),
                DeviceId(root_author_device_id.to_owned()),
            );
            merge_pinned_root(&mut pin.root, persisted_root)?;
        }
        if let Some(revoked) = persisted.get("revokedDeviceIds").and_then(Value::as_array) {
            for device_id in revoked.iter().filter_map(Value::as_str) {
                pin.revoked_device_ids
                    .insert(DeviceId(device_id.to_owned()));
            }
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
    } else {
        for event in history {
            if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
                pin.revoked_device_ids.insert(removed_device_id.clone());
            }
        }
    }

    Ok(pin)
}

pub(crate) fn persist_workspace_trust_pin(
    store: &EventStore,
    workspace_id: &WorkspaceId,
    pin: &WorkspaceTrustPin,
) -> Result<(), NetError> {
    if pin.root.is_none() && pin.revoked_device_ids.is_empty() {
        return Ok(());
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
    });
    let bytes =
        serde_json::to_vec(&persisted).map_err(|error| NetError::Protocol(error.to_string()))?;
    store
        .put_local_state_entry(
            TRUST_PIN_NAMESPACE,
            &workspace_id.0,
            TRUST_PIN_SCHEMA_VERSION,
            &bytes,
        )
        .map_err(|error| NetError::Protocol(error.to_string()))
}

pub(crate) fn validate_publish_against_trust_pin(
    pin: &WorkspaceTrustPin,
    workspace_id: &WorkspaceId,
    proof_events: &[SignedEvent],
    trust_snapshots: &[SignedTrustSnapshot],
    publish_events: &[SignedEvent],
) -> Result<WorkspaceTrustPin, NetError> {
    let mut pinned_root = pin.root.clone();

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
    }

    let mut effective_revoked = pin.revoked_device_ids.clone();
    for event in proof_events {
        if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
            effective_revoked.insert(removed_device_id.clone());
        }
    }
    for snapshot in trust_snapshots {
        for device_id in &snapshot.snapshot.removed_device_ids {
            effective_revoked.insert(device_id.clone());
        }
    }

    for snapshot in trust_snapshots {
        if effective_revoked.contains(&snapshot.snapshot.root_author_device_id) {
            return Err(NetError::Protocol(
                "trust snapshot root author is revoked".to_owned(),
            ));
        }
        if snapshot
            .snapshot
            .roles
            .iter()
            .any(|role| effective_revoked.contains(&role.device_id))
        {
            return Err(NetError::Protocol(
                "stale trust snapshot grants role to revoked device".to_owned(),
            ));
        }
        if snapshot.snapshot.channels.iter().any(|channel| {
            channel
                .member_device_ids
                .iter()
                .any(|device_id| effective_revoked.contains(device_id))
        }) {
            return Err(NetError::Protocol(
                "stale trust snapshot grants channel access to revoked device".to_owned(),
            ));
        }
    }

    for event in proof_events.iter().chain(publish_events.iter()) {
        reject_if_event_uses_revoked_device(event, &effective_revoked)?;
    }

    Ok(WorkspaceTrustPin {
        root: pinned_root,
        revoked_device_ids: effective_revoked,
    })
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
