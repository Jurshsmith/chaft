use std::time::Duration;

mod client;
mod client_wire;
pub use client_wire::*;
#[cfg(feature = "formal-trace")]
pub mod formal_trace;
mod framing;
mod peer_hello;
mod rbsr;
mod server;
mod traits;
mod trust_pins;
mod validation;
mod workspace_serving;

pub use chaft_wire::{WireRbsrRange, WireRbsrRangeResult};
pub use client::*;
pub use peer_hello::*;
pub use rbsr::{
    RbsrClientSession, RbsrItem, RbsrReconcileDiff, compute_rbsr_fingerprint,
    load_sorted_rbsr_items_from_store, validate_rbsr_request_ranges,
};
pub use server::{DirectPeerServer, SyncPeerStore};
pub use traits::*;
pub use validation::{
    build_publish_events_requests, validate_decoded_event_size,
    validate_wire_blob_availability_hashes, validate_wire_blob_descriptor_hashes,
    validate_wire_workspace_id,
};

pub const MAX_FRAME_LEN: usize = chaft_wire::SYNC_FRAME_MAX_BYTES;
pub const MAX_EVENT_UPLOAD_BATCH_BYTES: usize = MAX_FRAME_LEN / 2;
pub const MAX_WHOLE_BLOB_UPLOAD_BATCH_BYTES: usize = MAX_FRAME_LEN / 2;
pub const MAX_CHUNK_UPLOAD_BATCH_BYTES: usize = MAX_FRAME_LEN / 2;
pub const MAX_PUBLISH_EVENTS_PER_REQUEST: usize = 128;
pub const MAX_AUTHORIZATION_EVENTS_PER_REQUEST: usize = 128;
pub const MAX_AUTHORIZATION_SNAPSHOTS_PER_REQUEST: usize = 32;
pub const MAX_BLOB_UPLOAD_ENVELOPES_PER_REQUEST: usize = 128;
pub const MAX_BLOB_UPLOAD_DESCRIPTORS_PER_REQUEST: usize = 128;
pub const MAX_FETCH_EVENT_IDS_PER_REQUEST: usize = 128;
pub const MAX_FETCH_BLOB_HASHES_PER_REQUEST: usize = 128;
pub const MAX_JOIN_REQUEST_SUBMISSIONS_PER_REQUEST: usize = 1;
pub const MAX_JOIN_REQUEST_SUBMISSION_BYTES: usize = 16 * 1024;
pub const MAX_JOIN_RESPONSE_SUBMISSIONS_PER_REQUEST: usize = 1;
pub const MAX_JOIN_RESPONSE_SUBMISSION_BYTES: usize = 256 * 1024;
pub const MAX_FETCH_JOIN_REQUESTS_PER_REQUEST: usize = 20;
pub const MAX_FETCH_JOIN_RESPONSES_PER_REQUEST: usize = 20;
pub const MAX_JOIN_RESPONSE_REQUEST_ID_BYTES: usize = 128;
pub const MAX_INVENTORY_EVENT_IDS_PER_RESPONSE: usize = 1024;
pub const MAX_INVENTORY_EVENT_IDS_PER_PULL: usize = MAX_INVENTORY_EVENT_IDS_PER_RESPONSE * 1024;
pub const MAX_RBSR_RANGES_PER_REQUEST: usize = 128;
pub const MAX_RBSR_PENDING_RANGES: usize = 8_192;
pub const RBSR_LEAF_THRESHOLD: usize = 64;
pub const RBSR_FANOUT: usize = 4;
pub const RBSR_MAX_ROUNDS: usize = 256;
pub const MAX_ACTIVE_DIRECT_CONNECTIONS: usize = 256;
pub const MAX_SYNC_RESPONSE_ERROR_BYTES: usize = 2 * 1024;
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const FRAME_IO_TIMEOUT: Duration = Duration::from_secs(30);
const SYNC_RESPONSE_ERROR_TRUNCATED_SUFFIX: &str = "...";

#[cfg(test)]
mod tests;
