#![allow(unsafe_code)]

use chaft_types::{ChannelId, MessageId, WorkspaceId};
use std::ffi::c_char;

use crate::{
    envelope::{ffi_catch_c_string, ffi_error, into_c_string, result_envelope},
    id_args::{
        ffi_channel_id_arg, ffi_message_id_arg, ffi_optional_message_id_arg, ffi_workspace_id_arg,
    },
    input::read_c_string,
    runtime_query::*,
    snapshot::{
        decrypted_workspace_channel_snapshot_from_runtime_latest_result,
        decrypted_workspace_channel_snapshot_from_runtime_window_result,
        decrypted_workspace_snapshot_from_runtime_latest_result,
        decrypted_workspace_snapshot_from_runtime_result,
        decrypted_workspace_snapshot_from_runtime_window_result, demo_workspace_snapshot,
        workspace_snapshot_from_events_result, workspace_snapshot_from_store_latest_result,
        workspace_snapshot_from_store_result, workspace_snapshot_from_store_window_result,
    },
};

/// Returns locally available replies to one message, newest first page by default.
///
/// # Safety
///
/// Arguments are pointers to NUL-terminated UTF-8 strings. Only `identity_file`
/// may be null. Release the returned result string with `chaft_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_workspace_thread_page_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    parent_message_id: *const c_char,
    before_message_id: *const c_char,
) -> *mut c_char {
    let result = result_envelope(|| {
        let workspace_id = WorkspaceId(ffi_workspace_id_arg(read_c_string(
            workspace_id,
            "workspace_id",
        )?)?);
        let channel_id = ChannelId(ffi_channel_id_arg(read_c_string(
            channel_id,
            "channel_id",
        )?)?);
        let parent_id = MessageId(ffi_message_id_arg(read_c_string(
            parent_message_id,
            "parent_message_id",
        )?)?);
        let before_id = ffi_optional_message_id_arg(Some(read_c_string(
            before_message_id,
            "before_message_id",
        )?))?;
        crate::open_runtime_from_ffi(data_dir, identity_file)?
            .decrypted_workspace_thread_page(workspace_id, channel_id, parent_id, before_id)
            .map_err(|error| ffi_error("runtime_workspace_thread_page_failed", error.to_string()))
    });
    into_c_string(&result)
}

/// Loads the local room history surrounding one exact message.
///
/// # Safety
///
/// Arguments are pointers to NUL-terminated UTF-8 strings. Only `identity_file`
/// may be null. Release the returned result string with `chaft_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_workspace_message_context_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    message_id: *const c_char,
    timeline_limit: usize,
) -> *mut c_char {
    let result = result_envelope(|| {
        let workspace_id = WorkspaceId(ffi_workspace_id_arg(read_c_string(
            workspace_id,
            "workspace_id",
        )?)?);
        let channel_id = ChannelId(ffi_channel_id_arg(read_c_string(
            channel_id,
            "channel_id",
        )?)?);
        let message_id = MessageId(ffi_message_id_arg(read_c_string(
            message_id,
            "message_id",
        )?)?);
        crate::open_runtime_from_ffi(data_dir, identity_file)?
            .decrypted_workspace_channel_snapshot_around_message(
                workspace_id,
                channel_id,
                message_id,
                timeline_limit,
            )
            .map_err(|error| {
                ffi_error(
                    "runtime_workspace_message_context_failed",
                    error.to_string(),
                )
            })
    });
    into_c_string(&result)
}

/// Reads locally available reactions for one exact message in a room.
///
/// # Safety
///
/// Arguments are pointers to NUL-terminated UTF-8 strings. Only `identity_file`
/// may be null. Release the returned result string with `chaft_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_workspace_message_reactions_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    message_id: *const c_char,
    offset: usize,
) -> *mut c_char {
    into_c_string(&result_envelope(|| {
        let workspace_id = WorkspaceId(ffi_workspace_id_arg(read_c_string(
            workspace_id,
            "workspace_id",
        )?)?);
        let channel_id = ChannelId(ffi_channel_id_arg(read_c_string(
            channel_id,
            "channel_id",
        )?)?);
        let message_id = MessageId(ffi_message_id_arg(read_c_string(
            message_id,
            "message_id",
        )?)?);
        crate::open_runtime_from_ffi(data_dir, identity_file)?
            .workspace_message_reaction_page(workspace_id, channel_id, message_id, offset)
            .map_err(|error| {
                ffi_error(
                    "runtime_workspace_message_reactions_failed",
                    error.to_string(),
                )
            })
    }))
}

/// Returns an owned JSON `WorkspaceSnapshot` for desktop bootstrap previews.
///
/// The caller owns the returned string and must release it with
/// `chaft_string_free`.
#[unsafe(no_mangle)]
pub extern "C" fn chaft_demo_workspace_snapshot_json() -> *mut c_char {
    ffi_catch_c_string(|| into_c_string(&demo_workspace_snapshot()))
}

/// Searches all locally known members of the selected workspace.
///
/// # Safety
///
/// Arguments are pointers to NUL-terminated UTF-8 strings. Only `identity_file`
/// may be null. Release the returned result string with `chaft_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_search_workspace_members_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    query: *const c_char,
    limit: usize,
) -> *mut c_char {
    let result = result_envelope(|| {
        let workspace_id = WorkspaceId(ffi_workspace_id_arg(read_c_string(
            workspace_id,
            "workspace_id",
        )?)?);
        let query = read_c_string(query, "query")?;
        if query.len() > 512 {
            return Err(ffi_error(
                "query_too_large",
                "Member search is limited to 512 bytes.",
            ));
        }
        crate::open_runtime_from_ffi(data_dir, identity_file)?
            .search_workspace_members(workspace_id, &query, limit)
            .map_err(|error| ffi_error("runtime_workspace_member_search_failed", error.to_string()))
    });
    into_c_string(&result)
}

/// Builds a workspace snapshot from a UTF-8 workspace ID and JSON array of
/// signed events.
///
/// The returned string is a JSON result envelope:
/// `{ "ok": true, "value": WorkspaceSnapshot, "error": null }` or
/// `{ "ok": false, "value": null, "error": { "code": ..., "message": ... } }`.
/// The caller owns the returned string and must release it with
/// `chaft_string_free`.
///
/// # Safety
///
/// `workspace_id` and `events_json` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_workspace_snapshot_from_events_result_json(
    workspace_id: *const c_char,
    events_json: *const c_char,
) -> *mut c_char {
    let result = workspace_snapshot_from_events_result(workspace_id, events_json);
    into_c_string(&result)
}

/// Builds a workspace snapshot from a local SQLite event store.
///
/// The returned string is a JSON result envelope with the same shape as
/// `chaft_workspace_snapshot_from_events_result_json`. The caller owns the
/// returned string and must release it with `chaft_string_free`.
///
/// # Safety
///
/// `store_path` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_workspace_snapshot_from_store_result_json(
    store_path: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = workspace_snapshot_from_store_result(store_path, workspace_id);
    into_c_string(&result)
}

/// Builds a local-store workspace snapshot containing only the latest
/// `timeline_limit` timeline rows plus `timelineWindow` metadata.
/// The effective timeline limit is capped by the app view model window budget.
///
/// The returned string is a JSON result envelope with the same shape as
/// `chaft_workspace_snapshot_from_events_result_json`. The caller owns the
/// returned string and must release it with `chaft_string_free`.
///
/// # Safety
///
/// `store_path` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_workspace_snapshot_from_store_latest_result_json(
    store_path: *const c_char,
    workspace_id: *const c_char,
    timeline_limit: usize,
) -> *mut c_char {
    let result =
        workspace_snapshot_from_store_latest_result(store_path, workspace_id, timeline_limit);
    into_c_string(&result)
}

/// Builds a local-store workspace snapshot for the requested timeline window.
///
/// `timeline_start` is the zero-based row index inside the full materialized
/// timeline, and `timeline_limit` is the maximum number of rows to serialize.
/// The effective timeline limit is capped by the app view model window budget.
///
/// # Safety
///
/// `store_path` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_workspace_snapshot_from_store_window_result_json(
    store_path: *const c_char,
    workspace_id: *const c_char,
    timeline_start: usize,
    timeline_limit: usize,
) -> *mut c_char {
    let result = workspace_snapshot_from_store_window_result(
        store_path,
        workspace_id,
        timeline_start,
        timeline_limit,
    );
    into_c_string(&result)
}

/// Builds a decrypted workspace snapshot from a Chaft runtime data directory.
///
/// The returned string is a JSON result envelope with the same shape as
/// `chaft_workspace_snapshot_from_events_result_json`. Unlike the raw store
/// function, this opens the local workspace key from the runtime directory and
/// renders locally decrypted message bodies where possible. The caller owns the
/// returned string and must release it with `chaft_string_free`.
///
/// # Safety
///
/// `data_dir` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call. `identity_file`
/// may be null, in which case the runtime default identity path is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_decrypted_workspace_snapshot_from_runtime_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result =
        decrypted_workspace_snapshot_from_runtime_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Builds a decrypted runtime snapshot containing only the latest
/// `timeline_limit` timeline rows plus `timelineWindow` metadata.
/// The effective timeline limit is capped by the app view model window budget.
///
/// The returned string is a JSON result envelope with the same shape as
/// `chaft_workspace_snapshot_from_events_result_json`. The caller owns the
/// returned string and must release it with `chaft_string_free`.
///
/// # Safety
///
/// `data_dir` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call. `identity_file`
/// may be null, in which case the runtime default identity path is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    timeline_limit: usize,
) -> *mut c_char {
    let result = decrypted_workspace_snapshot_from_runtime_latest_result(
        data_dir,
        identity_file,
        workspace_id,
        timeline_limit,
    );
    into_c_string(&result)
}

/// Builds a decrypted runtime snapshot for the requested timeline window.
///
/// `timeline_start` is the zero-based row index inside the full materialized
/// timeline, and `timeline_limit` is the maximum number of rows to serialize.
/// The effective timeline limit is capped by the app view model window budget.
///
/// # Safety
///
/// `data_dir` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call. `identity_file`
/// may be null, in which case the runtime default identity path is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_decrypted_workspace_snapshot_from_runtime_window_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    timeline_start: usize,
    timeline_limit: usize,
) -> *mut c_char {
    let result = decrypted_workspace_snapshot_from_runtime_window_result(
        data_dir,
        identity_file,
        workspace_id,
        timeline_start,
        timeline_limit,
    );
    into_c_string(&result)
}

/// Builds a decrypted runtime snapshot containing only the latest timeline rows
/// for one channel.
/// The effective timeline limit is capped by the app view model window budget.
///
/// # Safety
///
/// `data_dir`, `workspace_id`, and `channel_id` must be valid, non-null
/// pointers to NUL-terminated UTF-8 strings for the duration of this call.
/// `identity_file` may be null, in which case the runtime default identity path
/// is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_decrypted_workspace_channel_snapshot_from_runtime_latest_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    timeline_limit: usize,
) -> *mut c_char {
    let result = decrypted_workspace_channel_snapshot_from_runtime_latest_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        timeline_limit,
    );
    into_c_string(&result)
}

/// Builds a decrypted runtime snapshot for one channel timeline window.
/// The effective timeline limit is capped by the app view model window budget.
///
/// # Safety
///
/// `data_dir`, `workspace_id`, and `channel_id` must be valid, non-null
/// pointers to NUL-terminated UTF-8 strings for the duration of this call.
/// `identity_file` may be null, in which case the runtime default identity path
/// is used.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_decrypted_workspace_channel_snapshot_from_runtime_window_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    timeline_start: usize,
    timeline_limit: usize,
) -> *mut c_char {
    let result = decrypted_workspace_channel_snapshot_from_runtime_window_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        timeline_start,
        timeline_limit,
    );
    into_c_string(&result)
}

/// Opens or creates a local runtime and returns the device ID.
///
/// # Safety
///
/// `data_dir` must be a valid, non-null pointer to a NUL-terminated UTF-8
/// string. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_device_id_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> *mut c_char {
    let result = runtime_device_id_result(data_dir, identity_file);
    into_c_string(&result)
}

/// Lists locally known workspaces in a runtime data directory.
///
/// # Safety
///
/// `data_dir` must be a valid, non-null pointer to a NUL-terminated UTF-8
/// string. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_workspaces_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> *mut c_char {
    let result = runtime_list_workspaces_result(data_dir, identity_file);
    into_c_string(&result)
}

/// Lists one bounded page of locally known workspace summaries.
///
/// # Safety
///
/// `data_dir` must be a valid, non-null pointer to a NUL-terminated UTF-8
/// string. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_workspace_page_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    start_index: usize,
    limit: usize,
) -> *mut c_char {
    let result = runtime_list_workspace_page_result(data_dir, identity_file, start_index, limit);
    into_c_string(&result)
}

/// Reports compact local event-store health for one runtime workspace.
///
/// This diagnostic counts total local rows, parseable rows, corrupt rows,
/// signature-valid metadata rows, and readable servable rows. It does not
/// contact peers or require workspace content keys.
///
/// # Safety
///
/// `data_dir` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call. `identity_file`
/// may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_workspace_storage_health_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_workspace_storage_health_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Repairs local event-store servable metadata for one runtime workspace.
///
/// This diagnostic repair recomputes each row's self-contained-signature-valid
/// metadata from the stored signed event bytes. It does not delete event rows,
/// contact peers, or require workspace content keys.
///
/// # Safety
///
/// `data_dir` and `workspace_id` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call. `identity_file`
/// may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_repair_workspace_storage_metadata_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_repair_workspace_storage_metadata_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Lists one bounded page of workspace members for desktop management.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_workspace_member_page_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    start_index: usize,
    limit: usize,
) -> *mut c_char {
    let result = runtime_list_workspace_member_page_result(
        data_dir,
        identity_file,
        workspace_id,
        start_index,
        limit,
    );
    into_c_string(&result)
}

/// Lists one bounded page of workspace channels for desktop navigation.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_workspace_channel_page_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    start_index: usize,
    limit: usize,
) -> *mut c_char {
    let result = runtime_list_workspace_channel_page_result(
        data_dir,
        identity_file,
        workspace_id,
        start_index,
        limit,
    );
    into_c_string(&result)
}

/// Lists the bounded workspace channel page that contains `channel_id`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_list_workspace_channel_page_containing_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    limit: usize,
) -> *mut c_char {
    let result = runtime_list_workspace_channel_page_containing_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        limit,
    );
    into_c_string(&result)
}

/// Searches accessible workspace channels by name or channel ID.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_search_workspace_channels_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    query: *const c_char,
    limit: usize,
) -> *mut c_char {
    let result = runtime_search_workspace_channels_result(
        data_dir,
        identity_file,
        workspace_id,
        query,
        limit,
    );
    into_c_string(&result)
}
