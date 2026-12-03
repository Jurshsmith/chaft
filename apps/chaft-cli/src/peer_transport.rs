use anyhow::Result;
use chaft_identity::DeviceIdentity;
use chaft_net::{ChaftTransport, PeerAddress};
use chaft_net_direct::{AccessEnvelopeTransport, AuthorizedPublishTransport, BlobSyncTransport};
#[cfg(test)]
use chaft_net_iroh::IrohEndpointRoute;
use chaft_net_iroh::IrohTransport;
use chaft_runtime::{
    BlobTransferRetryReport, LocalRuntime, PublishedWorkspace, PulledWorkspace, SyncedWorkspace,
};
use chaft_types::{EventId, WorkspaceId};
use serde_json::json;

use crate::args_helpers::{join_envelope_texts, signed_sample_events};

/// Returns the unified CLI peer transport supporting both native Iroh (`iroh://...`)
/// and direct TCP (`host:port` / `direct+tcp://...`) endpoints.
pub(crate) fn cli_peer_transport() -> IrohTransport {
    IrohTransport::from_environment()
}

#[cfg(test)]
pub(crate) fn classify_cli_peer_route(endpoint: &str) -> Result<IrohEndpointRoute> {
    IrohTransport::classify_endpoint(endpoint).map_err(Into::into)
}

pub(crate) async fn publish_workspace_with_transport<T>(
    runtime: &LocalRuntime,
    transport: &T,
    peer: &PeerAddress,
    workspace_id: WorkspaceId,
) -> Result<PublishedWorkspace>
where
    T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
{
    runtime
        .publish_workspace_direct(transport, peer, workspace_id)
        .await
        .map_err(Into::into)
}

pub(crate) async fn publish_event_with_trust_snapshot_with_transport<T>(
    runtime: &LocalRuntime,
    transport: &T,
    peer: &PeerAddress,
    workspace_id: WorkspaceId,
    event_id: EventId,
) -> Result<PublishedWorkspace>
where
    T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
{
    runtime
        .publish_event_direct_with_trust_snapshot(transport, peer, workspace_id, event_id)
        .await
        .map_err(Into::into)
}

pub(crate) async fn backup_workspace_with_transport<T>(
    runtime: &LocalRuntime,
    transport: &T,
    peer: &PeerAddress,
    workspace_id: WorkspaceId,
) -> Result<PublishedWorkspace>
where
    T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
{
    runtime
        .backup_workspace_direct_with_trust_snapshot(transport, peer, workspace_id)
        .await
        .map_err(Into::into)
}

pub(crate) async fn pull_workspace_with_transport<T>(
    runtime: &LocalRuntime,
    transport: &T,
    peer: &PeerAddress,
    workspace_id: WorkspaceId,
) -> Result<PulledWorkspace>
where
    T: ChaftTransport + BlobSyncTransport,
{
    runtime
        .pull_workspace_direct(transport, peer, workspace_id)
        .await
        .map_err(Into::into)
}

pub(crate) async fn sync_workspace_with_transport<T>(
    runtime: &LocalRuntime,
    transport: &T,
    peer: &PeerAddress,
    workspace_id: WorkspaceId,
) -> Result<SyncedWorkspace>
where
    T: ChaftTransport + AuthorizedPublishTransport + BlobSyncTransport,
{
    runtime
        .sync_workspace_direct(transport, peer, workspace_id)
        .await
        .map_err(Into::into)
}

pub(crate) async fn retry_blob_transfers_with_transport<T>(
    runtime: &LocalRuntime,
    transport: &T,
    workspace_id: WorkspaceId,
    peers: &[PeerAddress],
) -> Result<BlobTransferRetryReport>
where
    T: BlobSyncTransport,
{
    runtime
        .retry_pending_blob_transfers_direct(transport, workspace_id, peers)
        .await
        .map_err(Into::into)
}

pub(crate) async fn submit_join_request_with_transport<T>(
    transport: &T,
    peer: &PeerAddress,
    workspace_id: Option<&WorkspaceId>,
    request: Vec<u8>,
) -> Result<serde_json::Value>
where
    T: AccessEnvelopeTransport + Sync,
{
    transport
        .submit_join_request(peer, workspace_id, request)
        .await?;
    Ok(json!({
        "submitted": true,
        "workspaceId": workspace_id.map(|id| id.0.as_str()),
        "peer": peer.endpoint,
    }))
}

pub(crate) async fn submit_join_response_with_transport<T>(
    transport: &T,
    peer: &PeerAddress,
    workspace_id: Option<&WorkspaceId>,
    response: Vec<u8>,
) -> Result<serde_json::Value>
where
    T: AccessEnvelopeTransport + Sync,
{
    transport
        .submit_join_response(peer, workspace_id, response)
        .await?;
    Ok(json!({
        "submitted": true,
        "workspaceId": workspace_id.map(|id| id.0.as_str()),
        "peer": peer.endpoint,
    }))
}

pub(crate) async fn fetch_join_requests_with_transport<T>(
    transport: &T,
    peer: &PeerAddress,
    workspace_id: &WorkspaceId,
    max_entries: usize,
) -> Result<serde_json::Value>
where
    T: AccessEnvelopeTransport + Sync,
{
    let envelopes = transport
        .fetch_join_requests(peer, workspace_id, max_entries)
        .await?;
    let envelopes = join_envelope_texts(envelopes, "join request")?;
    Ok(json!({
        "workspaceId": workspace_id.0,
        "peer": peer.endpoint,
        "count": envelopes.len(),
        "envelopes": envelopes,
    }))
}

pub(crate) async fn fetch_join_responses_with_transport<T>(
    transport: &T,
    peer: &PeerAddress,
    workspace_id: &WorkspaceId,
    max_entries: usize,
) -> Result<serde_json::Value>
where
    T: AccessEnvelopeTransport + Sync,
{
    let envelopes = transport
        .fetch_join_responses(peer, workspace_id, max_entries)
        .await?;
    let envelopes = join_envelope_texts(envelopes, "join response")?;
    Ok(json!({
        "workspaceId": workspace_id.0,
        "peer": peer.endpoint,
        "count": envelopes.len(),
        "envelopes": envelopes,
    }))
}

pub(crate) async fn publish_sample_with_transport<T>(
    transport: &T,
    peer: &PeerAddress,
    identity: &DeviceIdentity,
) -> Result<Vec<EventId>>
where
    T: AuthorizedPublishTransport + Sync,
{
    let signed = signed_sample_events(identity)?;
    let event_ids = signed
        .iter()
        .map(|event| event.event_id.clone())
        .collect::<Vec<_>>();
    transport
        .publish_events_with_authorization(peer, signed, Vec::new(), Vec::new())
        .await?;
    Ok(event_ids)
}

pub(crate) async fn fetch_inventory_with_transport<T>(
    transport: &T,
    peer: &PeerAddress,
) -> Result<Vec<EventId>>
where
    T: ChaftTransport + Sync,
{
    transport.fetch_inventory(peer).await.map_err(Into::into)
}
