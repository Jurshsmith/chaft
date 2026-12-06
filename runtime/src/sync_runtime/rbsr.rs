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

fn should_fallback_rbsr_to_inventory(message: &str) -> bool {
    message.contains("exceeded max rounds")
        || message.contains("unknown sync request kind")
        || message.contains("unsupported sync request kind")
}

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
                if should_fallback_rbsr_to_inventory(&message) =>
            {
                tracing::warn!(
                    workspace_id = %workspace_id.0,
                    peer_id = %peer.peer_id.0,
                    endpoint = %peer.endpoint,
                    reason = %message,
                    "rbsr reconciliation unavailable or exceeded max rounds; falling back to inventory sync"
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

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use chaft_net::{ChaftTransport, NetError, PeerId};
    use chaft_net_direct::{WireRbsrRange, WireRbsrRangeResult};

    use super::*;

    struct UnsupportedRbsrTransport {
        inventory: Vec<chaft_types::EventId>,
    }

    #[async_trait]
    impl ChaftTransport for UnsupportedRbsrTransport {
        async fn connect(&self, _peer: PeerAddress) -> Result<(), NetError> {
            Ok(())
        }

        async fn fetch_inventory(
            &self,
            _peer: &PeerAddress,
        ) -> Result<Vec<chaft_types::EventId>, NetError> {
            Ok(self.inventory.clone())
        }

        async fn fetch_workspace_inventory(
            &self,
            _peer: &PeerAddress,
            _workspace_id: &WorkspaceId,
        ) -> Result<Vec<chaft_types::EventId>, NetError> {
            Ok(self.inventory.clone())
        }

        async fn publish_event(
            &self,
            _peer: &PeerAddress,
            _event: chaft_types::SignedEvent,
        ) -> Result<(), NetError> {
            Ok(())
        }

        async fn fetch_events(
            &self,
            _peer: &PeerAddress,
            _event_ids: Vec<chaft_types::EventId>,
        ) -> Result<Vec<chaft_types::SignedEvent>, NetError> {
            Ok(Vec::new())
        }
    }

    #[async_trait]
    impl RbsrTransport for UnsupportedRbsrTransport {
        async fn reconcile_rbsr_ranges(
            &self,
            _peer: &PeerAddress,
            _workspace_id: Option<&WorkspaceId>,
            _ranges: Vec<WireRbsrRange>,
        ) -> Result<Vec<WireRbsrRangeResult>, NetError> {
            Err(NetError::Protocol("unknown sync request kind 11".into()))
        }
    }

    #[tokio::test]
    async fn plan_workspace_sync_rbsr_falls_back_to_inventory_when_peer_lacks_rbsr() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = LocalRuntime::open(dir.path(), None).unwrap();
        let created = runtime
            .create_workspace("RBSR Fallback", "general")
            .unwrap();
        let workspace_id = WorkspaceId(created.workspace_id);
        let peer = PeerAddress {
            peer_id: PeerId("peer_legacy".into()),
            endpoint: "direct+tcp://127.0.0.1:9999".into(),
        };
        let remote_id = chaft_types::EventId(format!("evt_{}", "a".repeat(64)));
        let transport = UnsupportedRbsrTransport {
            inventory: vec![remote_id.clone()],
        };

        let plan = runtime
            .plan_workspace_sync_rbsr(&transport, &peer, &workspace_id)
            .await
            .unwrap();
        assert_eq!(plan.request_event_ids(), &[remote_id]);
    }
}
