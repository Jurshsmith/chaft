use std::{
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    thread,
};

use serde::Serialize;
use tokio::sync::oneshot;

use crate::envelope::{FfiError, ffi_error};

pub(crate) const MAX_CONCURRENT_HOSTED_PEERS: usize = 32;

static HOSTED_PEERS: OnceLock<Mutex<HashMap<String, RunningPeer>>> = OnceLock::new();
static HOSTED_PEER_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static HOSTED_PEER_ACTIVE_SLOTS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostedPeer {
    peer_id: String,
    endpoint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoppedPeer {
    peer_id: String,
    endpoint: String,
}

struct RunningPeer {
    endpoint: String,
    shutdown: oneshot::Sender<()>,
    thread: thread::JoinHandle<()>,
    _slot: HostedPeerSlotGuard,
}

pub(crate) struct HostedPeerSlotGuard;

impl Drop for HostedPeerSlotGuard {
    fn drop(&mut self) {
        HOSTED_PEER_ACTIVE_SLOTS.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(crate) fn acquire_hosted_peer_slot(
    limit_error_code: &'static str,
) -> Result<HostedPeerSlotGuard, FfiError> {
    let mut current = HOSTED_PEER_ACTIVE_SLOTS.load(Ordering::Acquire);
    loop {
        if current >= MAX_CONCURRENT_HOSTED_PEERS {
            return Err(ffi_error(
                limit_error_code,
                format!(
                    "hosted peer limit reached (max {MAX_CONCURRENT_HOSTED_PEERS} concurrent peers)"
                ),
            ));
        }
        match HOSTED_PEER_ACTIVE_SLOTS.compare_exchange_weak(
            current,
            current + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return Ok(HostedPeerSlotGuard),
            Err(observed) => current = observed,
        }
    }
}

pub(crate) fn next_hosted_peer_id(prefix: &'static str) -> String {
    format!(
        "{}-{}",
        prefix,
        HOSTED_PEER_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}

pub(crate) fn register_hosted_peer(
    peer_id: String,
    endpoint: String,
    shutdown: oneshot::Sender<()>,
    thread: thread::JoinHandle<()>,
    slot: HostedPeerSlotGuard,
    registry_error_code: &'static str,
) -> Result<HostedPeer, FfiError> {
    let mut registry = match hosted_peer_registry().lock() {
        Ok(guard) => guard,
        Err(_) => {
            let _ = shutdown.send(());
            let _ = thread.join();
            drop(slot);
            return Err(ffi_error(registry_error_code, "registry poisoned"));
        }
    };
    registry.insert(
        peer_id.clone(),
        RunningPeer {
            endpoint: endpoint.clone(),
            shutdown,
            thread,
            _slot: slot,
        },
    );

    Ok(HostedPeer { peer_id, endpoint })
}

pub(crate) fn stop_hosted_peer(peer_id: String) -> Result<StoppedPeer, FfiError> {
    let running = hosted_peer_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&peer_id)
        .ok_or_else(|| ffi_error("runtime_direct_peer_not_found", "peer is not running"))?;
    let endpoint = running.endpoint;
    let _ = running.shutdown.send(());
    running
        .thread
        .join()
        .map_err(|_| ffi_error("runtime_direct_peer_stop_failed", "peer thread panicked"))?;

    Ok(StoppedPeer { peer_id, endpoint })
}

fn hosted_peer_registry() -> &'static Mutex<HashMap<String, RunningPeer>> {
    HOSTED_PEERS.get_or_init(|| Mutex::new(HashMap::new()))
}
