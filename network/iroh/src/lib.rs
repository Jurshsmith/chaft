use std::{collections::HashMap, sync::Arc, time::Duration};

use chaft_net_direct::{DirectTransport, MAX_ACTIVE_DIRECT_CONNECTIONS};
use iroh::Endpoint;
use tokio::sync::Mutex;

mod client;
#[cfg(feature = "formal-trace")]
pub mod formal_trace;
mod pool;
mod server;

use pool::NativeConnectionCache;
pub use server::IrohSyncPeer;

pub const CHAFT_SYNC_ALPN: &[u8] = b"dev.chaft.sync.v1";
pub const MAX_ACTIVE_IROH_CONNECTIONS: usize = MAX_ACTIVE_DIRECT_CONNECTIONS;
pub const MAX_ACTIVE_IROH_STREAMS_PER_CONNECTION: usize = 128;
pub const MAX_CACHED_IROH_PEER_CONNECTIONS: usize = 64;
pub const NATIVE_IROH_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
pub const NATIVE_IROH_RELAY_READY_TIMEOUT: Duration = Duration::from_secs(12);
pub const CHAFT_IROH_ALLOW_PUBLIC_RELAYS_ENV: &str = "CHAFT_IROH_ALLOW_PUBLIC_RELAYS";
pub const CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY_ENV: &str = "CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY";
pub const CHAFT_IROH_DISABLE_DIRECT_TCP_BRIDGE_ENV: &str = "CHAFT_IROH_DISABLE_DIRECT_TCP_BRIDGE";
pub const IROH_POLICY_ENV_FLAG_MAX_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IrohTransportConfig {
    pub allow_public_relays: bool,
    pub allow_public_discovery: bool,
    pub allow_direct_tcp_bridge: bool,
}

#[derive(Clone)]
pub struct IrohTransport {
    pub config: IrohTransportConfig,
    direct: DirectTransport,
    native_client_endpoint: Arc<Mutex<Option<Endpoint>>>,
    native_connections: Arc<Mutex<NativeConnectionCache>>,
    native_connection_gates: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrohEndpointRoute {
    DirectTcp { address: String },
    NativeIroh { endpoint: String },
    PublicRelay { endpoint: String },
    PublicDiscovery { endpoint: String },
}

#[cfg(test)]
mod tests;
