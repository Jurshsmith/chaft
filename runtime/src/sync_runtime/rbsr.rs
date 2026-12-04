use chaft_net::PeerAddress;
use chaft_net_direct::{
    AuthorizedPublishTransport, BlobSyncTransport, RbsrTransport,
    load_sorted_rbsr_items_from_store, reconcile_rbsr_with_transport,
};
use chaft_sync::WorkspaceSyncPlan;
use chaft_types::WorkspaceId;

use crate::{
    LocalRuntime, PulledWorkspace, RuntimeError, SyncedWorkspace, validate_peer_address,
    validate_workspace_id_reference,
};

impl LocalRuntime {
    pub(super) async fn plan_workspace_sync_rbsr<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
    ) -> Result<WorkspaceSyncPlan, RuntimeError>
    where
        T: RbsrTransport + ?Sized,
    {
        let local_items = load_sorted_rbsr_items_from_store(&self.store, Some(&workspace_id.0))?;
        match reconcile_rbsr_with_transport(transport, peer, Some(workspace_id), local_items).await
        {
            Ok(diff) => WorkspaceSyncPlan::from_rbsr_diff(
                workspace_id.clone(),
                diff.local_event_ids,
                diff.remote_only_event_ids,
                diff.local_only_event_ids,
            )
            .map_err(Into::into),
            Err(chaft_net::NetError::Protocol(message))
                if message.contains("exceeded max rounds") =>
            {
                tracing::warn!(
                    workspace_id = %workspace_id.0,
                    peer_id = %peer.peer_id.0,
                    endpoint = %peer.endpoint,
                    reason = %message,
                    "rbsr reconciliation exceeded max rounds; falling back to inventory sync"
                );
                let remote_event_ids = transport
                    .fetch_workspace_inventory(peer, workspace_id)
                    .await?;
                crate::sync_runtime::plan_workspace_sync(
                    &self.store,
                    workspace_id,
                    remote_event_ids,
                )
                .map_err(Into::into)
            }
            Err(error) => Err(error.into()),
        }
    }

    pub async fn pull_workspace_direct_rbsr<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<PulledWorkspace, RuntimeError>
    where
        T: RbsrTransport + BlobSyncTransport,
    {
        validate_workspace_id_reference(&workspace_id)?;
        validate_peer_address(peer)?;
        let plan = self
            .plan_workspace_sync_rbsr(transport, peer, &workspace_id)
            .await?;
        self.pull_workspace_direct_with_plan(transport, peer, workspace_id, &plan, true)
            .await
    }

    pub async fn sync_workspace_direct_rbsr<T>(
        &self,
        transport: &T,
        peer: &PeerAddress,
        workspace_id: WorkspaceId,
    ) -> Result<SyncedWorkspace, RuntimeError>
    where
        T: RbsrTransport + AuthorizedPublishTransport + BlobSyncTransport,
    {
        validate_workspace_id_reference(&workspace_id)?;
        validate_peer_address(peer)?;
        let initial_plan = self
            .plan_workspace_sync_rbsr(transport, peer, &workspace_id)
            .await?;
        self.sync_workspace_direct_with_initial_plan(transport, peer, workspace_id, initial_plan)
            .await
    }
}
