#![allow(unsafe_code)]

use std::ffi::c_char;

use chaft_runtime::PortableWorkspaceExportOptions;

use crate::{
    envelope::into_c_string, portable_export::export_portable_workspace_archive_result,
    runtime_actions::*,
};

/// Sends an encrypted message in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_send_message_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    text: *const c_char,
) -> *mut c_char {
    let result =
        runtime_send_message_result(data_dir, identity_file, workspace_id, channel_id, text);
    into_c_string(&result)
}

/// Sends an encrypted message reply in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_send_message_reply_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    reply_to_message_id: *const c_char,
    text: *const c_char,
) -> *mut c_char {
    let result = runtime_send_message_reply_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        reply_to_message_id,
        text,
    );
    into_c_string(&result)
}

/// Sends an encrypted message with one encrypted local file attachment.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_send_attachment_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    text: *const c_char,
    file_path: *const c_char,
    media_type: *const c_char,
) -> *mut c_char {
    let result = runtime_send_attachment_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        text,
        file_path,
        media_type,
    );
    into_c_string(&result)
}

/// Sends an encrypted message reply with one encrypted local file attachment.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
/// `reply_to_message_id` may be null or empty to send a normal attachment
/// message.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_send_attachment_reply_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    reply_to_message_id: *const c_char,
    text: *const c_char,
    file_path: *const c_char,
    media_type: *const c_char,
) -> *mut c_char {
    let result = runtime_send_attachment_reply_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        reply_to_message_id,
        text,
        file_path,
        media_type,
    );
    into_c_string(&result)
}

/// Decrypts a locally available encrypted attachment to an output file.
///
/// `blob_hash` is kept for ABI compatibility and may contain either a stable
/// attachment ID or a legacy blob hash selector.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_save_attachment_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    message_id: *const c_char,
    blob_hash: *const c_char,
    output_path: *const c_char,
) -> *mut c_char {
    let result = runtime_save_attachment_result(
        data_dir,
        identity_file,
        workspace_id,
        message_id,
        blob_hash,
        output_path,
    );
    into_c_string(&result)
}

/// Returns a bounded local preview of a readable file without saving it.
///
/// # Safety
/// All non-null arguments must point to NUL-terminated UTF-8 strings for the
/// duration of this call. `identity_file` may be null. Release the returned
/// string with `chaft_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_attachment_preview_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    message_id: *const c_char,
    attachment_selector: *const c_char,
) -> *mut c_char {
    into_c_string(&runtime_attachment_preview_result(
        data_dir,
        identity_file,
        workspace_id,
        message_id,
        attachment_selector,
    ))
}

/// Writes a decrypted, portable workspace archive directly to `output_path`.
///
/// The returned string is a compact JSON result envelope containing export
/// metadata, counts, completeness warnings, the archive byte length, and its
/// SHA-256 digest. Archive bytes are never copied through the FFI boundary.
/// The caller owns the returned string and must release it with
/// `chaft_string_free`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_export_portable_workspace_archive(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    output_path: *const c_char,
) -> *mut c_char {
    let result = export_portable_workspace_archive_result(
        data_dir,
        identity_file,
        workspace_id,
        output_path,
        PortableWorkspaceExportOptions::default(),
    );
    into_c_string(&result)
}

/// Reads a bounded page of files in a locally readable room.
///
/// # Safety
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8 strings.
/// `identity_file` and `cursor` may be null. Release the result with
/// `chaft_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_room_files_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    query: *const c_char,
    cursor: *const c_char,
) -> *mut c_char {
    into_c_string(&runtime_room_files_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        query,
        cursor,
    ))
}

/// Writes a readable workspace archive with explicit scope.
///
/// # Safety
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
/// The returned string must be released with `chaft_string_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_export_portable_workspace_archive_with_options(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    output_path: *const c_char,
    include_direct_messages: bool,
    include_attachments: bool,
) -> *mut c_char {
    let result = export_portable_workspace_archive_result(
        data_dir,
        identity_file,
        workspace_id,
        output_path,
        PortableWorkspaceExportOptions {
            include_direct_messages,
            include_attachments,
        },
    );
    into_c_string(&result)
}

/// Prunes unreferenced local ciphertext blobs from a runtime blob cache.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_prune_blobs_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> *mut c_char {
    let result = runtime_prune_blobs_result(data_dir, identity_file);
    into_c_string(&result)
}

/// Edits a message with a new encrypted body in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_edit_message_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    message_id: *const c_char,
    text: *const c_char,
) -> *mut c_char {
    let result =
        runtime_edit_message_result(data_dir, identity_file, workspace_id, message_id, text);
    into_c_string(&result)
}

/// Deletes a message in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_delete_message_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    message_id: *const c_char,
) -> *mut c_char {
    let result = runtime_delete_message_result(data_dir, identity_file, workspace_id, message_id);
    into_c_string(&result)
}

/// Adds a reaction to a message in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_add_reaction_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    message_id: *const c_char,
    reaction: *const c_char,
) -> *mut c_char {
    let result =
        runtime_add_reaction_result(data_dir, identity_file, workspace_id, message_id, reaction);
    into_c_string(&result)
}

/// Removes one reaction count from a message in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_reaction_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    message_id: *const c_char,
    reaction: *const c_char,
) -> *mut c_char {
    let result =
        runtime_remove_reaction_result(data_dir, identity_file, workspace_id, message_id, reaction);
    into_c_string(&result)
}

/// Marks a channel read through its latest locally known message in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_mark_channel_read_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_mark_channel_read_result(data_dir, identity_file, workspace_id, channel_id);
    into_c_string(&result)
}
