use std::{
    collections::HashSet,
    net::SocketAddr,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use chaft_media::{BlobAvailability, BlobDescriptor, validate_blob_descriptor};
use chaft_net::NetError;
use chaft_net_direct::{
    MAX_SYNC_RESPONSE_ERROR_BYTES, SyncPeerStore, validate_decoded_event_size,
    validate_wire_blob_availability_hashes, validate_wire_blob_descriptor_hashes,
};
use chaft_types::{EventId, SignedEvent, WorkspaceId, validate_reserved_native_iroh_query_param};
use chaft_wire::{
    WireBlobAvailability, WireBlobDescriptor, WireBlobEnvelope, WireEventEnvelope, WireSyncRequest,
    WireSyncRequestKind, decode_event, decode_event_envelope,
};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey, TransportAddr,
    endpoint::{Connection, RecvStream, SendStream, presets},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::Semaphore,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

use crate::*;

pub struct IrohSyncPeer {
    endpoint: Endpoint,
    advertise_by_discovery: bool,
    task: JoinHandle<Result<(), NetError>>,
}

impl IrohSyncPeer {
    pub async fn bind(
        sync_store: SyncPeerStore,
        config: IrohTransportConfig,
    ) -> Result<Self, NetError> {
        Self::bind_inner(sync_store, config, None, None).await
    }

    pub async fn bind_with_allowed_remote_peers(
        sync_store: SyncPeerStore,
        config: IrohTransportConfig,
        allowed_remote_peers: impl IntoIterator<Item = EndpointId>,
    ) -> Result<Self, NetError> {
        let allowed = Arc::new(allowed_remote_peers.into_iter().collect::<HashSet<_>>());
        Self::bind_inner(sync_store, config, None, Some(allowed)).await
    }

    pub async fn bind_with_secret_key_bytes(
        sync_store: SyncPeerStore,
        config: IrohTransportConfig,
        secret_key_bytes: [u8; 32],
    ) -> Result<Self, NetError> {
        Self::bind_inner(sync_store, config, Some(secret_key_bytes), None).await
    }

    async fn bind_inner(
        sync_store: SyncPeerStore,
        config: IrohTransportConfig,
        secret_key_bytes: Option<[u8; 32]>,
        allowed_remote_peers: Option<Arc<HashSet<EndpointId>>>,
    ) -> Result<Self, NetError> {
        let endpoint = bind_native_endpoint_with_secret(&config, secret_key_bytes).await?;
        let endpoint_id = endpoint.id();
        tracing::info!(%endpoint_id, allow_public_discovery = config.allow_public_discovery, "iroh sync peer listening");
        let accept_endpoint = endpoint.clone();
        let task = tokio::spawn(async move {
            serve_native_endpoint_with_policy(
                accept_endpoint,
                sync_store,
                MAX_ACTIVE_IROH_CONNECTIONS,
                MAX_ACTIVE_IROH_STREAMS_PER_CONNECTION,
                allowed_remote_peers,
            )
            .await
        });
        Ok(Self {
            endpoint,
            advertise_by_discovery: config.allow_public_discovery,
            task,
        })
    }

    pub fn endpoint_url(&self) -> String {
        if self.advertise_by_discovery {
            format!("iroh://{}", self.endpoint.id())
        } else {
            native_endpoint_url(&self.endpoint)
        }
    }

    pub async fn close(self) -> Result<(), NetError> {
        let endpoint_id = self.endpoint.id();
        tracing::info!(%endpoint_id, "iroh sync peer closing");
        self.endpoint.close().await;
        match self.task.await {
            Ok(result) => result,
            Err(error) if error.is_cancelled() => Ok(()),
            Err(error) => Err(NetError::Io(error.to_string())),
        }
    }
}

pub(crate) struct IrohBiStream {
    send: SendStream,
    recv: RecvStream,
}

impl IrohBiStream {
    pub(crate) fn new(send: SendStream, recv: RecvStream) -> Self {
        Self { send, recv }
    }
}

impl AsyncRead for IrohBiStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        Pin::new(&mut this.recv).poll_read(cx, buf)
    }
}

impl AsyncWrite for IrohBiStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        match Pin::new(&mut this.send).poll_write(cx, buf) {
            Poll::Ready(Ok(written)) => Poll::Ready(Ok(written)),
            Poll::Ready(Err(error)) => Poll::Ready(Err(std::io::Error::other(error.to_string()))),
            Poll::Pending => Poll::Pending,
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        match Pin::new(&mut this.send).poll_flush(cx) {
            Poll::Ready(Ok(())) => Poll::Ready(Ok(())),
            Poll::Ready(Err(error)) => Poll::Ready(Err(std::io::Error::other(error.to_string()))),
            Poll::Pending => Poll::Pending,
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        match Pin::new(&mut this.send).poll_shutdown(cx) {
            Poll::Ready(Ok(())) => Poll::Ready(Ok(())),
            Poll::Ready(Err(error)) => Poll::Ready(Err(std::io::Error::other(error.to_string()))),
            Poll::Pending => Poll::Pending,
        }
    }
}

pub(crate) struct ParsedNativeEndpoint {
    pub(crate) endpoint: String,
    pub(crate) addr: EndpointAddr,
}

pub(crate) fn inventory_request(
    workspace_id: Option<&WorkspaceId>,
    inventory_start_index: Option<usize>,
    inventory_limit: Option<usize>,
) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::Inventory as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: workspace_id.map(|id| id.0.clone()),
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: inventory_start_index.map(|value| value as u64),
        inventory_limit: inventory_limit.map(|value| value as u64),
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn inventory_after_rowid_request(
    workspace_id: Option<&WorkspaceId>,
    inventory_after_rowid: u64,
    inventory_limit: usize,
) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::Inventory as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: workspace_id.map(|id| id.0.clone()),
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: Some(inventory_limit as u64),
        inventory_after_rowid: Some(inventory_after_rowid),
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn fetch_events_request(event_ids: Vec<EventId>) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::FetchEvents as i32,
        event_ids: event_ids.into_iter().map(|id| id.0).collect(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn put_blob_envelopes_request(blobs: Vec<WireBlobEnvelope>) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::PutBlobs as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs,
        blob_descriptors: Vec::new(),
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn fetch_blobs_request(hashes: Vec<String>) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::FetchBlobs as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: hashes,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn fetch_blob_availability_request(hashes: Vec<String>) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::FetchBlobAvailability as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: hashes,
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn put_blob_manifest_request(descriptor: &BlobDescriptor) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::PutBlobs as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: vec![descriptor_to_wire(descriptor)],
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn put_blob_chunks_request(
    descriptor: &BlobDescriptor,
    blobs: Vec<WireBlobEnvelope>,
) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::PutBlobs as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs,
        blob_descriptors: vec![descriptor_to_wire(descriptor)],
        workspace_id: None,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn descriptor_to_wire(descriptor: &BlobDescriptor) -> WireBlobDescriptor {
    WireBlobDescriptor {
        hash: descriptor.hash.clone(),
        byte_len: descriptor.byte_len,
        chunk_size: descriptor.chunk_size as u64,
        chunk_hashes: descriptor.chunk_hashes.clone(),
    }
}

pub(crate) fn wire_to_descriptor(
    descriptor: WireBlobDescriptor,
) -> Result<BlobDescriptor, NetError> {
    validate_wire_blob_descriptor_hashes(&descriptor)?;
    let chunk_size = usize::try_from(descriptor.chunk_size)
        .map_err(|_| NetError::Protocol("blob descriptor chunk size overflows usize".to_owned()))?;
    let descriptor = BlobDescriptor {
        hash: descriptor.hash,
        byte_len: descriptor.byte_len,
        chunk_size,
        chunk_hashes: descriptor.chunk_hashes,
    };
    validate_blob_descriptor(&descriptor).map_err(|error| NetError::Protocol(error.to_string()))?;
    Ok(descriptor)
}

pub(crate) fn wire_to_availability(
    availability: WireBlobAvailability,
) -> Result<BlobAvailability, NetError> {
    validate_wire_blob_availability_hashes(&availability)?;
    Ok(BlobAvailability {
        hash: availability.hash,
        has_whole_blob: availability.has_whole_blob,
        descriptor: availability
            .descriptor
            .map(wire_to_descriptor)
            .transpose()?,
        available_chunk_hashes: availability.available_chunk_hashes,
        missing_chunk_hashes: availability.missing_chunk_hashes,
    })
}

pub(crate) fn response_error(error: Option<String>) -> Result<(), NetError> {
    match error {
        Some(error) if error.len() > MAX_SYNC_RESPONSE_ERROR_BYTES => {
            Err(NetError::Protocol(format!(
                "peer error message length {} exceeds max {}",
                error.len(),
                MAX_SYNC_RESPONSE_ERROR_BYTES
            )))
        }
        Some(error) => Err(NetError::Protocol(error)),
        None => Ok(()),
    }
}

pub(crate) fn decode_events(
    event_envelopes: Vec<WireEventEnvelope>,
    event_bytes: Vec<Vec<u8>>,
) -> Result<Vec<SignedEvent>, NetError> {
    let mut events = Vec::with_capacity(event_envelopes.len() + event_bytes.len());
    for envelope in event_envelopes {
        let event = decode_event_envelope(envelope)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        validate_decoded_event_size(&event)?;
        events.push(event);
    }
    for bytes in event_bytes {
        let event = decode_event(&bytes).map_err(|error| NetError::Protocol(error.to_string()))?;
        validate_decoded_event_size(&event)?;
        events.push(event);
    }
    Ok(events)
}

pub(crate) fn parse_native_endpoint(
    endpoint: &str,
    config: &IrohTransportConfig,
) -> Result<ParsedNativeEndpoint, NetError> {
    let endpoint = endpoint.trim();
    let endpoint = endpoint.strip_prefix("iroh://").ok_or_else(|| {
        NetError::Protocol("native iroh endpoint must start with iroh://".to_owned())
    })?;
    let (endpoint_id, query) = endpoint.split_once('?').unwrap_or((endpoint, ""));
    if endpoint_id.is_empty() {
        return Err(NetError::Protocol(
            "native iroh endpoint ID is required".to_owned(),
        ));
    }
    let endpoint_id = endpoint_id
        .parse::<EndpointId>()
        .map_err(|error| NetError::Protocol(format!("invalid native iroh endpoint ID: {error}")))?;

    let mut addrs = Vec::new();
    let mut reserved_ext_count = 0usize;
    let mut relay_disabled = false;
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').ok_or_else(|| {
            NetError::Protocol(format!("invalid native iroh endpoint query: {pair}"))
        })?;
        match key {
            "addr" => {
                let addr = value.parse::<SocketAddr>().map_err(|error| {
                    NetError::Protocol(format!("invalid native iroh direct address: {error}"))
                })?;
                if addr.port() == 0 {
                    return Err(NetError::Protocol(
                        "invalid native iroh direct address: port must be greater than zero"
                            .to_owned(),
                    ));
                }
                addrs.push(TransportAddr::Ip(addr));
            }
            "relay" => {
                let relay = value.parse::<RelayUrl>().map_err(|error| {
                    NetError::Protocol(format!("invalid native iroh relay URL: {error}"))
                })?;
                if config.allow_public_relays {
                    addrs.push(TransportAddr::Relay(relay));
                } else {
                    relay_disabled = true;
                }
            }
            other => match validate_reserved_native_iroh_query_param(
                other,
                value,
                &mut reserved_ext_count,
            ) {
                Some(Ok(())) => {}
                Some(Err(reason)) => return Err(NetError::Protocol(reason.to_owned())),
                None => {
                    return Err(NetError::Protocol(format!(
                        "unsupported native iroh endpoint query key: {other}"
                    )));
                }
            },
        }
    }
    if addrs.is_empty() && relay_disabled {
        return Err(NetError::Unavailable(
            "iroh public relay endpoints are disabled",
        ));
    }
    if addrs.is_empty() && !config.allow_public_discovery {
        return Err(NetError::Unavailable(
            "iroh public discovery endpoints are disabled",
        ));
    }

    Ok(ParsedNativeEndpoint {
        endpoint: format_native_endpoint_addr(endpoint_id, addrs.iter()),
        addr: EndpointAddr::from_parts(endpoint_id, addrs),
    })
}

pub(crate) fn format_native_endpoint_addr<'a>(
    endpoint_id: EndpointId,
    addrs: impl IntoIterator<Item = &'a TransportAddr>,
) -> String {
    let mut endpoint = format!("iroh://{endpoint_id}");
    let mut first = true;
    for addr in addrs {
        endpoint.push(if first { '?' } else { '&' });
        first = false;
        match addr {
            TransportAddr::Ip(addr) => {
                endpoint.push_str("addr=");
                endpoint.push_str(&addr.to_string());
            }
            TransportAddr::Relay(url) => {
                endpoint.push_str("relay=");
                endpoint.push_str(url.as_str());
            }
            TransportAddr::Custom(addr) => {
                endpoint.push_str("custom=");
                endpoint.push_str(&addr.to_string());
            }
            _ => {}
        }
    }
    endpoint
}

pub(crate) fn native_endpoint_url(endpoint: &Endpoint) -> String {
    let addr = endpoint.addr();
    let addrs = addr
        .ip_addrs()
        .copied()
        .map(TransportAddr::Ip)
        .chain(addr.relay_urls().cloned().map(TransportAddr::Relay))
        .collect::<Vec<_>>();
    format_native_endpoint_addr(endpoint.id(), addrs.iter())
}

pub(crate) async fn bind_native_endpoint(
    config: &IrohTransportConfig,
) -> Result<Endpoint, NetError> {
    bind_native_endpoint_with_secret(config, None).await
}

pub(crate) async fn bind_native_endpoint_with_secret(
    config: &IrohTransportConfig,
    secret_key_bytes: Option<[u8; 32]>,
) -> Result<Endpoint, NetError> {
    let builder = if config.allow_public_discovery {
        Endpoint::builder(presets::N0)
    } else {
        Endpoint::builder(presets::Minimal)
    };
    let endpoint = builder
        .secret_key(
            secret_key_bytes
                .map(|bytes| SecretKey::from_bytes(&bytes))
                .unwrap_or_else(SecretKey::generate),
        )
        .alpns(vec![CHAFT_SYNC_ALPN.to_vec()])
        .relay_mode(if config.allow_public_relays {
            RelayMode::Default
        } else {
            RelayMode::Disabled
        })
        .bind()
        .await
        .map_err(|error| NetError::Io(error.to_string()))?;
    if config.allow_public_relays
        && timeout(NATIVE_IROH_RELAY_READY_TIMEOUT, endpoint.online())
            .await
            .is_err()
    {
        endpoint.close().await;
        return Err(NetError::Unavailable(
            "Iroh relay did not become reachable before timeout",
        ));
    }
    Ok(endpoint)
}

#[allow(dead_code)]
pub(crate) async fn serve_native_endpoint(
    endpoint: Endpoint,
    sync_store: SyncPeerStore,
) -> Result<(), NetError> {
    serve_native_endpoint_with_connection_limit(endpoint, sync_store, MAX_ACTIVE_IROH_CONNECTIONS)
        .await
}

#[allow(dead_code)]
pub(crate) async fn serve_native_endpoint_with_connection_limit(
    endpoint: Endpoint,
    sync_store: SyncPeerStore,
    max_active_connections: usize,
) -> Result<(), NetError> {
    serve_native_endpoint_with_limits(
        endpoint,
        sync_store,
        max_active_connections,
        MAX_ACTIVE_IROH_STREAMS_PER_CONNECTION,
    )
    .await
}

pub(crate) async fn serve_native_endpoint_with_limits(
    endpoint: Endpoint,
    sync_store: SyncPeerStore,
    max_active_connections: usize,
    max_active_streams_per_connection: usize,
) -> Result<(), NetError> {
    serve_native_endpoint_with_policy(
        endpoint,
        sync_store,
        max_active_connections,
        max_active_streams_per_connection,
        None,
    )
    .await
}

pub(crate) async fn serve_native_endpoint_with_policy(
    endpoint: Endpoint,
    sync_store: SyncPeerStore,
    max_active_connections: usize,
    max_active_streams_per_connection: usize,
    allowed_remote_peers: Option<Arc<HashSet<EndpointId>>>,
) -> Result<(), NetError> {
    if max_active_connections == 0 {
        return Err(NetError::Protocol(
            "native Iroh connection limit must be greater than zero".to_owned(),
        ));
    }
    if max_active_streams_per_connection == 0 {
        return Err(NetError::Protocol(
            "native Iroh stream limit must be greater than zero".to_owned(),
        ));
    }

    let mut connections = JoinSet::new();
    let connection_semaphore = Arc::new(Semaphore::new(max_active_connections));

    loop {
        while connections.try_join_next().is_some() {}

        let permit = loop {
            tokio::select! {
                permit = connection_semaphore.clone().acquire_owned() => {
                    match permit {
                        Ok(permit) => break permit,
                        Err(_) => return Ok(()),
                    }
                }
                _ = connections.join_next(), if !connections.is_empty() => {}
            }
        };

        let incoming = loop {
            tokio::select! {
                incoming = endpoint.accept() => break incoming,
                _ = connections.join_next(), if !connections.is_empty() => {}
            }
        };
        let Some(incoming) = incoming else {
            drop(permit);
            break;
        };

        let sync_store = sync_store.clone();
        let allowed_remote_peers = allowed_remote_peers.clone();
        connections.spawn(async move {
            let _permit = permit;
            let result = async {
                let mut accepting = incoming
                    .accept()
                    .map_err(|error| NetError::Io(error.to_string()))?;
                let alpn = timeout(NATIVE_IROH_HANDSHAKE_TIMEOUT, accepting.alpn())
                    .await
                    .map_err(|_| native_iroh_timeout_error("accept ALPN"))?
                    .map_err(|error| NetError::Io(error.to_string()))?;
                if alpn != CHAFT_SYNC_ALPN {
                    return Err(NetError::Protocol(format!(
                        "unsupported iroh ALPN: {}",
                        String::from_utf8_lossy(&alpn)
                    )));
                }
                let connection = timeout(NATIVE_IROH_HANDSHAKE_TIMEOUT, accepting)
                    .await
                    .map_err(|_| native_iroh_timeout_error("accept connection"))?
                    .map_err(|error| NetError::Io(error.to_string()))?;
                let remote_id = connection.remote_id();
                if let Some(allowed) = &allowed_remote_peers
                    && !allowed.contains(&remote_id)
                {
                    connection.close(0u8.into(), b"unauthorized peer");
                    return Err(NetError::Protocol(format!(
                        "rejected unauthorized iroh remote peer {remote_id}"
                    )));
                }
                serve_native_connection(connection, sync_store, max_active_streams_per_connection)
                    .await
            }
            .await;
            let _ = result;
        });
    }
    while connections.join_next().await.is_some() {}
    Ok(())
}

pub(crate) async fn serve_native_connection(
    connection: Connection,
    sync_store: SyncPeerStore,
    max_active_streams: usize,
) -> Result<(), NetError> {
    if max_active_streams == 0 {
        return Err(NetError::Protocol(
            "native Iroh stream limit must be greater than zero".to_owned(),
        ));
    }

    let mut streams = JoinSet::new();
    let stream_semaphore = Arc::new(Semaphore::new(max_active_streams));

    loop {
        while streams.try_join_next().is_some() {}

        let permit = loop {
            tokio::select! {
                permit = stream_semaphore.clone().acquire_owned() => {
                    match permit {
                        Ok(permit) => break permit,
                        Err(_) => return Ok(()),
                    }
                }
                _ = streams.join_next(), if !streams.is_empty() => {}
            }
        };

        let accepted = loop {
            tokio::select! {
                accepted = connection.accept_bi() => break accepted,
                _ = streams.join_next(), if !streams.is_empty() => {}
            }
        };
        match accepted {
            Ok((send, recv)) => {
                let sync_store = sync_store.clone();
                streams.spawn(async move {
                    let _stream_permit = permit;
                    let mut stream = IrohBiStream::new(send, recv);
                    sync_store.serve_stream(&mut stream).await
                });
            }
            Err(_) => {
                drop(permit);
                break;
            }
        }
    }

    while streams.join_next().await.is_some() {}
    Ok(())
}

pub(crate) fn native_iroh_timeout_error(operation: &str) -> NetError {
    NetError::Protocol(format!(
        "native Iroh {operation} timed out after {} ms",
        NATIVE_IROH_HANDSHAKE_TIMEOUT.as_millis()
    ))
}
