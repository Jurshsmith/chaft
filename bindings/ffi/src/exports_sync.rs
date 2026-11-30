#![allow(unsafe_code)]

use std::ffi::c_char;

use crate::{
    envelope::into_c_string, join_request_inbox::*, join_request_outbox::*, join_response_inbox::*,
    join_response_outbox::*, runtime_direct::*, runtime_peer::*,
    runtime_query::runtime_workspace_publish_queue_result,
};

/// Reports locally materialized events and blobs that are ready for a future
/// publish/backup without contacting a peer.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_workspace_publish_queue_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_workspace_publish_queue_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Publishes all local events for a workspace to a peer endpoint.
///
/// This is a synchronous C ABI wrapper around async network I/O. Desktop apps
/// should call it from a worker thread, not the UI thread.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_publish_workspace_direct_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    peer_endpoint: *const c_char,
) -> *mut c_char {
    let result = runtime_publish_workspace_direct_result(
        data_dir,
        identity_file,
        workspace_id,
        peer_endpoint,
    );
    into_c_string(&result)
}

/// Publishes materialized content/activity events for a workspace plus a compact
/// trust snapshot to a backup peer endpoint.
///
/// This is a synchronous C ABI wrapper around async network I/O. Desktop apps
/// should call it from a worker thread, not the UI thread.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_backup_workspace_direct_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    peer_endpoint: *const c_char,
) -> *mut c_char {
    let result = runtime_backup_workspace_direct_result(
        data_dir,
        identity_file,
        workspace_id,
        peer_endpoint,
    );
    into_c_string(&result)
}

/// Publishes one local workspace event plus a compact trust snapshot to a
/// peer endpoint.
///
/// This is a synchronous C ABI wrapper around async network I/O. Desktop apps
/// should call it from a worker thread, not the UI thread.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_publish_event_with_trust_snapshot_direct_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    event_id: *const c_char,
    peer_endpoint: *const c_char,
) -> *mut c_char {
    let result = runtime_publish_event_with_trust_snapshot_direct_result(
        data_dir,
        identity_file,
        workspace_id,
        event_id,
        peer_endpoint,
    );
    into_c_string(&result)
}

/// Pulls a workspace from a peer endpoint into the local runtime store.
///
/// This is a synchronous C ABI wrapper around async network I/O. Desktop apps
/// should call it from a worker thread, not the UI thread.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_pull_workspace_direct_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    peer_endpoint: *const c_char,
) -> *mut c_char {
    let result =
        runtime_pull_workspace_direct_result(data_dir, identity_file, workspace_id, peer_endpoint);
    into_c_string(&result)
}

/// Publishes local workspace events, then pulls missing workspace events from a
/// peer endpoint.
///
/// This is a synchronous C ABI wrapper around async network I/O. Desktop apps
/// should call it from a worker thread, not the UI thread.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_sync_workspace_direct_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    peer_endpoint: *const c_char,
) -> *mut c_char {
    let result =
        runtime_sync_workspace_direct_result(data_dir, identity_file, workspace_id, peer_endpoint);
    into_c_string(&result)
}

/// Retries pending or failed blob transfer ledger entries for a workspace.
///
/// `peer_endpoints` is a comma- or semicolon-separated list of peer endpoints.
/// This is a synchronous C ABI wrapper around async network I/O. Desktop apps
/// should call it from a worker thread, not the UI thread.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_retry_blob_transfers_direct_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    peer_endpoints: *const c_char,
) -> *mut c_char {
    let result = runtime_retry_blob_transfers_direct_result(
        data_dir,
        identity_file,
        workspace_id,
        peer_endpoints,
    );
    into_c_string(&result)
}

/// Submits a prepared workspace join request to a reachable admin peer.
///
/// `workspace_id` may be null or empty when the request itself carries the
/// target workspace context. The endpoint may use direct TCP or native Iroh;
/// the exported name is retained for ABI compatibility.
///
/// # Safety
///
/// `peer_endpoint` and `request_json` must be valid pointers to NUL-terminated
/// UTF-8 strings for the duration of this call. `workspace_id` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_submit_join_request_direct_result_json(
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    request_json: *const c_char,
) -> *mut c_char {
    let result =
        runtime_submit_join_request_direct_result(peer_endpoint, workspace_id, request_json);
    into_c_string(&result)
}

/// Pulls pending workspace join-request envelopes from a known peer into the
/// local runtime inbox.
///
/// This is a workspace-scoped known-peer exchange; it does not discover
/// workspaces or peers.
///
/// # Safety
///
/// All pointers must be valid pointers to NUL-terminated UTF-8 strings for the
/// duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_pull_join_requests_direct_result_json(
    data_dir: *const c_char,
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_pull_join_requests_direct_result(
        data_dir,
        peer_endpoint,
        workspace_id,
        max_entries,
    );
    into_c_string(&result)
}

/// Pulls pending workspace join-response envelopes from a known peer into the
/// local runtime inbox.
///
/// This is a workspace-scoped known-peer exchange; it does not discover
/// workspaces or peers.
///
/// # Safety
///
/// All pointers must be valid pointers to NUL-terminated UTF-8 strings for the
/// duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_pull_join_responses_direct_result_json(
    data_dir: *const c_char,
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_pull_join_responses_direct_result(
        data_dir,
        peer_endpoint,
        workspace_id,
        max_entries,
    );
    into_c_string(&result)
}

/// Pulls only the requested workspace join-response envelopes from a known
/// peer into the local runtime inbox.
///
/// `request_ids_json` must encode an array of request-ID strings. The array,
/// each ID, and `max_entries` are bounded by the access-envelope protocol.
/// The remote peer applies request-ID filtering before the result limit, and
/// the caller rejects a response whose request ID was not requested.
///
/// # Safety
///
/// All pointers must be valid pointers to NUL-terminated UTF-8 strings for the
/// duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_pull_join_responses_for_requests_direct_result_json(
    data_dir: *const c_char,
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    request_ids_json: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_pull_join_responses_for_requests_direct_result(
        data_dir,
        peer_endpoint,
        workspace_id,
        request_ids_json,
        max_entries,
    );
    into_c_string(&result)
}

/// Starts a background direct TCP peer serving a local runtime event/blob store.
///
/// `listen` may be null or empty to use `127.0.0.1:0`. The returned peer ID can
/// be passed to `chaft_runtime_stop_direct_peer_result_json`.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
/// `identity_file` and `listen` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_start_direct_peer_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    listen: *const c_char,
) -> *mut c_char {
    let result = runtime_start_direct_peer_result(data_dir, identity_file, listen);
    into_c_string(&result)
}

/// Starts a background native Iroh peer serving a local runtime event/blob store.
///
/// The returned peer ID can be passed to
/// `chaft_runtime_stop_direct_peer_result_json`.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
/// `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_start_iroh_peer_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> *mut c_char {
    let result = runtime_start_iroh_peer_result(data_dir, identity_file);
    into_c_string(&result)
}

/// Starts a background native Iroh peer with explicit public-service policy.
///
/// This variant avoids changing process environment variables after other
/// runtime workers have started.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
/// `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_start_iroh_peer_with_policy_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    allow_public_relays: bool,
    allow_public_discovery: bool,
) -> *mut c_char {
    let result = runtime_start_iroh_peer_with_policy_result(
        data_dir,
        identity_file,
        allow_public_relays,
        allow_public_discovery,
    );
    into_c_string(&result)
}

/// Lists incoming join requests received by runtime-hosted peers.
///
/// The returned string is a JSON result envelope. Passing `max_entries` as `0`
/// uses the runtime default limit.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_join_request_inbox_result_json(
    data_dir: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_list_join_request_inbox_result(data_dir, max_entries);
    into_c_string(&result)
}

/// Lists incoming join requests for one workspace.
///
/// Workspace filtering is applied before `max_entries`, so traffic for other
/// workspaces cannot consume this result window. Passing `max_entries` as `0`
/// uses the runtime default limit.
///
/// # Safety
///
/// `data_dir` and `workspace_id` must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_join_request_inbox_for_workspace_result_json(
    data_dir: *const c_char,
    workspace_id: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result =
        runtime_list_join_request_inbox_for_workspace_result(data_dir, workspace_id, max_entries);
    into_c_string(&result)
}

/// Acknowledges and removes an incoming join request from the runtime inbox.
///
/// # Safety
///
/// `data_dir` and `entry_id` must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_ack_join_request_inbox_entry_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> *mut c_char {
    let result = runtime_ack_join_request_inbox_entry_result(data_dir, entry_id);
    into_c_string(&result)
}

/// Queues a prepared workspace join request for durable retry/delivery.
///
/// `workspace_id` and `peer_endpoint` may be null or empty when the request
/// itself carries the target workspace context or must be handed off manually.
///
/// # Safety
///
/// `data_dir` and `request_json` must be valid pointers to NUL-terminated
/// UTF-8 strings for the duration of this call. `workspace_id` and
/// `peer_endpoint` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_queue_join_request_outbox_result_json(
    data_dir: *const c_char,
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    request_json: *const c_char,
) -> *mut c_char {
    let result = runtime_queue_join_request_outbox_result(
        data_dir,
        peer_endpoint,
        workspace_id,
        request_json,
    );
    into_c_string(&result)
}

/// Lists queued workspace join requests waiting for delivery or acknowledgement.
///
/// Passing `max_entries` as `0` uses the runtime default limit.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_join_request_outbox_result_json(
    data_dir: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_list_join_request_outbox_result(data_dir, max_entries);
    into_c_string(&result)
}

/// Lists queued workspace join requests that are due for direct retry.
///
/// Delivered, acknowledged, peerless, and backoff-delayed entries are omitted.
/// Passing `max_entries` as `0` uses the runtime default limit.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_due_join_request_outbox_result_json(
    data_dir: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_list_due_join_request_outbox_result(data_dir, max_entries);
    into_c_string(&result)
}

/// Updates queued join-request delivery state.
///
/// `status` accepts `pending`, `delivered`, `failed`, or `acknowledged`.
/// `error` may be null or empty.
///
/// # Safety
///
/// All non-null pointers must be valid pointers to NUL-terminated UTF-8 strings
/// for the duration of this call. `error` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_mark_join_request_outbox_entry_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
    status: *const c_char,
    error: *const c_char,
) -> *mut c_char {
    let result = runtime_mark_join_request_outbox_entry_result(data_dir, entry_id, status, error);
    into_c_string(&result)
}

/// Submits one queued join request to its stored peer endpoint.
///
/// The outbox entry is marked `delivered` on success and `failed` on transport
/// failure. Direct TCP and native Iroh endpoints are both supported; the
/// exported name is retained for ABI compatibility.
///
/// # Safety
///
/// `data_dir` and `entry_id` must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_submit_join_request_outbox_entry_direct_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> *mut c_char {
    let result = runtime_submit_join_request_outbox_entry_direct_result(data_dir, entry_id);
    into_c_string(&result)
}

/// Acknowledges and removes an outbound join request from the durable outbox.
///
/// # Safety
///
/// `data_dir` and `entry_id` must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_ack_join_request_outbox_entry_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> *mut c_char {
    let result = runtime_ack_join_request_outbox_entry_result(data_dir, entry_id);
    into_c_string(&result)
}

/// Lists incoming join responses received by runtime-hosted peers.
///
/// The returned string is a JSON result envelope. Passing `max_entries` as `0`
/// uses the runtime default limit.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_join_response_inbox_result_json(
    data_dir: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_list_join_response_inbox_result(data_dir, max_entries);
    into_c_string(&result)
}

/// Lists incoming join responses relevant to the local desktop session.
///
/// Every response must match a request ID in `pending_request_ids_json`.
/// Legacy and secure invite responses must additionally target
/// `local_device_id`. Filtering is applied before `max_entries`.
///
/// # Safety
///
/// `data_dir`, `local_device_id`, and `pending_request_ids_json` must be valid
/// pointers to NUL-terminated UTF-8 strings for the duration of this call.
/// `pending_request_ids_json` must encode an array of request-ID strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_join_response_inbox_scoped_result_json(
    data_dir: *const c_char,
    local_device_id: *const c_char,
    pending_request_ids_json: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_list_join_response_inbox_scoped_result(
        data_dir,
        local_device_id,
        pending_request_ids_json,
        max_entries,
    );
    into_c_string(&result)
}

/// Stages an incoming workspace join response in the runtime inbox.
///
/// # Safety
///
/// All arguments must be valid pointers to NUL-terminated UTF-8 strings for
/// the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_stage_join_response_inbox_result_json(
    data_dir: *const c_char,
    workspace_id: *const c_char,
    response_json: *const c_char,
) -> *mut c_char {
    let result = runtime_stage_join_response_inbox_result(data_dir, workspace_id, response_json);
    into_c_string(&result)
}

/// Acknowledges and removes an incoming join response from the runtime inbox.
///
/// # Safety
///
/// `data_dir` and `entry_id` must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_ack_join_response_inbox_entry_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> *mut c_char {
    let result = runtime_ack_join_response_inbox_entry_result(data_dir, entry_id);
    into_c_string(&result)
}

/// Queues a prepared workspace join response for durable retry/delivery.
///
/// `response_json` is an approval invite package or a join-response envelope.
///
/// # Safety
///
/// All non-null pointers must be valid pointers to NUL-terminated UTF-8 strings
/// for the duration of this call. `workspace_id` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_queue_join_response_outbox_result_json(
    data_dir: *const c_char,
    peer_endpoint: *const c_char,
    workspace_id: *const c_char,
    response_json: *const c_char,
) -> *mut c_char {
    let result = runtime_queue_join_response_outbox_result(
        data_dir,
        peer_endpoint,
        workspace_id,
        response_json,
    );
    into_c_string(&result)
}

/// Lists queued workspace join responses waiting for delivery or acknowledgement.
///
/// Passing `max_entries` as `0` uses the runtime default limit.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_join_response_outbox_result_json(
    data_dir: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_list_join_response_outbox_result(data_dir, max_entries);
    into_c_string(&result)
}

/// Lists queued workspace join responses that are due for direct retry.
///
/// Delivered, acknowledged, and backoff-delayed entries are omitted. Passing
/// `max_entries` as `0` uses the runtime default limit.
///
/// # Safety
///
/// `data_dir` must be a valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_due_join_response_outbox_result_json(
    data_dir: *const c_char,
    max_entries: usize,
) -> *mut c_char {
    let result = runtime_list_due_join_response_outbox_result(data_dir, max_entries);
    into_c_string(&result)
}

/// Updates queued join-response delivery state.
///
/// `status` accepts `pending`, `delivered`, `failed`, or `acknowledged`.
/// `error` may be null or empty.
///
/// # Safety
///
/// All non-null pointers must be valid pointers to NUL-terminated UTF-8 strings
/// for the duration of this call. `error` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_mark_join_response_outbox_entry_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
    status: *const c_char,
    error: *const c_char,
) -> *mut c_char {
    let result = runtime_mark_join_response_outbox_entry_result(data_dir, entry_id, status, error);
    into_c_string(&result)
}

/// Submits one queued join response to its stored peer endpoint.
///
/// The outbox entry is marked `delivered` on success and `failed` on transport
/// failure. Direct TCP and native Iroh endpoints are both supported; the
/// exported name is retained for ABI compatibility.
///
/// # Safety
///
/// `data_dir` and `entry_id` must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_submit_join_response_outbox_entry_direct_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> *mut c_char {
    let result = runtime_submit_join_response_outbox_entry_direct_result(data_dir, entry_id);
    into_c_string(&result)
}

/// Acknowledges and removes an outbound join response from the durable outbox.
///
/// # Safety
///
/// `data_dir` and `entry_id` must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_ack_join_response_outbox_entry_result_json(
    data_dir: *const c_char,
    entry_id: *const c_char,
) -> *mut c_char {
    let result = runtime_ack_join_response_outbox_entry_result(data_dir, entry_id);
    into_c_string(&result)
}

/// Stops a background peer previously started by this process.
///
/// # Safety
///
/// `peer_id` must be a valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_stop_direct_peer_result_json(
    peer_id: *const c_char,
) -> *mut c_char {
    let result = runtime_stop_direct_peer_result(peer_id);
    into_c_string(&result)
}
