#![allow(clippy::unwrap_used, clippy::panic)]

use chaft_net::{
    CURRENT_SYNC_PROTOCOL_VERSION, ChaftTransport, MIN_SUPPORTED_SYNC_PROTOCOL_VERSION, PeerAddress,
    PeerId,
};
use chaft_net_direct::SyncPeerStore;
use chaft_net_iroh::{IrohSyncPeer, IrohTransport, IrohTransportConfig};
use chaft_store::{EVENT_STORE_SCHEMA_VERSION, EventStore};
use chaft_types::MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION;

#[tokio::test]
async fn native_iroh_peer_hello_round_trips_capabilities() {
    let server = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory().unwrap()),
        IrohTransportConfig::default(),
    )
    .await
    .unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("native-peer-hello".to_owned()),
        endpoint: server.endpoint_url(),
    };
    let transport = IrohTransport::default();

    let caps = transport
        .peer_hello(&peer)
        .await
        .unwrap()
        .expect("native iroh server must advertise PeerHello capabilities");
    assert_eq!(caps.protocol_version, CURRENT_SYNC_PROTOCOL_VERSION);
    assert_eq!(
        caps.min_supported_protocol_version,
        MIN_SUPPORTED_SYNC_PROTOCOL_VERSION
    );
    assert_eq!(caps.app_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(
        caps.max_event_schema_version,
        MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION
    );
    assert_eq!(caps.storage_format_version, EVENT_STORE_SCHEMA_VERSION);
    assert!(caps.capabilities.contains(&"peer-hello-v1".to_owned()));

    server.close().await.unwrap();
}
