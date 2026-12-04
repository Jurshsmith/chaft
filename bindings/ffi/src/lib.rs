#![allow(unsafe_code)]

use std::ffi::c_char;

#[cfg(test)]
use std::ffi::CString;

#[cfg(test)]
use chaft_app::MAX_TIMELINE_WINDOW_ROWS;
#[cfg(test)]
use chaft_media::BlobStore;
#[cfg(test)]
use chaft_net::{PeerAddress, PeerId};
#[cfg(test)]
use chaft_net_direct::DirectTransport;
#[cfg(test)]
use chaft_net_iroh::IrohTransport;
#[cfg(test)]
use chaft_runtime::LocalRuntime;
#[cfg(test)]
use chaft_runtime::PEER_ENDPOINT_LIST_MAX_ITEMS;
#[cfg(test)]
use chaft_runtime::PEER_ENDPOINT_MAX_BYTES;
#[cfg(test)]
use chaft_runtime::PulledOpenMlsCatchup;
#[cfg(test)]
use chaft_runtime::{
    AppliedOpenMlsChannelGroupCommits, AppliedOpenMlsWorkspaceGroupCommits,
    BlobTransferRetryReport, ImportedWorkspaceRecoveryBundle, PrunedBlobCache, PublishedWorkspace,
    PulledWorkspace, RemovedMemberWithKeyRotation, RotatedChannelKey, RotatedWorkspaceKey,
    RotatedWorkspaceManualKeys, SyncedWorkspace, UpdatedOpenMlsChannelGroup,
    UpdatedOpenMlsWorkspaceGroup, UpdatedWorkspaceOpenMlsGroups, WorkspaceCompromiseReport,
    WorkspaceCompromiseResponse,
};
#[cfg(test)]
use chaft_types::WorkspaceId;
#[cfg(test)]
use chaft_types::{
    ATTACHMENT_ID_MAX_BYTES, ATTACHMENT_MEDIA_TYPE_MAX_BYTES, CHANNEL_ID_MAX_BYTES,
    CHANNEL_NAME_MAX_BYTES, DEVICE_ID_MAX_BYTES, DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
    DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES, EVENT_ID_MAX_BYTES, MESSAGE_ID_MAX_BYTES,
    MESSAGE_MARKDOWN_MAX_BYTES, PEER_ENDPOINT_TRANSPORT_MAX_BYTES, REACTION_TEXT_MAX_BYTES,
    WORKSPACE_ID_MAX_BYTES, WORKSPACE_NAME_MAX_BYTES,
};
#[cfg(test)]
use chaft_types::{SignedEvent, WorkspaceRole};

mod direct_network;
mod envelope;
mod exports_access;
mod exports_messaging;
mod exports_security;
mod exports_snapshot;
mod exports_sync;
mod exports_workspace;
mod id_args;
mod identity_passphrase;
mod input;
mod join_request_inbox;
mod join_request_outbox;
mod join_response_inbox;
mod join_response_outbox;
mod peer_endpoint;
mod peer_host;
mod portable_export;
mod result_sampling;
mod runtime_actions;
mod runtime_direct;
mod runtime_open;
mod runtime_openmls;
mod runtime_peer;
mod runtime_query;
mod runtime_security;
mod runtime_upgrade;
mod snapshot;
mod worker;

use envelope::ffi_catch_bool;
pub use exports_access::*;
pub use exports_messaging::*;
pub use exports_security::*;
pub use exports_snapshot::*;
pub use exports_sync::*;
pub use exports_workspace::*;
#[cfg(test)]
use id_args::*;
#[cfg(test)]
use identity_passphrase::env_identity_passphrase_is_usable;
#[cfg(test)]
use input::read_c_string;
#[cfg(test)]
use input::read_c_string_with_max_bytes;
#[cfg(test)]
use input::{
    FFI_GENERIC_STRING_MAX_BYTES, FFI_PASSPHRASE_MAX_BYTES, FFI_PATH_MAX_BYTES,
    KEY_TRANSFER_JSON_MAX_BYTES, RECOVERY_BUNDLE_JSON_MAX_BYTES, SEARCH_QUERY_MAX_BYTES,
    WORKSPACE_EVENTS_JSON_MAX_BYTES, WORKSPACE_ROLE_TEXT_MAX_BYTES,
};
#[cfg(test)]
use result_sampling::*;
use runtime_open::{
    clear_runtime_identity_passphrase_result, set_runtime_identity_passphrase_result,
};
pub(crate) use runtime_open::{open_runtime_from_ffi, open_runtime_from_paths};

pub const CHAFT_FFI_ABI_VERSION: u32 = 1;

const CORE_VERSION_CSTR: &std::ffi::CStr = match std::ffi::CStr::from_bytes_with_nul(
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes(),
) {
    Ok(value) => value,
    Err(_) => c"0.1.0",
};

#[unsafe(no_mangle)]
pub extern "C" fn chaft_core_version() -> *const c_char {
    CORE_VERSION_CSTR.as_ptr()
}

/// Returns the integer C ABI version exported by this `libchaft_ffi` build.
///
/// Desktop hosts check this value on startup to catch mismatched dynamic
/// libraries before invoking any JSON-envelope entrypoints.
#[unsafe(no_mangle)]
pub extern "C" fn chaft_ffi_abi_version() -> u32 {
    CHAFT_FFI_ABI_VERSION
}

/// Stores a runtime unlock passphrase in process memory for subsequent FFI calls.
///
/// This is keyed by `data_dir` and takes precedence over the
/// `CHAFT_IDENTITY_PASSPHRASE` development fallback. The passphrase is never
/// written to `desktop.json`; callers should clear it with
/// `chaft_runtime_clear_identity_passphrase` when locking the runtime.
///
/// # Safety
///
/// `data_dir` and `passphrase` must be valid, non-null pointers to
/// NUL-terminated UTF-8 strings for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_set_identity_passphrase(
    data_dir: *const c_char,
    passphrase: *const c_char,
) -> bool {
    ffi_catch_bool(|| set_runtime_identity_passphrase_result(data_dir, passphrase).is_ok())
}

/// Clears the in-process runtime unlock passphrase for `data_dir`.
///
/// # Safety
///
/// `data_dir` must be a valid, non-null pointer to a NUL-terminated UTF-8 string
/// for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_clear_identity_passphrase(data_dir: *const c_char) -> bool {
    ffi_catch_bool(|| clear_runtime_identity_passphrase_result(data_dir).is_ok())
}

/// Loads authenticated private drafts for this desktop runtime.
///
/// # Safety
/// `data_dir` and any non-null `identity_file` must be NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_load_desktop_drafts_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
) -> *mut c_char {
    envelope::into_c_string(&envelope::result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let drafts = runtime.load_desktop_drafts().map_err(|_| {
            envelope::ffi_error(
                "desktop_drafts_read_failed",
                "could not open private drafts",
            )
        })?;
        Ok(serde_json::json!({"drafts": drafts}))
    }))
}

/// Saves authenticated private drafts for this desktop runtime.
///
/// # Safety
/// Non-null arguments must be valid pointers to NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_save_desktop_drafts_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    drafts_json: *const c_char,
) -> *mut c_char {
    envelope::into_c_string(&envelope::result_envelope(|| {
        let drafts = zeroize::Zeroizing::new(input::read_c_string_with_max_bytes(
            drafts_json,
            "drafts_json",
            chaft_runtime::DESKTOP_DRAFTS_MAX_BYTES,
            "desktop_drafts_too_large",
            "8 MiB",
        )?);
        open_runtime_from_ffi(data_dir, identity_file)?
            .save_desktop_drafts(&drafts)
            .map_err(|_| {
                envelope::ffi_error(
                    "desktop_drafts_write_failed",
                    "could not save private drafts",
                )
            })?;
        Ok(serde_json::json!({"saved": true}))
    }))
}

/// Releases strings returned by Chaft FFI functions.
///
/// Overwrites the entire C-string buffer (including the trailing NUL) with zeroes
/// before deallocation so sensitive JSON payloads, passphrases, or key material do
/// not linger in freed heap memory.
///
/// # Safety
///
/// `value` must be either null or a pointer previously returned by a Chaft FFI
/// function that transfers string ownership to the caller. Passing a static
/// string such as `chaft_core_version()` or a pointer from another allocator is
/// undefined behavior.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_string_free(value: *mut c_char) {
    // SAFETY: Caller contract requires `value` to be either null or a pointer previously
    // allocated via `CString::into_raw` by a Chaft FFI function, freed at most once.
    unsafe {
        chaft_ffi_abi::free_zeroized_c_string(value);
    }
}

#[cfg(test)]
mod miri_tests {
    use std::ffi::CStr;

    use super::*;
    use crate::envelope::{FfiResult, ffi_error, into_c_string, result_envelope};

    #[test]
    fn miri_chaft_string_free_handles_null_and_valid_buffers() {
        // SAFETY: Null pointer is explicitly permitted by `chaft_string_free`.
        unsafe {
            chaft_string_free(std::ptr::null_mut());
        }

        let ptr = CString::new("sensitive_passphrase_material")
            .expect("cstring")
            .into_raw();
        // SAFETY: `ptr` was created via `CString::into_raw` and has not been freed.
        unsafe {
            chaft_string_free(ptr);
        }
    }

    #[test]
    fn miri_error_envelope_serializes_and_frees_cleanly() {
        let envelope: FfiResult<()> =
            result_envelope(|| Err(ffi_error("miri_probe_error", "bounded message")));
        let raw = into_c_string(&envelope);
        assert!(!raw.is_null());
        // SAFETY: `raw` is a valid NUL-terminated CString returned by `into_c_string`.
        let text = unsafe { CStr::from_ptr(raw) }
            .to_str()
            .expect("utf8")
            .to_owned();
        assert!(text.contains("miri_probe_error"));
        // SAFETY: `raw` was returned by `into_c_string` and is freed exactly once.
        unsafe {
            chaft_string_free(raw);
        }
    }
}

#[cfg(test)]
mod tests;
