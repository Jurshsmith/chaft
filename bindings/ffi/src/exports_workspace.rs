#![allow(unsafe_code)]

use std::ffi::c_char;

use crate::{envelope::into_c_string, runtime_actions::*, runtime_openmls::*};

/// Creates a workspace and default channel in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_workspace_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    name: *const c_char,
    default_channel_name: *const c_char,
) -> *mut c_char {
    let result =
        runtime_create_workspace_result(data_dir, identity_file, name, default_channel_name);
    into_c_string(&result)
}

/// Records the primary owner's signed deletion for a workspace.
///
/// # Safety
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_delete_workspace_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    into_c_string(&runtime_delete_workspace_result(
        data_dir,
        identity_file,
        workspace_id,
    ))
}

/// Creates a workspace and default channel with an explicit access policy.
///
/// `access_policy` accepts `invite_only`, `request_access`, or `discoverable`.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_workspace_with_access_policy_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    name: *const c_char,
    default_channel_name: *const c_char,
    access_policy: *const c_char,
) -> *mut c_char {
    let result = runtime_create_workspace_with_access_policy_result(
        data_dir,
        identity_file,
        name,
        default_channel_name,
        access_policy,
    );
    into_c_string(&result)
}

/// Creates a channel in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_channel_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    name: *const c_char,
    is_private: bool,
) -> *mut c_char {
    let result =
        runtime_create_channel_result(data_dir, identity_file, workspace_id, name, is_private);
    into_c_string(&result)
}

/// Creates a direct-message channel in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_direct_message_channel_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    name: *const c_char,
    participant_device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_create_direct_message_channel_result(
        data_dir,
        identity_file,
        workspace_id,
        name,
        participant_device_id,
    );
    into_c_string(&result)
}

/// Updates signed channel name/topic metadata in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file`, `name`, and `topic`
/// may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_channel_details_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    name: *const c_char,
    topic: *const c_char,
) -> *mut c_char {
    let result = runtime_update_channel_details_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        name,
        topic,
    );
    into_c_string(&result)
}

/// Archives or restores a signed channel in a local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_channel_archive_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    archived: bool,
) -> *mut c_char {
    let result = runtime_update_channel_archive_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        archived,
    );
    into_c_string(&result)
}

/// Updates this device's signed display profile in a local workspace.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_device_profile_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    display_name: *const c_char,
) -> *mut c_char {
    let result =
        runtime_update_device_profile_result(data_dir, identity_file, workspace_id, display_name);
    into_c_string(&result)
}

/// Atomically updates this device's signed display name and avatar selection.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_device_profile_with_avatar_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    display_name: *const c_char,
    avatar_id: *const c_char,
) -> *mut c_char {
    let result = runtime_update_device_profile_with_avatar_result(
        data_dir,
        identity_file,
        workspace_id,
        display_name,
        avatar_id,
    );
    into_c_string(&result)
}

/// Updates this device's signed person profile in a local workspace.
///
/// If the local device has not yet linked itself to a person in this workspace,
/// the runtime creates that self-link before writing the profile update.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_local_person_profile_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    display_name: *const c_char,
) -> *mut c_char {
    let result = runtime_update_local_person_profile_result(
        data_dir,
        identity_file,
        workspace_id,
        display_name,
    );
    into_c_string(&result)
}

/// Atomically updates this device's linked person display name and avatar selection.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_local_person_profile_with_avatar_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    display_name: *const c_char,
    avatar_id: *const c_char,
) -> *mut c_char {
    let result = runtime_update_local_person_profile_with_avatar_result(
        data_dir,
        identity_file,
        workspace_id,
        display_name,
        avatar_id,
    );
    into_c_string(&result)
}

/// Publishes an opaque device key package file as signed workspace metadata.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_publish_device_key_package_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    protocol: *const c_char,
    key_package_file: *const c_char,
) -> *mut c_char {
    let result = runtime_publish_device_key_package_result(
        data_dir,
        identity_file,
        workspace_id,
        protocol,
        key_package_file,
    );
    into_c_string(&result)
}

/// Publishes a signed peer endpoint hint for this workspace member.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_publish_peer_endpoint_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    endpoint_id: *const c_char,
    endpoint: *const c_char,
    transport: *const c_char,
    is_backup_peer: bool,
    has_expires_at_ms: bool,
    expires_at_ms: i64,
) -> *mut c_char {
    let result = runtime_publish_peer_endpoint_result(PeerEndpointFfiArgs {
        data_dir,
        identity_file,
        workspace_id,
        endpoint_id,
        endpoint,
        transport,
        is_backup_peer,
        has_expires_at_ms,
        expires_at_ms,
        replica_storage_class: std::ptr::null(),
        replica_retention_hint: std::ptr::null(),
    });
    into_c_string(&result)
}

/// Publishes a signed peer endpoint hint with optional replica capability
/// metadata for this workspace member.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file`,
/// `replica_storage_class`, and `replica_retention_hint` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_publish_peer_endpoint_with_replica_capability_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    endpoint_id: *const c_char,
    endpoint: *const c_char,
    transport: *const c_char,
    is_backup_peer: bool,
    has_expires_at_ms: bool,
    expires_at_ms: i64,
    replica_storage_class: *const c_char,
    replica_retention_hint: *const c_char,
) -> *mut c_char {
    let result = runtime_publish_peer_endpoint_result(PeerEndpointFfiArgs {
        data_dir,
        identity_file,
        workspace_id,
        endpoint_id,
        endpoint,
        transport,
        is_backup_peer,
        has_expires_at_ms,
        expires_at_ms,
        replica_storage_class,
        replica_retention_hint,
    });
    into_c_string(&result)
}

/// Generates and publishes an OpenMLS device key package as signed workspace
/// metadata, storing the corresponding private bundle in the local runtime.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_publish_openmls_device_key_package_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_publish_openmls_device_key_package_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Reconciles this device's OpenMLS access after workspace events have changed.
///
/// The operation is idempotent: it replenishes device key packages, joins and
/// advances available groups, and provisions eligible private-room members.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_reconcile_openmls_access_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result = runtime_reconcile_openmls_access_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Creates the local private OpenMLS workspace group state for a workspace.
///
/// This writes local MLS state only; it does not publish key material or group
/// epoch secrets to peers.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_openmls_workspace_group_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_create_openmls_workspace_group_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Adds an invited member to the local OpenMLS workspace group using their
/// published key package.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_add_openmls_workspace_group_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    key_package_id: *const c_char,
) -> *mut c_char {
    let result = runtime_add_openmls_workspace_group_member_result(
        data_dir,
        identity_file,
        workspace_id,
        key_package_id,
    );
    into_c_string(&result)
}

/// Removes a member from the local OpenMLS workspace group and publishes the
/// remove commit.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_openmls_workspace_group_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_remove_openmls_workspace_group_member_result(
        data_dir,
        identity_file,
        workspace_id,
        device_id,
    );
    into_c_string(&result)
}

/// Joins the local device to an OpenMLS workspace group from a replicated
/// welcome event.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` and
/// `source_event_id` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_join_openmls_workspace_group_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    source_event_id: *const c_char,
) -> *mut c_char {
    let result = runtime_join_openmls_workspace_group_result(
        data_dir,
        identity_file,
        workspace_id,
        source_event_id,
    );
    into_c_string(&result)
}

/// Publishes an OpenMLS workspace self-update commit and advances local group state.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_openmls_workspace_group_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_update_openmls_workspace_group_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Publishes OpenMLS self-update commits for every local group in a workspace.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_workspace_openmls_groups_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> *mut c_char {
    let result =
        runtime_update_workspace_openmls_groups_result(data_dir, identity_file, workspace_id);
    into_c_string(&result)
}

/// Applies replicated OpenMLS workspace group commits to the local group state.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` and
/// `source_event_id` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_apply_openmls_workspace_group_commits_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    source_event_id: *const c_char,
) -> *mut c_char {
    let result = runtime_apply_openmls_workspace_group_commits_result(
        data_dir,
        identity_file,
        workspace_id,
        source_event_id,
    );
    into_c_string(&result)
}

/// Creates local private OpenMLS group state for a channel.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_create_openmls_channel_group_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
) -> *mut c_char {
    let result = runtime_create_openmls_channel_group_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
    );
    into_c_string(&result)
}

/// Adds an invited channel member to a channel OpenMLS group using their
/// published key package.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_add_openmls_channel_group_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    key_package_id: *const c_char,
) -> *mut c_char {
    let result = runtime_add_openmls_channel_group_member_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        key_package_id,
    );
    into_c_string(&result)
}

/// Removes a member from the local channel OpenMLS group and publishes the
/// remove commit.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_remove_openmls_channel_group_member_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    device_id: *const c_char,
) -> *mut c_char {
    let result = runtime_remove_openmls_channel_group_member_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        device_id,
    );
    into_c_string(&result)
}

/// Joins the local device to a channel OpenMLS group from a replicated welcome
/// event.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` and
/// `source_event_id` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_join_openmls_channel_group_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    source_event_id: *const c_char,
) -> *mut c_char {
    let result = runtime_join_openmls_channel_group_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        source_event_id,
    );
    into_c_string(&result)
}

/// Publishes an OpenMLS channel self-update commit and advances local group state.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_update_openmls_channel_group_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
) -> *mut c_char {
    let result = runtime_update_openmls_channel_group_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
    );
    into_c_string(&result)
}

/// Applies replicated OpenMLS channel group commits to the local group state.
///
/// # Safety
///
/// All non-null arguments must be valid pointers to NUL-terminated UTF-8
/// strings for the duration of this call. `identity_file` and
/// `source_event_id` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chaft_runtime_apply_openmls_channel_group_commits_result_json(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    source_event_id: *const c_char,
) -> *mut c_char {
    let result = runtime_apply_openmls_channel_group_commits_result(
        data_dir,
        identity_file,
        workspace_id,
        channel_id,
        source_event_id,
    );
    into_c_string(&result)
}
