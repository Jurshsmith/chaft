#![cfg(feature = "formal-trace")]

use std::{fs, path::PathBuf};

use chaft_identity::DeviceIdentity;
use chaft_net::{ChaftTransport, PeerAddress, PeerId};
use chaft_net_direct::SyncPeerStore;
use chaft_net_iroh::{IrohSyncPeer, IrohTransport, IrohTransportConfig, formal_trace};
use chaft_store::EventStore;
use chaft_types::{EventBody, SignableEvent, WorkspaceId};

fn trace_output_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHAFT_FORMAL_TRACE_OUT_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/formal-traces")
}

#[tokio::test]
async fn formal_trace_iroh_pool_emits_valid_green_trace() -> Result<(), Box<dyn std::error::Error>>
{
    let trace_path = trace_output_dir().join("iroh_pool.jsonl");
    formal_trace::set_output_path(&trace_path)?;

    let identity = DeviceIdentity::generate();
    let root = identity.sign_event(SignableEvent::new(
        WorkspaceId::new(),
        None,
        identity.device_id().clone(),
        EventBody::WorkspaceCreated {
            name: "Iroh Pool Trace".to_owned(),
        },
    ));
    let store1 = EventStore::open_in_memory()?;
    store1.append_event(&root)?;
    let server1 =
        IrohSyncPeer::bind(SyncPeerStore::new(store1), IrohTransportConfig::default()).await?;
    let server2 = IrohSyncPeer::bind(
        SyncPeerStore::new(EventStore::open_in_memory()?),
        IrohTransportConfig::default(),
    )
    .await?;

    let url1 = server1.endpoint_url();
    let url2 = server2.endpoint_url();
    let peer2 = PeerAddress {
        peer_id: PeerId("peer2".to_owned()),
        endpoint: url2.clone(),
    };
    let transport = IrohTransport::default();

    // 1. Task t1 connects to ep1 (cache limit = 1).
    let conn1 =
        formal_trace::scope_task("t1", transport.trace_acquire_connection(&url1, 1)).await?;

    // 2. Task t2 connects to ep2 (cache limit = 1) -> evicts ep1 while t1 is streaming on conn1!
    let conn2 =
        formal_trace::scope_task("t2", transport.trace_acquire_connection(&url2, 1)).await?;

    // 3. t1 completes its stream on evicted conn1 cleanly (proving eviction does not close active streams).
    let inv1 = formal_trace::scope_task(
        "t1",
        transport.trace_request_inventory_on_connection(&conn1),
    )
    .await?;
    assert_eq!(inv1, vec![root.event_id.0.clone()]);

    // 4. t2 completes its stream on conn2.
    let inv2 = formal_trace::scope_task(
        "t2",
        transport.trace_request_inventory_on_connection(&conn2),
    )
    .await?;
    assert!(inv2.is_empty());

    // 5. t1 hits cached ep2 via ChaftTransport::fetch_inventory.
    let inv2_hit = formal_trace::scope_task("t1", transport.fetch_inventory(&peer2)).await?;
    assert!(inv2_hit.is_empty());

    // 6. t2 grabs cached conn2, server2 closes, stream fails, and CAS removes ep2 from cache.
    let conn2_fail =
        formal_trace::scope_task("t2", transport.trace_acquire_connection(&url2, 1)).await?;
    server2.close().await?;
    let err_res = formal_trace::scope_task(
        "t2",
        transport.trace_request_inventory_on_connection(&conn2_fail),
    )
    .await;
    assert!(err_res.is_err());
    formal_trace::scope_task(
        "t2",
        transport
            .trace_remove_connection_if_same(conn2_fail.endpoint_key(), conn2_fail.stable_id()),
    )
    .await;

    // 7. t1 starts a connect to an unreachable endpoint and waits deterministically for AcquireGate
    //    before cancelling mid-dial via tokio::select!, then waits deterministically for AsyncCancel.
    let unreachable_peer = PeerAddress {
        peer_id: PeerId("ep3".to_owned()),
        endpoint: formal_trace::unreachable_endpoint_url_for_trace(),
    };
    let gate_seq = formal_trace::acquire_gate_count();
    let cancel_seq = formal_trace::async_cancel_count();
    formal_trace::scope_task("t1", async {
        let fut = transport.fetch_inventory(&unreachable_peer);
        tokio::pin!(fut);
        tokio::select! {
            _ = &mut fut => {}
            _ = formal_trace::wait_next_acquire_gate(gate_seq) => {}
        }
    })
    .await;

    formal_trace::wait_next_async_cancel(cancel_seq).await;
    server1.close().await?;

    formal_trace::flush();
    let contents = fs::read_to_string(&trace_path)?;
    assert!(!contents.lines().collect::<Vec<_>>().is_empty());
    Ok(())
}
