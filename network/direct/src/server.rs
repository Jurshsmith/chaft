use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use chaft_media::BlobStore;
use chaft_net::NetError;
use chaft_store::{EventStore, ServableInventoryWindow, StoreError};
use chaft_types::EventId;
use chaft_wire::{
    WireBlobEnvelope, WireSyncRequest, WireSyncRequestKind, WireSyncResponse, decode_sync_request,
    encode_event_envelope, encode_sync_response,
};
use prost::Message as _;
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinSet,
};

use crate::workspace_serving::{WorkspaceServingScope, deletion_candidates_for_events};
use crate::{client_wire::*, framing::*, rbsr::*, traits::*, trust_pins::*, validation::*, *};

const MAX_PUBLISH_CONFLICT_RETRIES: usize = 4;
const MAX_INVENTORY_READ_RETRIES: usize = 3;

pub struct DirectPeerServer {
    listener: TcpListener,
    sync_store: SyncPeerStore,
}

#[derive(Clone)]
pub struct SyncPeerStore {
    store: Arc<Mutex<EventStore>>,
    blob_store: Option<Arc<BlobStore>>,
    join_request_inbox: Option<Arc<dyn JoinRequestInbox>>,
    join_response_inbox: Option<Arc<dyn JoinResponseInbox>>,
    trust_pins: Arc<Mutex<WorkspaceTrustPinStore>>,
}

impl SyncPeerStore {
    pub fn new(store: EventStore) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            blob_store: None,
            join_request_inbox: None,
            join_response_inbox: None,
            trust_pins: Arc::new(Mutex::new(WorkspaceTrustPinStore::default())),
        }
    }

    pub fn with_blobs(store: EventStore, blob_store: BlobStore) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            blob_store: Some(Arc::new(blob_store)),
            join_request_inbox: None,
            join_response_inbox: None,
            trust_pins: Arc::new(Mutex::new(WorkspaceTrustPinStore::default())),
        }
    }

    pub fn with_join_request_inbox(
        store: EventStore,
        join_request_inbox: Arc<dyn JoinRequestInbox>,
    ) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            blob_store: None,
            join_request_inbox: Some(join_request_inbox),
            join_response_inbox: None,
            trust_pins: Arc::new(Mutex::new(WorkspaceTrustPinStore::default())),
        }
    }

    pub fn with_blobs_and_join_request_inbox(
        store: EventStore,
        blob_store: BlobStore,
        join_request_inbox: Arc<dyn JoinRequestInbox>,
    ) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            blob_store: Some(Arc::new(blob_store)),
            join_request_inbox: Some(join_request_inbox),
            join_response_inbox: None,
            trust_pins: Arc::new(Mutex::new(WorkspaceTrustPinStore::default())),
        }
    }

    pub fn with_access_envelope_inboxes(
        store: EventStore,
        join_request_inbox: Arc<dyn JoinRequestInbox>,
        join_response_inbox: Arc<dyn JoinResponseInbox>,
    ) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            blob_store: None,
            join_request_inbox: Some(join_request_inbox),
            join_response_inbox: Some(join_response_inbox),
            trust_pins: Arc::new(Mutex::new(WorkspaceTrustPinStore::default())),
        }
    }

    pub fn with_blobs_and_access_envelope_inboxes(
        store: EventStore,
        blob_store: BlobStore,
        join_request_inbox: Arc<dyn JoinRequestInbox>,
        join_response_inbox: Arc<dyn JoinResponseInbox>,
    ) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            blob_store: Some(Arc::new(blob_store)),
            join_request_inbox: Some(join_request_inbox),
            join_response_inbox: Some(join_response_inbox),
            trust_pins: Arc::new(Mutex::new(WorkspaceTrustPinStore::default())),
        }
    }

    pub async fn serve_stream<S>(&self, stream: &mut S) -> Result<(), NetError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        handle_sync_stream_with_trust_pins(
            stream,
            Arc::clone(&self.store),
            self.blob_store.clone(),
            self.join_request_inbox.clone(),
            self.join_response_inbox.clone(),
            Arc::clone(&self.trust_pins),
        )
        .await
    }
}

pub(crate) async fn resolve_bind_addr(
    addr: impl tokio::net::ToSocketAddrs,
) -> Result<SocketAddr, NetError> {
    tokio::net::lookup_host(addr)
        .await
        .map_err(NetError::from)?
        .next()
        .ok_or_else(|| NetError::Protocol("no socket address resolved".to_owned()))
}

impl DirectPeerServer {
    pub async fn bind(
        addr: impl tokio::net::ToSocketAddrs,
        store: EventStore,
    ) -> Result<Self, NetError> {
        let addr = resolve_bind_addr(addr).await?;
        let listener = TcpListener::bind(addr).await?;

        Ok(Self {
            listener,
            sync_store: SyncPeerStore::new(store),
        })
    }

    pub async fn bind_with_blobs(
        addr: impl tokio::net::ToSocketAddrs,
        store: EventStore,
        blob_store: BlobStore,
    ) -> Result<Self, NetError> {
        let addr = resolve_bind_addr(addr).await?;
        let listener = TcpListener::bind(addr).await?;
        let server = Self {
            listener,
            sync_store: SyncPeerStore::with_blobs(store, blob_store),
        };
        Ok(server)
    }

    pub async fn bind_with_join_request_inbox(
        addr: impl tokio::net::ToSocketAddrs,
        store: EventStore,
        join_request_inbox: Arc<dyn JoinRequestInbox>,
    ) -> Result<Self, NetError> {
        let addr = resolve_bind_addr(addr).await?;
        let listener = TcpListener::bind(addr).await?;
        Ok(Self {
            listener,
            sync_store: SyncPeerStore::with_join_request_inbox(store, join_request_inbox),
        })
    }

    pub async fn bind_with_blobs_and_join_request_inbox(
        addr: impl tokio::net::ToSocketAddrs,
        store: EventStore,
        blob_store: BlobStore,
        join_request_inbox: Arc<dyn JoinRequestInbox>,
    ) -> Result<Self, NetError> {
        let addr = resolve_bind_addr(addr).await?;
        let listener = TcpListener::bind(addr).await?;
        Ok(Self {
            listener,
            sync_store: SyncPeerStore::with_blobs_and_join_request_inbox(
                store,
                blob_store,
                join_request_inbox,
            ),
        })
    }

    pub async fn bind_with_blobs_and_access_envelope_inboxes(
        addr: impl tokio::net::ToSocketAddrs,
        store: EventStore,
        blob_store: BlobStore,
        join_request_inbox: Arc<dyn JoinRequestInbox>,
        join_response_inbox: Arc<dyn JoinResponseInbox>,
    ) -> Result<Self, NetError> {
        let addr = resolve_bind_addr(addr).await?;
        let listener = TcpListener::bind(addr).await?;
        Ok(Self {
            listener,
            sync_store: SyncPeerStore::with_blobs_and_access_envelope_inboxes(
                store,
                blob_store,
                join_request_inbox,
                join_response_inbox,
            ),
        })
    }

    pub fn local_addr(&self) -> Result<SocketAddr, NetError> {
        Ok(self.listener.local_addr()?)
    }

    pub async fn serve_one(&self) -> Result<(), NetError> {
        let (stream, _) = self.listener.accept().await?;
        handle_connection(stream, self.sync_store.clone()).await
    }

    pub async fn serve_until_shutdown(
        &self,
        shutdown: oneshot::Receiver<()>,
    ) -> Result<(), NetError> {
        self.serve_until_shutdown_with_max_connections(shutdown, MAX_ACTIVE_DIRECT_CONNECTIONS)
            .await
    }

    pub async fn serve_until_shutdown_with_max_connections(
        &self,
        shutdown: oneshot::Receiver<()>,
        max_active_connections: usize,
    ) -> Result<(), NetError> {
        self.serve_until_shutdown_with_connection_limit(shutdown, max_active_connections)
            .await
    }

    async fn serve_until_shutdown_with_connection_limit(
        &self,
        mut shutdown: oneshot::Receiver<()>,
        max_active_connections: usize,
    ) -> Result<(), NetError> {
        if max_active_connections == 0 {
            return Err(NetError::Protocol(
                "direct peer connection limit must be greater than zero".to_owned(),
            ));
        }

        let local_addr = self.listener.local_addr().ok();
        tracing::info!(
            ?local_addr,
            max_active_connections,
            "direct peer server listening"
        );
        let mut connections = JoinSet::new();
        let mut active_connections = 0usize;

        loop {
            tokio::select! {
                accept = self.listener.accept(), if active_connections < max_active_connections => {
                    let (stream, _) = accept?;
                    let sync_store = self.sync_store.clone();
                    connections.spawn(async move {
                        let _ = handle_connection(stream, sync_store).await;
                    });
                    active_connections += 1;
                }
                result = connections.join_next(), if active_connections > 0 => {
                    if result.is_some() {
                        active_connections -= 1;
                    } else {
                        active_connections = 0;
                    }
                }
                _ = &mut shutdown => {
                    tracing::info!(?local_addr, "direct peer server shutting down");
                    return Ok(());
                }
            }
        }
    }
}

pub(crate) async fn handle_connection(
    mut stream: TcpStream,
    sync_store: SyncPeerStore,
) -> Result<(), NetError> {
    sync_store.serve_stream(&mut stream).await
}

pub(crate) async fn handle_sync_stream_with_trust_pins<S>(
    stream: &mut S,
    store: Arc<Mutex<EventStore>>,
    blob_store: Option<Arc<BlobStore>>,
    join_request_inbox: Option<Arc<dyn JoinRequestInbox>>,
    join_response_inbox: Option<Arc<dyn JoinResponseInbox>>,
    trust_pins: Arc<Mutex<WorkspaceTrustPinStore>>,
) -> Result<(), NetError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let request_bytes = read_frame(stream).await?;
    let response = match decode_sync_request(&request_bytes)
        .map_err(|error| NetError::Protocol(error.to_string()))
    {
        Ok(request) => match tokio::task::spawn_blocking(move || {
            handle_request_with_trust_pins(
                request,
                store,
                blob_store,
                join_request_inbox,
                join_response_inbox,
                trust_pins,
            )
        })
        .await
        {
            Ok(Ok(response)) => response,
            Ok(Err(error)) => sync_error_response(error),
            Err(error) => sync_error_response(NetError::Protocol(format!(
                "sync request worker failed: {error}"
            ))),
        },
        Err(error) => sync_error_response(error),
    };
    write_frame(stream, &encode_sync_response_with_frame_limit(response)).await?;
    stream.shutdown().await?;
    Ok(())
}

pub(crate) fn sync_error_response(error: NetError) -> WireSyncResponse {
    WireSyncResponse {
        event_ids: Vec::new(),
        events: Vec::new(),
        error: Some(bounded_sync_response_error(&error.to_string())),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        blob_availability: Vec::new(),
        event_envelopes: Vec::new(),
        inventory_total_count: None,
        inventory_next_cursor: None,
        rbsr_results: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn encode_sync_response_with_frame_limit(response: WireSyncResponse) -> Vec<u8> {
    let response_bytes = encode_sync_response(&response);
    if response_bytes.len() <= MAX_FRAME_LEN {
        return response_bytes;
    }

    encode_sync_response(&sync_error_response(oversized_sync_response_error(
        "sync",
        response_bytes.len(),
    )))
}

pub(crate) fn validate_sync_response_frame_len(
    context: &str,
    response: &WireSyncResponse,
) -> Result<(), NetError> {
    let len = response.encoded_len();
    if len <= MAX_FRAME_LEN {
        return Ok(());
    }

    Err(oversized_sync_response_error(context, len))
}

pub(crate) fn oversized_sync_response_error(context: &str, len: usize) -> NetError {
    NetError::Protocol(format!(
        "{context} response frame length {len} exceeds max {MAX_FRAME_LEN}"
    ))
}

pub(crate) fn bounded_sync_response_error(error: &str) -> String {
    if error.len() <= MAX_SYNC_RESPONSE_ERROR_BYTES {
        return error.to_owned();
    }

    let mut end =
        MAX_SYNC_RESPONSE_ERROR_BYTES.saturating_sub(SYNC_RESPONSE_ERROR_TRUNCATED_SUFFIX.len());
    while end > 0 && !error.is_char_boundary(end) {
        end -= 1;
    }

    let mut bounded = error[..end].to_owned();
    bounded.push_str(SYNC_RESPONSE_ERROR_TRUNCATED_SUFFIX);
    bounded
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InventoryPageRequest {
    Offset { start_index: usize, limit: usize },
    KeysetCursor { after_rowid: u64, limit: usize },
}

pub(crate) fn inventory_page_request(
    request: &WireSyncRequest,
) -> Result<InventoryPageRequest, NetError> {
    if request.inventory_start_index.is_some() && request.inventory_after_rowid.is_some() {
        return Err(NetError::Protocol(
            "inventory_start_index and inventory_after_rowid are mutually exclusive".to_owned(),
        ));
    }

    if let Some(after_rowid) = request.inventory_after_rowid {
        let limit = request.inventory_limit.ok_or_else(|| {
            NetError::Protocol("inventory_after_rowid requires inventory_limit".to_owned())
        })?;
        let limit = inventory_page_value("inventory_limit", limit)?;
        validate_request_item_count(
            "inventory page",
            limit,
            MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
        )?;
        let _ = inventory_page_value("inventory_after_rowid", after_rowid)?;
        return Ok(InventoryPageRequest::KeysetCursor { after_rowid, limit });
    }

    match (request.inventory_start_index, request.inventory_limit) {
        (None, None) => Ok(InventoryPageRequest::Offset {
            start_index: 0,
            limit: MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
        }),
        (Some(_), None) => Err(NetError::Protocol(
            "inventory_start_index requires inventory_limit".to_owned(),
        )),
        (start_index, Some(limit)) => {
            let start_index =
                inventory_page_value("inventory_start_index", start_index.unwrap_or_default())?;
            let limit = inventory_page_value("inventory_limit", limit)?;
            validate_request_item_count(
                "inventory page",
                limit,
                MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
            )?;
            Ok(InventoryPageRequest::Offset { start_index, limit })
        }
    }
}

pub(crate) fn inventory_page_value(context: &str, value: u64) -> Result<usize, NetError> {
    usize::try_from(value).map_err(|_| NetError::Protocol(format!("{context} is too large")))
}

/// Fetches a page of servable event IDs using either SQLite `WHERE rowid > ?` keyset pagination
/// or legacy offset pagination.
fn fetch_servable_inventory_page(
    store: &EventStore,
    workspace_id: Option<&str>,
    page: InventoryPageRequest,
    denied: &[EventId],
) -> Result<(Vec<EventId>, u64, Option<u64>), NetError> {
    if !denied.is_empty() {
        let (window, limit) = match page {
            InventoryPageRequest::Offset { start_index, limit } => {
                (ServableInventoryWindow::Offset(start_index), limit)
            }
            InventoryPageRequest::KeysetCursor { after_rowid, limit } => {
                let _ = inventory_page_value("inventory_after_rowid", after_rowid)?;
                (ServableInventoryWindow::AfterRowId(after_rowid), limit)
            }
        };
        let (page, total) = store
            .filtered_servable_inventory(workspace_id, window, limit, denied)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        return Ok((page.event_ids, total, page.next_cursor));
    }
    let total_count = match workspace_id {
        Some(workspace_id) => store
            .count_servable_events_for_workspace(workspace_id)
            .map_err(|error| NetError::Protocol(error.to_string()))?,
        None => store
            .count_servable_events()
            .map_err(|error| NetError::Protocol(error.to_string()))?,
    };

    match page {
        InventoryPageRequest::Offset { start_index, limit } => {
            let event_ids = match workspace_id {
                Some(workspace_id) => store
                    .list_servable_event_ids_for_workspace_page(workspace_id, start_index, limit)
                    .map_err(|error| NetError::Protocol(error.to_string()))?,
                None => store
                    .list_servable_event_ids_page(start_index, limit)
                    .map_err(|error| NetError::Protocol(error.to_string()))?,
            };
            Ok((event_ids, total_count as u64, None))
        }
        InventoryPageRequest::KeysetCursor { after_rowid, limit } => {
            let _ = inventory_page_value("inventory_after_rowid", after_rowid)?;
            let cursor_page = match workspace_id {
                Some(workspace_id) => store
                    .list_servable_event_ids_for_workspace_after_cursor(
                        workspace_id,
                        Some(after_rowid),
                        limit,
                    )
                    .map_err(|error| NetError::Protocol(error.to_string()))?,
                None => store
                    .list_servable_event_ids_after_cursor(Some(after_rowid), limit)
                    .map_err(|error| NetError::Protocol(error.to_string()))?,
            };
            Ok((
                cursor_page.event_ids,
                total_count as u64,
                cursor_page.next_cursor,
            ))
        }
    }
}

fn workspace_serving_scope(
    store: &EventStore,
    trust_pins: &Arc<Mutex<WorkspaceTrustPinStore>>,
    candidates: Vec<String>,
) -> Result<WorkspaceServingScope, NetError> {
    if candidates.is_empty() {
        return Ok(WorkspaceServingScope::default());
    }
    lock_trust_pins(trust_pins)?
        .workspace_serving
        .scope(store, candidates)
}

fn workspace_scoped_inventory(
    store: &EventStore,
    trust_pins: &Arc<Mutex<WorkspaceTrustPinStore>>,
    workspace_id: Option<&str>,
    page: InventoryPageRequest,
) -> Result<(Vec<EventId>, u64, Option<u64>), NetError> {
    for _ in 0..MAX_INVENTORY_READ_RETRIES {
        let version = store
            .event_read_version()
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        let mut checked_archive = false;
        let response = store
            .with_event_read_snapshot(|| {
                let candidates = store
                    .workspace_deletion_candidate_ids(workspace_id)
                    .map_err(|error| NetError::Protocol(error.to_string()))?;
                checked_archive = !candidates.is_empty();
                let scope = workspace_serving_scope(store, trust_pins, candidates)?;
                fetch_servable_inventory_page(store, workspace_id, page, &scope.inventory_denials())
            })
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        if !checked_archive
            || version
                == store
                    .event_read_version()
                    .map_err(|error| NetError::Protocol(error.to_string()))?
        {
            return response;
        }
        lock_trust_pins(trust_pins)?.workspace_serving.clear();
    }
    Err(NetError::Protocol(
        "workspace inventory changed during read".to_owned(),
    ))
}

fn lock_trust_pins(
    trust_pins: &Arc<Mutex<WorkspaceTrustPinStore>>,
) -> Result<std::sync::MutexGuard<'_, WorkspaceTrustPinStore>, NetError> {
    trust_pins
        .lock()
        .map_err(|_| NetError::Protocol("workspace trust pin lock poisoned".to_owned()))
}

#[cfg(test)]
pub(crate) fn handle_request(
    request: WireSyncRequest,
    store: Arc<Mutex<EventStore>>,
    blob_store: Option<Arc<BlobStore>>,
) -> Result<WireSyncResponse, NetError> {
    handle_request_with_join_request_inbox(request, store, blob_store, None, None)
}

#[cfg(test)]
pub(crate) fn handle_request_with_join_request_inbox(
    request: WireSyncRequest,
    store: Arc<Mutex<EventStore>>,
    blob_store: Option<Arc<BlobStore>>,
    join_request_inbox: Option<Arc<dyn JoinRequestInbox>>,
    join_response_inbox: Option<Arc<dyn JoinResponseInbox>>,
) -> Result<WireSyncResponse, NetError> {
    handle_request_with_trust_pins(
        request,
        store,
        blob_store,
        join_request_inbox,
        join_response_inbox,
        Arc::new(Mutex::new(WorkspaceTrustPinStore::default())),
    )
}

pub(crate) fn handle_request_with_trust_pins(
    request: WireSyncRequest,
    store: Arc<Mutex<EventStore>>,
    blob_store: Option<Arc<BlobStore>>,
    join_request_inbox: Option<Arc<dyn JoinRequestInbox>>,
    join_response_inbox: Option<Arc<dyn JoinResponseInbox>>,
    trust_pins: Arc<Mutex<WorkspaceTrustPinStore>>,
) -> Result<WireSyncResponse, NetError> {
    let kind = WireSyncRequestKind::try_from(request.kind)
        .map_err(|_| NetError::Protocol(format!("unknown sync request kind {}", request.kind)))?;

    match kind {
        WireSyncRequestKind::Inventory => {
            validate_request_shape(
                &request,
                "inventory",
                AllowedRequestFields {
                    workspace_id: true,
                    inventory_start_index: true,
                    inventory_limit: true,
                    inventory_after_rowid: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_workspace_id_option("inventory", request.workspace_id.as_deref())?;
            let inventory_page = inventory_page_request(&request)?;
            let (event_ids, total_count, inventory_next_cursor) = {
                let store = lock_event_store(&store)?;
                workspace_scoped_inventory(
                    &store,
                    &trust_pins,
                    request.workspace_id.as_deref(),
                    inventory_page,
                )?
            };
            #[cfg(feature = "formal-trace")]
            if request.inventory_limit.is_some() || request.inventory_after_rowid.is_some() {
                crate::formal_trace::emit(&serde_json::json!({
                    "action": "FetchNextPage",
                }));
            }
            Ok(WireSyncResponse {
                event_ids: event_ids.into_iter().map(|event_id| event_id.0).collect(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: Some(total_count),
                inventory_next_cursor,
                rbsr_results: Vec::new(),
                peer_capabilities: None,
            })
        }
        WireSyncRequestKind::FetchEvents => {
            validate_request_shape(
                &request,
                "fetch-events",
                AllowedRequestFields {
                    event_ids: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_item_count(
                "fetch-events event id",
                request.event_ids.len(),
                MAX_FETCH_EVENT_IDS_PER_REQUEST,
            )?;
            validate_request_items_unique("fetch-events event id", &request.event_ids)?;
            validate_request_event_ids(request.event_ids.iter().map(String::as_str))?;
            let events = {
                let store = lock_event_store(&store)?;
                let mut events = Vec::new();
                for event_id in request.event_ids {
                    if let Some(event) = store
                        .get_servable_event(&EventId(event_id))
                        .map_err(|error| NetError::Protocol(error.to_string()))?
                    {
                        events.push(event);
                    }
                }
                let candidates = deletion_candidates_for_events(&store, &events)?;
                let scope = workspace_serving_scope(&store, &trust_pins, candidates)?;
                events.retain(|event| scope.allows(&event.event.workspace_id.0, &event.event_id));
                events
            };
            let mut response = WireSyncResponse {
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
                peer_capabilities: None,
            };
            for event in &events {
                response.event_envelopes.push(encode_event_envelope(event));
                validate_sync_response_frame_len("fetch-events", &response)?;
            }
            Ok(response)
        }
        WireSyncRequestKind::PublishEvents => {
            validate_request_shape(
                &request,
                "publish-events",
                AllowedRequestFields {
                    events: true,
                    authorization_events: true,
                    authorization_snapshots: true,
                    workspace_id: true,
                    event_envelopes: true,
                    authorization_event_envelopes: true,
                    authorization_snapshot_envelopes: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_workspace_id_option(
                "publish-events",
                request.workspace_id.as_deref(),
            )?;
            validate_request_item_count(
                "publish-events event",
                request
                    .event_envelopes
                    .len()
                    .saturating_add(request.events.len()),
                MAX_PUBLISH_EVENTS_PER_REQUEST,
            )?;
            validate_request_item_count(
                "publish-events authorization event",
                request
                    .authorization_event_envelopes
                    .len()
                    .saturating_add(request.authorization_events.len()),
                MAX_AUTHORIZATION_EVENTS_PER_REQUEST,
            )?;
            validate_request_item_count(
                "publish-events authorization snapshot",
                request
                    .authorization_snapshot_envelopes
                    .len()
                    .saturating_add(request.authorization_snapshots.len()),
                MAX_AUTHORIZATION_SNAPSHOTS_PER_REQUEST,
            )?;
            let proof_events = decode_and_verify_events(
                request.authorization_event_envelopes,
                request.authorization_events,
            )?;
            let trust_snapshots = decode_and_verify_trust_snapshots(
                request.authorization_snapshot_envelopes,
                request.authorization_snapshots,
            )?;
            let publish_events = decode_and_verify_events(request.event_envelopes, request.events)?;
            validate_publish_event_sets_unique(&proof_events, &publish_events)?;
            validate_trust_snapshots_unique(&trust_snapshots)?;
            let workspace_id = publish_request_workspace_id(
                request.workspace_id.as_deref(),
                &proof_events,
                &trust_snapshots,
                &publish_events,
            )?;

            if let Some(workspace_id) = workspace_id {
                let mut committed = false;
                for _attempt in 0..MAX_PUBLISH_CONFLICT_RETRIES {
                    let store_guard = lock_event_store(&store)?;
                    let mut pins_guard = lock_trust_pins(&trust_pins)?;

                    let history = store_guard
                        .list_servable_events_for_workspace(&workspace_id.0)
                        .map_err(|error| NetError::Protocol(error.to_string()))?;
                    let expected_event_ids = store_guard
                        .list_event_ids_for_workspace(&workspace_id.0)
                        .map_err(|error| NetError::Protocol(error.to_string()))?;
                    let pin = load_effective_workspace_trust_pin(
                        &pins_guard,
                        &store_guard,
                        &workspace_id,
                        &history,
                    )?;
                    let history_has_root = canonical_history_has_root(&history);

                    let validated_pin = validate_publish_against_trust_pin(
                        &pin,
                        &workspace_id,
                        history_has_root,
                        &proof_events,
                        &trust_snapshots,
                        &publish_events,
                    )
                    .inspect_err(|_error| {
                        #[cfg(feature = "formal-trace")]
                        {
                            let msg = _error.to_string();
                            if msg.contains("workspace root mismatch") {
                                crate::formal_trace::emit(&serde_json::json!({
                                    "action": "RejectForgedPublish",
                                }));
                            } else if msg.contains("revoked device") || msg.contains("is revoked") {
                                crate::formal_trace::emit(&serde_json::json!({
                                    "action": "RejectRevokedPublish",
                                }));
                            }
                        }
                    })?;

                    let (authorized_to_store, updated_revoked) = authorize_publish_batch_in_memory(
                        &workspace_id,
                        &history,
                        proof_events.clone(),
                        &trust_snapshots,
                        publish_events.clone(),
                        &pin.revoked_device_ids,
                    )
                    .inspect_err(|_error| {
                        #[cfg(feature = "formal-trace")]
                        {
                            let msg = _error.to_string();
                            if msg.contains("workspace root mismatch") {
                                crate::formal_trace::emit(&serde_json::json!({
                                    "action": "RejectForgedPublish",
                                }));
                            } else if msg.contains("revoked device") || msg.contains("is revoked") {
                                crate::formal_trace::emit(&serde_json::json!({
                                    "action": "RejectRevokedPublish",
                                }));
                            }
                        }
                    })?;

                    let mut final_revoked = updated_revoked;
                    if !history_has_root {
                        final_revoked.extend(validated_pin.revoked_device_ids);
                    }
                    let updated_pin = WorkspaceTrustPin {
                        root: validated_pin.root,
                        revoked_device_ids: final_revoked,
                        max_snapshot_sequence_by_author: validated_pin
                            .max_snapshot_sequence_by_author,
                        max_threshold_governance_epoch: validated_pin
                            .max_threshold_governance_epoch,
                    };

                    if authorized_to_store.is_empty() && updated_pin == pin {
                        committed = true;
                        break;
                    }

                    let encoded_pin = if updated_pin != pin {
                        encode_workspace_trust_pin_bytes(&updated_pin)?
                    } else {
                        None
                    };
                    let local_state_entry = encoded_pin.as_deref().map(|bytes| {
                        (
                            TRUST_PIN_NAMESPACE,
                            workspace_id.0.as_str(),
                            TRUST_PIN_SCHEMA_VERSION,
                            bytes,
                        )
                    });

                    match store_guard
                        .append_events_and_local_state_atomically_if_workspace_history_matches(
                            &workspace_id.0,
                            &expected_event_ids,
                            &authorized_to_store,
                            local_state_entry,
                        ) {
                        Ok(()) => {
                            if updated_pin != pin {
                                pins_guard.upsert(
                                    workspace_id.clone(),
                                    updated_pin,
                                    history_has_root,
                                );
                            }
                            committed = true;
                            break;
                        }
                        Err(StoreError::WorkspaceHistoryChanged) => continue,
                        Err(error) => return Err(NetError::Protocol(error.to_string())),
                    }
                }
                if !committed {
                    return Err(NetError::Protocol(
                        "workspace history changed concurrently during publish".to_owned(),
                    ));
                }
            }

            Ok(WireSyncResponse {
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
                peer_capabilities: None,
            })
        }
        WireSyncRequestKind::SubmitJoinRequest => {
            validate_request_shape(
                &request,
                "submit-join-request",
                AllowedRequestFields {
                    events: true,
                    workspace_id: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_workspace_id_option(
                "submit-join-request",
                request.workspace_id.as_deref(),
            )?;
            validate_request_item_count(
                "submit-join-request payload",
                request.events.len(),
                MAX_JOIN_REQUEST_SUBMISSIONS_PER_REQUEST,
            )?;
            if request.events.is_empty() {
                return Err(NetError::Protocol(
                    "submit-join-request payload is required".to_owned(),
                ));
            }
            for submission in &request.events {
                validate_join_request_submission_bytes(submission)?;
            }
            let Some(inbox) = join_request_inbox else {
                return Err(NetError::Protocol(
                    "join request inbox unavailable".to_owned(),
                ));
            };
            let workspace_id = request.workspace_id.as_deref();
            for submission in request.events {
                inbox.submit_join_request(workspace_id, submission)?;
            }
            Ok(WireSyncResponse {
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
                peer_capabilities: None,
            })
        }
        WireSyncRequestKind::SubmitJoinResponse => {
            validate_request_shape(
                &request,
                "submit-join-response",
                AllowedRequestFields {
                    events: true,
                    workspace_id: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_workspace_id_option(
                "submit-join-response",
                request.workspace_id.as_deref(),
            )?;
            validate_request_item_count(
                "submit-join-response payload",
                request.events.len(),
                MAX_JOIN_RESPONSE_SUBMISSIONS_PER_REQUEST,
            )?;
            if request.events.is_empty() {
                return Err(NetError::Protocol(
                    "submit-join-response payload is required".to_owned(),
                ));
            }
            for submission in &request.events {
                validate_join_response_submission_bytes(submission)?;
            }
            let Some(inbox) = join_response_inbox else {
                return Err(NetError::Protocol(
                    "join response inbox unavailable".to_owned(),
                ));
            };
            let workspace_id = request.workspace_id.as_deref();
            for submission in request.events {
                inbox.submit_join_response(workspace_id, submission)?;
            }
            Ok(WireSyncResponse {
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
                peer_capabilities: None,
            })
        }
        WireSyncRequestKind::FetchJoinRequests => {
            validate_request_shape(
                &request,
                "fetch-join-requests",
                AllowedRequestFields {
                    workspace_id: true,
                    inventory_limit: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            Err(NetError::Protocol(
                "remote join request listing is disabled".to_owned(),
            ))
        }
        WireSyncRequestKind::FetchJoinResponses => {
            validate_request_shape(
                &request,
                "fetch-join-responses",
                AllowedRequestFields {
                    event_ids: true,
                    workspace_id: true,
                    inventory_limit: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            let workspace_id = required_request_workspace_id(
                "fetch-join-responses",
                request.workspace_id.as_deref(),
            )?;
            let limit = request_access_envelope_fetch_limit(
                "fetch-join-responses",
                request.inventory_limit,
                MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
            )?;
            validate_request_item_count(
                "fetch-join-responses request id",
                request.event_ids.len(),
                MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
            )?;
            validate_request_items_unique("fetch-join-responses request id", &request.event_ids)?;
            let requested = validated_join_response_request_ids(&request.event_ids)?;
            let Some(inbox) = join_response_inbox else {
                return Err(NetError::Protocol(
                    "join response inbox unavailable".to_owned(),
                ));
            };
            let responses =
                inbox.list_join_responses_for_requests(workspace_id, &request.event_ids, limit)?;
            let envelopes = filter_join_responses_for_requests(responses, &requested, limit)?;
            validate_request_item_count("fetch-join-responses payload", envelopes.len(), limit)?;
            for envelope in &envelopes {
                validate_join_response_submission_bytes(envelope)?;
            }
            let response = WireSyncResponse {
                event_ids: Vec::new(),
                events: envelopes,
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: Vec::new(),
                peer_capabilities: None,
            };
            validate_sync_response_frame_len("fetch-join-responses", &response)?;
            Ok(response)
        }
        WireSyncRequestKind::PutBlobs => {
            validate_request_shape(
                &request,
                "put-blobs",
                AllowedRequestFields {
                    blobs: true,
                    blob_descriptors: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_item_count(
                "put-blobs blob",
                request.blobs.len(),
                MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST,
            )?;
            validate_request_item_count(
                "put-blobs descriptor",
                request.blob_descriptors.len(),
                MAX_BLOB_UPLOAD_DESCRIPTORS_PER_REQUEST,
            )?;
            let descriptors = validate_put_blobs_request_uploads(&request)?;
            let blob_store = blob_store
                .as_ref()
                .ok_or_else(|| NetError::Protocol("blob store unavailable".to_owned()))?;
            if descriptors.is_empty() {
                for blob in request.blobs {
                    blob_store
                        .put_bytes_with_hash(&blob.hash, &blob.bytes)
                        .map_err(|error| NetError::Protocol(error.to_string()))?;
                }
            } else {
                for descriptor in &descriptors {
                    if let Ok(Some(existing)) = blob_store.get_manifest(&descriptor.hash)
                        && &existing != descriptor
                    {
                        return Err(NetError::Protocol(
                            "conflicting blob manifest already exists".to_owned(),
                        ));
                    }
                    if let Ok(Some(existing_bytes)) = blob_store.get_bytes(&descriptor.hash)
                        && existing_bytes.len() as u64 != descriptor.byte_len
                    {
                        return Err(NetError::Protocol(
                            "conflicting blob manifest disagrees with stored blob".to_owned(),
                        ));
                    }
                }
                for descriptor in &descriptors {
                    blob_store
                        .put_manifest(descriptor)
                        .map_err(|error| NetError::Protocol(error.to_string()))?;
                }
                for blob in request.blobs {
                    blob_store
                        .put_chunk_with_hash(&blob.hash, &blob.bytes)
                        .map_err(|error| NetError::Protocol(error.to_string()))?;
                }
            }
            Ok(WireSyncResponse {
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
                peer_capabilities: None,
            })
        }
        WireSyncRequestKind::FetchBlobs => {
            validate_request_shape(
                &request,
                "fetch-blobs",
                AllowedRequestFields {
                    blob_hashes: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_item_count(
                "fetch-blobs blob hash",
                request.blob_hashes.len(),
                MAX_FETCH_BLOB_HASHES_PER_REQUEST,
            )?;
            validate_request_items_unique("fetch-blobs blob hash", &request.blob_hashes)?;
            validate_request_blob_hashes(&request.blob_hashes)?;
            let blob_store = blob_store
                .as_ref()
                .ok_or_else(|| NetError::Protocol("blob store unavailable".to_owned()))?;
            let mut response = WireSyncResponse {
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
                peer_capabilities: None,
            };
            for hash in request.blob_hashes {
                if let Some(availability) = blob_store
                    .availability(&hash)
                    .map_err(|error| NetError::Protocol(error.to_string()))?
                {
                    response
                        .blob_availability
                        .push(availability_to_wire(&availability));
                    validate_sync_response_frame_len("fetch-blobs", &response)?;
                }
                let manifest = blob_store
                    .get_manifest(&hash)
                    .map_err(|error| NetError::Protocol(error.to_string()))?;
                if let Some(bytes) = blob_store
                    .get_bytes(&hash)
                    .map_err(|error| NetError::Protocol(error.to_string()))?
                {
                    if manifest.is_none() || bytes.len() <= MAX_WHOLE_BLOB_UPLOAD_BATCH_BYTES {
                        response.blobs.push(WireBlobEnvelope {
                            hash: hash.clone(),
                            bytes,
                        });
                        validate_sync_response_frame_len("fetch-blobs", &response)?;
                    }
                } else if let Some(bytes) = blob_store
                    .get_chunk(&hash)
                    .map_err(|error| NetError::Protocol(error.to_string()))?
                {
                    response.blobs.push(WireBlobEnvelope {
                        hash: hash.clone(),
                        bytes,
                    });
                    validate_sync_response_frame_len("fetch-blobs", &response)?;
                }
                if let Some(descriptor) = manifest {
                    response
                        .blob_descriptors
                        .push(descriptor_to_wire(&descriptor));
                    validate_sync_response_frame_len("fetch-blobs", &response)?;
                }
            }
            Ok(response)
        }
        WireSyncRequestKind::FetchBlobAvailability => {
            validate_request_shape(
                &request,
                "fetch-blob-availability",
                AllowedRequestFields {
                    blob_hashes: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_item_count(
                "fetch-blob-availability blob hash",
                request.blob_hashes.len(),
                MAX_FETCH_BLOB_HASHES_PER_REQUEST,
            )?;
            validate_request_items_unique(
                "fetch-blob-availability blob hash",
                &request.blob_hashes,
            )?;
            validate_request_blob_hashes(&request.blob_hashes)?;
            let blob_store = blob_store
                .as_ref()
                .ok_or_else(|| NetError::Protocol("blob store unavailable".to_owned()))?;
            let mut response = WireSyncResponse {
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
                peer_capabilities: None,
            };
            for hash in request.blob_hashes {
                if let Some(availability) = blob_store
                    .availability(&hash)
                    .map_err(|error| NetError::Protocol(error.to_string()))?
                {
                    response
                        .blob_availability
                        .push(availability_to_wire(&availability));
                    validate_sync_response_frame_len("fetch-blob-availability", &response)?;
                }
            }
            Ok(response)
        }
        WireSyncRequestKind::RbsrReconcile => {
            validate_request_shape(
                &request,
                "rbsr-reconcile",
                AllowedRequestFields {
                    workspace_id: true,
                    rbsr_ranges: true,
                    inventory_limit: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            validate_request_workspace_id_option(
                "rbsr-reconcile",
                request.workspace_id.as_deref(),
            )?;
            validate_rbsr_request_ranges(&request.rbsr_ranges)?;
            let leaf_threshold = match request.inventory_limit {
                Some(0) => {
                    return Err(NetError::Protocol(
                        "rbsr-reconcile inventory_limit must be greater than zero".to_owned(),
                    ));
                }
                Some(limit) => inventory_page_value("rbsr-reconcile inventory_limit", limit)?
                    .min(MAX_INVENTORY_EVENT_IDS_PER_RESPONSE),
                None => RBSR_LEAF_THRESHOLD,
            };
            let sorted_items = {
                let store = lock_event_store(&store)?;
                let workspace_id = request.workspace_id.as_deref();
                let candidates = store
                    .workspace_deletion_candidate_ids(workspace_id)
                    .map_err(|error| NetError::Protocol(error.to_string()))?;
                let scope = workspace_serving_scope(&store, &trust_pins, candidates)?;
                load_sorted_rbsr_items_filtered(&store, workspace_id, |ws, id| {
                    scope.allows(ws, id)
                })?
            };
            let rbsr_results =
                evaluate_rbsr_ranges(&sorted_items, &request.rbsr_ranges, leaf_threshold)?;
            let response = WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results,
                peer_capabilities: None,
            };
            validate_sync_response_frame_len("rbsr-reconcile", &response)?;
            Ok(response)
        }
        WireSyncRequestKind::PeerHello => {
            validate_request_shape(
                &request,
                "peer-hello",
                AllowedRequestFields {
                    peer_capabilities: true,
                    ..AllowedRequestFields::empty()
                },
            )?;
            if let Some(ref peer_caps) = request.peer_capabilities {
                let _ = validate_peer_capabilities(peer_caps)?;
            }
            Ok(WireSyncResponse {
                peer_capabilities: Some(local_peer_capabilities()),
                ..Default::default()
            })
        }
        WireSyncRequestKind::Unspecified => Ok(WireSyncResponse {
            event_ids: Vec::new(),
            events: Vec::new(),
            error: Some("unspecified sync request kind".to_owned()),
            blobs: Vec::new(),
            blob_descriptors: Vec::new(),
            blob_availability: Vec::new(),
            event_envelopes: Vec::new(),
            inventory_total_count: None,
            inventory_next_cursor: None,
            rbsr_results: Vec::new(),
            peer_capabilities: None,
        }),
    }
}
