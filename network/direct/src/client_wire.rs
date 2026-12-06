use std::collections::BTreeSet;

use chaft_media::{
    BlobDescriptor, blob_hash, validate_blob_availability, validate_blob_descriptor,
};
use chaft_net::{NetError, PeerAddress};
use chaft_types::{EventId, SignedEvent, WorkspaceId, is_canonical_event_id_str};
use chaft_wire::{
    WireBlobEnvelope, WireRbsrRange, WireSyncRequest, WireSyncRequestKind, WireSyncResponse,
    decode_sync_response, encode_sync_request,
};
use prost::Message as _;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{client::*, framing::*, validation::*, *};

pub fn validate_fetch_events_wire_response(
    response: &WireSyncResponse,
    requested_event_count: usize,
) -> Result<(), NetError> {
    validate_response_shape(
        response,
        "unexpected fetch-events",
        AllowedResponseFields {
            events: true,
            event_envelopes: true,
            ..AllowedResponseFields::empty()
        },
    )?;
    validate_response_item_count(
        "fetch-events event",
        response
            .event_envelopes
            .len()
            .saturating_add(response.events.len()),
        requested_event_count,
    )
}

pub fn validate_fetch_events_response(
    events: &[SignedEvent],
    requested_event_ids: &BTreeSet<EventId>,
) -> Result<(), NetError> {
    let mut seen_event_ids = BTreeSet::new();
    for event in events {
        if !requested_event_ids.contains(&event.event_id) {
            return Err(NetError::Protocol(format!(
                "peer returned unrequested event {}",
                event.event_id
            )));
        }
        if !seen_event_ids.insert(event.event_id.clone()) {
            return Err(NetError::Protocol(format!(
                "peer returned duplicate event {}",
                event.event_id
            )));
        }
    }
    Ok(())
}

pub fn validate_inventory_event_ids(event_ids: &[String]) -> Result<(), NetError> {
    let mut seen = BTreeSet::new();
    for event_id in event_ids {
        if !is_canonical_wire_event_id(event_id) {
            return Err(NetError::Protocol(
                "peer returned non-canonical inventory event id".to_owned(),
            ));
        }
        if !seen.insert(event_id.as_str()) {
            return Err(NetError::Protocol(format!(
                "peer returned duplicate inventory event id {event_id}"
            )));
        }
    }
    Ok(())
}

pub fn validate_inventory_response(response: &WireSyncResponse) -> Result<(), NetError> {
    validate_response_shape(
        response,
        "unexpected inventory",
        AllowedResponseFields {
            event_ids: true,
            inventory_total_count: true,
            inventory_next_cursor: true,
            ..AllowedResponseFields::empty()
        },
    )?;
    validate_inventory_event_ids(&response.event_ids)
}

pub fn validate_rbsr_reconcile_response(response: &WireSyncResponse) -> Result<(), NetError> {
    validate_response_shape(
        response,
        "unexpected rbsr-reconcile",
        AllowedResponseFields {
            rbsr_results: true,
            ..AllowedResponseFields::empty()
        },
    )
}

pub fn validate_inventory_page_response(
    response: &WireSyncResponse,
    requested_limit: usize,
) -> Result<(), NetError> {
    if response.event_ids.len() > requested_limit {
        return Err(NetError::Protocol(format!(
            "peer returned inventory page count {} exceeds requested limit {}",
            response.event_ids.len(),
            requested_limit
        )));
    }
    Ok(())
}

pub fn validate_inventory_total_count(total_count: u64) -> Result<usize, NetError> {
    let total_count = usize::try_from(total_count).map_err(|_| {
        NetError::Protocol("peer returned inventory total count too large".to_owned())
    })?;
    if total_count <= MAX_INVENTORY_EVENT_IDS_PER_PULL {
        return Ok(total_count);
    }

    Err(NetError::Protocol(format!(
        "peer returned inventory total count {total_count} exceeds max {MAX_INVENTORY_EVENT_IDS_PER_PULL}"
    )))
}

pub(crate) fn validate_response_item_count(
    context: &str,
    count: usize,
    max: usize,
) -> Result<(), NetError> {
    if count <= max {
        return Ok(());
    }

    Err(NetError::Protocol(format!(
        "peer returned {context} count {count} exceeds requested limit {max}"
    )))
}

pub fn validate_empty_ack_response(response: &WireSyncResponse) -> Result<(), NetError> {
    validate_response_shape(response, "non-empty ack", AllowedResponseFields::empty())
}

#[derive(Clone, Copy)]
pub(crate) struct AllowedResponseFields {
    pub(crate) event_ids: bool,
    pub(crate) events: bool,
    pub(crate) blobs: bool,
    pub(crate) blob_descriptors: bool,
    pub(crate) blob_availability: bool,
    pub(crate) event_envelopes: bool,
    pub(crate) inventory_total_count: bool,
    pub(crate) inventory_next_cursor: bool,
    pub(crate) rbsr_results: bool,
    pub(crate) peer_capabilities: bool,
}

impl AllowedResponseFields {
    pub(crate) const fn empty() -> Self {
        Self {
            event_ids: false,
            events: false,
            blobs: false,
            blob_descriptors: false,
            blob_availability: false,
            event_envelopes: false,
            inventory_total_count: false,
            inventory_next_cursor: false,
            rbsr_results: false,
            peer_capabilities: false,
        }
    }
}

pub(crate) fn validate_response_shape(
    response: &WireSyncResponse,
    context: &str,
    allowed: AllowedResponseFields,
) -> Result<(), NetError> {
    let mut fields = Vec::new();
    if !allowed.event_ids && !response.event_ids.is_empty() {
        fields.push("event_ids");
    }
    if !allowed.events && !response.events.is_empty() {
        fields.push("events");
    }
    if !allowed.blobs && !response.blobs.is_empty() {
        fields.push("blobs");
    }
    if !allowed.blob_descriptors && !response.blob_descriptors.is_empty() {
        fields.push("blob_descriptors");
    }
    if !allowed.blob_availability && !response.blob_availability.is_empty() {
        fields.push("blob_availability");
    }
    if !allowed.event_envelopes && !response.event_envelopes.is_empty() {
        fields.push("event_envelopes");
    }
    if !allowed.inventory_total_count && response.inventory_total_count.is_some() {
        fields.push("inventory_total_count");
    }
    if !allowed.inventory_next_cursor && response.inventory_next_cursor.is_some() {
        fields.push("inventory_next_cursor");
    }
    if !allowed.rbsr_results && !response.rbsr_results.is_empty() {
        fields.push("rbsr_results");
    }
    if !allowed.peer_capabilities && response.peer_capabilities.is_some() {
        fields.push("peer_capabilities");
    }

    if fields.is_empty() {
        return Ok(());
    }

    Err(NetError::Protocol(format!(
        "peer returned {context} response fields: {}",
        fields.join(", ")
    )))
}

pub(crate) fn is_canonical_wire_event_id(event_id: &str) -> bool {
    is_canonical_event_id_str(event_id)
}

pub fn validate_request_event_ids<'a>(
    event_ids: impl IntoIterator<Item = &'a str>,
) -> Result<(), NetError> {
    for event_id in event_ids {
        if !is_canonical_wire_event_id(event_id) {
            return Err(NetError::Protocol(
                "peer requested non-canonical event id".to_owned(),
            ));
        }
    }
    Ok(())
}

pub fn validate_request_blob_hashes(hashes: &[String]) -> Result<(), NetError> {
    for hash in hashes {
        if !is_canonical_wire_blob_hash(hash) {
            return Err(NetError::Protocol(
                "peer requested non-canonical blob hash".to_owned(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn is_canonical_wire_blob_hash(hash: &str) -> bool {
    const BLAKE3_HEX_LEN: usize = 64;

    hash.len() == BLAKE3_HEX_LEN
        && hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) async fn put_blob_envelopes_batched(
    peer: &PeerAddress,
    envelopes: Vec<WireBlobEnvelope>,
) -> Result<(), NetError> {
    let base_bytes = encode_sync_request(&put_blob_envelopes_request(Vec::new())).len();
    let mut batch = Vec::new();
    let mut batch_bytes = base_bytes;

    for envelope in envelopes {
        let envelope_bytes = message_field_encoded_len(envelope.encoded_len());
        let single_frame_bytes = base_bytes.saturating_add(envelope_bytes);
        if single_frame_bytes > MAX_FRAME_LEN {
            return Err(NetError::Protocol(format!(
                "blob upload frame length {single_frame_bytes} exceeds max {MAX_FRAME_LEN}"
            )));
        }

        if !batch.is_empty()
            && (batch.len() >= MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST
                || batch_bytes.saturating_add(envelope_bytes) > MAX_WHOLE_BLOB_UPLOAD_BATCH_BYTES)
        {
            let mut response =
                request_peer(peer, put_blob_envelopes_request(std::mem::take(&mut batch))).await?;
            response_error(response.error.take())?;
            validate_empty_ack_response(&response)?;
            batch_bytes = base_bytes;
        }

        batch_bytes = batch_bytes.saturating_add(envelope_bytes);
        batch.push(envelope);
    }

    if !batch.is_empty() {
        let mut response = request_peer(peer, put_blob_envelopes_request(batch)).await?;
        response_error(response.error.take())?;
        validate_empty_ack_response(&response)?;
    }

    Ok(())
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

pub(crate) async fn fetch_blobs_responses_batched(
    peer: &PeerAddress,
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
        match fetch_blobs_response_once(peer, batch.clone()).await {
            Ok(response) => responses.push(response),
            Err(error) if batch.len() > 1 && response_error_may_be_oversized_response(&error) => {
                let mid = batch.len() / 2;
                pending.push(batch[mid..].to_vec());
                pending.push(batch[..mid].to_vec());
            }
            Err(error) if batch.len() == 1 && response_error_may_be_oversized_response(&error) => {
                continue;
            }
            Err(error) => return Err(error),
        }
    }

    Ok(responses)
}

pub(crate) async fn fetch_blob_availability_responses_batched(
    peer: &PeerAddress,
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
        match fetch_blob_availability_response_once(peer, batch.clone()).await {
            Ok(response) => responses.push(response),
            Err(error) if batch.len() > 1 && response_error_may_be_oversized_response(&error) => {
                let mid = batch.len() / 2;
                pending.push(batch[mid..].to_vec());
                pending.push(batch[..mid].to_vec());
            }
            Err(error) if batch.len() == 1 && response_error_may_be_oversized_response(&error) => {
                continue;
            }
            Err(error) => return Err(error),
        }
    }

    Ok(responses)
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

pub(crate) fn validate_chunk_upload_single_frame_lengths(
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
            base_bytes.saturating_add(message_field_encoded_len(envelope.encoded_len()));
        if frame_len > MAX_FRAME_LEN {
            return Err(NetError::Protocol(format!(
                "chunk upload frame length {frame_len} exceeds max {MAX_FRAME_LEN}"
            )));
        }
    }

    Ok(())
}

pub(crate) async fn fetch_blobs_response_once(
    peer: &PeerAddress,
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
            peer_capabilities: None,
        });
    }

    validate_request_blob_hashes(&hashes)?;
    let requested = hashes.iter().cloned().collect::<BTreeSet<_>>();
    let mut response = request_peer(peer, fetch_blobs_request(hashes)).await?;
    response_error(response.error.take())?;
    validate_fetch_blobs_response(&response, &requested)?;
    Ok(response)
}

pub(crate) async fn fetch_blob_availability_response_once(
    peer: &PeerAddress,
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
            peer_capabilities: None,
        });
    }

    validate_request_blob_hashes(&hashes)?;
    let requested = hashes.iter().cloned().collect::<BTreeSet<_>>();
    let mut response = request_peer(peer, fetch_blob_availability_request(hashes)).await?;
    response_error(response.error.take())?;
    validate_fetch_blob_availability_response(&response, &requested)?;
    Ok(response)
}

pub fn validate_fetch_blobs_response(
    response: &WireSyncResponse,
    requested_hashes: &BTreeSet<String>,
) -> Result<(), NetError> {
    validate_response_shape(
        response,
        "unexpected fetch-blobs",
        AllowedResponseFields {
            blobs: true,
            blob_descriptors: true,
            blob_availability: true,
            ..AllowedResponseFields::empty()
        },
    )?;
    validate_response_item_count(
        "fetch-blobs blob",
        response.blobs.len(),
        requested_hashes.len(),
    )?;
    validate_response_item_count(
        "fetch-blobs descriptor",
        response.blob_descriptors.len(),
        requested_hashes.len(),
    )?;
    validate_response_item_count(
        "fetch-blobs availability",
        response.blob_availability.len(),
        requested_hashes.len(),
    )?;

    let mut blob_hashes = BTreeSet::new();
    for blob in &response.blobs {
        validate_requested_blob_hash("blob", &blob.hash, requested_hashes)?;
        validate_unique_response_blob_hash("blob", &blob.hash, &mut blob_hashes)?;
        let actual = blob_hash(&blob.bytes);
        if actual != blob.hash {
            return Err(NetError::Protocol(format!(
                "fetched blob hash mismatch: expected {}, actual {}",
                blob.hash, actual
            )));
        }
    }

    let mut descriptor_hashes = BTreeSet::new();
    for descriptor in &response.blob_descriptors {
        validate_requested_blob_hash("blob descriptor", &descriptor.hash, requested_hashes)?;
        validate_unique_response_blob_hash(
            "blob descriptor",
            &descriptor.hash,
            &mut descriptor_hashes,
        )?;
        let descriptor = wire_to_descriptor(descriptor.clone())?;
        validate_blob_descriptor(&descriptor)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
    }

    let mut availability_hashes = BTreeSet::new();
    for availability in &response.blob_availability {
        validate_requested_blob_hash("blob availability", &availability.hash, requested_hashes)?;
        validate_unique_response_blob_hash(
            "blob availability",
            &availability.hash,
            &mut availability_hashes,
        )?;
        let availability = wire_to_availability(availability.clone())?;
        validate_blob_availability(&availability)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
    }

    Ok(())
}

pub fn validate_fetch_blob_availability_response(
    response: &WireSyncResponse,
    requested_hashes: &BTreeSet<String>,
) -> Result<(), NetError> {
    validate_response_shape(
        response,
        "unexpected fetch-blob-availability",
        AllowedResponseFields {
            blob_availability: true,
            ..AllowedResponseFields::empty()
        },
    )?;
    validate_response_item_count(
        "fetch-blob-availability availability",
        response.blob_availability.len(),
        requested_hashes.len(),
    )?;

    let mut availability_hashes = BTreeSet::new();
    for availability in &response.blob_availability {
        validate_requested_blob_hash("blob availability", &availability.hash, requested_hashes)?;
        validate_unique_response_blob_hash(
            "blob availability",
            &availability.hash,
            &mut availability_hashes,
        )?;
        let availability = wire_to_availability(availability.clone())?;
        validate_blob_availability(&availability)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
    }

    Ok(())
}

pub(crate) fn validate_unique_response_blob_hash(
    kind: &str,
    hash: &str,
    seen_hashes: &mut BTreeSet<String>,
) -> Result<(), NetError> {
    if seen_hashes.insert(hash.to_owned()) {
        return Ok(());
    }

    Err(NetError::Protocol(format!(
        "peer returned duplicate {kind} {hash}"
    )))
}

pub(crate) fn validate_requested_blob_hash(
    kind: &str,
    hash: &str,
    requested_hashes: &BTreeSet<String>,
) -> Result<(), NetError> {
    if !is_canonical_wire_blob_hash(hash) {
        return Err(NetError::Protocol(format!(
            "peer returned non-canonical {kind} hash"
        )));
    }
    if requested_hashes.contains(hash) {
        return Ok(());
    }
    Err(NetError::Protocol(format!(
        "peer returned unrequested {kind} {hash}"
    )))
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

pub fn rbsr_reconcile_request(
    workspace_id: Option<&WorkspaceId>,
    rbsr_ranges: Vec<WireRbsrRange>,
) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::RbsrReconcile as i32,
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
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges,
        peer_capabilities: None,
    }
}

pub fn fetch_events_error_may_be_oversized_response(error: &NetError) -> bool {
    response_error_may_be_oversized_response(error)
}

pub fn response_error_may_be_oversized_response(error: &NetError) -> bool {
    match error {
        NetError::Protocol(message) => protocol_error_may_be_oversized_response_frame(message),
        NetError::Io(message) => {
            let message = message.to_ascii_lowercase();
            message.contains("early eof")
                || message.contains("failed to fill whole buffer")
                || message.contains("unexpected end of file")
                || message.contains("connection reset")
                || message.contains("broken pipe")
        }
        NetError::Unavailable(_) | NetError::IncompatibleProtocol { .. } => false,
    }
}

pub(crate) fn protocol_error_may_be_oversized_response_frame(message: &str) -> bool {
    let message = message.strip_prefix("protocol error: ").unwrap_or(message);
    if !message.contains(" exceeds max ") {
        return false;
    }

    message.starts_with("frame length ") || message.contains(" response frame length ")
}

pub async fn request_sync_stream<S>(
    stream: &mut S,
    request: WireSyncRequest,
) -> Result<WireSyncResponse, NetError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    write_frame(stream, &encode_sync_request(&request)).await?;
    let response_bytes = read_frame(stream).await?;
    decode_sync_response(&response_bytes).map_err(|error| NetError::Protocol(error.to_string()))
}
