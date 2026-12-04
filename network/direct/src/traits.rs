use std::collections::{BTreeSet, HashMap};

use async_trait::async_trait;
use chaft_media::{BlobAvailability, BlobDescriptor};
use chaft_net::{ChaftTransport, NetError, PeerAddress};
use chaft_types::{SignedEvent, SignedTrustSnapshot, WorkspaceId};
use chaft_wire::{WireRbsrRange, WireRbsrRangeResult, WireSyncRequest, WireSyncResponse};

use crate::{client_wire::*, framing::*, validation::*};

#[derive(Debug, Clone, Default)]
pub struct DirectTransport;

#[async_trait]
pub trait AuthorizedPublishTransport: ChaftTransport {
    async fn publish_events_with_authorization(
        &self,
        peer: &PeerAddress,
        events: Vec<SignedEvent>,
        authorization_events: Vec<SignedEvent>,
        authorization_snapshots: Vec<SignedTrustSnapshot>,
    ) -> Result<(), NetError>;
}

#[async_trait]
pub trait BlobSyncTransport: ChaftTransport {
    async fn put_blobs(
        &self,
        peer: &PeerAddress,
        blobs: Vec<Vec<u8>>,
    ) -> Result<Vec<String>, NetError>;

    async fn fetch_blobs(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, Vec<u8>>, NetError>;

    async fn fetch_blob_availabilities(
        &self,
        peer: &PeerAddress,
        hashes: Vec<String>,
    ) -> Result<HashMap<String, BlobAvailability>, NetError>;

    async fn put_blob_chunked(
        &self,
        peer: &PeerAddress,
        bytes: Vec<u8>,
        chunk_size: usize,
    ) -> Result<BlobDescriptor, NetError>;

    async fn fetch_blob_chunked(
        &self,
        peer: &PeerAddress,
        hash: &str,
    ) -> Result<Option<Vec<u8>>, NetError>;
}

#[async_trait]
pub trait RbsrTransport: ChaftTransport {
    async fn reconcile_rbsr_ranges(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        ranges: Vec<WireRbsrRange>,
    ) -> Result<Vec<WireRbsrRangeResult>, NetError>;
}

#[async_trait]
pub trait AccessEnvelopeTransport {
    async fn submit_join_request(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        request: Vec<u8>,
    ) -> Result<(), NetError>;

    async fn submit_join_response(
        &self,
        peer: &PeerAddress,
        workspace_id: Option<&WorkspaceId>,
        response_package: Vec<u8>,
    ) -> Result<(), NetError>;

    async fn fetch_join_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError>;

    async fn fetch_join_responses(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError>;

    async fn fetch_join_responses_for_requests(
        &self,
        peer: &PeerAddress,
        workspace_id: &WorkspaceId,
        request_ids: Vec<String>,
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError>;
}

#[derive(Debug, Clone)]
pub struct PreparedAccessEnvelopeExchange {
    pub(crate) request: WireSyncRequest,
    pub(crate) response: AccessEnvelopeResponseExpectation,
}

#[derive(Debug, Clone)]
pub(crate) enum AccessEnvelopeResponseExpectation {
    EmptyAck,
    JoinRequests {
        max_entries: usize,
    },
    JoinResponses {
        max_entries: usize,
        requested: Option<BTreeSet<String>>,
    },
}

impl PreparedAccessEnvelopeExchange {
    pub fn wire_request(&self) -> WireSyncRequest {
        self.request.clone()
    }

    pub fn validate_response(
        self,
        mut response: WireSyncResponse,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        response_error(response.error.take())?;
        match self.response {
            AccessEnvelopeResponseExpectation::EmptyAck => {
                validate_empty_ack_response(&response)?;
                Ok(Vec::new())
            }
            AccessEnvelopeResponseExpectation::JoinRequests { max_entries } => {
                validate_join_envelope_fetch_response(
                    "fetch-join-requests",
                    &response,
                    max_entries,
                    validate_join_request_submission_bytes,
                )?;
                Ok(response.events)
            }
            AccessEnvelopeResponseExpectation::JoinResponses {
                max_entries,
                requested,
            } => {
                validate_join_envelope_fetch_response(
                    "fetch-join-responses",
                    &response,
                    max_entries,
                    validate_join_response_submission_bytes,
                )?;
                if let Some(requested) = requested {
                    validate_scoped_join_response_envelopes(&response.events, &requested)?;
                }
                Ok(response.events)
            }
        }
    }
}

pub trait JoinRequestInbox: Send + Sync {
    fn submit_join_request(
        &self,
        workspace_id: Option<&str>,
        request: Vec<u8>,
    ) -> Result<(), NetError>;

    fn list_join_requests(
        &self,
        _workspace_id: &str,
        _max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        Err(NetError::Protocol(
            "join request listing unavailable".to_owned(),
        ))
    }
}

pub trait JoinResponseInbox: Send + Sync {
    fn submit_join_response(
        &self,
        workspace_id: Option<&str>,
        response: Vec<u8>,
    ) -> Result<(), NetError>;

    fn list_join_responses(
        &self,
        _workspace_id: &str,
        _max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        Err(NetError::Protocol(
            "join response listing unavailable".to_owned(),
        ))
    }

    fn list_join_responses_for_requests(
        &self,
        workspace_id: &str,
        request_ids: &[String],
        max_entries: usize,
    ) -> Result<Vec<Vec<u8>>, NetError> {
        if request_ids.is_empty() || max_entries == 0 {
            return Ok(Vec::new());
        }
        let requested = validated_join_response_request_ids(request_ids)?;
        let responses = self.list_join_responses(workspace_id, usize::MAX)?;
        filter_join_responses_for_requests(responses, &requested, max_entries)
    }
}
