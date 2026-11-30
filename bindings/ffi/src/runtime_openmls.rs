use std::ffi::c_char;

use chaft_runtime::{
    AddedOpenMlsChannelGroupMember, AddedOpenMlsWorkspaceGroupMember,
    AppliedOpenMlsChannelGroupCommits, AppliedOpenMlsWorkspaceGroupCommits,
    CreatedOpenMlsChannelGroup, CreatedOpenMlsWorkspaceGroup, JoinedOpenMlsChannelGroup,
    JoinedOpenMlsWorkspaceGroup, PublishedOpenMlsKeyPackage, PulledOpenMlsCatchup,
    RemovedOpenMlsChannelGroupMember, RemovedOpenMlsWorkspaceGroupMember,
    UpdatedOpenMlsChannelGroup, UpdatedOpenMlsWorkspaceGroup, UpdatedWorkspaceOpenMlsGroups,
};
use chaft_types::{ChannelId, DeviceId, DeviceKeyPackageId, WorkspaceId};

use crate::{
    envelope::{FfiResult, ffi_error, result_envelope},
    id_args::{
        ffi_channel_id_arg, ffi_device_id_arg, ffi_device_key_package_id_arg,
        ffi_optional_event_id_arg, ffi_workspace_id_arg,
    },
    input::{optional_c_string, read_c_string},
    open_runtime_from_ffi,
    result_sampling::{
        sample_applied_openmls_channel_commits_report,
        sample_applied_openmls_workspace_commits_report, sample_pulled_openmls_catchup_report,
        sample_updated_workspace_openmls_groups_report,
    },
};

pub(crate) fn runtime_publish_openmls_device_key_package_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> FfiResult<PublishedOpenMlsKeyPackage> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        runtime
            .publish_openmls_device_key_package(WorkspaceId(workspace_id))
            .map_err(|error| {
                ffi_error(
                    "runtime_publish_openmls_device_key_package_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_reconcile_openmls_access_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> FfiResult<PulledOpenMlsCatchup> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        runtime
            .reconcile_openmls_access(WorkspaceId(workspace_id))
            .map_err(|error| {
                ffi_error("runtime_reconcile_openmls_access_failed", error.to_string())
            })
            .map(|mut report| {
                sample_pulled_openmls_catchup_report(&mut report);
                report
            })
    })
}

pub(crate) fn runtime_create_openmls_workspace_group_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> FfiResult<CreatedOpenMlsWorkspaceGroup> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        runtime
            .create_openmls_workspace_group(WorkspaceId(workspace_id))
            .map_err(|error| {
                ffi_error(
                    "runtime_create_openmls_workspace_group_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_add_openmls_workspace_group_member_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    key_package_id: *const c_char,
) -> FfiResult<AddedOpenMlsWorkspaceGroupMember> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let key_package_id =
            ffi_device_key_package_id_arg(read_c_string(key_package_id, "key_package_id")?)?;
        runtime
            .add_openmls_workspace_group_member(
                WorkspaceId(workspace_id),
                DeviceKeyPackageId(key_package_id),
            )
            .map_err(|error| {
                ffi_error(
                    "runtime_add_openmls_workspace_group_member_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_remove_openmls_workspace_group_member_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    device_id: *const c_char,
) -> FfiResult<RemovedOpenMlsWorkspaceGroupMember> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let device_id = ffi_device_id_arg(read_c_string(device_id, "device_id")?)?;
        runtime
            .remove_openmls_workspace_group_member(WorkspaceId(workspace_id), DeviceId(device_id))
            .map_err(|error| {
                ffi_error(
                    "runtime_remove_openmls_workspace_group_member_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_join_openmls_workspace_group_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    source_event_id: *const c_char,
) -> FfiResult<JoinedOpenMlsWorkspaceGroup> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let source_event_id =
            ffi_optional_event_id_arg(optional_c_string(source_event_id, "source_event_id")?)?;
        runtime
            .join_openmls_workspace_group(WorkspaceId(workspace_id), source_event_id)
            .map_err(|error| {
                ffi_error(
                    "runtime_join_openmls_workspace_group_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_update_openmls_workspace_group_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> FfiResult<UpdatedOpenMlsWorkspaceGroup> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        runtime
            .update_openmls_workspace_group(WorkspaceId(workspace_id))
            .map_err(|error| {
                ffi_error(
                    "runtime_update_openmls_workspace_group_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_update_workspace_openmls_groups_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
) -> FfiResult<UpdatedWorkspaceOpenMlsGroups> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        runtime
            .update_workspace_openmls_groups(WorkspaceId(workspace_id))
            .map_err(|error| {
                ffi_error(
                    "runtime_update_workspace_openmls_groups_failed",
                    error.to_string(),
                )
            })
            .map(sample_updated_workspace_openmls_groups_report)
    })
}

pub(crate) fn runtime_apply_openmls_workspace_group_commits_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    source_event_id: *const c_char,
) -> FfiResult<AppliedOpenMlsWorkspaceGroupCommits> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let source_event_id =
            ffi_optional_event_id_arg(optional_c_string(source_event_id, "source_event_id")?)?;
        runtime
            .apply_openmls_workspace_group_commits(WorkspaceId(workspace_id), source_event_id)
            .map_err(|error| {
                ffi_error(
                    "runtime_apply_openmls_workspace_group_commits_failed",
                    error.to_string(),
                )
            })
            .map(sample_applied_openmls_workspace_commits_report)
    })
}

pub(crate) fn runtime_create_openmls_channel_group_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
) -> FfiResult<CreatedOpenMlsChannelGroup> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let channel_id = ffi_channel_id_arg(read_c_string(channel_id, "channel_id")?)?;
        runtime
            .create_openmls_channel_group(WorkspaceId(workspace_id), ChannelId(channel_id))
            .map_err(|error| {
                ffi_error(
                    "runtime_create_openmls_channel_group_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_add_openmls_channel_group_member_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    key_package_id: *const c_char,
) -> FfiResult<AddedOpenMlsChannelGroupMember> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let channel_id = ffi_channel_id_arg(read_c_string(channel_id, "channel_id")?)?;
        let key_package_id =
            ffi_device_key_package_id_arg(read_c_string(key_package_id, "key_package_id")?)?;
        runtime
            .add_openmls_channel_group_member(
                WorkspaceId(workspace_id),
                ChannelId(channel_id),
                DeviceKeyPackageId(key_package_id),
            )
            .map_err(|error| {
                ffi_error(
                    "runtime_add_openmls_channel_group_member_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_remove_openmls_channel_group_member_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    device_id: *const c_char,
) -> FfiResult<RemovedOpenMlsChannelGroupMember> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let channel_id = ffi_channel_id_arg(read_c_string(channel_id, "channel_id")?)?;
        let device_id = ffi_device_id_arg(read_c_string(device_id, "device_id")?)?;
        runtime
            .remove_openmls_channel_group_member(
                WorkspaceId(workspace_id),
                ChannelId(channel_id),
                DeviceId(device_id),
            )
            .map_err(|error| {
                ffi_error(
                    "runtime_remove_openmls_channel_group_member_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_join_openmls_channel_group_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    source_event_id: *const c_char,
) -> FfiResult<JoinedOpenMlsChannelGroup> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let channel_id = ffi_channel_id_arg(read_c_string(channel_id, "channel_id")?)?;
        let source_event_id =
            ffi_optional_event_id_arg(optional_c_string(source_event_id, "source_event_id")?)?;
        runtime
            .join_openmls_channel_group(
                WorkspaceId(workspace_id),
                ChannelId(channel_id),
                source_event_id,
            )
            .map_err(|error| {
                ffi_error(
                    "runtime_join_openmls_channel_group_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_update_openmls_channel_group_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
) -> FfiResult<UpdatedOpenMlsChannelGroup> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let channel_id = ffi_channel_id_arg(read_c_string(channel_id, "channel_id")?)?;
        runtime
            .update_openmls_channel_group(WorkspaceId(workspace_id), ChannelId(channel_id))
            .map_err(|error| {
                ffi_error(
                    "runtime_update_openmls_channel_group_failed",
                    error.to_string(),
                )
            })
    })
}

pub(crate) fn runtime_apply_openmls_channel_group_commits_result(
    data_dir: *const c_char,
    identity_file: *const c_char,
    workspace_id: *const c_char,
    channel_id: *const c_char,
    source_event_id: *const c_char,
) -> FfiResult<AppliedOpenMlsChannelGroupCommits> {
    result_envelope(|| {
        let runtime = open_runtime_from_ffi(data_dir, identity_file)?;
        let workspace_id = ffi_workspace_id_arg(read_c_string(workspace_id, "workspace_id")?)?;
        let channel_id = ffi_channel_id_arg(read_c_string(channel_id, "channel_id")?)?;
        let source_event_id =
            ffi_optional_event_id_arg(optional_c_string(source_event_id, "source_event_id")?)?;
        runtime
            .apply_openmls_channel_group_commits(
                WorkspaceId(workspace_id),
                ChannelId(channel_id),
                source_event_id,
            )
            .map_err(|error| {
                ffi_error(
                    "runtime_apply_openmls_channel_group_commits_failed",
                    error.to_string(),
                )
            })
            .map(sample_applied_openmls_channel_commits_report)
    })
}
