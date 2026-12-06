#![allow(unsafe_code)]

use std::ffi::c_char;

use crate::{envelope::into_c_string, runtime_query::*, runtime_security::*, runtime_upgrade::*};

/// Exports a plaintext workspace key bundle for explicit manual transfer.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_export_workspace_key_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_export_workspace_key_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Rotates the local workspace content key and publishes signed epoch metadata.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_rotate_workspace_key_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_rotate_workspace_key_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Rotates the local manual workspace content key and every local manual
/// private-channel content key for the workspace.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_rotate_workspace_manual_keys_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_rotate_workspace_manual_keys_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Rotates all local workspace key material for suspected compromise.
///
/// This publishes OpenMLS self-update events for local OpenMLS groups when they
/// exist, then rotates manual fallback workspace/private-channel key rings when
/// present.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_rotate_workspace_for_suspected_compromise_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_rotate_workspace_for_suspected_compromise_result(
        data_dir,
        identity_file,
        workspace_id,
    );
    into_c_string(&result)
}

/// Reports conservative suspected-compromise signals for a workspace.
///
/// This scans stored workspace events for invalid self-contained signatures and
/// returns a local-device rotation trigger flag without modifying local keys.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_detect_compromise_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_detect_compromise_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Runs the local suspected-compromise response policy for a workspace.
///
/// The policy rotates local secret state only for unhandled local-device
/// compromise signals; remote-only signals remain review-only.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_respond_compromise_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_respond_compromise_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Exports a root-signed trust snapshot proving the materialized workspace
/// authorization graph.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_export_trust_snapshot_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_export_trust_snapshot_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Imports a plaintext workspace key bundle JSON into a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_import_workspace_key_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    key_json: *const c_char,
) -> *mut c_char {
    let result = runtime_import_workspace_key_result(data_dir, identity_file, key_json);
    into_c_string(&result)
}

/// Exports a plaintext private-channel key bundle for explicit manual transfer.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_export_channel_key_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_export_channel_key_result(data_dir, identity_file, workspace_id, channel_id);
    into_c_string(&result)
}

/// Rotates the local private-channel content key and publishes signed epoch
/// metadata scoped to that channel.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_rotate_channel_key_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_rotate_channel_key_result(data_dir, identity_file, workspace_id, channel_id);
    into_c_string(&result)
}

/// Imports a plaintext private-channel key bundle JSON into a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_import_channel_key_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    key_json: *const c_char,
) -> *mut c_char {
    let result = runtime_import_channel_key_result(data_dir, identity_file, key_json);
    into_c_string(&result)
}

/// Exports a passphrase-encrypted recovery bundle containing workspace and
/// local private-channel keys for explicit manual recovery or device transfer.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_export_recovery_bundle_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    passphrase: *const c_char,
) -> *mut c_char {
    let result =
        runtime_export_recovery_bundle_result(data_dir, identity_file, workspace_id, passphrase);
    into_c_string(&result)
}

/// Imports a passphrase-encrypted recovery bundle into a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_import_recovery_bundle_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    bundle_json: *const c_char,
    passphrase: *const c_char,
) -> *mut c_char {
    let result =
        runtime_import_recovery_bundle_result(data_dir, identity_file, bundle_json, passphrase);
    into_c_string(&result)
}

/// Rebuilds the private local search index for a workspace using local keys.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_reindex_workspace_search_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_reindex_workspace_search_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Searches the private local search index for a workspace.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_search_workspace_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    query: *const c_char,
) -> *mut c_char {
    let result = runtime_search_workspace_result(data_dir, identity_file, workspace_id, query);
    into_c_string(&result)
}

/// Inspects the on-disk storage format metadata and pre-upgrade backup status
/// for `data_dir`.
///
/// The returned string is a JSON result envelope containing a
/// `StorageFormatStatus` value. The caller owns the returned string and must
/// release it with `chaft_string_free`.
///
/// # Safety
///
/// `data_dir` must be a valid, non-null pointer to a NUL-terminated UTF-8
/// string. `identity_file` may be null or a valid pointer to a NUL-terminated
/// UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_storage_format_status_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> *mut c_char {
    let result = runtime_storage_format_status_result(data_dir, identity_file);
    into_c_string(&result)
}

/// Flushes and truncates the SQLite WAL cleanly prior to an application update
/// or shutdown.
///
/// The caller owns the returned string and must release it with
/// `chaft_string_free`.
///
/// # Safety
///
/// `data_dir` must be a valid, non-null pointer to a NUL-terminated UTF-8
/// string. `identity_file` may be null or a valid pointer to a NUL-terminated
/// UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_prepare_for_upgrade_shutdown_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> *mut c_char {
    let result = runtime_prepare_for_upgrade_shutdown_result(data_dir, identity_file);
    into_c_string(&result)
}

/// Exports a passphrase-encrypted full backup (`chaft.backup.v1`) of the local
/// runtime directory to `destination_path`.
///
/// The caller owns the returned string and must release it with
/// `chaft_string_free`.
///
/// # Safety
///
/// `data_dir`, `destination_path`, and `passphrase` must be valid, non-null
/// pointers to NUL-terminated UTF-8 strings. `identity_file` may be null or a
/// valid pointer to a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_export_encrypted_backup_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    destination_path: *const c_char,
    passphrase: *const c_char,
    include_blobs: bool,
) -> *mut c_char {
    let result = runtime_export_encrypted_backup_result(
        data_dir,
        identity_file,
        destination_path,
        passphrase,
        include_blobs,
    );
    into_c_string(&result)
}

/// Verifies and restores a passphrase-encrypted full backup (`chaft.backup.v1`)
/// into an empty `target_data_dir`.
///
/// The caller owns the returned string and must release it with
/// `chaft_string_free`.
///
/// # Safety
///
/// `backup_path`, `target_data_dir`, and `passphrase` must be valid, non-null
/// pointers to NUL-terminated UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_restore_encrypted_backup_result_json(
    backup_path: *const c_char,
    target_data_dir: *const c_char,
    passphrase: *const c_char,
) -> *mut c_char {
    let result = runtime_restore_encrypted_backup_result(backup_path, target_data_dir, passphrase);
    into_c_string(&result)
}

/// Verifies a 2-tier Ed25519 signed v2 update feed envelope against a root trust
/// store and evaluates lifecycle/revocation/rollout policy for the active build.
///
/// The caller owns the returned string and must release it with
/// `chaft_string_free`.
///
/// # Safety
///
/// `request_json` must be a valid, non-null pointer to a NUL-terminated UTF-8
/// JSON string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_verify_update_feed_v2_result_json(
    request_json: *const c_char,
) -> *mut c_char {
    let result = verify_update_feed_v2_result(request_json);
    into_c_string(&result)
}
