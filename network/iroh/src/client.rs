use std::{
    collections::{BTreeSet, HashMap},
    env, fmt,
    sync::{Arc, Mutex as StdMutex, OnceLock},
};

use async_trait::async_trait;
use chaft_media::{
    BlobAvailability, BlobDescriptor, blob_hash, describe_blob, validate_blob_descriptor,
    validate_chunk_payload, validate_reassembled_blob,
};
use chaft_net::{ChaftTransport, NetError, PeerAddress, PeerId};
use chaft_net_direct::{
    AccessEnvelopeTransport, AuthorizedPublishTransport, BlobSyncTransport, DirectTransport,
    MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST, MAX_CHUNK_UPLOAD_BATCH_BYTES,
    MAX_FETCH_BLOB_HASHES_PER_REQUEST, MAX_FETCH_EVENT_IDS_PER_REQUEST, MAX_FRAME_LEN,
    MAX_INVENTORY_EVENT_IDS_PER_PULL, MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
    MAX_WHOLE_BLOB_UPLOAD_BATCH_BYTES, PreparedAccessEnvelopeExchange,
    RbsrTransport, build_publish_events_requests, prepare_join_request_fetch,
    prepare_join_request_submission, prepare_join_response_fetch, prepare_join_response_submission,
    prepare_scoped_join_response_fetch, rbsr_reconcile_request, request_sync_stream,
    response_error_may_be_oversized_response, validate_empty_ack_response,
    validate_fetch_blob_availability_response, validate_fetch_blobs_response,
    validate_fetch_events_response, validate_fetch_events_wire_response,
    validate_inventory_page_response, validate_inventory_response, validate_inventory_total_count,
    validate_rbsr_reconcile_response, validate_request_blob_hashes, validate_request_event_ids,
    validate_wire_workspace_id,
};
use chaft_types::{
    EventId, SignedEvent, SignedTrustSnapshot, WorkspaceId,
    direct_tcp_peer_endpoint_address_is_valid,
};
use chaft_wire::{
    WireBlobEnvelope, WireRbsrRange, WireRbsrRangeResult, WireSyncRequest, WireSyncResponse,
    encode_sync_request,
};
use iroh::{Endpoint, endpoint::Connection};
use tokio::{
    io::AsyncWriteExt,
    sync::{Mutex, Semaphore},
    time::timeout,
};

use crate::{pool::*, server::*, *};

impl IrohTransport {
    pub fn new(config: IrohTransportConfig) -> Self {
        Self {
            config,
            direct: DirectTransport,
            native_client_endpoint: Arc::new(Mutex::new(None)),
            native_connections: Arc::new(Mutex::new(NativeConnectionCache::default())),
            native_connection_gates: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn from_environment() -> Self {
        Self::new(IrohTransportConfig::from_environment())
    }

    /// Returns a process-shared transport for the current environment policy.
    /// Clones share the native endpoint and live-connection cache.
    pub fn shared_from_environment() -> Self {
        Self::shared_for_config(IrohTransportConfig::from_environment())
    }

    pub(crate) fn shared_for_config(config: IrohTransportConfig) -> Self {
        static TRANSPORTS: OnceLock<StdMutex<HashMap<IrohTransportConfig, IrohTransport>>> =
            OnceLock::new();

        let transports = TRANSPORTS.get_or_init(|| StdMutex::new(HashMap::new()));
        let mut transports = transports
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        transports
            .entry(config.clone())
            .or_insert_with(|| Self::new(config))
            .clone()
    }

    pub fn classify_endpoint(endpoint: &str) -> Result<IrohEndpointRoute, NetError> {
        let endpoint = endpoint.trim();
        if endpoint.is_empty() {
            return Err(NetError::Protocol("peer endpoint is empty".to_owned()));
        }

        if let Some(address) = endpoint.strip_prefix("direct+tcp://") {
            return Self::direct_tcp_route(address);
        }
        if let Some(address) = endpoint.strip_prefix("tcp://") {
            return Self::direct_tcp_route(address);
        }
        if endpoint.contains("://") {
            if endpoint.starts_with("iroh+relay://") || endpoint.starts_with("relay://") {
                return Ok(IrohEndpointRoute::PublicRelay {
                    endpoint: endpoint.to_owned(),
                });
            }
            if endpoint.starts_with("iroh+discovery://") || endpoint.starts_with("discovery://") {
                return Ok(IrohEndpointRoute::PublicDiscovery {
                    endpoint: endpoint.to_owned(),
                });
            }
            if endpoint.starts_with("iroh://") {
                return Ok(IrohEndpointRoute::NativeIroh {
                    endpoint: endpoint.to_owned(),
                });
            }
            let scheme = endpoint
                .split_once("://")
                .map(|(scheme, _)| scheme)
                .unwrap_or(endpoint);
            return Err(NetError::Protocol(format!(
                "unsupported peer endpoint scheme: {scheme}"
            )));
        }

        Self::direct_tcp_route(endpoint)
    }

    fn direct_tcp_route(address: &str) -> Result<IrohEndpointRoute, NetError> {
        let address = address.trim();
        if !direct_tcp_peer_endpoint_address_is_valid(address) {
            return Err(NetError::Protocol(
                "direct TCP endpoint must be host:port with nonzero numeric port".to_owned(),
            ));
        }
        Ok(IrohEndpointRoute::DirectTcp {
            address: address.to_owned(),
        })
    }

    fn resolve_peer(&self, peer: &PeerAddress) -> Result<ResolvedPeer, NetError> {
        match Self::classify_endpoint(&peer.endpoint)? {
            IrohEndpointRoute::DirectTcp { address } => self.direct_tcp_peer(peer, &address),
            IrohEndpointRoute::NativeIroh { endpoint } => {
                let native_peer = parse_native_endpoint(&endpoint, &self.config)?;
                verify_peer_id_matches_endpoint_id(peer, native_peer.addr.id)?;
                Ok(ResolvedPeer::NativeIroh {
                    endpoint: native_peer.endpoint,
                })
            }
            IrohEndpointRoute::PublicRelay { .. } => {
                if !self.config.allow_public_relays {
                    return Err(NetError::Unavailable(
                        "iroh public relay endpoints are disabled",
                    ));
                }
                Err(NetError::Unavailable(
                    "native iroh relay backend is not linked yet",
                ))
            }
            IrohEndpointRoute::PublicDiscovery { .. } => {
                if !self.config.allow_public_discovery {
                    return Err(NetError::Unavailable(
                        "iroh public discovery endpoints are disabled",
                    ));
                }
                Err(NetError::Unavailable(
                    "native iroh discovery backend is not linked yet",
                ))
            }
        }
    }

    fn direct_tcp_peer(&self, peer: &PeerAddress, address: &str) -> Result<ResolvedPeer, NetError> {
        if !self.config.allow_direct_tcp_bridge {
            return Err(NetError::Unavailable("direct TCP bridge is disabled"));
        }
        let address = address.trim();
        if address.is_empty() {
            return Err(NetError::Protocol(
                "direct TCP endpoint is empty".to_owned(),
            ));
        }

        Ok(ResolvedPeer::DirectTcp(PeerAddress {
            peer_id: PeerId(peer.peer_id.0.clone()),
            endpoint: address.to_owned(),
        }))
    }

    async fn native_request(
        &self,
        endpoint: &str,
        request: WireSyncRequest,
    ) -> Result<WireSyncResponse, NetError> {
        self.request_native_endpoint(endpoint, request).await
    }

    pub(crate) async fn native_client_endpoint(&self) -> Result<Endpoint, NetError> {
        let mut endpoint = self.native_client_endpoint.lock().await;
        if let Some(existing) = endpoint.as_ref()
            && !existing.is_closed()
        {
            return Ok(existing.clone());
        }

        let bound = bind_native_endpoint(&self.config).await?;
        *endpoint = Some(bound.clone());
        Ok(bound)
    }

    async fn request_native_endpoint(
        &self,
        endpoint: &str,
        request: WireSyncRequest,
    ) -> Result<WireSyncResponse, NetError> {
        let parsed = parse_native_endpoint(endpoint, &self.config)?;
        let endpoint_key = parsed.endpoint.clone();
        let (connection, stream_semaphore) = self.native_connection_and_semaphore(parsed).await?;
        let response = self
            .request_native_connection_stream(&connection, &stream_semaphore, request)
            .await;
        if let Err(error) = &response
            && should_evict_cached_connection_on_error(&connection, error)
        {
            self.remove_native_connection_if_same(&endpoint_key, connection.stable_id())
                .await;
        }
        response
    }

    async fn native_connection_and_semaphore(
        &self,
        parsed: ParsedNativeEndpoint,
    ) -> Result<(Connection, Arc<Semaphore>), NetError> {
        self.native_connection_with_semaphore_and_limit(parsed, MAX_CACHED_IROH_PEER_CONNECTIONS)
            .await
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) async fn native_connection_with_cache_limit(
        &self,
        parsed: ParsedNativeEndpoint,
        max_cached_connections: usize,
    ) -> Result<Connection, NetError> {
        self.native_connection_with_semaphore_and_limit(parsed, max_cached_connections)
            .await
            .map(|(connection, _)| connection)
    }

    async fn native_connection_with_semaphore_and_limit(
        &self,
        parsed: ParsedNativeEndpoint,
        max_cached_connections: usize,
    ) -> Result<(Connection, Arc<Semaphore>), NetError> {
        if max_cached_connections == 0 {
            return Err(NetError::Protocol(
                "native Iroh connection cache limit must be greater than zero".to_owned(),
            ));
        }

        let expected_id = parsed.addr.id;
        if let Some((connection, semaphore)) =
            self.cached_live_native_connection(&parsed.endpoint).await
        {
            #[cfg(feature = "formal-trace")]
            crate::formal_trace::emit_start_request(&parsed.endpoint, true);
            verify_connection_remote_id(&connection, expected_id)?;
            return Ok((connection, semaphore));
        }
        #[cfg(feature = "formal-trace")]
        crate::formal_trace::emit_start_request(&parsed.endpoint, false);

        let endpoint_key = parsed.endpoint.clone();
        let mut _gate_guard = ConnectionGateGuard::acquire(
            endpoint_key.clone(),
            self.native_connection_gates.clone(),
            self.native_connections.clone(),
        )
        .await;
        if let Some((connection, semaphore)) =
            self.cached_live_native_connection(&endpoint_key).await
        {
            #[cfg(feature = "formal-trace")]
            {
                _gate_guard.disarm_trace();
                crate::formal_trace::emit_acquire_gate(&endpoint_key, true);
            }
            verify_connection_remote_id(&connection, expected_id)?;
            return Ok((connection, semaphore));
        }
        #[cfg(feature = "formal-trace")]
        crate::formal_trace::emit_acquire_gate(&endpoint_key, false);

        let local = self.native_client_endpoint().await?;
        let connection = match timeout(
            NATIVE_IROH_HANDSHAKE_TIMEOUT,
            local.connect(parsed.addr, CHAFT_SYNC_ALPN),
        )
        .await
        {
            Ok(Ok(connection)) => connection,
            Ok(Err(error)) => {
                #[cfg(feature = "formal-trace")]
                {
                    _gate_guard.disarm_trace();
                    crate::formal_trace::emit_connect_fail(&endpoint_key);
                }
                return Err(NetError::Io(error.to_string()));
            }
            Err(_) => {
                #[cfg(feature = "formal-trace")]
                {
                    _gate_guard.disarm_trace();
                    crate::formal_trace::emit_connect_fail(&endpoint_key);
                }
                return Err(native_iroh_timeout_error("connect"));
            }
        };
        if let Err(error) = verify_connection_remote_id(&connection, expected_id) {
            #[cfg(feature = "formal-trace")]
            {
                _gate_guard.disarm_trace();
                crate::formal_trace::emit_connect_fail(&endpoint_key);
            }
            connection.close(0u8.into(), b"remote id mismatch");
            return Err(error);
        }

        let (semaphore, evicted_endpoints) = {
            let mut connections = self.native_connections.lock().await;
            connections.insert(
                endpoint_key.clone(),
                connection.clone(),
                max_cached_connections,
            )
        };
        #[cfg(feature = "formal-trace")]
        {
            _gate_guard.disarm_trace();
            crate::formal_trace::emit_connect_success(
                &endpoint_key,
                connection.stable_id(),
                &evicted_endpoints,
            );
        }
        for endpoint in evicted_endpoints {
            self.remove_native_connection_gate(&endpoint).await;
        }
        Ok((connection, semaphore))
    }

    async fn cached_live_native_connection(
        &self,
        endpoint: &str,
    ) -> Option<(Connection, Arc<Semaphore>)> {
        let (entry, remove_gate) = {
            let mut connections = self.native_connections.lock().await;
            connections.live_connection(endpoint)
        };
        if remove_gate {
            self.remove_native_connection_gate(endpoint).await;
        }
        entry
    }

    pub(crate) async fn remove_native_connection_if_same(&self, endpoint: &str, stable_id: usize) {
        let removed = {
            let mut connections = self.native_connections.lock().await;
            connections.remove_if_stable_id(endpoint, stable_id)
        };
        #[cfg(feature = "formal-trace")]
        crate::formal_trace::emit_remove_if_same(endpoint, stable_id, removed);
        if removed {
            self.remove_native_connection_gate(endpoint).await;
        }
    }

    async fn remove_native_connection_gate(&self, endpoint: &str) {
        let mut gates = self.native_connection_gates.lock().await;
        if let Some(gate) = gates.get(endpoint)
            && Arc::strong_count(gate) == 1
        {
            gates.remove(endpoint);
        }
    }

    pub(crate) async fn request_native_connection_stream(
        &self,
        connection: &Connection,
        stream_semaphore: &Arc<Semaphore>,
        request: WireSyncRequest,
    ) -> Result<WireSyncResponse, NetError> {
        let result = async {
            let _stream_permit = timeout(
                NATIVE_IROH_HANDSHAKE_TIMEOUT,
                stream_semaphore.clone().acquire_owned(),
            )
            .await
            .map_err(|_| native_iroh_timeout_error("acquire stream permit"))?
            .map_err(|error| NetError::Io(error.to_string()))?;

            let (send, recv) = timeout(NATIVE_IROH_HANDSHAKE_TIMEOUT, connection.open_bi())
                .await
                .map_err(|_| native_iroh_timeout_error("open bidirectional stream"))?
                .map_err(|error| NetError::Io(error.to_string()))?;
            let mut stream = IrohBiStream::new(send, recv);
            let response = request_sync_stream(&mut stream, request).await;
            if response.is_ok() {
                stream
                    .shutdown()
                    .await
                    .map_err(|error| NetError::Io(error.to_string()))?;
            }
            response
        }
        .await;
        #[cfg(feature = "formal-trace")]
        crate::formal_trace::emit_stream_outcome(connection.stable_id(), result.is_ok());
        result
    }

    #[cfg(feature = "formal-trace")]
    pub async fn trace_acquire_connection(
        &self,
        endpoint: &str,
        max_cached_connections: usize,
    ) -> Result<crate::formal_trace::TraceConnectionHandle, NetError> {
        let parsed = parse_native_endpoint(endpoint, &self.config)?;
        let ep = parsed.endpoint.clone();
        let (conn, sem) = self
            .native_connection_with_semaphore_and_limit(parsed, max_cached_connections)
            .await?;
        Ok(crate::formal_trace::TraceConnectionHandle {
            conn,
            sem,
            endpoint: ep,
        })
    }

    #[cfg(feature = "formal-trace")]
    pub async fn trace_request_inventory_on_connection(
        &self,
        handle: &crate::formal_trace::TraceConnectionHandle,
    ) -> Result<Vec<String>, NetError> {
        let req = inventory_after_rowid_request(None, 0, 10);
        self.request_native_connection_stream(&handle.conn, &handle.sem, req)
            .await
            .map(|resp| resp.event_ids)
    }

    #[cfg(feature = "formal-trace")]
    pub async fn trace_remove_connection_if_same(&self, endpoint: &str, stable_id: usize) {
        self.remove_native_connection_if_same(endpoint, stable_id)
            .await;
    }

    async fn native_fetch_inventory_paged(
        &self,
        endpoint: &str,
        workspace_id: Option<&WorkspaceId>,
    ) -> Result<Vec<EventId>, NetError> {
        if let Some(workspace_id) = workspace_id {
            validate_wire_workspace_id("inventory", &workspace_id.0)?;
        }

        let mut start_index = 0usize;
        let mut cursor: Option<u64> = Some(0);
        let mut event_ids = Vec::new();
        let mut seen = BTreeSet::new();

        loop {
            let request = match cursor {
                Some(after_rowid) => inventory_after_rowid_request(
                    workspace_id,
                    after_rowid,
                    MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
                ),
                None => inventory_request(
                    workspace_id,
                    Some(start_index),
                    Some(MAX_INVENTORY_EVENT_IDS_PER_RESPONSE),
                ),
            };
            let mut response = self.native_request(endpoint, request).await?;
            response_error(response.error.take())?;
            validate_inventory_response(&response)?;
            let Some(total_count) = response.inventory_total_count else {
                return Ok(response.event_ids.into_iter().map(EventId).collect());
            };
            let total_count = validate_inventory_total_count(total_count)?;
            validate_inventory_page_response(&response, MAX_INVENTORY_EVENT_IDS_PER_RESPONSE)?;
            if cursor.is_none()
                && start_index.saturating_add(response.event_ids.len()) > total_count
            {
                return Err(NetError::Protocol(
                    "peer returned inventory page past total count".to_owned(),
                ));
            }
            if event_ids.len().saturating_add(response.event_ids.len())
                > MAX_INVENTORY_EVENT_IDS_PER_PULL
            {
                return Err(NetError::Protocol(format!(
                    "peer returned inventory exceeding max pull budget {MAX_INVENTORY_EVENT_IDS_PER_PULL}"
                )));
            }

            let page_len = response.event_ids.len();
            for event_id in response.event_ids {
                if !seen.insert(event_id.clone()) {
                    return Err(NetError::Protocol(format!(
                        "peer returned duplicate inventory event id {event_id}"
                    )));
                }
                event_ids.push(EventId(event_id));
            }

            if let Some(next_cursor) = response.inventory_next_cursor {
                if page_len == 0 {
                    return Err(NetError::Protocol(
                        "peer returned empty inventory page with next cursor".to_owned(),
                    ));
                }
                if let Some(prev_cursor) = cursor
                    && next_cursor <= prev_cursor
                {
                    return Err(NetError::Protocol(
                        "peer returned non-advancing inventory cursor".to_owned(),
                    ));
                }
                cursor = Some(next_cursor);
                continue;
            }

            if event_ids.len() >= total_count {
                return Ok(event_ids);
            }
            if cursor == Some(0) && page_len > 0 {
                cursor = None;
                start_index = page_len;
                continue;
            }
            if cursor.is_some() {
                return Ok(event_ids);
            }
            if page_len == 0 {
                return Err(NetError::Protocol(
                    "peer returned empty inventory page before total count".to_owned(),
                ));
            }
            start_index = start_index.saturating_add(page_len);
        }
    }

    async fn native_fetch_events_batched(
        &self,
        endpoint: &str,
        event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        let event_ids = deduplicate_event_ids(event_ids);
        let mut pending = event_ids
            .chunks(MAX_FETCH_EVENT_IDS_PER_REQUEST)
            .rev()
            .map(|chunk| chunk.to_vec())
            .collect::<Vec<_>>();
        let mut events = Vec::new();

        while let Some(batch) = pending.pop() {
            match self.native_fetch_events_once(endpoint, batch.clone()).await {
                Ok(mut fetched) => events.append(&mut fetched),
                Err(error)
                    if batch.len() > 1 && response_error_may_be_oversized_response(&error) =>
                {
                    let mid = batch.len() / 2;
                    pending.push(batch[mid..].to_vec());
                    pending.push(batch[..mid].to_vec());
                }
                Err(error) => return Err(error),
            }
        }

        Ok(events)
    }

    async fn native_fetch_events_once(
        &self,
        endpoint: &str,
        event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        if event_ids.is_empty() {
            return Ok(Vec::new());
        }

        validate_request_event_ids(event_ids.iter().map(|event_id| event_id.0.as_str()))?;
        let requested = event_ids.iter().cloned().collect::<BTreeSet<_>>();
        let mut response = self
            .native_request(endpoint, fetch_events_request(event_ids))
            .await?;
        response_error(response.error.take())?;
        validate_fetch_events_wire_response(&response, requested.len())?;
        let events = decode_events(response.event_envelopes, response.events)?;
        validate_fetch_events_response(&events, &requested)?;
        Ok(events)
    }

    async fn native_put_blob_envelopes_batched(
        &self,
        endpoint: &str,
        envelopes: Vec<WireBlobEnvelope>,
    ) -> Result<(), NetError> {
        let base_bytes = encode_sync_request(&put_blob_envelopes_request(Vec::new())).len();
        let mut batch = Vec::new();
        let mut batch_bytes = base_bytes;

        for envelope in envelopes {
            let envelope_bytes =
                encode_sync_request(&put_blob_envelopes_request(vec![envelope.clone()]))
                    .len()
                    .saturating_sub(base_bytes);
            let single_frame_bytes = base_bytes.saturating_add(envelope_bytes);
            if single_frame_bytes > MAX_FRAME_LEN {
                return Err(NetError::Protocol(format!(
                    "blob upload frame length {single_frame_bytes} exceeds max {MAX_FRAME_LEN}"
                )));
            }

            if !batch.is_empty()
                && (batch.len() >= MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST
                    || batch_bytes.saturating_add(envelope_bytes)
                        > MAX_WHOLE_BLOB_UPLOAD_BATCH_BYTES)
            {
                let mut response = self
                    .native_request(
                        endpoint,
                        put_blob_envelopes_request(std::mem::take(&mut batch)),
                    )
                    .await?;
                response_error(response.error.take())?;
                validate_empty_ack_response(&response)?;
                batch_bytes = base_bytes;
            }

            batch_bytes = batch_bytes.saturating_add(envelope_bytes);
            batch.push(envelope);
        }

        if !batch.is_empty() {
            let mut response = self
                .native_request(endpoint, put_blob_envelopes_request(batch))
                .await?;
            response_error(response.error.take())?;
            validate_empty_ack_response(&response)?;
        }

        Ok(())
    }

    async fn native_fetch_blobs_responses_batched(
        &self,
        endpoint: &str,
        hashes: Vec<String>,
    ) -> Result<Vec<WireSyncResponse>, NetError> {
        let hashes = deduplicate_strings(hashes);
        let mut pending = hashes
            .chunks(MAX_FETCH_BLOB_HASHES_PER_REQUEST)
            .rev()
            .map(|chunk| chunk.to_vec())
            .collect::<Vec<_>>();
        let mut responses = Vec::new();

        while let Some(batch) = pending.pop() {
            match self
                .native_fetch_blobs_response_once(endpoint, batch.clone())
                .await
            {
                Ok(response) => responses.push(response),
                Err(error)
                    if batch.len() > 1 && response_error_may_be_oversized_response(&error) =>
                {
                    let mid = batch.len() / 2;
                    pending.push(batch[mid..].to_vec());
                    pending.push(batch[..mid].to_vec());
                }
                Err(error)
                    if batch.len() == 1 && response_error_may_be_oversized_response(&error) =>
                {
                    // Single oversized whole blob: let chunked blob fetch handle it without
                    // dropping the other blobs in this batch.
                    continue;
                }
                Err(error) => return Err(error),
            }
        }

        Ok(responses)
    }

    async fn native_fetch_blobs_response_once(
        &self,
        endpoint: &str,
        hashes: Vec<String>,
    ) -> Result<WireSyncResponse, NetError> {
        if hashes.is_empty() {
            return Ok(WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: Vec::new(),
            });
        }

        validate_request_blob_hashes(&hashes)?;
        let requested = hashes.iter().cloned().collect::<BTreeSet<_>>();
        let mut response = self
            .native_request(endpoint, fetch_blobs_request(hashes))
            .await?;
        response_error(response.error.take())?;
        validate_fetch_blobs_response(&response, &requested)?;
        Ok(response)
    }

    async fn native_fetch_blob_availability_responses_batched(
        &self,
        endpoint: &str,
        hashes: Vec<String>,
    ) -> Result<Vec<WireSyncResponse>, NetError> {
        let hashes = deduplicate_strings(hashes);
        let mut pending = hashes
            .chunks(MAX_FETCH_BLOB_HASHES_PER_REQUEST)
            .rev()
            .map(|chunk| chunk.to_vec())
            .collect::<Vec<_>>();
        let mut responses = Vec::new();

        while let Some(batch) = pending.pop() {
            match self
                .native_fetch_blob_availability_response_once(endpoint, batch.clone())
                .await
            {
                Ok(response) => responses.push(response),
                Err(error)
                    if batch.len() > 1 && response_error_may_be_oversized_response(&error) =>
                {
                    let mid = batch.len() / 2;
                    pending.push(batch[mid..].to_vec());
                    pending.push(batch[..mid].to_vec());
                }
                Err(error)
                    if batch.len() == 1 && response_error_may_be_oversized_response(&error) =>
                {
                    // Single oversized whole blob: let chunked blob fetch handle it without
                    // dropping the other blobs in this batch.
                    continue;
                }
                Err(error) => return Err(error),
            }
        }

        Ok(responses)
    }

    async fn native_fetch_blob_availability_response_once(
        &self,
        endpoint: &str,
        hashes: Vec<String>,
    ) -> Result<WireSyncResponse, NetError> {
        if hashes.is_empty() {
            return Ok(WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: Vec::new(),
            });
        }

        validate_request_blob_hashes(&hashes)?;
        let requested = hashes.iter().cloned().collect::<BTreeSet<_>>();
        let mut response = self
            .native_request(endpoint, fetch_blob_availability_request(hashes))
            .await?;
        response_error(response.error.take())?;
        validate_fetch_blob_availability_response(&response, &requested)?;
        Ok(response)
    }

    pub async fn submit_join_request(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        request: Vec<u8>,
    ) -> Result<(), NetError> {
        let exchange = prepare_join_request_submission(workspace_id, &request)?;
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .submit_join_request(&peer, workspace_id, request)
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => self
                .execute_native_access_envelope_exchange(&endpoint, exchange)
                .await
                .map(|_| ()),
        }
    }

    pub async fn submit_join_response(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        response_package: Vec<u8>,
    ) -> Result<(), NetError> {
        let exchange = prepare_join_response_submission(workspace_id, &response_package)?;
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .submit_join_response(&peer, workspace_id, response_package)
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => self
                .execute_native_access_envelope_exchange(&endpoint, exchange)
                .await
                .map(|_| ()),
        }
    }

    pub async fn fetch_join_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        let exchange = prepare_join_request_fetch(workspace_id, max_entries)?;
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .fetch_join_requests(&peer, workspace_id, max_entries)
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                self.execute_native_access_envelope_exchange(&endpoint, exchange)
                    .await
            }
        }
    }

    pub async fn fetch_join_responses(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        let exchange = prepare_join_response_fetch(workspace_id, max_entries)?;
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .fetch_join_responses(&peer, workspace_id, max_entries)
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                self.execute_native_access_envelope_exchange(&endpoint, exchange)
                    .await
            }
        }
    }

    pub async fn fetch_join_responses_for_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        request_ids: Vec<String>,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        let Some(exchange) =
            prepare_scoped_join_response_fetch(workspace_id, &request_ids, max_entries)?
        else {
            return Ok(Vec::new());
        };
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .fetch_join_responses_for_requests(
                        &peer,
                        workspace_id,
                        request_ids,
                        max_entries,
                    )
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                self.execute_native_access_envelope_exchange(&endpoint, exchange)
                    .await
            }
        }
    }

    async fn execute_native_access_envelope_exchange(
        &self,
        endpoint: &str,
        exchange: PreparedAccessEnvelopeExchange,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        let response = self
            .native_request(endpoint, exchange.wire_request())
            .await?;
        exchange.validate_response(response)
    }
}

pub(crate) fn deduplicate_event_ids(event_ids: Vec<EventId>) -> Vec<EventId> {
    let mut seen = BTreeSet::new();
    event_ids
        .into_iter()
        .filter(|event_id| seen.insert(event_id.clone()))
        .collect()
}

pub(crate) fn deduplicate_strings(values: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    values
        .into_iter()
        .filter(|value| seen.insert(value.clone()))
        .collect()
}

pub(crate) fn whole_blob_upload_envelopes(
    blobs: Vec<Vec<u8>>,
) -> (Vec<WireBlobEnvelope>, Vec<String>) {
    let mut seen = BTreeSet::new();
    let mut envelopes = Vec::new();
    let mut hashes = Vec::new();
    for bytes in blobs {
        let hash = blob_hash(&bytes);
        if seen.insert(hash.clone()) {
            hashes.push(hash.clone());
            envelopes.push(WireBlobEnvelope { hash, bytes });
        }
    }
    (envelopes, hashes)
}

pub(crate) fn validate_native_chunk_upload_single_frame_lengths(
    descriptor: &BlobDescriptor,
    bytes: &[u8],
) -> Result<(), NetError> {
    let base_bytes = encode_sync_request(&put_blob_chunks_request(descriptor, Vec::new())).len();
    if base_bytes > MAX_FRAME_LEN {
        return Err(NetError::Protocol(format!(
            "chunk upload frame length {base_bytes} exceeds max {MAX_FRAME_LEN}"
        )));
    }

    for (chunk_hash, chunk) in descriptor
        .chunk_hashes
        .iter()
        .zip(bytes.chunks(descriptor.chunk_size))
    {
        let envelope = WireBlobEnvelope {
            hash: chunk_hash.clone(),
            bytes: chunk.to_vec(),
        };
        let frame_len =
            encode_sync_request(&put_blob_chunks_request(descriptor, vec![envelope])).len();
        if frame_len > MAX_FRAME_LEN {
            return Err(NetError::Protocol(format!(
                "chunk upload frame length {frame_len} exceeds max {MAX_FRAME_LEN}"
            )));
        }
    }

    Ok(())
}

impl fmt::Debug for IrohTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IrohTransport")
            .field("config", &self.config)
            .field("direct", &self.direct)
            .finish_non_exhaustive()
    }
}

impl Default for IrohTransport {
    fn default() -> Self {
        Self::new(IrohTransportConfig::default())
    }
}

impl Default for IrohTransportConfig {
    fn default() -> Self {
        Self {
            allow_public_relays: false,
            allow_public_discovery: false,
            allow_direct_tcp_bridge: true,
        }
    }
}

impl IrohTransportConfig {
    pub fn from_environment() -> Self {
        Self::from_env_lookup(|key| env::var(key).ok())
    }

    pub(crate) fn from_env_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            allow_public_relays: lookup(CHAFT_IROH_ALLOW_PUBLIC_RELAYS_ENV)
                .is_some_and(|value| parse_env_enabled_flag(&value)),
            allow_public_discovery: lookup(CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY_ENV)
                .is_some_and(|value| parse_env_enabled_flag(&value)),
            allow_direct_tcp_bridge: !lookup(CHAFT_IROH_DISABLE_DIRECT_TCP_BRIDGE_ENV)
                .is_some_and(|value| parse_env_enabled_flag(&value)),
        }
    }
}

pub(crate) fn parse_env_enabled_flag(value: &str) -> bool {
    if value.len() > IROH_POLICY_ENV_FLAG_MAX_BYTES {
        return false;
    }

    let value = value.trim();
    value == "1"
        || value.eq_ignore_ascii_case("true")
        || value.eq_ignore_ascii_case("yes")
        || value.eq_ignore_ascii_case("on")
}

#[derive(Debug, Clone)]
pub(crate) enum ResolvedPeer {
    DirectTcp(PeerAddress),
    NativeIroh { endpoint: String },
}

#[async_trait]
impl ChaftTransport for IrohTransport {
    async fn connect(&self, peer: PeerAddress) -> Result<(), NetError> {
        match self.resolve_peer(&peer)? {
            ResolvedPeer::DirectTcp(peer) => self.direct.connect(peer).await,
            ResolvedPeer::NativeIroh { endpoint } => {
                let mut response = self
                    .native_request(&endpoint, inventory_request(None, Some(0), Some(0)))
                    .await?;
                response_error(response.error.take())?;
                validate_inventory_response(&response)?;
                validate_inventory_page_response(&response, 0)
            }
        }
    }

    async fn fetch_inventory(&self, peer: &PeerAddress) -> Result<Vec<EventId>, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => self.direct.fetch_inventory(&peer).await,
            ResolvedPeer::NativeIroh { endpoint } => {
                self.native_fetch_inventory_paged(&endpoint, None).await
            }
        }
    }

    async fn fetch_workspace_inventory(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<EventId>, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .fetch_workspace_inventory(&peer, workspace_id)
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                self.native_fetch_inventory_paged(&endpoint, Some(workspace_id))
                    .await
            }
        }
    }

    async fn publish_event(&self, peer: &PeerAddress, event: SignedEvent) -> Result<(), NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => self.direct.publish_event(&peer, event).await,
            ResolvedPeer::NativeIroh { endpoint } => {
                for request in build_publish_events_requests(vec![event], Vec::new(), Vec::new())? {
                    let mut response = self.native_request(&endpoint, request).await?;
                    response_error(response.error.take())?;
                    validate_empty_ack_response(&response)?;
                }
                Ok(())
            }
        }
    }

    async fn fetch_events(
        &self,
        peer: &PeerAddress,
        event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => self.direct.fetch_events(&peer, event_ids).await,
            ResolvedPeer::NativeIroh { endpoint } => {
                self.native_fetch_events_batched(&endpoint, event_ids).await
            }
        }
    }
}

#[async_trait]
impl AccessEnvelopeTransport for IrohTransport {
    async fn submit_join_request(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        request: Vec<u8>,
    ) -> Result<(), NetError> {
        IrohTransport::submit_join_request(self, peer, workspace_id, request).await
    }

    async fn submit_join_response(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        response_package: Vec<u8>,
    ) -> Result<(), NetError> {
        IrohTransport::submit_join_response(self, peer, workspace_id, response_package).await
    }

    async fn fetch_join_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        IrohTransport::fetch_join_requests(self, peer, workspace_id, max_entries).await
    }

    async fn fetch_join_responses(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        IrohTransport::fetch_join_responses(self, peer, workspace_id, max_entries).await
    }

    async fn fetch_join_responses_for_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        request_ids: Vec<String>,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        IrohTransport::fetch_join_responses_for_requests(
            self,
            peer,
            workspace_id,
            request_ids,
            max_entries,
        )
        .await
    }
}

#[async_trait]
impl AuthorizedPublishTransport for IrohTransport {
    async fn publish_events_with_authorization(
        &self,
        peer: &PeerAddress,
        events: Vec<SignedEvent>,
        authorization_events: Vec<SignedEvent>,
        authorization_snapshots: Vec<SignedTrustSnapshot>,
    ) -> Result<(), NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .publish_events_with_authorization(
                        &peer,
                        events,
                        authorization_events,
                        authorization_snapshots,
                    )
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                for request in build_publish_events_requests(
                    events,
                    authorization_events,
                    authorization_snapshots,
                )? {
                    let mut response = self.native_request(&endpoint, request).await?;
                    response_error(response.error.take())?;
                    validate_empty_ack_response(&response)?;
                }
                Ok(())
            }
        }
    }
}

#[async_trait]
impl BlobSyncTransport for IrohTransport {
    async fn put_blobs(
        &self,
        peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => self.direct.put_blobs(&peer, blobs).await,
            ResolvedPeer::NativeIroh { endpoint } => {
                let (envelopes, blob_hashes) = whole_blob_upload_envelopes(blobs);
                self.native_put_blob_envelopes_batched(&endpoint, envelopes)
                    .await?;
                Ok(blob_hashes)
            }
        }
    }

    async fn fetch_blobs(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => self.direct.fetch_blobs(&peer, hashes).await,
            ResolvedPeer::NativeIroh { endpoint } => {
                let mut blobs = HashMap::new();
                for response in self
                    .native_fetch_blobs_responses_batched(&endpoint, hashes)
                    .await?
                {
                    blobs.extend(
                        response
                            .blobs
                            .into_iter()
                            .map(|blob| (blob.hash, blob.bytes)),
                    );
                }
                Ok(blobs)
            }
        }
    }

    async fn fetch_blob_availabilities(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct.fetch_blob_availabilities(&peer, hashes).await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                let mut availabilities = HashMap::new();
                for response in self
                    .native_fetch_blob_availability_responses_batched(&endpoint, hashes)
                    .await?
                {
                    let response_availabilities = response
                        .blob_availability
                        .into_iter()
                        .map(wire_to_availability)
                        .map(|availability| availability.map(|value| (value.hash.clone(), value)))
                        .collect::<Result<HashMap<_, _>, _>>()?;
                    availabilities.extend(response_availabilities);
                }
                Ok(availabilities)
            }
        }
    }

    async fn put_blob_chunked(
        &self,
        peer: &PeerAddress,
        bytes: Vec<u8>,
        chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct.put_blob_chunked(&peer, bytes, chunk_size).await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                let descriptor = describe_blob(&bytes, chunk_size);
                validate_blob_descriptor(&descriptor)
                    .map_err(|error| NetError::Protocol(error.to_string()))?;
                validate_native_chunk_upload_single_frame_lengths(&descriptor, &bytes)?;
                let mut response = self
                    .native_request(&endpoint, put_blob_manifest_request(&descriptor))
                    .await?;
                response_error(response.error.take())?;
                validate_empty_ack_response(&response)?;

                let availability_response = self
                    .native_fetch_blob_availability_response_once(
                        &endpoint,
                        vec![descriptor.hash.clone()],
                    )
                    .await?;
                let availability = availability_response
                    .blob_availability
                    .into_iter()
                    .find(|availability| availability.hash == descriptor.hash)
                    .map(wire_to_availability)
                    .transpose()?;
                if availability
                    .as_ref()
                    .is_some_and(|availability| availability.has_whole_blob)
                {
                    return Ok(descriptor);
                }
                let available_chunks = availability
                    .filter(|availability| availability.descriptor.as_ref() == Some(&descriptor))
                    .map(|availability| {
                        availability
                            .available_chunk_hashes
                            .into_iter()
                            .collect::<BTreeSet<_>>()
                    })
                    .unwrap_or_default();

                let chunk_frame_base_bytes =
                    encode_sync_request(&put_blob_chunks_request(&descriptor, Vec::new())).len();
                let mut batch = Vec::new();
                let mut batch_bytes = chunk_frame_base_bytes;
                let mut planned_chunk_hashes = BTreeSet::new();

                for (chunk_hash, chunk) in descriptor
                    .chunk_hashes
                    .iter()
                    .zip(bytes.chunks(descriptor.chunk_size))
                {
                    if available_chunks.contains(chunk_hash) {
                        continue;
                    }
                    if !planned_chunk_hashes.insert(chunk_hash.clone()) {
                        continue;
                    }
                    if blob_hash(chunk) != *chunk_hash {
                        return Err(NetError::Protocol(
                            "chunked blob descriptor hash mismatch".to_owned(),
                        ));
                    }
                    let envelope = WireBlobEnvelope {
                        hash: chunk_hash.clone(),
                        bytes: chunk.to_vec(),
                    };
                    let envelope_bytes = encode_sync_request(&put_blob_chunks_request(
                        &descriptor,
                        vec![envelope.clone()],
                    ))
                    .len()
                    .saturating_sub(chunk_frame_base_bytes);
                    if !batch.is_empty()
                        && (batch.len() >= MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST
                            || batch_bytes.saturating_add(envelope_bytes)
                                > MAX_CHUNK_UPLOAD_BATCH_BYTES)
                    {
                        let mut chunk_response = self
                            .native_request(
                                &endpoint,
                                put_blob_chunks_request(&descriptor, std::mem::take(&mut batch)),
                            )
                            .await?;
                        response_error(chunk_response.error.take())?;
                        validate_empty_ack_response(&chunk_response)?;
                        batch_bytes = chunk_frame_base_bytes;
                    }
                    batch_bytes = batch_bytes.saturating_add(envelope_bytes);
                    batch.push(envelope);
                }

                if !batch.is_empty() {
                    let mut chunk_response = self
                        .native_request(&endpoint, put_blob_chunks_request(&descriptor, batch))
                        .await?;
                    response_error(chunk_response.error.take())?;
                    validate_empty_ack_response(&chunk_response)?;
                }
                Ok(descriptor)
            }
        }
    }

    async fn fetch_blob_chunked(
        &self,
        peer: &PeerAddress,
        hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => self.direct.fetch_blob_chunked(&peer, hash).await,
            ResolvedPeer::NativeIroh { endpoint } => {
                let manifest_response = self
                    .native_fetch_blobs_response_once(&endpoint, vec![hash.to_owned()])
                    .await?;
                if let Some(blob) = manifest_response
                    .blobs
                    .into_iter()
                    .find(|blob| blob.hash == hash)
                {
                    return Ok(Some(blob.bytes));
                }

                let descriptor_from_list = manifest_response
                    .blob_descriptors
                    .into_iter()
                    .find(|descriptor| descriptor.hash == hash)
                    .map(wire_to_descriptor)
                    .transpose()?;
                let descriptor_from_availability = manifest_response
                    .blob_availability
                    .into_iter()
                    .find(|availability| availability.hash == hash)
                    .and_then(|availability| availability.descriptor)
                    .map(wire_to_descriptor)
                    .transpose()?;
                let descriptor = descriptor_from_list.or(descriptor_from_availability);
                let Some(descriptor) = descriptor else {
                    return Ok(None);
                };

                let chunk_hashes = descriptor
                    .chunk_hashes
                    .iter()
                    .cloned()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>();
                let mut chunks = HashMap::new();
                for response in self
                    .native_fetch_blobs_responses_batched(&endpoint, chunk_hashes)
                    .await?
                {
                    chunks.extend(
                        response
                            .blobs
                            .into_iter()
                            .map(|blob| (blob.hash, blob.bytes)),
                    );
                }
                let mut bytes = Vec::new();
                for (chunk_index, chunk_hash) in descriptor.chunk_hashes.iter().enumerate() {
                    let Some(chunk) = chunks.get(chunk_hash) else {
                        return Ok(None);
                    };
                    validate_chunk_payload(&descriptor, chunk_index, chunk)
                        .map_err(|error| NetError::Protocol(error.to_string()))?;
                    bytes.extend_from_slice(chunk);
                }

                validate_reassembled_blob(&descriptor, &bytes)
                    .map_err(|error| NetError::Protocol(error.to_string()))?;
                Ok(Some(bytes))
            }
        }
    }
}

#[async_trait]
impl RbsrTransport for IrohTransport {
    async fn reconcile_rbsr_ranges(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        ranges: Vec<WireRbsrRange>,
    ) -> Result<Vec<WireRbsrRangeResult>, NetError> {
        chaft_net_direct::validate_rbsr_request_ranges(&ranges)?;
        match self.resolve_peer(peer)? {
            ResolvedPeer::DirectTcp(peer) => {
                self.direct
                    .reconcile_rbsr_ranges(&peer, workspace_id, ranges)
                    .await
            }
            ResolvedPeer::NativeIroh { endpoint } => {
                if let Some(workspace_id) = workspace_id {
                    validate_wire_workspace_id("rbsr-reconcile", &workspace_id.0)?;
                }
                let mut response = self
                    .native_request(&endpoint, rbsr_reconcile_request(workspace_id, ranges))
                    .await?;
                response_error(response.error.take())?;
                validate_rbsr_reconcile_response(&response)?;
                Ok(response.rbsr_results)
            }
        }
    }
}
