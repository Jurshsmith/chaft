#![allow(unsafe_code)]

use std::ffi::c_char;

use crate::{envelope::into_c_string, runtime_actions::*};

/// Invites a device to a workspace in a local runtime.
///
/// `role` accepts `owner`, `admin`, `member`, or `guest`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_invite_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    device_id: *const c_char,
    role: *const c_char,
) -> *mut c_char {
    let result =
        runtime_invite_member_result(data_dir, identity_file, workspace_id, device_id, role);
    into_c_string(&result)
}

/// Creates a one-time, claimable workspace invite.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_workspace_invite_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    display_name: *const c_char,
    role: *const c_char,
    expires_at: *const c_char,
    peer_endpoint: *const c_char,
    sync_expectation: *const c_char,
) -> *mut c_char {
    let result = runtime_create_workspace_invite_result(
        data_dir,
        identity_file,
        workspace_id,
        display_name,
        role,
        expires_at,
        peer_endpoint,
        sync_expectation,
    );
    into_c_string(&result)
}

/// Creates a claimable workspace invite with a bounded claim capacity.
///
/// `max_claims` is capped by the runtime. A value of zero uses the safe
/// one-claim default.
///
/// # Safety
///
/// All non-null pointer arguments must be valid pointers to NUL-terminated
/// UTF-8 strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_workspace_invite_with_max_claims_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    display_name: *const c_char,
    role: *const c_char,
    max_claims: u32,
    expires_at: *const c_char,
    peer_endpoint: *const c_char,
    sync_expectation: *const c_char,
) -> *mut c_char {
    let result = runtime_create_workspace_invite_with_max_claims_result(
        data_dir,
        identity_file,
        workspace_id,
        display_name,
        role,
        max_claims,
        expires_at,
        peer_endpoint,
        sync_expectation,
    );
    into_c_string(&result)
}

/// Prepares a device-bound claim for a claimable workspace invite.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_prepare_workspace_invite_claim_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    artifact_json: *const c_char,
    display_name: *const c_char,
    note: *const c_char,
    response_peer_endpoint: *const c_char,
) -> *mut c_char {
    let result = runtime_prepare_workspace_invite_claim_result(
        data_dir,
        identity_file,
        artifact_json,
        display_name,
        note,
        response_peer_endpoint,
        std::ptr::null(),
    );
    into_c_string(&result)
}

/// Prepares a claim and remembers the recipient's chosen local avatar.
///
/// # Safety
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_prepare_workspace_invite_claim_with_avatar_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    artifact_json: *const c_char,
    display_name: *const c_char,
    note: *const c_char,
    response_peer_endpoint: *const c_char,
    avatar_id: *const c_char,
) -> *mut c_char {
    let result = runtime_prepare_workspace_invite_claim_result(
        data_dir,
        identity_file,
        artifact_json,
        display_name,
        note,
        response_peer_endpoint,
        avatar_id,
    );
    into_c_string(&result)
}

/// Claims a workspace invite and creates its encrypted response.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_claim_workspace_invite_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    claim_json: *const c_char,
) -> *mut c_char {
    let result = runtime_claim_workspace_invite_result(data_dir, identity_file, claim_json);
    into_c_string(&result)
}

/// Imports the encrypted response for a previously claimed workspace invite.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_import_workspace_invite_response_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    response_json: *const c_char,
) -> *mut c_char {
    let result =
        runtime_import_workspace_invite_response_result(data_dir, identity_file, response_json);
    into_c_string(&result)
}

/// Records a workspace join request in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_record_workspace_join_request_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    request_id: *const c_char,
    device_id: *const c_char,
    display_name: *const c_char,
    note: *const c_char,
    source_type: *const c_char,
    source_invite_id: *const c_char,
    source_display_name: *const c_char,
    source_approval_policy: *const c_char,
) -> *mut c_char {
    let result = runtime_record_workspace_join_request_result(
        data_dir,
        identity_file,
        workspace_id,
        request_id,
        device_id,
        display_name,
        note,
        source_type,
        source_invite_id,
        source_display_name,
        source_approval_policy,
    );
    into_c_string(&result)
}

/// Records a workspace join request with an optional requester response route.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` and
/// `response_peer_endpoint` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_record_workspace_join_request_with_response_route_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    request_id: *const c_char,
    device_id: *const c_char,
    display_name: *const c_char,
    note: *const c_char,
    source_type: *const c_char,
    source_invite_id: *const c_char,
    source_display_name: *const c_char,
    source_approval_policy: *const c_char,
    response_peer_endpoint: *const c_char,
) -> *mut c_char {
    let result = runtime_record_workspace_join_request_with_response_route_result(
        data_dir,
        identity_file,
        workspace_id,
        request_id,
        device_id,
        display_name,
        note,
        source_type,
        source_invite_id,
        source_display_name,
        source_approval_policy,
        response_peer_endpoint,
    );
    into_c_string(&result)
}

/// Records a workspace invite handoff in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` and `request_id` may
/// be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_record_workspace_invite_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    invite_id: *const c_char,
    device_id: *const c_char,
    display_name: *const c_char,
    role: *const c_char,
    request_id: *const c_char,
    expires_at: *const c_char,
    approval_policy: *const c_char,
    sync_expectation: *const c_char,
) -> *mut c_char {
    let result = runtime_record_workspace_invite_result(
        data_dir,
        identity_file,
        workspace_id,
        invite_id,
        device_id,
        display_name,
        role,
        request_id,
        expires_at,
        approval_policy,
        sync_expectation,
    );
    into_c_string(&result)
}

/// Resolves a workspace invite handoff in a local runtime.
///
/// `resolution` accepts `revoked`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_resolve_workspace_invite_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    invite_id: *const c_char,
    resolution: *const c_char,
) -> *mut c_char {
    let result = runtime_resolve_workspace_invite_result(
        data_dir,
        identity_file,
        workspace_id,
        invite_id,
        resolution,
    );
    into_c_string(&result)
}

/// Resolves a workspace join request in a local runtime.
///
/// `resolution` accepts `approved`, `declined`, or `revoked`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_resolve_workspace_join_request_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    request_id: *const c_char,
    resolution: *const c_char,
) -> *mut c_char {
    let result = runtime_resolve_workspace_join_request_result(
        data_dir,
        identity_file,
        workspace_id,
        request_id,
        resolution,
    );
    into_c_string(&result)
}

/// Updates a workspace member's role in a local runtime.
///
/// `role` accepts `owner`, `admin`, `member`, or `guest`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_member_role_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    device_id: *const c_char,
    role: *const c_char,
) -> *mut c_char {
    let result =
        runtime_update_member_role_result(data_dir, identity_file, workspace_id, device_id, role);
    into_c_string(&result)
}

/// Reviews local workspace ownership, grants co-ownership, or handles an
/// acknowledgement from the selected owner's device.
///
/// # Safety
/// Every non-null argument must point to a valid NUL-terminated UTF-8 string
/// for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_workspace_ownership_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    command_json: *const c_char,
) -> *mut c_char {
    into_c_string(&runtime_workspace_ownership_result(
        data_dir,
        identity_file,
        workspace_id,
        command_json,
    ))
}

/// Updates a workspace's access policy in a local runtime.
///
/// `access_policy` accepts `invite_only`, `request_access`, or `discoverable`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_workspace_access_policy_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    access_policy: *const c_char,
) -> *mut c_char {
    let result = runtime_update_workspace_access_policy_result(
        data_dir,
        identity_file,
        workspace_id,
        access_policy,
    );
    into_c_string(&result)
}

/// Removes a device from a workspace in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_remove_member_result(data_dir, identity_file, workspace_id, device_id);
    into_c_string(&result)
}

/// Removes a device from the OpenMLS workspace group first, then revokes
/// workspace membership in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_member_with_openmls_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_remove_member_with_openmls_result(data_dir, identity_file, workspace_id, device_id);
    into_c_string(&result)
}

/// Removes a device from a workspace, then rotates local manual workspace and
/// private-channel content keys in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_member_with_key_rotation_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_remove_member_with_key_rotation_result(
        data_dir,
        identity_file,
        workspace_id,
        device_id,
    );
    into_c_string(&result)
}

/// Adds an invited workspace device to a private channel in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_add_channel_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_add_channel_member_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        device_id,
    );
    into_c_string(&result)
}

/// Removes a device from a private channel in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_channel_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_remove_channel_member_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        device_id,
    );
    into_c_string(&result)
}

/// Removes a device from the channel OpenMLS group first, then revokes private
/// channel access in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_channel_member_with_openmls_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_remove_channel_member_with_openmls_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        device_id,
    );
    into_c_string(&result)
}

/// Removes a device from a private channel, then rotates that channel's local
/// manual content key in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_channel_member_with_key_rotation_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_remove_channel_member_with_key_rotation_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        device_id,
    );
    into_c_string(&result)
}
