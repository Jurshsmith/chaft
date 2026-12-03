use std::{ffi::c_char, slice};

use chaft_net_direct::MAX_JOIN_RESPONSE_SUBMISSION_BYTES;
use chaft_types::{
    ATTACHMENT_ID_MAX_BYTES, ATTACHMENT_MEDIA_TYPE_MAX_BYTES, AVATAR_ID_MAX_BYTES,
    CHANNEL_ID_MAX_BYTES, CHANNEL_NAME_MAX_BYTES, CHANNEL_TOPIC_MAX_BYTES,
    DEVICE_DISPLAY_NAME_MAX_BYTES, DEVICE_ID_MAX_BYTES, DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
    DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES, EVENT_ID_MAX_BYTES, MESSAGE_ID_MAX_BYTES,
    MESSAGE_MARKDOWN_MAX_BYTES, PEER_ENDPOINT_ID_MAX_BYTES, PEER_ENDPOINT_LIST_MAX_ITEMS,
    PEER_ENDPOINT_MAX_BYTES, PEER_ENDPOINT_TRANSPORT_MAX_BYTES, REACTION_TEXT_MAX_BYTES,
    REPLICA_RETENTION_HINT_MAX_BYTES, WORKSPACE_ACCESS_POLICY_MAX_BYTES, WORKSPACE_ID_MAX_BYTES,
    WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES, WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
    WORKSPACE_INVITE_ID_MAX_BYTES, WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES,
    WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES, WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES,
    WORKSPACE_NAME_MAX_BYTES, WorkspaceAccessPolicy, WorkspaceInviteResolution,
    WorkspaceJoinRequestResolution, WorkspaceRole,
};

use crate::envelope::{FfiError, ffi_error};

pub(crate) const WORKSPACE_EVENTS_JSON_MAX_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const KEY_TRANSFER_JSON_MAX_BYTES: usize = 256 * 1024;
pub(crate) const RECOVERY_BUNDLE_JSON_MAX_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const INVITE_ARTIFACT_JSON_MAX_BYTES: usize = 64 * 1024;
pub(crate) const INVITE_CLAIM_JSON_MAX_BYTES: usize = 64 * 1024;
pub(crate) const PEER_ENDPOINT_LIST_TEXT_MAX_BYTES: usize =
    PEER_ENDPOINT_LIST_MAX_ITEMS * (PEER_ENDPOINT_MAX_BYTES + 1);
pub(crate) const SEARCH_QUERY_MAX_BYTES: usize = 512;
pub(crate) const FFI_PATH_MAX_BYTES: usize = 64 * 1024;
pub(crate) const FFI_PASSPHRASE_MAX_BYTES: usize = 16 * 1024;
pub(crate) const FFI_OUTBOX_ERROR_MAX_BYTES: usize = 512;
pub(crate) const FFI_OUTBOX_STATUS_MAX_BYTES: usize = 32;
pub(crate) const WORKSPACE_ROLE_TEXT_MAX_BYTES: usize = 16;
pub(crate) const FFI_GENERIC_STRING_MAX_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn read_c_string(
    value: *const c_char,
    field_name: &'static str,
) -> Result<String, FfiError> {
    if let Some((max_bytes, error_code, label)) = bounded_c_string_field(field_name) {
        return read_c_string_with_max_bytes(value, field_name, max_bytes, error_code, label);
    }

    read_c_string_with_max_bytes(
        value,
        field_name,
        FFI_GENERIC_STRING_MAX_BYTES,
        "ffi_string_too_large",
        "FFI string",
    )
}

pub(crate) fn read_c_string_with_max_bytes(
    value: *const c_char,
    field_name: &'static str,
    max_bytes: usize,
    error_code: &'static str,
    label: &'static str,
) -> Result<String, FfiError> {
    if value.is_null() {
        return Err(ffi_error(field_name, "null pointer"));
    }

    for actual_bytes in 0..=max_bytes {
        // SAFETY: Callers promise a valid C string pointer. Bounded fields scan at most
        // max_bytes + 1 bytes so an oversized input is rejected before an unbounded walk.
        let byte = unsafe { *value.add(actual_bytes) };
        if byte == 0 {
            // SAFETY: We only build a slice over the non-NUL prefix already scanned above.
            let bytes = unsafe { slice::from_raw_parts(value.cast::<u8>(), actual_bytes) };
            let value = std::str::from_utf8(bytes)
                .map_err(|error| ffi_error(field_name, error.to_string()))?;
            return Ok(value.to_owned());
        }
    }

    let actual_bytes = max_bytes.saturating_add(1);
    Err(ffi_error(
        error_code,
        format!("{label} is too large ({actual_bytes} bytes, max {max_bytes})"),
    ))
}

pub(crate) fn optional_c_string(
    value: *const c_char,
    field_name: &'static str,
) -> Result<Option<String>, FfiError> {
    if value.is_null() {
        return Ok(None);
    }
    read_c_string(value, field_name).map(Some)
}

fn bounded_c_string_field(field_name: &'static str) -> Option<(usize, &'static str, &'static str)> {
    match field_name {
        "workspace_id" => Some((
            WORKSPACE_ID_MAX_BYTES,
            "workspace_id_too_large",
            "workspace ID",
        )),
        "data_dir" => Some((FFI_PATH_MAX_BYTES, "data_dir_too_large", "data directory")),
        "identity_file" => Some((
            FFI_PATH_MAX_BYTES,
            "identity_file_too_large",
            "identity file path",
        )),
        "store_path" => Some((FFI_PATH_MAX_BYTES, "store_path_too_large", "store path")),
        "file_path" => Some((FFI_PATH_MAX_BYTES, "file_path_too_large", "file path")),
        "output_path" => Some((FFI_PATH_MAX_BYTES, "output_path_too_large", "output path")),
        "key_package_file" => Some((
            FFI_PATH_MAX_BYTES,
            "key_package_file_too_large",
            "key package file path",
        )),
        "passphrase" => Some((
            FFI_PASSPHRASE_MAX_BYTES,
            "passphrase_too_large",
            "passphrase",
        )),
        "role" => Some((
            WORKSPACE_ROLE_TEXT_MAX_BYTES,
            "workspace_role_too_large",
            "workspace role",
        )),
        "access_policy" => Some((
            WORKSPACE_ACCESS_POLICY_MAX_BYTES,
            "workspace_access_policy_too_large",
            "workspace access policy",
        )),
        "join_request_resolution" => Some((
            WORKSPACE_ROLE_TEXT_MAX_BYTES,
            "join_request_resolution_too_large",
            "join request resolution",
        )),
        "invite_resolution" => Some((
            WORKSPACE_ROLE_TEXT_MAX_BYTES,
            "invite_resolution_too_large",
            "invite resolution",
        )),
        "invite_id" | "source_invite_id" => Some((
            WORKSPACE_INVITE_ID_MAX_BYTES,
            "invite_id_too_large",
            "invite ID",
        )),
        "timestamp" | "expires_at" => Some((
            WORKSPACE_INVITE_EXPIRES_AT_MAX_BYTES,
            "timestamp_too_large",
            "timestamp",
        )),
        "invite_approval_policy" | "source_approval_policy" => Some((
            WORKSPACE_INVITE_APPROVAL_POLICY_MAX_BYTES,
            "invite_approval_policy_too_large",
            "invite approval policy",
        )),
        "invite_sync_expectation" | "sync_expectation" => Some((
            WORKSPACE_INVITE_SYNC_EXPECTATION_MAX_BYTES,
            "invite_sync_expectation_too_large",
            "invite sync expectation",
        )),
        "join_request_source" => Some((
            WORKSPACE_ACCESS_POLICY_MAX_BYTES,
            "join_request_source_too_large",
            "join request source",
        )),
        "request_id" | "entry_id" => Some((
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            "join_request_id_too_large",
            "join request ID",
        )),
        "join_request_note" | "note" => Some((
            WORKSPACE_JOIN_REQUEST_NOTE_MAX_BYTES,
            "join_request_note_too_large",
            "join request note",
        )),
        "channel_id" => Some((CHANNEL_ID_MAX_BYTES, "channel_id_too_large", "channel ID")),
        "message_id" | "reply_to_message_id" => {
            Some((MESSAGE_ID_MAX_BYTES, "message_id_too_large", "message ID"))
        }
        "event_id" | "source_event_id" => {
            Some((EVENT_ID_MAX_BYTES, "event_id_too_large", "event ID"))
        }
        "device_id" | "participant_device_id" => {
            Some((DEVICE_ID_MAX_BYTES, "device_id_too_large", "device ID"))
        }
        "key_package_id" => Some((
            DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
            "key_package_id_too_large",
            "key package ID",
        )),
        "name" => Some((WORKSPACE_NAME_MAX_BYTES, "name_too_large", "name")),
        "default_channel_name" => Some((
            CHANNEL_NAME_MAX_BYTES,
            "channel_name_too_large",
            "channel name",
        )),
        "topic" => Some((
            CHANNEL_TOPIC_MAX_BYTES,
            "channel_topic_too_large",
            "channel topic",
        )),
        "display_name" | "source_display_name" => Some((
            DEVICE_DISPLAY_NAME_MAX_BYTES,
            "display_name_too_large",
            "display name",
        )),
        "avatar_id" => Some((AVATAR_ID_MAX_BYTES, "avatar_id_too_large", "avatar ID")),
        "protocol" => Some((
            DEVICE_KEY_PACKAGE_PROTOCOL_MAX_BYTES,
            "key_package_protocol_too_large",
            "key package protocol",
        )),
        "text" => Some((
            MESSAGE_MARKDOWN_MAX_BYTES,
            "message_markdown_too_large",
            "message markdown",
        )),
        "reaction" => Some((REACTION_TEXT_MAX_BYTES, "reaction_too_large", "reaction")),
        "query" => Some((
            SEARCH_QUERY_MAX_BYTES,
            "search_query_too_large",
            "search query",
        )),
        "media_type" => Some((
            ATTACHMENT_MEDIA_TYPE_MAX_BYTES,
            "attachment_media_type_too_large",
            "attachment media type",
        )),
        "blob_hash" => Some((
            ATTACHMENT_ID_MAX_BYTES,
            "attachment_selector_too_large",
            "attachment selector",
        )),
        "endpoint" | "peer_endpoint" | "response_peer_endpoint" => Some((
            PEER_ENDPOINT_MAX_BYTES,
            "peer_endpoint_too_large",
            "peer endpoint",
        )),
        "endpoint_id" => Some((
            PEER_ENDPOINT_ID_MAX_BYTES,
            "peer_endpoint_id_too_large",
            "peer endpoint ID",
        )),
        "transport" => Some((
            PEER_ENDPOINT_TRANSPORT_MAX_BYTES,
            "peer_endpoint_transport_too_large",
            "peer endpoint transport",
        )),
        "replica_storage_class" => Some((
            PEER_ENDPOINT_TRANSPORT_MAX_BYTES,
            "replica_storage_class_too_large",
            "replica storage class",
        )),
        "replica_retention_hint" => Some((
            REPLICA_RETENTION_HINT_MAX_BYTES,
            "replica_retention_hint_too_large",
            "replica retention hint",
        )),
        "peer_id" => Some((PEER_ENDPOINT_ID_MAX_BYTES, "peer_id_too_large", "peer ID")),
        "status" => Some((
            FFI_OUTBOX_STATUS_MAX_BYTES,
            "outbox_status_too_large",
            "outbox status",
        )),
        "error" => Some((
            FFI_OUTBOX_ERROR_MAX_BYTES,
            "outbox_error_too_large",
            "outbox error",
        )),
        "artifact_json" => Some((
            INVITE_ARTIFACT_JSON_MAX_BYTES,
            "artifact_json_too_large",
            "invite artifact JSON",
        )),
        "claim_json" => Some((
            INVITE_CLAIM_JSON_MAX_BYTES,
            "claim_json_too_large",
            "invite claim JSON",
        )),
        "response_json" => Some((
            MAX_JOIN_RESPONSE_SUBMISSION_BYTES,
            "join_response_too_large",
            "join response",
        )),
        "events_json" => Some((
            WORKSPACE_EVENTS_JSON_MAX_BYTES,
            "events_json_too_large",
            "events JSON",
        )),
        "bundle_json" => Some((
            RECOVERY_BUNDLE_JSON_MAX_BYTES,
            "recovery_bundle_json_too_large",
            "recovery bundle JSON",
        )),
        _ => None,
    }
}

pub(crate) fn optional_c_string_with_max_bytes(
    value: *const c_char,
    field_name: &'static str,
    max_bytes: usize,
    error_code: &'static str,
    label: &'static str,
) -> Result<Option<String>, FfiError> {
    if value.is_null() {
        return Ok(None);
    }
    read_c_string_with_max_bytes(value, field_name, max_bytes, error_code, label).map(Some)
}

pub(crate) fn validate_json_payload_size(
    value: &str,
    max_bytes: usize,
    error_code: &'static str,
    label: &str,
) -> Result<(), FfiError> {
    let actual_bytes = value.len();
    if actual_bytes > max_bytes {
        return Err(ffi_error(
            error_code,
            format!("{label} is too large ({actual_bytes} bytes, max {max_bytes})"),
        ));
    }
    Ok(())
}

pub(crate) fn parse_workspace_role(input: &str) -> Result<WorkspaceRole, FfiError> {
    let quoted = format!("\"{}\"", input);
    serde_json::from_str::<WorkspaceRole>(&quoted).map_err(|_| {
        ffi_error(
            "invalid_workspace_role",
            "expected owner, admin, member, or guest",
        )
    })
}

pub(crate) fn parse_workspace_access_policy(
    input: &str,
) -> Result<WorkspaceAccessPolicy, FfiError> {
    let quoted = format!("\"{}\"", input);
    serde_json::from_str::<WorkspaceAccessPolicy>(&quoted).map_err(|_| {
        ffi_error(
            "invalid_workspace_access_policy",
            "expected invite_only, request_access, or discoverable",
        )
    })
}

pub(crate) fn parse_workspace_join_request_resolution(
    input: &str,
) -> Result<WorkspaceJoinRequestResolution, FfiError> {
    let quoted = format!("\"{}\"", input);
    serde_json::from_str::<WorkspaceJoinRequestResolution>(&quoted).map_err(|_| {
        ffi_error(
            "invalid_join_request_resolution",
            "expected approved, declined, or revoked",
        )
    })
}

pub(crate) fn parse_workspace_invite_resolution(
    input: &str,
) -> Result<WorkspaceInviteResolution, FfiError> {
    let quoted = format!("\"{}\"", input);
    serde_json::from_str::<WorkspaceInviteResolution>(&quoted)
        .map_err(|_| ffi_error("invalid_invite_resolution", "expected revoked"))
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;

    use super::*;

    #[test]
    fn miri_read_c_string_rejects_null_and_oversized_buffers() {
        let null_err =
            read_c_string(std::ptr::null(), "workspace_id").expect_err("null pointer must fail");
        assert_eq!(null_err.code, "workspace_id");

        let oversized = [b'a' as c_char; WORKSPACE_ID_MAX_BYTES + 2];
        let err = read_c_string(oversized.as_ptr(), "workspace_id")
            .expect_err("oversized input without scanning past cap must fail");
        assert_eq!(err.code, "workspace_id_too_large");

        let valid = CString::new("wrk_miri_test").expect("cstring");
        assert_eq!(
            read_c_string(valid.as_ptr(), "workspace_id").expect("valid workspace id"),
            "wrk_miri_test"
        );
    }

    #[test]
    fn miri_read_c_string_with_max_bytes_handles_exact_bound_and_invalid_utf8() {
        let exact = CString::new("abcd").expect("cstring");
        assert_eq!(
            read_c_string_with_max_bytes(exact.as_ptr(), "topic", 4, "too_large", "topic")
                .expect("exact length succeeds"),
            "abcd"
        );

        let too_long = CString::new("abcde").expect("cstring");
        let err = read_c_string_with_max_bytes(too_long.as_ptr(), "topic", 4, "too_large", "topic")
            .expect_err("max_bytes + 1 must fail");
        assert_eq!(err.code, "too_large");

        let bad_utf8: [u8; 3] = [0xff, 0xfe, 0x00];
        let utf8_err = read_c_string_with_max_bytes(
            bad_utf8.as_ptr().cast::<c_char>(),
            "topic",
            8,
            "too_large",
            "topic",
        )
        .expect_err("invalid UTF-8 must fail");
        assert_eq!(utf8_err.code, "topic");
    }

    #[test]
    fn miri_optional_c_string_handles_null_and_bounded_values() {
        assert_eq!(
            optional_c_string(std::ptr::null(), "topic").expect("null optional is None"),
            None
        );
        let note = CString::new("hello").expect("cstring");
        assert_eq!(
            optional_c_string(note.as_ptr(), "note")
                .expect("valid optional")
                .as_deref(),
            Some("hello")
        );
    }

    #[test]
    fn all_known_ffi_fields_have_tighter_bounds_than_generic_fallback() {
        for field in [
            "workspace_id",
            "data_dir",
            "identity_file",
            "store_path",
            "file_path",
            "output_path",
            "key_package_file",
            "passphrase",
            "role",
            "access_policy",
            "join_request_resolution",
            "invite_resolution",
            "invite_id",
            "source_invite_id",
            "timestamp",
            "expires_at",
            "invite_approval_policy",
            "source_approval_policy",
            "invite_sync_expectation",
            "sync_expectation",
            "join_request_source",
            "request_id",
            "entry_id",
            "join_request_note",
            "note",
            "channel_id",
            "message_id",
            "reply_to_message_id",
            "event_id",
            "source_event_id",
            "device_id",
            "participant_device_id",
            "key_package_id",
            "name",
            "default_channel_name",
            "topic",
            "display_name",
            "source_display_name",
            "avatar_id",
            "protocol",
            "text",
            "reaction",
            "query",
            "media_type",
            "blob_hash",
            "endpoint",
            "peer_endpoint",
            "response_peer_endpoint",
            "endpoint_id",
            "transport",
            "replica_storage_class",
            "replica_retention_hint",
            "peer_id",
            "status",
            "error",
            "artifact_json",
            "claim_json",
            "response_json",
            "bundle_json",
        ] {
            let (bound, _, _) = bounded_c_string_field(field).expect("missing bound for FFI field");
            assert!(
                bound < FFI_GENERIC_STRING_MAX_BYTES,
                "field {field} bound {bound} should be tighter than generic cap"
            );
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_read_c_string_rejects_null_pointer() {
        let max_bytes: usize = kani::any();
        kani::assume(max_bytes <= 1024);
        let result = read_c_string_with_max_bytes(
            std::ptr::null(),
            "workspace_id",
            max_bytes,
            "workspace_id_too_large",
            "workspace ID",
        );
        assert!(result.is_err());
    }

    #[kani::proof]
    fn kani_read_c_string_with_max_bytes_bounds_length() {
        let mut buf: [u8; 8] = kani::any();
        let max_bytes: usize = kani::any();
        kani::assume(max_bytes <= 4);
        // Ensure the buffer is NUL-terminated within its allocation so reads up to
        // max_bytes + 1 (at most 5) are always in-bounds.
        buf[7] = 0;
        let ptr = buf.as_ptr().cast::<c_char>();
        if let Ok(parsed) =
            read_c_string_with_max_bytes(ptr, "field", max_bytes, "too_large", "field")
        {
            assert!(parsed.len() <= max_bytes);
        }
    }

    #[kani::proof]
    fn kani_optional_c_string_handles_null() {
        let max_bytes: usize = kani::any();
        kani::assume(max_bytes <= 1024);
        let res = optional_c_string_with_max_bytes(
            std::ptr::null(),
            "field",
            max_bytes,
            "too_large",
            "field",
        );
        assert!(matches!(res, Ok(None)));
    }
}
