use std::collections::{BTreeSet, HashMap};

use async_trait::async_trait;
use chaft_media::{
    BlobAvailability, BlobDescriptor, blob_hash, describe_blob, validate_blob_descriptor,
    validate_chunk_payload, validate_reassembled_blob,
};
use chaft_net::{ChaftTransport, NetError, PeerAddress};
use chaft_types::{
    EventId, SignedEvent, SignedTrustSnapshot, WorkspaceId,
    direct_tcp_peer_endpoint_address_is_valid,
};
use chaft_wire::{
    WireBlobEnvelope, WireRbsrRange, WireRbsrRangeResult, WireSyncRequest, WireSyncRequestKind,
    WireSyncResponse, encode_event_envelope, encode_sync_request,
};
use prost::Message as _;
use tokio::{net::TcpStream, time::timeout};

use crate::{client_wire::*, framing::*, traits::*, validation::*, *};

#[async_trait]
impl ChaftTransport for DirectTransport {
    async fn connect(&self, peer: PeerAddress) -> Result<(), NetError> {
        let response = DirectTransport::fetch_inventory_page(&peer, None, 0, 0).await?;
        validate_inventory_page_response(&response, 0)
    }

    async fn peer_hello(
        &self,
        peer: &PeerAddress,
    ) -> Result<Option<chaft_net::PeerCapabilities>, NetError> {
        parse_peer_hello_response(request_peer(peer, peer_hello_request()).await?)
    }

    async fn fetch_inventory(&self, peer: &PeerAddress) -> Result<Vec<EventId>, NetError> {
        fetch_inventory_paged(peer, None).await
    }

    async fn fetch_workspace_inventory(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<EventId>, NetError> {
        DirectTransport::fetch_workspace_inventory(self, peer, workspace_id).await
    }

    async fn publish_event(&self, peer: &PeerAddress, event: SignedEvent) -> Result<(), NetError> {
        let request = WireSyncRequest {
            kind: WireSyncRequestKind::PublishEvents as i32,
            event_ids: Vec::new(),
            events: Vec::new(),
            authorization_events: Vec::new(),
            authorization_snapshots: Vec::new(),
            blob_hashes: Vec::new(),
            blobs: Vec::new(),
            blob_descriptors: Vec::new(),
            workspace_id: None,
            event_envelopes: vec![encode_event_envelope(&event)],
            authorization_event_envelopes: Vec::new(),
            authorization_snapshot_envelopes: Vec::new(),
            inventory_start_index: None,
            inventory_limit: None,
            inventory_after_rowid: None,
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        };
        let mut response = request_peer(peer, request).await?;
        response_error(response.error.take())?;
        validate_empty_ack_response(&response)
    }

    async fn fetch_events(
        &self,
        peer: &PeerAddress,
        event_ids: Vec<EventId>,
    ) -> Result<Vec<SignedEvent>, NetError> {
        fetch_events_batched(peer, event_ids).await
    }
}

pub fn prepare_join_request_submission(
    workspace_id: Option<&WorkspaceId>,
    request: &[u8],
) -> Result<PreparedAccessEnvelopeExchange, NetError> {
    validate_join_request_submission_bytes(request)?;
    if let Some(workspace_id) = workspace_id {
        validate_wire_workspace_id("submit-join-request", &workspace_id.0)?;
    }
    Ok(PreparedAccessEnvelopeExchange {
        request: access_envelope_wire_request(
            WireSyncRequestKind::SubmitJoinRequest,
            workspace_id.map(|id| id.0.clone()),
            Vec::new(),
            vec![request.to_vec()],
            None,
        ),
        response: AccessEnvelopeResponseExpectation::EmptyAck,
    })
}

pub fn prepare_join_response_submission(
    workspace_id: Option<&WorkspaceId>,
    response_package: &[u8],
) -> Result<PreparedAccessEnvelopeExchange, NetError> {
    validate_join_response_submission_bytes(response_package)?;
    if let Some(workspace_id) = workspace_id {
        validate_wire_workspace_id("submit-join-response", &workspace_id.0)?;
    }
    Ok(PreparedAccessEnvelopeExchange {
        request: access_envelope_wire_request(
            WireSyncRequestKind::SubmitJoinResponse,
            workspace_id.map(|id| id.0.clone()),
            Vec::new(),
            vec![response_package.to_vec()],
            None,
        ),
        response: AccessEnvelopeResponseExpectation::EmptyAck,
    })
}

pub fn prepare_join_request_fetch(
    workspace_id: &WorkspaceId,
    max_entries: usize,
) -> Result<PreparedAccessEnvelopeExchange, NetError> {
    validate_wire_workspace_id("fetch-join-requests", &workspace_id.0)?;
    let limit = access_envelope_fetch_limit(
        "fetch-join-requests limit",
        max_entries,
        MAX_FETCH_JOIN_REQUESTS_PER_REQUEST,
    )?;
    Ok(PreparedAccessEnvelopeExchange {
        request: access_envelope_wire_request(
            WireSyncRequestKind::FetchJoinRequests,
            Some(workspace_id.0.clone()),
            Vec::new(),
            Vec::new(),
            Some(limit),
        ),
        response: AccessEnvelopeResponseExpectation::JoinRequests { max_entries: limit },
    })
}

pub fn prepare_join_response_fetch(
    workspace_id: &WorkspaceId,
    max_entries: usize,
) -> Result<PreparedAccessEnvelopeExchange, NetError> {
    validate_wire_workspace_id("fetch-join-responses", &workspace_id.0)?;
    let limit = access_envelope_fetch_limit(
        "fetch-join-responses limit",
        max_entries,
        MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
    )?;
    Ok(PreparedAccessEnvelopeExchange {
        request: access_envelope_wire_request(
            WireSyncRequestKind::FetchJoinResponses,
            Some(workspace_id.0.clone()),
            Vec::new(),
            Vec::new(),
            Some(limit),
        ),
        response: AccessEnvelopeResponseExpectation::JoinResponses {
            max_entries: limit,
            requested: None,
        },
    })
}

pub fn prepare_scoped_join_response_fetch(
    workspace_id: &WorkspaceId,
    request_ids: &[String],
    max_entries: usize,
) -> Result<Option<PreparedAccessEnvelopeExchange>, NetError> {
    validate_wire_workspace_id("fetch-join-responses", &workspace_id.0)?;
    let limit = access_envelope_fetch_limit(
        "fetch-join-responses limit",
        max_entries,
        MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
    )?;
    let request_ids = deduplicate_join_response_request_ids(request_ids.to_vec())?;
    if request_ids.is_empty() {
        return Ok(None);
    }
    validate_request_item_count(
        "fetch-join-responses request id",
        request_ids.len(),
        MAX_FETCH_JOIN_RESPONSES_PER_REQUEST,
    )?;
    let requested = request_ids.iter().cloned().collect::<BTreeSet<_>>();
    Ok(Some(PreparedAccessEnvelopeExchange {
        request: access_envelope_wire_request(
            WireSyncRequestKind::FetchJoinResponses,
            Some(workspace_id.0.clone()),
            request_ids,
            Vec::new(),
            Some(limit),
        ),
        response: AccessEnvelopeResponseExpectation::JoinResponses {
            max_entries: limit,
            requested: Some(requested),
        },
    }))
}

pub(crate) fn access_envelope_wire_request(
    kind: WireSyncRequestKind,
    workspace_id: Option<String>,
    event_ids: Vec<String>,
    events: Vec<Vec<u8>>,
    max_entries: Option<usize>,
) -> WireSyncRequest {
    WireSyncRequest {
        kind: kind as i32,
        event_ids,
        events,
        authorization_events: Vec::new(),
        authorization_snapshots: Vec::new(),
        blob_hashes: Vec::new(),
        blobs: Vec::new(),
        blob_descriptors: Vec::new(),
        workspace_id,
        event_envelopes: Vec::new(),
        authorization_event_envelopes: Vec::new(),
        authorization_snapshot_envelopes: Vec::new(),
        inventory_start_index: None,
        inventory_limit: max_entries.map(|limit| limit as u64),
        inventory_after_rowid: None,
        rbsr_ranges: Vec::new(),
        peer_capabilities: None,
    }
}

impl DirectTransport {
    pub async fn fetch_workspace_inventory(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<EventId>, NetError> {
        fetch_inventory_paged(peer, Some(workspace_id)).await
    }

    pub async fn submit_join_request(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        request: Vec<u8>,
    ) -> Result<(), NetError> {
        let exchange = prepare_join_request_submission(workspace_id, &request)?;
        let response = request_peer(peer, exchange.wire_request()).await?;
        exchange.validate_response(response).map(|_| ())
    }

    pub async fn submit_join_response(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        response_package: Vec<u8>,
    ) -> Result<(), NetError> {
        let exchange = prepare_join_response_submission(workspace_id, &response_package)?;
        let response = request_peer(peer, exchange.wire_request()).await?;
        exchange.validate_response(response).map(|_| ())
    }

    pub async fn fetch_join_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        let exchange = prepare_join_request_fetch(workspace_id, max_entries)?;
        let response = request_peer(peer, exchange.wire_request()).await?;
        exchange.validate_response(response)
    }

    pub async fn fetch_join_responses(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        let exchange = prepare_join_response_fetch(workspace_id, max_entries)?;
        let response = request_peer(peer, exchange.wire_request()).await?;
        exchange.validate_response(response)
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
        let response = request_peer(peer, exchange.wire_request()).await?;
        exchange.validate_response(response)
    }

    pub async fn fetch_inventory_page(
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        start_index: usize,
        limit: usize,
    ) -> Result<WireSyncResponse, NetError> {
        let request = WireSyncRequest {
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
            inventory_start_index: Some(start_index as u64),
            inventory_limit: Some(limit as u64),
            inventory_after_rowid: None,
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        };
        let mut response = request_peer(peer, request).await?;
        response_error(response.error.take())?;
        validate_inventory_response(&response)?;
        Ok(response)
    }

    async fn fetch_inventory_after_rowid_page(
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        after_rowid: u64,
        limit: usize,
    ) -> Result<WireSyncResponse, NetError> {
        let request = WireSyncRequest {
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
            inventory_limit: Some(limit as u64),
            inventory_after_rowid: Some(after_rowid),
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        };
        let mut response = request_peer(peer, request).await?;
        response_error(response.error.take())?;
        validate_inventory_response(&response)?;
        Ok(response)
    }

    pub async fn fetch_workspace_inventory_keyset(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<EventId>, NetError> {
        fetch_inventory_keyset_paged(peer, Some(workspace_id)).await
    }

    pub async fn publish_events_with_proof(
        &self,
        peer: &PeerAddress,
        events: Vec<SignedEvent>,
        authorization_events: Vec<SignedEvent>,
    ) -> Result<(), NetError> {
        self.publish_events_with_authorization(peer, events, authorization_events, Vec::new())
            .await
    }

    pub async fn publish_events_with_authorization(
        &self,
        peer: &PeerAddress,
        events: Vec<SignedEvent>,
        authorization_events: Vec<SignedEvent>,
        authorization_snapshots: Vec<SignedTrustSnapshot>,
    ) -> Result<(), NetError> {
        if events.is_empty() {
            return Ok(());
        }

        for request in
            build_publish_events_requests(events, authorization_events, authorization_snapshots)?
        {
            let mut response = request_peer(peer, request).await?;
            response_error(response.error.take())?;
            validate_empty_ack_response(&response)?;
        }
        Ok(())
    }

    pub async fn publish_event_with_proof(
        &self,
        peer: &PeerAddress,
        event: SignedEvent,
        authorization_events: Vec<SignedEvent>,
    ) -> Result<(), NetError> {
        self.publish_events_with_proof(peer, vec![event], authorization_events)
            .await
    }

    pub async fn publish_event_with_trust_snapshot(
        &self,
        peer: &PeerAddress,
        event: SignedEvent,
        authorization_snapshot: SignedTrustSnapshot,
    ) -> Result<(), NetError> {
        self.publish_events_with_authorization(
            peer,
            vec![event],
            Vec::new(),
            vec![authorization_snapshot],
        )
        .await
    }

    pub async fn put_blob(&self, peer: &PeerAddress, bytes: Vec<u8>) -> Result<String, NetError> {
        let mut hashes = self.put_blobs(peer, vec![bytes]).await?;
        hashes
            .pop()
            .ok_or_else(|| NetError::Protocol("blob upload returned no hash".to_owned()))
    }

    pub async fn put_blobs(
        &self,
        peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        if blobs.is_empty() {
            return Ok(Vec::new());
        }

        let (envelopes, hashes) = whole_blob_upload_envelopes(blobs);
        put_blob_envelopes_batched(peer, envelopes).await?;
        Ok(hashes)
    }

    pub async fn fetch_blob(
        &self,
        peer: &PeerAddress,
        hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        let mut blobs = self.fetch_blobs(peer, vec![hash.to_owned()]).await?;
        Ok(blobs.remove(hash))
    }

    pub async fn fetch_blobs(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        if hashes.is_empty() {
            return Ok(HashMap::new());
        }

        let mut blobs = HashMap::new();
        for response in fetch_blobs_responses_batched(peer, hashes).await? {
            blobs.extend(
                response
                    .blobs
                    .into_iter()
                    .map(|blob| (blob.hash, blob.bytes)),
            );
        }
        Ok(blobs)
    }

    pub async fn fetch_blob_availability(
        &self,
        peer: &PeerAddress,
        hash: &str,
    ) -> Result<Option<BlobAvailability>, NetError> {
        let mut availability = self
            .fetch_blob_availabilities(peer, vec![hash.to_owned()])
            .await?;
        Ok(availability.remove(hash))
    }

    pub async fn fetch_blob_availabilities(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        if hashes.is_empty() {
            return Ok(HashMap::new());
        }

        let mut availabilities = HashMap::new();
        for response in fetch_blob_availability_responses_batched(peer, hashes).await? {
            let response_availabilities = response
                .blob_availability
                .into_iter()
                .map(wire_to_availability)
                .map(|availability| {
                    availability.map(|availability| (availability.hash.clone(), availability))
                })
                .collect::<Result<HashMap<_, _>, _>>()?;
            availabilities.extend(response_availabilities);
        }
        Ok(availabilities)
    }

    pub async fn put_blob_chunked(
        &self,
        peer: &PeerAddress,
        bytes: Vec<u8>,
        chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        let descriptor = describe_blob(&bytes, chunk_size);
        validate_blob_descriptor(&descriptor)
            .map_err(|error| NetError::Protocol(error.to_string()))?;
        validate_chunk_upload_single_frame_lengths(&descriptor, &bytes)?;
        let manifest_request = WireSyncRequest {
            kind: WireSyncRequestKind::PutBlobs as i32,
            event_ids: Vec::new(),
            events: Vec::new(),
            authorization_events: Vec::new(),
            authorization_snapshots: Vec::new(),
            blob_hashes: Vec::new(),
            blobs: Vec::new(),
            blob_descriptors: vec![descriptor_to_wire(&descriptor)],
            workspace_id: None,
            event_envelopes: Vec::new(),
            authorization_event_envelopes: Vec::new(),
            authorization_snapshot_envelopes: Vec::new(),
            inventory_start_index: None,
            inventory_limit: None,
            inventory_after_rowid: None,
            rbsr_ranges: Vec::new(),
            peer_capabilities: None,
        };
        let mut manifest_response = request_peer(peer, manifest_request).await?;
        response_error(manifest_response.error.take())?;
        validate_empty_ack_response(&manifest_response)?;

        let availability = self.fetch_blob_availability(peer, &descriptor.hash).await?;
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
            let envelope_bytes = message_field_encoded_len(envelope.encoded_len());
            if !batch.is_empty()
                && (batch.len() >= MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST
                    || batch_bytes.saturating_add(envelope_bytes) > MAX_CHUNK_UPLOAD_BATCH_BYTES)
            {
                let mut chunk_response = request_peer(
                    peer,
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
            let mut chunk_response =
                request_peer(peer, put_blob_chunks_request(&descriptor, batch)).await?;
            response_error(chunk_response.error.take())?;
            validate_empty_ack_response(&chunk_response)?;
        }
        Ok(descriptor)
    }

    pub async fn fetch_blob_chunked(
        &self,
        peer: &PeerAddress,
        hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        let requested_hashes = vec![hash.to_owned()];
        validate_request_blob_hashes(&requested_hashes)?;
        let mut manifest_response = request_peer(
            peer,
            WireSyncRequest {
                kind: WireSyncRequestKind::FetchBlobs as i32,
                event_ids: Vec::new(),
                events: Vec::new(),
                authorization_events: Vec::new(),
                authorization_snapshots: Vec::new(),
                blob_hashes: requested_hashes.clone(),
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
            },
        )
        .await?;
        response_error(manifest_response.error.take())?;
        let requested = requested_hashes.into_iter().collect::<BTreeSet<_>>();
        validate_fetch_blobs_response(&manifest_response, &requested)?;

        if let Some(blob) = manifest_response
            .blobs
            .into_iter()
            .find(|blob| blob.hash == hash)
        {
            return Ok(Some(blob.bytes));
        }

        let Some(descriptor) = manifest_response
            .blob_descriptors
            .into_iter()
            .find(|descriptor| descriptor.hash == hash)
            .map(wire_to_descriptor)
            .transpose()?
        else {
            return Ok(None);
        };

        let chunk_hashes = descriptor
            .chunk_hashes
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let chunks = self.fetch_blobs(peer, chunk_hashes).await?;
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

#[async_trait]
impl AccessEnvelopeTransport for DirectTransport {
    async fn submit_join_request(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        request: Vec<u8>,
    ) -> Result<(), NetError> {
        DirectTransport::submit_join_request(self, peer, workspace_id, request).await
    }

    async fn submit_join_response(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        response_package: Vec<u8>,
    ) -> Result<(), NetError> {
        DirectTransport::submit_join_response(self, peer, workspace_id, response_package).await
    }

    async fn fetch_join_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        DirectTransport::fetch_join_requests(self, peer, workspace_id, max_entries).await
    }

    async fn fetch_join_responses(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        DirectTransport::fetch_join_responses(self, peer, workspace_id, max_entries).await
    }

    async fn fetch_join_responses_for_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        request_ids: Vec<String>,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        DirectTransport::fetch_join_responses_for_requests(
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
impl AuthorizedPublishTransport for DirectTransport {
    async fn publish_events_with_authorization(
        &self,
        peer: &PeerAddress,
        events: Vec<SignedEvent>,
        authorization_events: Vec<SignedEvent>,
        authorization_snapshots: Vec<SignedTrustSnapshot>,
    ) -> Result<(), NetError> {
        DirectTransport::publish_events_with_authorization(
            self,
            peer,
            events,
            authorization_events,
            authorization_snapshots,
        )
        .await
    }
}

#[async_trait]
impl BlobSyncTransport for DirectTransport {
    async fn put_blobs(
        &self,
        peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError> {
        DirectTransport::put_blobs(self, peer, blobs).await
    }

    async fn fetch_blobs(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError> {
        DirectTransport::fetch_blobs(self, peer, hashes).await
    }

    async fn fetch_blob_availabilities(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError> {
        DirectTransport::fetch_blob_availabilities(self, peer, hashes).await
    }

    async fn put_blob_chunked(
        &self,
        peer: &PeerAddress,
        bytes: Vec<u8>,
        chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError> {
        DirectTransport::put_blob_chunked(self, peer, bytes, chunk_size).await
    }

    async fn fetch_blob_chunked(
        &self,
        peer: &PeerAddress,
        hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError> {
        DirectTransport::fetch_blob_chunked(self, peer, hash).await
    }
}

#[async_trait]
impl RbsrTransport for DirectTransport {
    async fn reconcile_rbsr_ranges(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        ranges: Vec<WireRbsrRange>,
    ) -> Result<Vec<WireRbsrRangeResult>, NetError> {
        if let Some(workspace_id) = workspace_id {
            validate_wire_workspace_id("rbsr-reconcile", &workspace_id.0)?;
        }
        crate::rbsr::validate_rbsr_request_ranges(&ranges)?;
        let mut response = request_peer(peer, rbsr_reconcile_request(workspace_id, ranges)).await?;
        response_error(response.error.take())?;
        validate_rbsr_reconcile_response(&response)?;
        Ok(response.rbsr_results)
    }
}

pub async fn reconcile_rbsr_with_transport<T: RbsrTransport + ?Sized>(
    transport: &T,
    peer: &PeerAddress,
    workspace_id: Option<&WorkspaceId>,
    local_items: Vec<RbsrItem>,
) -> Result<RbsrReconcileDiff, NetError> {
    if let Some(workspace_id) = workspace_id {
        validate_wire_workspace_id("rbsr-reconcile", &workspace_id.0)?;
    }
    let mut session = RbsrClientSession::new(local_items);
    while let Some(ranges) = session.next_batch()? {
        let rbsr_results = transport
            .reconcile_rbsr_ranges(peer, workspace_id, ranges.clone())
            .await?;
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
        session.apply_batch_results(&ranges, &response)?;
    }
    session.finish()
}

pub(crate) async fn request_peer(
    peer: &PeerAddress,
    request: WireSyncRequest,
) -> Result<WireSyncResponse, NetError> {
    let endpoint = validate_direct_peer_endpoint(peer)?;
    let mut stream = timeout(CONNECT_TIMEOUT, TcpStream::connect(endpoint))
        .await
        .map_err(|_| {
            NetError::Protocol(format!(
                "direct TCP connect to {} timed out after {} ms",
                endpoint,
                CONNECT_TIMEOUT.as_millis()
            ))
        })??;
    request_sync_stream(&mut stream, request).await
}

pub(crate) fn validate_direct_peer_endpoint(peer: &PeerAddress) -> Result<&str, NetError> {
    let endpoint = peer.endpoint.trim();
    if direct_tcp_peer_endpoint_address_is_valid(endpoint) {
        return Ok(endpoint);
    }
    Err(NetError::Protocol(format!(
        "direct TCP endpoint must be host:port with nonzero numeric port: {}",
        peer.endpoint
    )))
}

pub(crate) async fn fetch_inventory_paged(
    peer: &PeerAddress,
    workspace_id: Option<&WorkspaceId>,
) -> Result<Vec<EventId>, NetError> {
    fetch_inventory_paged_inner(peer, workspace_id, false).await
}

pub(crate) async fn fetch_inventory_keyset_paged(
    peer: &PeerAddress,
    workspace_id: Option<&WorkspaceId>,
) -> Result<Vec<EventId>, NetError> {
    fetch_inventory_paged_inner(peer, workspace_id, true).await
}

async fn fetch_inventory_paged_inner(
    peer: &PeerAddress,
    workspace_id: Option<&WorkspaceId>,
    start_with_keyset_cursor: bool,
) -> Result<Vec<EventId>, NetError> {
    if let Some(workspace_id) = workspace_id {
        validate_wire_workspace_id("inventory", &workspace_id.0)?;
    }

    let mut start_index = 0usize;
    let mut cursor: Option<u64> = start_with_keyset_cursor.then_some(0);
    let mut event_ids = Vec::new();
    let mut seen = BTreeSet::new();

    loop {
        let response = match cursor {
            Some(after_rowid) => {
                DirectTransport::fetch_inventory_after_rowid_page(
                    peer,
                    workspace_id,
                    after_rowid,
                    MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
                )
                .await?
            }
            None => {
                DirectTransport::fetch_inventory_page(
                    peer,
                    workspace_id,
                    start_index,
                    MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
                )
                .await?
            }
        };
        let Some(total_count) = response.inventory_total_count else {
            return Ok(response.event_ids.into_iter().map(EventId).collect());
        };
        let total_count = validate_inventory_total_count(total_count)?;
        validate_inventory_page_response(&response, MAX_INVENTORY_EVENT_IDS_PER_RESPONSE)?;
        if cursor.is_none() && start_index.saturating_add(response.event_ids.len()) > total_count {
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

        if cursor.is_some() || event_ids.len() >= total_count {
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

pub(crate) async fn fetch_events_batched(
    peer: &PeerAddress,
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
        match fetch_events_once(peer, batch.clone()).await {
            Ok(mut fetched) => events.append(&mut fetched),
            Err(error)
                if batch.len() > 1 && fetch_events_error_may_be_oversized_response(&error) =>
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

pub(crate) async fn fetch_events_once(
    peer: &PeerAddress,
    event_ids: Vec<EventId>,
) -> Result<Vec<SignedEvent>, NetError> {
    if event_ids.is_empty() {
        return Ok(Vec::new());
    }

    validate_request_event_ids(event_ids.iter().map(|event_id| event_id.0.as_str()))?;
    let requested = event_ids.iter().cloned().collect::<BTreeSet<_>>();
    let mut response = request_peer(peer, fetch_events_request(event_ids)).await?;
    response_error(response.error.take())?;
    validate_fetch_events_wire_response(&response, requested.len())?;
    let events = decode_events(response.event_envelopes, response.events)?;
    validate_fetch_events_response(&events, &requested)?;
    Ok(events)
}

pub(crate) fn deduplicate_event_ids(event_ids: Vec<EventId>) -> Vec<EventId> {
    let mut seen = BTreeSet::new();
    event_ids
        .into_iter()
        .filter(|event_id| seen.insert(event_id.clone()))
        .collect()
}
