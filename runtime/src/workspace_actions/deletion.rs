use chaft_core::authorize_event_with_history;
use chaft_store::StoreError;
use chaft_types::{EventBody, SignableEvent, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{LocalRuntime, RuntimeError, runtime_validation::validate_workspace_id_reference};

const DELETE_HISTORY_RETRY_LIMIT: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedWorkspace {
    pub workspace_id: String,
    pub deleted: bool,
    pub event_id: String,
}

impl LocalRuntime {
    /// Permanently closes an owned workspace by appending a signed event.
    /// Retain the history and keys so peers can authenticate the deletion.
    pub fn delete_workspace(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<DeletedWorkspace, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        for _ in 0..DELETE_HISTORY_RETRY_LIMIT {
            let expected_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
            let context = self.workspace_context(&workspace_id)?;
            if self.store.list_event_ids_for_workspace(&workspace_id.0)? != expected_ids {
                continue;
            }
            if context
                .state
                .access_index()
                .effective_root_owner_device_id()
                != Some(self.identity.device_id())
            {
                return Err(RuntimeError::WorkspaceDeletionPrimaryOwnerRequired);
            }
            if let Some(event_id) = context.state.deleted_event_id {
                return Ok(DeletedWorkspace {
                    workspace_id: workspace_id.0,
                    deleted: true,
                    event_id: event_id.0,
                });
            }

            let mut deletion = SignableEvent::new(
                workspace_id.clone(),
                None,
                self.identity.device_id().clone(),
                EventBody::WorkspaceDeleted {},
            );
            deletion.parents = context.head_event_ids;
            let deletion = self.identity.sign_event(deletion);
            authorize_event_with_history(&context.events, &deletion)?;
            match self
                .store
                .append_events_atomically_if_workspace_history_matches(
                    &workspace_id.0,
                    &expected_ids,
                    std::slice::from_ref(&deletion),
                ) {
                Ok(()) => {
                    return Ok(DeletedWorkspace {
                        workspace_id: workspace_id.0,
                        deleted: true,
                        event_id: deletion.event_id.0,
                    });
                }
                Err(StoreError::WorkspaceHistoryChanged) => continue,
                Err(error) => return Err(error.into()),
            }
        }
        Err(StoreError::WorkspaceHistoryChanged.into())
    }
}
