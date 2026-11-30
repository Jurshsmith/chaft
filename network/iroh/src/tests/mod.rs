#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    env, fmt,
    net::SocketAddr,
    pin::Pin,
    sync::{Arc, Mutex as StdMutex, OnceLock},
    task::{Context, Poll},
    time::Duration,
};

use async_trait::async_trait;
use chaft_media::{
    BlobAvailability, BlobDescriptor, blob_hash, describe_blob, validate_blob_descriptor,
    validate_chunk_payload, validate_reassembled_blob,
};
use chaft_net::{ChaftTransport, NetError, PeerAddress, PeerId};
use chaft_net_direct::{
    AccessEnvelopeTransport, AuthorizedPublishTransport, BlobSyncTransport, DirectTransport,
    MAX_ACTIVE_DIRECT_CONNECTIONS, MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST,
    MAX_CHUNK_UPLOAD_BATCH_BYTES, MAX_FETCH_BLOB_HASHES_PER_REQUEST,
    MAX_FETCH_EVENT_IDS_PER_REQUEST, MAX_FRAME_LEN, MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
    MAX_SYNC_RESPONSE_ERROR_BYTES, MAX_WHOLE_BLOB_UPLOAD_BATCH_BYTES,
    PreparedAccessEnvelopeExchange, SyncPeerStore, build_publish_events_requests,
    prepare_join_request_fetch, prepare_join_request_submission, prepare_join_response_fetch,
    prepare_join_response_submission, prepare_scoped_join_response_fetch, request_sync_stream,
    response_error_may_be_oversized_response, validate_decoded_event_size,
    validate_empty_ack_response, validate_fetch_blob_availability_response,
    validate_fetch_blobs_response, validate_fetch_events_response,
    validate_fetch_events_wire_response, validate_inventory_page_response,
    validate_inventory_response, validate_inventory_total_count, validate_request_blob_hashes,
    validate_request_event_ids, validate_wire_blob_availability_hashes,
    validate_wire_blob_descriptor_hashes, validate_wire_workspace_id,
};
use chaft_types::{
    EventId, SignedEvent, SignedTrustSnapshot, WorkspaceId,
    direct_tcp_peer_endpoint_address_is_valid,
};
use chaft_wire::{
    WireBlobAvailability, WireBlobDescriptor, WireBlobEnvelope, WireEventEnvelope, WireSyncRequest,
    WireSyncRequestKind, WireSyncResponse, decode_event, decode_event_envelope,
    encode_sync_request,
};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey, TransportAddr,
    endpoint::{Connection, RecvStream, SendStream, presets},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf},
    sync::Mutex,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

use crate::{client::*, server::*};
use chaft_identity::DeviceIdentity;
use chaft_media::{BLOB_CHUNK_FILE_MAX_BYTES, BlobStore};
use chaft_net_direct::{DirectPeerServer, JoinRequestInbox, JoinResponseInbox};
use chaft_store::{EVENT_JSON_MAX_BYTES, EventStore};
use chaft_types::{
    ChannelId, DeviceId, EventBody, MessageId, SignableEvent, WORKSPACE_ID_MAX_BYTES,
};
use tokio::{io::AsyncReadExt, sync::oneshot};

use super::*;

#[derive(Default)]
struct MemoryAccessInbox {
    join_requests: StdMutex<Vec<(String, Vec<u8>)>>,
    join_responses: StdMutex<Vec<(String, Vec<u8>)>>,
}

impl JoinRequestInbox for MemoryAccessInbox {
    fn submit_join_request(
        &self,
        workspace_id: Option<&str>,
        request: Vec<u8>,
    ) -> Result<(), NetError> {
        self.join_requests
            .lock()
            .unwrap()
            .push((workspace_id.unwrap_or_default().to_owned(), request));
        Ok(())
    }
}

impl JoinResponseInbox for MemoryAccessInbox {
    fn submit_join_response(
        &self,
        workspace_id: Option<&str>,
        response: Vec<u8>,
    ) -> Result<(), NetError> {
        self.join_responses
            .lock()
            .unwrap()
            .push((workspace_id.unwrap_or_default().to_owned(), response));
        Ok(())
    }

    fn list_join_responses(
        &self,
        workspace_id: &str,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        Ok(self
            .join_responses
            .lock()
            .unwrap()
            .iter()
            .filter(|(entry_workspace_id, _)| entry_workspace_id == workspace_id)
            .take(max_entries)
            .map(|(_, response)| response.clone())
            .collect())
    }
}

async fn assert_access_envelope_transport_round_trip(
    transport: &IrohTransport,
    peer: &PeerAddress,
    inbox: &MemoryAccessInbox,
) {
    let workspace_id = WorkspaceId("wrk_access_transport".to_owned());
    let request =
        br#"{"kind":"chaft.workspace-invite-claim.v1","requestId":"req_route_1"}"#.to_vec();
    let response = br#"{"kind":"chaft.workspace-invite-response.v1","requestId":"req_route_1","workspaceId":"wrk_access_transport"}"#
        .to_vec();

    transport
        .submit_join_request(peer, Some(&workspace_id), request.clone())
        .await
        .unwrap();
    assert_eq!(
        inbox.join_requests.lock().unwrap().as_slice(),
        [(workspace_id.0.clone(), request)].as_slice()
    );

    transport
        .submit_join_response(peer, Some(&workspace_id), response.clone())
        .await
        .unwrap();
    assert_eq!(
        inbox.join_responses.lock().unwrap().as_slice(),
        [(workspace_id.0.clone(), response.clone())].as_slice()
    );

    let request_listing_error = transport
        .fetch_join_requests(peer, &workspace_id, 1)
        .await
        .unwrap_err()
        .to_string();
    assert!(request_listing_error.contains("remote join request listing is disabled"));

    let unscoped_response_error = transport
        .fetch_join_responses(peer, &workspace_id, 1)
        .await
        .unwrap_err()
        .to_string();
    assert!(unscoped_response_error.contains("requires at least one request id"));

    let responses = transport
        .fetch_join_responses_for_requests(
            peer,
            &workspace_id,
            vec!["req_route_1".to_owned(), "req_route_1".to_owned()],
            1,
        )
        .await
        .unwrap();
    assert_eq!(responses, vec![response]);
}

async fn read_native_test_request(stream: &mut IrohBiStream) -> WireSyncRequest {
    let request_len = stream.read_u32().await.unwrap() as usize;
    let mut request_bytes = vec![0; request_len];
    stream.read_exact(&mut request_bytes).await.unwrap();
    chaft_wire::decode_sync_request(&request_bytes).unwrap()
}

async fn write_native_test_response(stream: &mut IrohBiStream, response: WireSyncResponse) {
    let response = chaft_wire::encode_sync_response(&response);
    stream.write_u32(response.len() as u32).await.unwrap();
    stream.write_all(&response).await.unwrap();
    stream.shutdown().await.unwrap();
}

mod suite_01;
mod suite_02;
