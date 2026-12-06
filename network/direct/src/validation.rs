use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard},
};

use chaft_core::{WorkspaceAccessIndex, WorkspaceState};
use chaft_identity::{verify_self_contained_event, verify_self_contained_trust_snapshot};
use chaft_media::{BlobAvailability, BlobDescriptor, blob_hash, validate_blob_descriptor};
use chaft_net::NetError;
use chaft_store::{EventStore, validate_signed_event_json_size};
use chaft_types::{
    AttachmentRef, ChannelId, DeviceId, EventBody, EventId, PayloadEncryption, SealedPayload,
    SignedEvent, SignedTrustSnapshot, WorkspaceId, validate_workspace_id_str,
};
use chaft_wire::{
    WireBlobAvailability, WireBlobDescriptor, WireBlobEnvelope, WireEventEnvelope,
    WireSignedTrustSnapshot, WireSyncRequest, WireSyncRequestKind, WireSyncResponse, decode_event,
    decode_event_envelope, decode_trust_snapshot, decode_trust_snapshot_envelope,
    encode_event_envelope, encode_sync_request, encode_trust_snapshot_envelope,
};
use prost::Message as _;

use crate::{client_wire::*, *};

pub(crate) fn validate_request_item_count(
    context: &str,
    count: usize,
    max: usize,
) -> Result<(), NetError> {
    if count <= max {
        return Ok(());
    }

    Err(NetError::Protocol(format!(
        "{context} count {count} exceeds max {max}"
    )))
}

pub(crate) fn validate_request_items_unique(
    context: &str,
    values: &[String],
) -> Result<(), NetError> {
    let mut seen = BTreeSet::new();
    for value in values {
        if !seen.insert(value.as_str()) {
            return Err(NetError::Protocol(format!("{context} duplicate value")));
        }
    }
    Ok(())
}

pub(crate) fn validate_join_response_request_id(request_id: &str) -> Result<(), NetError> {
    let bytes = request_id.as_bytes();
    if bytes.is_empty() {
        return Err(NetError::Protocol(
            "fetch-join-responses request id is empty".to_owned(),
        ));
    }
    if bytes.len() > MAX_JOIN_RESPONSE_REQUEST_ID_BYTES {
        return Err(NetError::Protocol(format!(
            "fetch-join-responses request id length {} exceeds max {}",
            bytes.len(),
            MAX_JOIN_RESPONSE_REQUEST_ID_BYTES
        )));
    }
    if !bytes.iter().all(|byte| {
        matches!(
            byte,
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-'
        )
    }) {
        return Err(NetError::Protocol(
            "fetch-join-responses request id contains unsupported characters".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn validated_join_response_request_ids(
    request_ids: &[String],
) -> Result<BTreeSet<String>, NetError> {
    if request_ids.is_empty() {
        return Err(NetError::Protocol(
            "fetch-join-responses requires at least one request id".to_owned(),
        ));
    }
    validate_request_item_count(
        "fetch-join-responses request id",
        request_ids.len(),
        MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
    )?;
    validate_request_items_unique("fetch-join-responses request id", request_ids)?;
    for request_id in request_ids {
        validate_join_response_request_id(request_id)?;
    }
    Ok(request_ids.iter().cloned().collect())
}

pub(crate) fn deduplicate_join_response_request_ids(
    request_ids: Vec<String>,
) -> Result<Vec<String>, NetError> {
    let mut seen = BTreeSet::new();
    let mut unique = Vec::with_capacity(request_ids.len());
    for request_id in request_ids {
        validate_join_response_request_id(&request_id)?;
        if seen.insert(request_id.clone()) {
            unique.push(request_id);
        }
    }
    validate_request_item_count(
        "fetch-join-responses request id",
        unique.len(),
        MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
    )?;
    Ok(unique)
}

pub(crate) fn join_response_request_id(response: &[u8]) -> Result<String, NetError> {
    let value: serde_json::Value = serde_json::from_slice(response).map_err(|_| {
        NetError::Protocol("join response payload must be a JSON object".to_owned())
    })?;
    let request_id = value
        .as_object()
        .and_then(|object| object.get("requestId"))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| NetError::Protocol("join response request id is required".to_owned()))?;
    validate_join_response_request_id(request_id)?;
    Ok(request_id.to_owned())
}

pub(crate) fn filter_join_responses_for_requests(
    responses: Vec<Vec<u8>>,
    requested: &BTreeSet<String>,
    max_entries: usize,
) -> Result<Vec<Vec<u8>>, NetError> {
    if requested.is_empty() || max_entries == 0 {
        return Ok(Vec::new());
    }
    let mut filtered = Vec::with_capacity(max_entries.min(requested.len()));
    let mut seen = BTreeSet::new();
    for response in responses {
        // Skip poisoned or malformed inbox entries instead of allowing one bad
        // submission to DoS FetchJoinResponses for legitimate request_ids.
        if validate_join_response_submission_bytes(&response).is_err() {
            continue;
        }
        let Ok(request_id) = join_response_request_id(&response) else {
            continue;
        };
        if !requested.contains(&request_id) || !seen.insert(request_id) {
            continue;
        }
        filtered.push(response);
        if filtered.len() == max_entries {
            break;
        }
    }
    Ok(filtered)
}

pub(crate) fn validate_scoped_join_response_envelopes(
    responses: &[Vec<u8>],
    requested: &BTreeSet<String>,
) -> Result<(), NetError> {
    let mut seen = BTreeSet::new();
    for response in responses {
        let request_id = join_response_request_id(response)?;
        if !requested.contains(&request_id) {
            return Err(NetError::Protocol(
                "peer returned an unrequested join response".to_owned(),
            ));
        }
        if !seen.insert(request_id) {
            return Err(NetError::Protocol(
                "peer returned a duplicate join response".to_owned(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn validate_join_request_submission_bytes(request: &[u8]) -> Result<(), NetError> {
    if request.is_empty() {
        return Err(NetError::Protocol(
            "submit-join-request payload is empty".to_owned(),
        ));
    }
    if request.len() > MAX_JOIN_REQUEST_SUBMISSION_BYTES {
        return Err(NetError::Protocol(format!(
            "submit-join-request payload byte length {} exceeds max {}",
            request.len(),
            MAX_JOIN_REQUEST_SUBMISSION_BYTES
        )));
    }
    Ok(())
}

pub(crate) fn validate_join_response_submission_bytes(response: &[u8]) -> Result<(), NetError> {
    if response.is_empty() {
        return Err(NetError::Protocol(
            "submit-join-response payload is empty".to_owned(),
        ));
    }
    if response.len() > MAX_JOIN_RESPONSE_SUBMISSION_BYTES {
        return Err(NetError::Protocol(format!(
            "submit-join-response payload byte length {} exceeds max {}",
            response.len(),
            MAX_JOIN_RESPONSE_SUBMISSION_BYTES
        )));
    }
    Ok(())
}

pub(crate) fn access_envelope_fetch_limit(
    context: &str,
    max_entries: usize,
    max_allowed: usize,
) -> Result<usize, NetError> {
    if max_entries == 0 {
        return Err(NetError::Protocol(format!(
            "{context} must be greater than zero"
        )));
    }
    validate_request_item_count(context, max_entries, max_allowed)?;
    Ok(max_entries)
}

pub(crate) fn request_access_envelope_fetch_limit(
    context: &str,
    limit: Option<u64>,
    max_allowed: usize,
) -> Result<usize, NetError> {
    let limit = limit
        .ok_or_else(|| NetError::Protocol(format!("{context} inventory_limit is required")))?;
    let limit = usize::try_from(limit)
        .map_err(|_| NetError::Protocol(format!("{context} inventory_limit is too large")))?;
    access_envelope_fetch_limit(&format!("{context} inventory_limit"), limit, max_allowed)
}

pub(crate) fn validate_join_envelope_fetch_response(
    context: &str,
    response: &WireSyncResponse,
    max_entries: usize,
    validate_payload: fn(&[u8]) -> Result<(), NetError>,
) -> Result<(), NetError> {
    if !response.event_ids.is_empty()
        || !response.blobs.is_empty()
        || !response.blob_descriptors.is_empty()
        || !response.blob_availability.is_empty()
        || !response.event_envelopes.is_empty()
        || response.inventory_total_count.is_some()
        || response.inventory_next_cursor.is_some()
        || !response.rbsr_results.is_empty()
    {
        return Err(NetError::Protocol(format!(
            "{context} response contains unexpected fields"
        )));
    }
    validate_request_item_count(
        &format!("{context} payload"),
        response.events.len(),
        max_entries,
    )?;
    for payload in &response.events {
        validate_payload(payload)?;
    }
    Ok(())
}

pub(crate) fn required_request_workspace_id<'a>(
    context: &str,
    workspace_id: Option<&'a str>,
) -> Result<&'a str, NetError> {
    let workspace_id = workspace_id
        .ok_or_else(|| NetError::Protocol(format!("{context} workspace ID is required")))?;
    validate_wire_workspace_id(context, workspace_id)?;
    Ok(workspace_id)
}

pub(crate) fn validate_request_workspace_id_option(
    context: &str,
    workspace_id: Option<&str>,
) -> Result<(), NetError> {
    if let Some(workspace_id) = workspace_id {
        validate_wire_workspace_id(context, workspace_id)?;
    }
    Ok(())
}

pub fn validate_wire_workspace_id(context: &str, workspace_id: &str) -> Result<(), NetError> {
    if workspace_id.trim().is_empty() {
        return Err(NetError::Protocol(format!(
            "{context} workspace ID is blank"
        )));
    }
    if workspace_id.trim() != workspace_id {
        return Err(NetError::Protocol(format!(
            "{context} workspace ID must be trimmed"
        )));
    }
    validate_workspace_id_str(workspace_id).map_err(|error| NetError::Protocol(error.to_string()))
}

pub(crate) fn validate_put_blobs_request_uploads(
    request: &WireSyncRequest,
) -> Result<Vec<BlobDescriptor>, NetError> {
    validate_put_blobs_request_uniqueness(request)?;
    if request.blob_descriptors.is_empty() {
        validate_whole_blob_upload_envelopes(&request.blobs)?;
        return Ok(Vec::new());
    }

    let descriptors = request
        .blob_descriptors
        .iter()
        .cloned()
        .map(wire_to_descriptor)
        .collect::<Result<Vec<_>, _>>()?;
    validate_chunk_uploads_declared_by_descriptors(&request.blobs, &descriptors)?;
    validate_chunk_upload_payloads(&request.blobs, &descriptors)?;
    Ok(descriptors)
}

pub(crate) fn validate_put_blobs_request_uniqueness(
    request: &WireSyncRequest,
) -> Result<(), NetError> {
    if request.blob_descriptors.is_empty() {
        validate_blob_envelope_hashes_unique("put-blobs blob", &request.blobs)?;
    } else {
        validate_blob_envelope_hashes_unique("put-blobs chunk", &request.blobs)?;
    }
    validate_blob_descriptor_hashes_unique("put-blobs descriptor", &request.blob_descriptors)
}

pub(crate) fn validate_whole_blob_upload_envelopes(
    blobs: &[WireBlobEnvelope],
) -> Result<(), NetError> {
    for blob in blobs {
        validate_canonical_wire_blob_hash("put-blobs blob", &blob.hash)?;
        validate_blob_envelope_content_hash("put-blobs blob", blob)?;
    }
    Ok(())
}

pub(crate) fn validate_chunk_upload_payloads(
    blobs: &[WireBlobEnvelope],
    descriptors: &[BlobDescriptor],
) -> Result<(), NetError> {
    let expected_lengths = descriptor_chunk_lengths_by_hash(descriptors)?;
    for blob in blobs {
        validate_canonical_wire_blob_hash("put-blobs chunk", &blob.hash)?;
        validate_blob_envelope_content_hash("put-blobs chunk", blob)?;
        let Some(lengths) = expected_lengths.get(&blob.hash) else {
            return Err(NetError::Protocol(format!(
                "put-blobs chunk {} not declared by descriptor",
                blob.hash
            )));
        };
        if !lengths.contains(&blob.bytes.len()) {
            return Err(NetError::Protocol(format!(
                "put-blobs chunk {} byte length {} does not match descriptor",
                blob.hash,
                blob.bytes.len()
            )));
        }
    }
    Ok(())
}

pub(crate) fn descriptor_chunk_lengths_by_hash(
    descriptors: &[BlobDescriptor],
) -> Result<HashMap<String, BTreeSet<usize>>, NetError> {
    let mut lengths_by_hash: HashMap<String, BTreeSet<usize>> = HashMap::new();
    for descriptor in descriptors {
        for (chunk_index, chunk_hash) in descriptor.chunk_hashes.iter().enumerate() {
            lengths_by_hash
                .entry(chunk_hash.clone())
                .or_default()
                .insert(descriptor_chunk_byte_len(descriptor, chunk_index)?);
        }
    }
    Ok(lengths_by_hash)
}

pub(crate) fn descriptor_chunk_byte_len(
    descriptor: &BlobDescriptor,
    chunk_index: usize,
) -> Result<usize, NetError> {
    if chunk_index + 1 < descriptor.chunk_hashes.len() {
        return Ok(descriptor.chunk_size);
    }

    let chunk_size = u64::try_from(descriptor.chunk_size)
        .map_err(|_| NetError::Protocol("blob descriptor chunk size overflows u64".to_owned()))?;
    let chunks_before = u64::try_from(chunk_index)
        .map_err(|_| NetError::Protocol("blob descriptor chunk index overflows u64".to_owned()))?;
    let consumed_before = chunks_before
        .checked_mul(chunk_size)
        .ok_or_else(|| NetError::Protocol("blob descriptor byte length overflows".to_owned()))?;
    let remaining = descriptor
        .byte_len
        .checked_sub(consumed_before)
        .ok_or_else(|| NetError::Protocol("invalid blob descriptor".to_owned()))?;
    usize::try_from(remaining).map_err(|_| {
        NetError::Protocol("blob descriptor chunk byte length overflows usize".to_owned())
    })
}

pub(crate) fn validate_blob_envelope_content_hash(
    context: &str,
    blob: &WireBlobEnvelope,
) -> Result<(), NetError> {
    let actual = blob_hash(&blob.bytes);
    if actual == blob.hash {
        return Ok(());
    }

    Err(NetError::Protocol(format!(
        "{context} hash mismatch: declared {}, actual {}",
        blob.hash, actual
    )))
}

pub(crate) fn validate_blob_envelope_hashes_unique(
    context: &str,
    blobs: &[WireBlobEnvelope],
) -> Result<(), NetError> {
    let mut seen = BTreeSet::new();
    for blob in blobs {
        if !seen.insert(blob.hash.as_str()) {
            return Err(NetError::Protocol(format!("{context} duplicate value")));
        }
    }
    Ok(())
}

pub(crate) fn validate_blob_descriptor_hashes_unique(
    context: &str,
    descriptors: &[WireBlobDescriptor],
) -> Result<(), NetError> {
    let mut seen = BTreeSet::new();
    for descriptor in descriptors {
        if !seen.insert(descriptor.hash.as_str()) {
            return Err(NetError::Protocol(format!("{context} duplicate value")));
        }
    }
    Ok(())
}

pub(crate) fn validate_canonical_wire_blob_hash(context: &str, hash: &str) -> Result<(), NetError> {
    if is_canonical_wire_blob_hash(hash) {
        return Ok(());
    }

    Err(NetError::Protocol(format!(
        "{context} non-canonical blob hash"
    )))
}

pub fn validate_wire_blob_descriptor_hashes(
    descriptor: &WireBlobDescriptor,
) -> Result<(), NetError> {
    validate_canonical_wire_blob_hash("blob descriptor", &descriptor.hash)?;
    for chunk_hash in &descriptor.chunk_hashes {
        validate_canonical_wire_blob_hash("blob descriptor chunk", chunk_hash)?;
    }
    Ok(())
}

pub fn validate_wire_blob_availability_hashes(
    availability: &WireBlobAvailability,
) -> Result<(), NetError> {
    validate_canonical_wire_blob_hash("blob availability", &availability.hash)?;
    if let Some(descriptor) = availability.descriptor.as_ref() {
        validate_wire_blob_descriptor_hashes(descriptor)?;
    }
    for chunk_hash in &availability.available_chunk_hashes {
        validate_canonical_wire_blob_hash("blob availability available chunk", chunk_hash)?;
    }
    for chunk_hash in &availability.missing_chunk_hashes {
        validate_canonical_wire_blob_hash("blob availability missing chunk", chunk_hash)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct AllowedRequestFields {
    pub(crate) event_ids: bool,
    pub(crate) events: bool,
    pub(crate) authorization_events: bool,
    pub(crate) authorization_snapshots: bool,
    pub(crate) blob_hashes: bool,
    pub(crate) blobs: bool,
    pub(crate) blob_descriptors: bool,
    pub(crate) workspace_id: bool,
    pub(crate) event_envelopes: bool,
    pub(crate) authorization_event_envelopes: bool,
    pub(crate) authorization_snapshot_envelopes: bool,
    pub(crate) inventory_start_index: bool,
    pub(crate) inventory_limit: bool,
    pub(crate) inventory_after_rowid: bool,
    pub(crate) rbsr_ranges: bool,
    pub(crate) peer_capabilities: bool,
}

impl AllowedRequestFields {
    pub(crate) const fn empty() -> Self {
        Self {
            event_ids: false,
            events: false,
            authorization_events: false,
            authorization_snapshots: false,
            blob_hashes: false,
            blobs: false,
            blob_descriptors: false,
            workspace_id: false,
            event_envelopes: false,
            authorization_event_envelopes: false,
            authorization_snapshot_envelopes: false,
            inventory_start_index: false,
            inventory_limit: false,
            inventory_after_rowid: false,
            rbsr_ranges: false,
            peer_capabilities: false,
        }
    }
}

pub(crate) fn validate_request_shape(
    request: &WireSyncRequest,
    context: &str,
    allowed: AllowedRequestFields,
) -> Result<(), NetError> {
    let mut fields = Vec::new();
    if !allowed.event_ids && !request.event_ids.is_empty() {
        fields.push("event_ids");
    }
    if !allowed.events && !request.events.is_empty() {
        fields.push("events");
    }
    if !allowed.authorization_events && !request.authorization_events.is_empty() {
        fields.push("authorization_events");
    }
    if !allowed.authorization_snapshots && !request.authorization_snapshots.is_empty() {
        fields.push("authorization_snapshots");
    }
    if !allowed.blob_hashes && !request.blob_hashes.is_empty() {
        fields.push("blob_hashes");
    }
    if !allowed.blobs && !request.blobs.is_empty() {
        fields.push("blobs");
    }
    if !allowed.blob_descriptors && !request.blob_descriptors.is_empty() {
        fields.push("blob_descriptors");
    }
    if !allowed.workspace_id && request.workspace_id.is_some() {
        fields.push("workspace_id");
    }
    if !allowed.event_envelopes && !request.event_envelopes.is_empty() {
        fields.push("event_envelopes");
    }
    if !allowed.authorization_event_envelopes && !request.authorization_event_envelopes.is_empty() {
        fields.push("authorization_event_envelopes");
    }
    if !allowed.authorization_snapshot_envelopes
        && !request.authorization_snapshot_envelopes.is_empty()
    {
        fields.push("authorization_snapshot_envelopes");
    }
    if !allowed.inventory_start_index && request.inventory_start_index.is_some() {
        fields.push("inventory_start_index");
    }
    if !allowed.inventory_limit && request.inventory_limit.is_some() {
        fields.push("inventory_limit");
    }
    if !allowed.inventory_after_rowid && request.inventory_after_rowid.is_some() {
        fields.push("inventory_after_rowid");
    }
    if !allowed.rbsr_ranges && !request.rbsr_ranges.is_empty() {
        fields.push("rbsr_ranges");
    }
    if !allowed.peer_capabilities && request.peer_capabilities.is_some() {
        fields.push("peer_capabilities");
    }

    if fields.is_empty() {
        return Ok(());
    }

    Err(NetError::Protocol(format!(
        "peer sent unexpected {context} request fields: {}",
        fields.join(", ")
    )))
}

pub(crate) fn lock_event_store(
    store: &Arc<Mutex<EventStore>>,
) -> Result<MutexGuard<'_, EventStore>, NetError> {
    store
        .lock()
        .map_err(|_| NetError::Protocol("event store lock poisoned".to_owned()))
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

pub fn validate_decoded_event_size(event: &SignedEvent) -> Result<(), NetError> {
    validate_signed_event_json_size(event).map_err(|error| NetError::Protocol(error.to_string()))
}

pub(crate) fn decode_and_verify_events(
    event_envelopes: Vec<WireEventEnvelope>,
    event_bytes: Vec<Vec<u8>>,
) -> Result<Vec<SignedEvent>, NetError> {
    let events = decode_events(event_envelopes, event_bytes)?;
    for event in &events {
        verify_self_contained_event(event)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
    }
    Ok(events)
}

pub(crate) fn validate_publish_event_sets_unique(
    proof_events: &[SignedEvent],
    publish_events: &[SignedEvent],
) -> Result<(), NetError> {
    let mut proof_event_ids = BTreeSet::new();
    for event in proof_events {
        if !proof_event_ids.insert(&event.event_id) {
            return Err(NetError::Protocol(format!(
                "publish-events proof event duplicate value {}",
                event.event_id
            )));
        }
    }

    let mut publish_event_ids = BTreeSet::new();
    for event in publish_events {
        if !publish_event_ids.insert(&event.event_id) {
            return Err(NetError::Protocol(format!(
                "publish-events event duplicate value {}",
                event.event_id
            )));
        }
        if proof_event_ids.contains(&event.event_id) {
            return Err(NetError::Protocol(format!(
                "publish-events event also appears as proof event {}",
                event.event_id
            )));
        }
    }

    Ok(())
}

pub(crate) fn validate_trust_snapshots_unique(
    snapshots: &[SignedTrustSnapshot],
) -> Result<(), NetError> {
    let mut seen_snapshots = BTreeSet::new();
    for snapshot in snapshots {
        let key = (
            snapshot.snapshot.signing_bytes(),
            snapshot.root_event.event_id.0.clone(),
            snapshot.author_public_key.clone(),
            snapshot.signature.clone(),
        );
        if !seen_snapshots.insert(key) {
            return Err(NetError::Protocol(format!(
                "publish-events trust snapshot duplicate value {}",
                snapshot.snapshot.root_event_id
            )));
        }
    }
    Ok(())
}

pub(crate) fn decode_and_verify_trust_snapshots(
    snapshot_envelopes: Vec<WireSignedTrustSnapshot>,
    snapshot_bytes: Vec<Vec<u8>>,
) -> Result<Vec<SignedTrustSnapshot>, NetError> {
    let mut snapshots = Vec::with_capacity(snapshot_envelopes.len() + snapshot_bytes.len());
    for envelope in snapshot_envelopes {
        let snapshot = decode_trust_snapshot_envelope(envelope)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        verify_self_contained_trust_snapshot(&snapshot)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        #[cfg(feature = "formal-trace")]
        if crate::formal_trace::is_forged_root(
            &snapshot.snapshot.workspace_id.0,
            &snapshot.snapshot.root_event_id.0,
        ) {
            crate::formal_trace::emit(&serde_json::json!({
                "action": "AttackerForgesSnapshot",
            }));
        }
        snapshots.push(snapshot);
    }
    for bytes in snapshot_bytes {
        let snapshot =
            decode_trust_snapshot(&bytes).map_err(|error| NetError::Protocol(error.to_string()))?;
        verify_self_contained_trust_snapshot(&snapshot)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        #[cfg(feature = "formal-trace")]
        if crate::formal_trace::is_forged_root(
            &snapshot.snapshot.workspace_id.0,
            &snapshot.snapshot.root_event_id.0,
        ) {
            crate::formal_trace::emit(&serde_json::json!({
                "action": "AttackerForgesSnapshot",
            }));
        }
        snapshots.push(snapshot);
    }
    Ok(snapshots)
}

pub(crate) fn publish_request_workspace_id(
    wire_workspace_id: Option<&str>,
    proof_events: &[SignedEvent],
    trust_snapshots: &[SignedTrustSnapshot],
    publish_events: &[SignedEvent],
) -> Result<Option<WorkspaceId>, NetError> {
    validate_request_workspace_id_option("publish-events", wire_workspace_id)?;
    let mut workspace_id =
        wire_workspace_id.map(|workspace_id| WorkspaceId(workspace_id.to_owned()));
    for event in publish_events.iter().chain(proof_events) {
        observe_publish_workspace(&mut workspace_id, &event.event.workspace_id)?;
    }
    for snapshot in trust_snapshots {
        observe_publish_workspace(&mut workspace_id, &snapshot.snapshot.workspace_id)?;
        observe_publish_workspace(&mut workspace_id, &snapshot.root_event.event.workspace_id)?;
    }
    Ok(workspace_id)
}

pub(crate) fn observe_publish_workspace(
    workspace_id: &mut Option<WorkspaceId>,
    candidate: &WorkspaceId,
) -> Result<(), NetError> {
    let Some(existing) = workspace_id else {
        *workspace_id = Some(candidate.clone());
        return Ok(());
    };
    if existing == candidate {
        return Ok(());
    }
    Err(NetError::Protocol(
        "publish request spans multiple workspaces".to_owned(),
    ))
}

pub(crate) fn authorize_publish_batch_in_memory(
    workspace_id: &WorkspaceId,
    history: &[SignedEvent],
    proof_events: Vec<SignedEvent>,
    trust_snapshots: &[SignedTrustSnapshot],
    publish_events: Vec<SignedEvent>,
    initial_revoked: &HashSet<DeviceId>,
) -> Result<(Vec<SignedEvent>, HashSet<DeviceId>), NetError> {
    if proof_events.is_empty() && publish_events.is_empty() {
        return Ok((Vec::new(), initial_revoked.clone()));
    }

    let mut seen_event_ids = history
        .iter()
        .map(|event| event.event_id.clone())
        .collect::<HashSet<_>>();

    let mut history_state = WorkspaceState::new(workspace_id.clone());
    let history_report = history_state
        .apply_batch(history)
        .map_err(|error| NetError::Protocol(error.to_string()))?;
    let mut history_index = history_state.access_index().clone();
    let history_gap_ids = history_report
        .gaps
        .iter()
        .map(|gap| gap.event_id.clone())
        .collect::<HashSet<_>>();

    let mut channel_creations = HashMap::<ChannelId, EventId>::new();
    let mut conflicting_channels = HashSet::<ChannelId>::new();
    let mut conflict_origin_events = HashSet::<EventId>::new();
    for event in history {
        #[cfg(feature = "formal-trace")]
        if matches!(event.event.body, EventBody::WorkspaceCreated { .. }) {
            crate::formal_trace::record_workspace_root(&workspace_id.0, &event.event_id.0);
        }
        record_channel_creation_conflict(
            event,
            &mut channel_creations,
            &mut conflicting_channels,
            &mut conflict_origin_events,
        );
    }

    let mut sorted_history = history.iter().collect::<Vec<_>>();
    sorted_history.sort_by(|left, right| bec_sort_key(left).cmp(&bec_sort_key(right)));

    let mut snapshot_indices = Vec::with_capacity(trust_snapshots.len());
    for snapshot in trust_snapshots {
        let mut idx = WorkspaceAccessIndex::from_trust_snapshot(&snapshot.snapshot)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        if !sorted_history.is_empty() {
            let mut applied = vec![false; sorted_history.len()];
            loop {
                let mut progressed = false;
                for (slot, candidate) in sorted_history.iter().enumerate() {
                    if applied[slot] {
                        continue;
                    }
                    if idx.authorize_and_apply(candidate).is_ok() {
                        applied[slot] = true;
                        progressed = true;
                    }
                }
                if !progressed {
                    break;
                }
            }
        }
        snapshot_indices.push(idx);
    }

    let mut batch_revoked = initial_revoked.clone();
    let mut pending_proof = proof_events;
    pending_proof.sort_by(|left, right| bec_sort_key(left).cmp(&bec_sort_key(right)));
    let proof_removed_later = crate::trust_pins::max_removal_chronological_keys(&pending_proof);
    let mut root_added_by_proof = false;
    let history_has_root = history
        .iter()
        .any(|event| matches!(event.event.body, EventBody::WorkspaceCreated { .. }));

    loop {
        let mut progressed = false;
        let mut next_pending = Vec::new();
        for event in pending_proof {
            if seen_event_ids.contains(&event.event_id) {
                progressed = true;
                continue;
            }
            let allow_reinvite = history_has_root
                && crate::trust_pins::event_is_reinvite_for_authorized_check(
                    &event,
                    &batch_revoked,
                );
            let allow_pre_removal_proof =
                crate::trust_pins::event_targets_device_before_proof_removal(
                    &event,
                    &batch_revoked,
                    &proof_removed_later,
                );
            if !(allow_reinvite || allow_pre_removal_proof) {
                crate::trust_pins::reject_if_event_uses_revoked_device(&event, &batch_revoked)?;
            }
            if check_channel_conflict(&event, &conflicting_channels, &conflict_origin_events)
                .is_ok()
                && history_index.authorize(&event).is_ok()
            {
                validate_replica_event_privacy_policy(&event)?;
                if matches!(event.event.body, EventBody::WorkspaceCreated { .. }) {
                    root_added_by_proof = true;
                }
                let _ = history_index.authorize_and_apply(&event);
                if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
                    batch_revoked.insert(removed_device_id.clone());
                } else if allow_reinvite
                    && let Some(reinvited) = crate::trust_pins::reinvited_device_id(&event)
                    && !history_index.is_removed_device(reinvited)
                {
                    batch_revoked.remove(reinvited);
                }
                for snap_idx in &mut snapshot_indices {
                    let _ = snap_idx.authorize_and_apply(&event);
                }
                record_channel_creation_conflict(
                    &event,
                    &mut channel_creations,
                    &mut conflicting_channels,
                    &mut conflict_origin_events,
                );
                seen_event_ids.insert(event.event_id);
                progressed = true;
            } else {
                next_pending.push(event);
            }
        }
        pending_proof = next_pending;
        if pending_proof.is_empty() {
            break;
        }
        if !progressed {
            let event = &pending_proof[0];
            let err_msg =
                match check_channel_conflict(event, &conflicting_channels, &conflict_origin_events)
                {
                    Err(err) => err.to_string(),
                    Ok(()) => {
                        let snap_err = snapshot_indices
                            .first()
                            .and_then(|snap_idx| snap_idx.authorize(event).err());
                        match (history_has_root, snap_err, history_index.authorize(event)) {
                            (false, Some(err), _) => format!("snapshot: {err}"),
                            (_, _, Err(err)) => err.to_string(),
                            (_, _, Ok(())) => "authorization failed".to_owned(),
                        }
                    }
                };
            return Err(NetError::Protocol(format!(
                "event {} is not authorized by workspace history: {}",
                event.event_id, err_msg
            )));
        }
    }

    if root_added_by_proof && !history_gap_ids.is_empty() {
        let mut applied_gaps = HashSet::new();
        loop {
            let mut progressed = false;
            for candidate in &sorted_history {
                if history_gap_ids.contains(&candidate.event_id)
                    && !applied_gaps.contains(&candidate.event_id)
                    && history_index.authorize_and_apply(candidate).is_ok()
                {
                    applied_gaps.insert(candidate.event_id.clone());
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
    }

    let mut pending_publish = publish_events;
    // Prioritize root, removals, role/policy updates, and governance (classes 0..=2)
    // before general events while preserving topological/input order within class 3+.
    pending_publish.sort_by_key(|event| bec_priority_class(&event.event.body).min(3));
    let publish_removed_later = crate::trust_pins::max_removal_chronological_keys(&pending_publish);
    let mut authorized_to_store = Vec::with_capacity(pending_publish.len());

    loop {
        let mut progressed = false;
        let mut next_pending = Vec::new();
        for event in pending_publish {
            if seen_event_ids.contains(&event.event_id) {
                progressed = true;
                continue;
            }
            let allow_reinvite = history_has_root
                && crate::trust_pins::event_is_reinvite_for_authorized_check(
                    &event,
                    &batch_revoked,
                );
            let allow_pre_removal_invite = !history_has_root
                && crate::trust_pins::reinvited_device_id(&event).is_some_and(|target| {
                    !initial_revoked.contains(target)
                        && crate::trust_pins::event_targets_device_before_proof_removal(
                            &event,
                            &batch_revoked,
                            &publish_removed_later,
                        )
                });
            if !(allow_reinvite || allow_pre_removal_invite) {
                crate::trust_pins::reject_if_event_uses_revoked_device(&event, &batch_revoked)?;
            }
            let authorized =
                check_channel_conflict(&event, &conflicting_channels, &conflict_origin_events)
                    .is_ok()
                    && (history_index.authorize(&event).is_ok()
                        || snapshot_indices
                            .iter()
                            .any(|snap_idx| snap_idx.authorize(&event).is_ok()));

            if authorized {
                validate_replica_event_privacy_policy(&event)?;
                #[cfg(feature = "formal-trace")]
                if matches!(event.event.body, EventBody::WorkspaceCreated { .. }) {
                    crate::formal_trace::record_workspace_root(&workspace_id.0, &event.event_id.0);
                }
                let _ = history_index.authorize_and_apply(&event);
                if let EventBody::MemberRemoved { removed_device_id } = &event.event.body {
                    #[cfg(feature = "formal-trace")]
                    crate::formal_trace::emit(&serde_json::json!({
                        "action": "OwnerRevokesMemberM",
                        "revoked": "MemberM",
                    }));
                    batch_revoked.insert(removed_device_id.clone());
                } else if allow_reinvite
                    && let Some(reinvited) = crate::trust_pins::reinvited_device_id(&event)
                    && !history_index.is_removed_device(reinvited)
                {
                    batch_revoked.remove(reinvited);
                }
                for snap_idx in &mut snapshot_indices {
                    let _ = snap_idx.authorize_and_apply(&event);
                }
                record_channel_creation_conflict(
                    &event,
                    &mut channel_creations,
                    &mut conflicting_channels,
                    &mut conflict_origin_events,
                );
                seen_event_ids.insert(event.event_id.clone());
                authorized_to_store.push(event);
                progressed = true;
            } else {
                next_pending.push(event);
            }
        }
        pending_publish = next_pending;
        if pending_publish.is_empty() {
            break;
        }
        if !progressed {
            let event = &pending_publish[0];
            let err_msg =
                match check_channel_conflict(event, &conflicting_channels, &conflict_origin_events)
                {
                    Err(err) => err.to_string(),
                    Ok(()) => {
                        let snap_err = snapshot_indices
                            .first()
                            .and_then(|snap_idx| snap_idx.authorize(event).err());
                        match (history_has_root, snap_err, history_index.authorize(event)) {
                            (false, Some(err), _) => format!("snapshot: {err}"),
                            (_, _, Err(err)) => err.to_string(),
                            (_, _, Ok(())) => "authorization failed".to_owned(),
                        }
                    }
                };
            return Err(NetError::Protocol(format!(
                "event {} is not authorized by workspace history: {}",
                event.event_id, err_msg
            )));
        }
    }

    Ok((authorized_to_store, batch_revoked))
}

fn bec_priority_class(body: &EventBody) -> u8 {
    match body {
        EventBody::WorkspaceCreated { .. } => 0,
        EventBody::MemberRemoved { .. } => 1,
        EventBody::MemberRoleUpdated { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::WorkspaceInviteResolved { .. }
        | EventBody::WorkspaceJoinRequestResolved { .. }
        | EventBody::ChannelMemberRemoved { .. }
        | EventBody::ThresholdGovernancePolicyConfigured { .. }
        | EventBody::ThresholdGovernanceProposalCreated { .. }
        | EventBody::ThresholdGovernanceShareSubmitted { .. }
        | EventBody::ThresholdGovernanceFinalized { .. } => 2,
        EventBody::MemberInvited { .. }
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
        | EventBody::WorkspacePeerInviteCreated { .. }
        | EventBody::WorkspacePeerInviteRedeemed { .. }
        | EventBody::WorkspaceJoinRequestRecorded { .. }
        | EventBody::ChannelCreated { .. }
        | EventBody::DirectMessageChannelCreated { .. }
        | EventBody::ChannelMemberAdded { .. }
        | EventBody::PersonDeviceLinked { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
        | EventBody::OpenMlsChannelGroupMemberAdded { .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
        | EventBody::ContentKeyEpochPublished { .. } => 3,
        _ => 4,
    }
}

pub(crate) fn bec_sort_key(event: &SignedEvent) -> (u8, i64, u32, &EventId) {
    (
        bec_priority_class(&event.event.body),
        event.event.timestamp.physical_ms,
        event.event.timestamp.logical,
        &event.event_id,
    )
}

fn event_declared_channel_id(event: &SignedEvent) -> Option<&ChannelId> {
    let body_channel = match &event.event.body {
        EventBody::ChannelCreated { channel_id, .. }
        | EventBody::DirectMessageChannelCreated { channel_id, .. }
        | EventBody::ChannelDetailsUpdated { channel_id, .. }
        | EventBody::ChannelMemberAdded { channel_id, .. }
        | EventBody::ChannelMemberRemoved { channel_id, .. }
        | EventBody::OpenMlsChannelGroupMemberAdded { channel_id, .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { channel_id, .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. }
        | EventBody::ReadMarkerUpdated { channel_id, .. } => Some(channel_id),
        EventBody::ContentKeyEpochPublished {
            scope: chaft_types::ContentKeyScope::Channel { channel_id },
            ..
        } => Some(channel_id),
        _ => None,
    };
    body_channel.or(event.event.channel_id.as_ref())
}

fn record_channel_creation_conflict(
    event: &SignedEvent,
    channel_creations: &mut HashMap<ChannelId, EventId>,
    conflicting_channels: &mut HashSet<ChannelId>,
    conflict_origin_events: &mut HashSet<EventId>,
) {
    if let EventBody::ChannelCreated { channel_id, .. }
    | EventBody::DirectMessageChannelCreated { channel_id, .. } = &event.event.body
    {
        if let Some(existing_event_id) = channel_creations.get(channel_id) {
            if existing_event_id != &event.event_id {
                conflicting_channels.insert(channel_id.clone());
                conflict_origin_events.insert(existing_event_id.clone());
                conflict_origin_events.insert(event.event_id.clone());
            }
        } else {
            channel_creations.insert(channel_id.clone(), event.event_id.clone());
        }
    } else if event
        .event
        .parents
        .iter()
        .any(|parent| conflict_origin_events.contains(parent))
    {
        conflict_origin_events.insert(event.event_id.clone());
    }
}

fn check_channel_conflict(
    event: &SignedEvent,
    conflicting_channels: &HashSet<ChannelId>,
    conflict_origin_events: &HashSet<EventId>,
) -> Result<(), chaft_core::AuthorizationError> {
    if let Some(channel_id) = event_declared_channel_id(event)
        && conflicting_channels.contains(channel_id)
    {
        return Err(chaft_core::AuthorizationError::ChannelAlreadyCreated {
            channel_id: channel_id.clone(),
        });
    }
    if event
        .event
        .parents
        .iter()
        .any(|parent_id| conflict_origin_events.contains(parent_id))
    {
        return Err(chaft_core::AuthorizationError::ChannelAlreadyCreated {
            channel_id: event_declared_channel_id(event)
                .cloned()
                .unwrap_or_else(|| ChannelId("conflicting_channel".to_owned())),
        });
    }
    Ok(())
}

pub(crate) fn validate_chunk_uploads_declared_by_descriptors(
    blobs: &[WireBlobEnvelope],
    descriptors: &[BlobDescriptor],
) -> Result<(), NetError> {
    let declared_chunk_hashes = descriptors
        .iter()
        .flat_map(|descriptor| descriptor.chunk_hashes.iter().map(String::as_str))
        .collect::<BTreeSet<_>>();

    for blob in blobs {
        if !declared_chunk_hashes.contains(blob.hash.as_str()) {
            return Err(NetError::Protocol(format!(
                "put-blobs chunk {} not declared by descriptor",
                blob.hash
            )));
        }
    }

    Ok(())
}

pub(crate) fn descriptor_to_wire(descriptor: &BlobDescriptor) -> WireBlobDescriptor {
    WireBlobDescriptor {
        hash: descriptor.hash.clone(),
        byte_len: descriptor.byte_len,
        chunk_size: descriptor.chunk_size as u64,
        chunk_hashes: descriptor.chunk_hashes.clone(),
    }
}

pub fn build_publish_events_requests(
    events: Vec<SignedEvent>,
    authorization_events: Vec<SignedEvent>,
    authorization_snapshots: Vec<SignedTrustSnapshot>,
) -> Result<Vec<WireSyncRequest>, NetError> {
    if events.is_empty() {
        return Ok(Vec::new());
    }
    validate_publish_event_sets_unique(&authorization_events, &events)?;
    validate_trust_snapshots_unique(&authorization_snapshots)?;

    let event_envelopes = events.iter().map(encode_event_envelope).collect::<Vec<_>>();
    let authorization_event_envelopes = authorization_events
        .iter()
        .map(encode_event_envelope)
        .collect::<Vec<_>>();
    let authorization_snapshot_envelopes = authorization_snapshots
        .iter()
        .map(encode_trust_snapshot_envelope)
        .collect::<Vec<_>>();

    build_publish_event_envelope_requests(
        event_envelopes,
        authorization_event_envelopes,
        authorization_snapshot_envelopes,
    )
}

pub(crate) fn build_publish_event_envelope_requests(
    event_envelopes: Vec<WireEventEnvelope>,
    authorization_event_envelopes: Vec<WireEventEnvelope>,
    authorization_snapshot_envelopes: Vec<WireSignedTrustSnapshot>,
) -> Result<Vec<WireSyncRequest>, NetError> {
    validate_request_item_count(
        "publish-events authorization event",
        authorization_event_envelopes.len(),
        MAX_AUTHORIZATION_EVENTS_PER_REQUEST,
    )?;
    validate_request_item_count(
        "publish-events authorization snapshot",
        authorization_snapshot_envelopes.len(),
        MAX_AUTHORIZATION_SNAPSHOTS_PER_REQUEST,
    )?;

    let proof_bytes = encode_sync_request(&publish_events_request_from_envelopes(
        Vec::new(),
        authorization_event_envelopes.clone(),
        authorization_snapshot_envelopes.clone(),
    ))
    .len();
    if proof_bytes > MAX_FRAME_LEN {
        return Err(NetError::Protocol(format!(
            "publish proof frame length {proof_bytes} exceeds max {MAX_FRAME_LEN}"
        )));
    }

    let mut requests = Vec::new();
    let mut batch = Vec::new();
    let mut batch_bytes = proof_bytes;

    for envelope in event_envelopes {
        let event_bytes = message_field_encoded_len(envelope.encoded_len());
        let single_frame_bytes = proof_bytes.saturating_add(event_bytes);
        if single_frame_bytes > MAX_FRAME_LEN {
            return Err(NetError::Protocol(format!(
                "publish event frame length {single_frame_bytes} exceeds max {MAX_FRAME_LEN}"
            )));
        }

        if !batch.is_empty()
            && (batch.len() >= MAX_PUBLISH_EVENTS_PER_REQUEST
                || batch_bytes.saturating_add(event_bytes) > MAX_EVENT_UPLOAD_BATCH_BYTES)
        {
            requests.push(publish_events_request_from_envelopes(
                std::mem::take(&mut batch),
                authorization_event_envelopes.clone(),
                authorization_snapshot_envelopes.clone(),
            ));
            batch_bytes = proof_bytes;
        }

        batch_bytes = batch_bytes.saturating_add(event_bytes);
        batch.push(envelope);
    }

    if !batch.is_empty() {
        requests.push(publish_events_request_from_envelopes(
            batch,
            authorization_event_envelopes,
            authorization_snapshot_envelopes,
        ));
    }

    Ok(requests)
}

pub(crate) fn publish_events_request_from_envelopes(
    event_envelopes: Vec<WireEventEnvelope>,
    authorization_event_envelopes: Vec<WireEventEnvelope>,
    authorization_snapshot_envelopes: Vec<WireSignedTrustSnapshot>,
) -> WireSyncRequest {
    WireSyncRequest {
        kind: WireSyncRequestKind::PublishEvents as i32,
        event_ids: Vec::new(),
        events: Vec::new(),
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id: None,
        event_envelopes,
        authorization_event_envelopes,
        authorization_snapshot_envelopes,
        inventory_start_index: None,
        inventory_limit: None,
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

pub(crate) fn message_field_encoded_len(message_len: usize) -> usize {
    1 + varint_encoded_len(message_len as u64) + message_len
}

pub(crate) fn varint_encoded_len(mut value: u64) -> usize {
    let mut len = 1;
    while value >= 0x80 {
        value >>= 7;
        len += 1;
    }
    len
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

pub(crate) fn availability_to_wire(availability: &BlobAvailability) -> WireBlobAvailability {
    WireBlobAvailability {
        hash: availability.hash.clone(),
        has_whole_blob: availability.has_whole_blob,
        descriptor: availability.descriptor.as_ref().map(descriptor_to_wire),
        available_chunk_hashes: availability.available_chunk_hashes.clone(),
        missing_chunk_hashes: availability.missing_chunk_hashes.clone(),
    }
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

pub(crate) fn validate_replica_event_privacy_policy(event: &SignedEvent) -> Result<(), NetError> {
    match &event.event.body {
        EventBody::MessageCreated { .. }
        | EventBody::MessageReplyCreated { .. }
        | EventBody::MessageEdited { .. } => Err(NetError::Protocol(
            "replica sync requires encrypted message payloads".to_owned(),
        )),
        EventBody::MessageCreatedEncrypted {
            sealed_markdown,
            attachments,
            ..
        }
        | EventBody::MessageReplyCreatedEncrypted {
            sealed_markdown,
            attachments,
            ..
        } => {
            validate_sealed_message_payload(sealed_markdown)?;
            validate_encrypted_attachment_refs(attachments)
        }
        EventBody::MessageEditedEncrypted {
            sealed_markdown, ..
        } => validate_sealed_message_payload(sealed_markdown),
        EventBody::WorkspaceCreated { .. }
        | EventBody::WorkspaceDetailsUpdated { .. }
        | EventBody::MemberInvited { .. }
        | EventBody::MemberRoleUpdated { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
        | EventBody::WorkspacePeerInviteCreated { .. }
        | EventBody::WorkspacePeerInviteRedeemed { .. }
        | EventBody::WorkspaceInviteResolved { .. }
        | EventBody::WorkspaceJoinRequestRecorded { .. }
        | EventBody::WorkspaceJoinRequestResolved { .. }
        | EventBody::MemberRemoved { .. }
        | EventBody::ChannelCreated { .. }
        | EventBody::DirectMessageChannelCreated { .. }
        | EventBody::ChannelDetailsUpdated { .. }
        | EventBody::ChannelMemberAdded { .. }
        | EventBody::ChannelMemberRemoved { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PersonDeviceLinked { .. }
        | EventBody::PersonProfileUpdated { .. }
        | EventBody::DeviceKeyPackagePublished { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
        | EventBody::OpenMlsChannelGroupMemberAdded { .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
        | EventBody::ContentKeyEpochPublished { .. }
        | EventBody::MessageDeleted { .. }
        | EventBody::ReactionAdded { .. }
        | EventBody::ReactionRemoved { .. }
        | EventBody::ReadMarkerUpdated { .. }
        | EventBody::ThresholdGovernancePolicyConfigured { .. }
        | EventBody::ThresholdGovernanceProposalCreated { .. }
        | EventBody::ThresholdGovernanceShareSubmitted { .. }
        | EventBody::ThresholdGovernanceFinalized { .. } => Ok(()),
    }
}

pub(crate) fn validate_sealed_message_payload(sealed: &SealedPayload) -> Result<(), NetError> {
    if sealed.mode != PayloadEncryption::Aes256GcmSiv {
        return Err(NetError::Protocol(
            "replica sync requires AES-256-GCM-SIV encrypted message payloads".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_encrypted_attachment_refs(
    attachments: &[AttachmentRef],
) -> Result<(), NetError> {
    for attachment in attachments {
        let Some(encryption) = &attachment.encryption else {
            return Err(NetError::Protocol(
                "replica sync requires encrypted attachment metadata".to_owned(),
            ));
        };
        if encryption.mode != PayloadEncryption::Aes256GcmSiv {
            return Err(NetError::Protocol(
                "replica sync requires AES-256-GCM-SIV encrypted attachment metadata".to_owned(),
            ));
        }
    }
    Ok(())
}
