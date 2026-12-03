use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use chaft_net::{NetError, PeerAddress};
use iroh::{EndpointId, endpoint::Connection};
use tokio::sync::{Mutex, OwnedMutexGuard, Semaphore};

use crate::MAX_ACTIVE_IROH_STREAMS_PER_CONNECTION;

#[derive(Default)]
pub(crate) struct NativeConnectionCache {
    pub(crate) connections: HashMap<String, Connection>,
    order: VecDeque<String>,
    stream_semaphores: HashMap<usize, Arc<Semaphore>>,
}

impl NativeConnectionCache {
    pub(crate) fn live_connection(
        &mut self,
        endpoint: &str,
    ) -> (Option<(Connection, Arc<Semaphore>)>, bool) {
        let Some(connection) = self.connections.get(endpoint) else {
            return (None, false);
        };
        if connection.close_reason().is_none() {
            let connection = connection.clone();
            let semaphore = self.ensure_stream_semaphore(&connection);
            self.touch(endpoint);
            return (Some((connection, semaphore)), false);
        }

        self.remove(endpoint);
        (None, true)
    }

    pub(crate) fn insert(
        &mut self,
        endpoint: String,
        connection: Connection,
        max_cached_connections: usize,
    ) -> (Arc<Semaphore>, Vec<String>) {
        // Never call `connection.close(...)` on replace or eviction: live
        // streams already holding a `Connection` clone must keep running.
        self.remove(&endpoint);
        let semaphore = self.ensure_stream_semaphore(&connection);
        self.connections.insert(endpoint.clone(), connection);
        self.order.push_back(endpoint);

        let mut evicted = Vec::new();
        while self.connections.len() > max_cached_connections {
            let Some(candidate) = self.order.pop_front() else {
                break;
            };
            if let Some(evicted_connection) = self.connections.remove(&candidate) {
                self.prune_stream_semaphore_if_unreferenced(evicted_connection.stable_id());
                evicted.push(candidate);
            }
        }
        (semaphore, evicted)
    }

    pub(crate) fn remove(&mut self, endpoint: &str) {
        if let Some(connection) = self.connections.remove(endpoint) {
            self.prune_stream_semaphore_if_unreferenced(connection.stable_id());
        }
        self.order.retain(|candidate| candidate != endpoint);
    }

    pub(crate) fn remove_if_stable_id(&mut self, endpoint: &str, stable_id: usize) -> bool {
        let matches = self
            .connections
            .get(endpoint)
            .is_some_and(|connection| connection.stable_id() == stable_id);
        if matches {
            self.remove(endpoint);
            true
        } else {
            false
        }
    }

    fn ensure_stream_semaphore(&mut self, connection: &Connection) -> Arc<Semaphore> {
        self.stream_semaphores
            .entry(connection.stable_id())
            .or_insert_with(|| Arc::new(Semaphore::new(MAX_ACTIVE_IROH_STREAMS_PER_CONNECTION)))
            .clone()
    }

    fn prune_stream_semaphore_if_unreferenced(&mut self, stable_id: usize) {
        if !self
            .connections
            .values()
            .any(|connection| connection.stable_id() == stable_id)
        {
            self.stream_semaphores.remove(&stable_id);
        }
    }

    fn touch(&mut self, endpoint: &str) {
        self.order.retain(|candidate| candidate != endpoint);
        self.order.push_back(endpoint.to_owned());
    }
}

pub(crate) struct ConnectionGateGuard {
    endpoint: String,
    gate: Arc<Mutex<()>>,
    gates: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    connections: Arc<Mutex<NativeConnectionCache>>,
    _lock: Option<OwnedMutexGuard<()>>,
    #[cfg(feature = "formal-trace")]
    trace_task: String,
    #[cfg(feature = "formal-trace")]
    trace_ep: String,
    #[cfg(feature = "formal-trace")]
    trace_armed: bool,
}

#[cfg(feature = "formal-trace")]
struct WaitGateCancelGuard {
    task: String,
    ep: String,
    armed: bool,
}

#[cfg(feature = "formal-trace")]
impl Drop for WaitGateCancelGuard {
    fn drop(&mut self) {
        if self.armed {
            crate::formal_trace::emit_async_cancel(&self.task, &self.ep);
        }
    }
}

impl ConnectionGateGuard {
    pub(crate) async fn acquire(
        endpoint: String,
        gates: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
        connections: Arc<Mutex<NativeConnectionCache>>,
    ) -> Self {
        #[cfg(feature = "formal-trace")]
        let trace_task = crate::formal_trace::current_task_id();
        #[cfg(feature = "formal-trace")]
        let mut wait_guard = WaitGateCancelGuard {
            task: trace_task.clone(),
            ep: endpoint.clone(),
            armed: true,
        };
        let gate = {
            let mut map = gates.lock().await;
            map.entry(endpoint.clone())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        #[cfg(feature = "formal-trace")]
        {
            wait_guard.armed = false;
        }
        let mut guard = Self {
            #[cfg(feature = "formal-trace")]
            trace_task,
            #[cfg(feature = "formal-trace")]
            trace_ep: endpoint.clone(),
            #[cfg(feature = "formal-trace")]
            trace_armed: true,
            endpoint,
            gate: gate.clone(),
            gates,
            connections,
            _lock: None,
        };
        let lock = gate.lock_owned().await;
        guard._lock = Some(lock);
        guard
    }

    #[cfg(feature = "formal-trace")]
    pub(crate) fn disarm_trace(&mut self) {
        self.trace_armed = false;
    }
}

impl Drop for ConnectionGateGuard {
    fn drop(&mut self) {
        #[cfg(feature = "formal-trace")]
        if self.trace_armed {
            crate::formal_trace::emit_async_cancel(&self.trace_task, &self.trace_ep);
        }
        drop(self._lock.take());
        let endpoint = std::mem::take(&mut self.endpoint);
        if endpoint.is_empty() {
            return;
        }
        if let Ok(connections) = self.connections.try_lock() {
            if connections.connections.contains_key(&endpoint) {
                return;
            }
            drop(connections);
            if let Ok(mut gates) = self.gates.try_lock() {
                if let Some(entry) = gates.get(&endpoint)
                    && Arc::ptr_eq(entry, &self.gate)
                    && Arc::strong_count(entry) <= 2
                {
                    gates.remove(&endpoint);
                }
                return;
            }
        }
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let gates = self.gates.clone();
            let connections = self.connections.clone();
            let gate = self.gate.clone();
            handle.spawn(async move {
                let is_cached = {
                    let cache = connections.lock().await;
                    cache.connections.contains_key(&endpoint)
                };
                if is_cached {
                    return;
                }
                let mut map = gates.lock().await;
                if let Some(entry) = map.get(&endpoint)
                    && Arc::ptr_eq(entry, &gate)
                    && Arc::strong_count(entry) <= 2
                {
                    map.remove(&endpoint);
                }
            });
        }
    }
}

pub(crate) fn verify_peer_id_matches_endpoint_id(
    peer: &PeerAddress,
    expected: EndpointId,
) -> Result<(), NetError> {
    let raw = peer.peer_id.0.trim();
    if let Some(stripped) = raw.strip_prefix("iroh://") {
        let endpoint_part = stripped
            .split_once('?')
            .map(|(id, _)| id)
            .unwrap_or(stripped);
        let parsed = endpoint_part.parse::<EndpointId>().map_err(|error| {
            NetError::Protocol(format!(
                "invalid iroh peer_id '{}': {error}",
                peer.peer_id.0
            ))
        })?;
        if parsed != expected {
            return Err(NetError::Protocol(format!(
                "peer_id {parsed} does not match iroh endpoint id {expected}"
            )));
        }
        return Ok(());
    }
    if let Ok(parsed) = raw.parse::<EndpointId>()
        && parsed != expected
    {
        return Err(NetError::Protocol(format!(
            "peer_id {parsed} does not match iroh endpoint id {expected}"
        )));
    }
    Ok(())
}

pub(crate) fn verify_connection_remote_id(
    connection: &Connection,
    expected: EndpointId,
) -> Result<(), NetError> {
    let actual = connection.remote_id();
    if actual != expected {
        return Err(NetError::Protocol(format!(
            "authenticated iroh remote id {actual} does not match expected endpoint id {expected}"
        )));
    }
    Ok(())
}

pub(crate) fn should_evict_cached_connection_on_error(
    connection: &Connection,
    error: &NetError,
) -> bool {
    connection.close_reason().is_some()
        || matches!(error, NetError::Io(_))
        || matches!(error, NetError::Protocol(message) if message.contains("timed out"))
}
