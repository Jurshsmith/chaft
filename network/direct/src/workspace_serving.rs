use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use chaft_core::{WorkspaceState, workspace_deletion_history};
use chaft_identity::verify_self_contained_event;
use chaft_net::NetError;
use chaft_store::EventStore;
use chaft_types::{EventBody, EventId, SignedEvent, WorkspaceId};

#[derive(Debug)]
struct DeletionClosure {
    allowed: HashSet<EventId>,
    denied: Vec<EventId>,
}

#[derive(Debug, Default)]
pub(crate) struct WorkspaceServingCache {
    store_version: Option<(i64, u64)>,
    closures: HashMap<String, Arc<DeletionClosure>>,
}

#[derive(Debug, Default)]
pub(crate) struct WorkspaceServingScope {
    closed: HashMap<String, Arc<DeletionClosure>>,
}

impl WorkspaceServingCache {
    pub(crate) fn clear(&mut self) {
        self.store_version = None;
        self.closures.clear();
    }

    pub(crate) fn scope(
        &mut self,
        store: &EventStore,
        candidates: Vec<String>,
    ) -> Result<WorkspaceServingScope, NetError> {
        let mut scope = WorkspaceServingScope::default();
        if candidates.is_empty() {
            return Ok(scope);
        }
        let version = store
            .event_read_version()
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        if self.store_version != Some(version) {
            self.closures.clear();
            self.store_version = Some(version);
        }
        for workspace_id in candidates {
            let stored = if let Some(stored) = self.closures.get(&workspace_id) {
                Some(Arc::clone(stored))
            } else {
                let closure = validated_deletion_closure(store, &workspace_id)?.map(Arc::new);
                if let Some(closure) = &closure {
                    self.closures
                        .insert(workspace_id.clone(), Arc::clone(closure));
                }
                closure
            };
            if let Some(closure) = stored {
                scope.closed.insert(workspace_id, closure);
            }
        }
        Ok(scope)
    }
}

impl WorkspaceServingScope {
    pub(crate) fn allows(&self, workspace_id: &str, event_id: &EventId) -> bool {
        self.closed
            .get(workspace_id)
            .is_none_or(|closure| closure.allowed.contains(event_id))
    }

    pub(crate) fn inventory_denials(&self) -> Vec<EventId> {
        self.closed
            .values()
            .flat_map(|closure| closure.denied.iter().cloned())
            .collect()
    }
}

pub(crate) fn deletion_candidates_for_events(
    store: &EventStore,
    events: &[SignedEvent],
) -> Result<Vec<String>, NetError> {
    let workspaces = events
        .iter()
        .map(|event| event.event.workspace_id.0.as_str())
        .collect::<HashSet<_>>();
    let mut candidates = Vec::new();
    for workspace_id in workspaces {
        candidates.extend(
            store
                .workspace_deletion_candidate_ids(Some(workspace_id))
                .map_err(|error| NetError::Protocol(error.to_string()))?,
        );
    }
    Ok(candidates)
}

fn validated_deletion_closure(
    store: &EventStore,
    workspace_id: &str,
) -> Result<Option<DeletionClosure>, NetError> {
    let mut events = store
        .list_servable_events_for_workspace(workspace_id)
        .map_err(|error| NetError::Protocol(error.to_string()))?;
    events.retain(|event| {
        verify_self_contained_event(event).is_ok()
            && (!matches!(event.event.body, EventBody::WorkspaceDeleted {})
                || (event.event.channel_id.is_none() && !event.event.parents.is_empty()))
    });
    let mut state = WorkspaceState::new(WorkspaceId(workspace_id.to_owned()));
    let applied = state
        .apply_batch(&events)
        .map_err(|error| NetError::Protocol(error.to_string()))?;
    if !state.deleted {
        return Ok(None);
    }
    let events_by_id = events
        .iter()
        .map(|event| (&event.event_id, event))
        .collect::<HashMap<_, _>>();
    let Some(allowed) = workspace_deletion_history(
        applied
            .applied_events
            .iter()
            .filter_map(|id| events_by_id.get(id).copied()),
    ) else {
        return Err(NetError::Protocol(
            "validated workspace deletion is missing from history".to_owned(),
        ));
    };
    let denied = store
        .list_servable_event_ids_for_workspace(workspace_id)
        .map_err(|error| NetError::Protocol(error.to_string()))?
        .into_iter()
        .filter(|id| !allowed.contains(id))
        .collect();
    Ok(Some(DeletionClosure { allowed, denied }))
}
