use chaft_core::workspace_deletion_history;
use chaft_types::{SignedEvent, WorkspaceId};

use crate::{LocalRuntime, PulledWorkspace, RuntimeError, SyncedWorkspace};

/// A peer that has learned about deletion still shares the authorized history
/// needed to verify it. Its unsent concurrent writes stay on its own device.
pub(super) fn retain_workspace_deletion_history(events: &mut Vec<SignedEvent>) -> bool {
    let Some(required) = workspace_deletion_history(events.iter()) else {
        return false;
    };
    events.retain(|event| required.contains(&event.event_id));
    true
}

impl LocalRuntime {
    pub(super) fn closed_sync_after_publish_failure(
        workspace_id: WorkspaceId,
        error: RuntimeError,
        pull: Result<PulledWorkspace, RuntimeError>,
    ) -> Result<SyncedWorkspace, RuntimeError> {
        match pull {
            Ok(pulled) if pulled.deleted => Ok(SyncedWorkspace {
                published: Self::empty_published_workspace(workspace_id.clone()),
                workspace_id: workspace_id.0,
                pulled,
            }),
            _ => Err(error),
        }
    }
}
