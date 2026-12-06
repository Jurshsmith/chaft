#![allow(clippy::unwrap_used, clippy::panic)]

use chaft_net::{
    CURRENT_SYNC_PROTOCOL_VERSION, ChaftTransport, MIN_SUPPORTED_SYNC_PROTOCOL_VERSION, NetError,
    PeerAddress, PeerId,
};
use chaft_net_direct::{
    DirectPeerServer, DirectTransport, parse_peer_hello_response, validate_peer_capabilities,
};
use chaft_store::{EVENT_STORE_SCHEMA_VERSION, EventStore};
use chaft_types::MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION;
use chaft_wire::{
    WirePeerCapabilities, WireSyncRequestKind, WireSyncResponse, decode_sync_request,
    encode_sync_response,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::oneshot,
};

async fn spawn_single_response_mock_peer(
    response: WireSyncResponse,
) -> (PeerAddress, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut len_buf = [0u8; 4];
        socket.read_exact(&mut len_buf).await.unwrap();
        let frame_len = u32::from_be_bytes(len_buf) as usize;
        let mut payload = vec![0u8; frame_len];
        socket.read_exact(&mut payload).await.unwrap();
        let req = decode_sync_request(&payload).unwrap();
        assert_eq!(req.kind, WireSyncRequestKind::PeerHello as i32);

        let encoded = encode_sync_response(&response);
        let resp_len = u32::try_from(encoded.len()).unwrap().to_be_bytes();
        socket.write_all(&resp_len).await.unwrap();
        socket.write_all(&encoded).await.unwrap();
    });
    (
        PeerAddress {
            peer_id: PeerId("mock-peer".to_owned()),
            endpoint: addr.to_string(),
        },
        handle,
    )
}

#[tokio::test]
async fn direct_tcp_peer_hello_round_trips_capabilities() {
    let store = EventStore::open_in_memory().unwrap();
    let server = DirectPeerServer::bind("127.0.0.1:0", store).await.unwrap();
    let peer = PeerAddress {
        peer_id: PeerId("replica".to_owned()),
        endpoint: server.local_addr().unwrap().to_string(),
    };
    let (shutdown_tx, shutdown_rx) = oneshot::channel();
    let server_task = tokio::spawn(async move { server.serve_until_shutdown(shutdown_rx).await });

    let transport = DirectTransport;
    let caps = transport
        .peer_hello(&peer)
        .await
        .unwrap()
        .expect("current server must advertise PeerHello capabilities");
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
    assert!(caps.capabilities.contains(&"event-v2".to_owned()));

    shutdown_tx.send(()).unwrap();
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn peer_hello_returns_none_for_legacy_peer_without_kind_12() {
    let (peer, handle) = spawn_single_response_mock_peer(WireSyncResponse {
        error: Some("unknown sync request kind 12".to_owned()),
        ..Default::default()
    })
    .await;

    let transport = DirectTransport;
    let result = transport.peer_hello(&peer).await.unwrap();
    assert!(result.is_none());
    handle.await.unwrap();
}

#[tokio::test]
async fn peer_hello_rejects_incompatible_protocol_range() {
    let (peer, handle) = spawn_single_response_mock_peer(WireSyncResponse {
        peer_capabilities: Some(WirePeerCapabilities {
            protocol_version: 2,
            min_supported_protocol_version: 2,
            app_version: "2.0.0".to_owned(),
            max_event_schema_version: 3,
            storage_format_version: 3,
            capabilities: vec!["event-v3".to_owned()],
        }),
        ..Default::default()
    })
    .await;

    let transport = DirectTransport;
    let error = transport.peer_hello(&peer).await.unwrap_err();
    assert!(matches!(
        error,
        NetError::IncompatibleProtocol {
            local_version: 1,
            peer_version: 2,
            peer_min_version: 2,
            ref peer_app_version,
        } if peer_app_version == "2.0.0"
    ));
    assert!(error.to_string().contains("please update Chaft"));
    handle.await.unwrap();
}

#[test]
fn peer_hello_rejects_malformed_capabilities() {
    let base = WirePeerCapabilities {
        protocol_version: 1,
        min_supported_protocol_version: 1,
        app_version: "0.1.0".to_owned(),
        max_event_schema_version: 2,
        storage_format_version: 2,
        capabilities: vec!["event-v2".to_owned()],
    };

    for invalid in [
        WirePeerCapabilities {
            protocol_version: 1,
            min_supported_protocol_version: 2,
            ..base.clone()
        },
        WirePeerCapabilities {
            capabilities: (0..33).map(|idx| format!("cap-{idx}")).collect(),
            ..base.clone()
        },
        WirePeerCapabilities {
            app_version: "bad version with space".to_owned(),
            ..base.clone()
        },
        WirePeerCapabilities {
            capabilities: vec!["INVALID_UPPER".to_owned()],
            ..base
        },
    ] {
        assert!(
            matches!(
                validate_peer_capabilities(&invalid),
                Err(NetError::Protocol(_))
            ),
            "expected protocol error for malformed capabilities {invalid:?}"
        );
        assert!(matches!(
            parse_peer_hello_response(WireSyncResponse {
                peer_capabilities: Some(invalid),
                ..Default::default()
            }),
            Err(NetError::Protocol(_))
        ));
    }

    assert!(matches!(
        parse_peer_hello_response(WireSyncResponse::default()),
        Err(NetError::Protocol(_))
    ));
}
