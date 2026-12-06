use async_trait::async_trait;
use chaft_types::{EventId, SignedEvent, WorkspaceId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const CURRENT_SYNC_PROTOCOL_VERSION: u32 = 1;
pub const MIN_SUPPORTED_SYNC_PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("transport unavailable: {0}")]
    Unavailable(&'static str),
    #[error("I/O error: {0}")]
    Io(String),
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error(
        "peer requires sync protocol v{peer_min_version}..=v{peer_version} (peer app {peer_app_version}), which is incompatible with local v{local_version}; please update Chaft"
    )]
    IncompatibleProtocol {
        local_version: u32,
        peer_version: u32,
        peer_min_version: u32,
        peer_app_version: String,
    },
}

impl From<std::io::Error> for NetError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerCapabilities {
    pub protocol_version: u32,
    pub min_supported_protocol_version: u32,
    pub app_version: String,
    pub max_event_schema_version: u32,
    pub storage_format_version: u32,
    pub capabilities: Vec<String>,
}

impl PeerCapabilities {
    pub fn check_compatibility(&self) -> Result<(), NetError> {
        if self.min_supported_protocol_version > CURRENT_SYNC_PROTOCOL_VERSION
            || self.protocol_version < MIN_SUPPORTED_SYNC_PROTOCOL_VERSION
        {
            return Err(NetError::IncompatibleProtocol {
                local_version: CURRENT_SYNC_PROTOCOL_VERSION,
                peer_version: self.protocol_version,
                peer_min_version: self.min_supported_protocol_version,
                peer_app_version: self.app_version.clone(),
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PeerId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerAddress {
    pub peer_id: PeerId,
    pub endpoint: String,
}

#[async_trait]
pub trait ChaftTransport: Send + Sync {
    async fn connect(&self, peer: PeerAddress) -> Result<(), NetError>;
    async fn peer_hello(&self, _peer: &PeerAddress) -> Result<Option<PeerCapabilities>, NetError> {
        Ok(None)
    }
    async fn fetch_inventory(&self, peer: &PeerAddress) -> Result<Vec<EventId>, NetError>;
    async fn fetch_workspace_inventory(
        &self,
        peer: &PeerAddress,
        _workspace_id: &WorkspaceId,
    ) -> Result<Vec<EventId>, NetError> {
        self.fetch_inventory(peer).await
    }
    async fn publish_event(&self, peer: &PeerAddress, event: SignedEvent) -> Result<(), NetError>;
    async fn fetch_events(
        &self,
        peer: &PeerAddress,
        event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError>;
}
