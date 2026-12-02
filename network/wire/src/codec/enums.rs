use chaft_types::{
    PayloadEncryption, WorkspaceAccessPolicy, WorkspaceInviteResolution,
    WorkspaceJoinRequestResolution, WorkspaceRole,
};

use crate::{WireError, messages::*};

pub(crate) fn role_to_wire(role: WorkspaceRole) -> i32 {
    match role {
        WorkspaceRole::Owner => WireWorkspaceRole::Owner as i32,
        WorkspaceRole::Admin => WireWorkspaceRole::Admin as i32,
        WorkspaceRole::Member => WireWorkspaceRole::Member as i32,
        WorkspaceRole::Guest => WireWorkspaceRole::Guest as i32,
    }
}

pub(crate) fn role_from_wire(role: i32) -> Result<WorkspaceRole, WireError> {
    match WireWorkspaceRole::try_from(role).map_err(|_| WireError::WorkspaceRole(role))? {
        WireWorkspaceRole::Owner => Ok(WorkspaceRole::Owner),
        WireWorkspaceRole::Admin => Ok(WorkspaceRole::Admin),
        WireWorkspaceRole::Member => Ok(WorkspaceRole::Member),
        WireWorkspaceRole::Guest => Ok(WorkspaceRole::Guest),
        WireWorkspaceRole::Unspecified => Err(WireError::WorkspaceRole(role)),
    }
}

pub(crate) fn access_policy_to_wire(policy: WorkspaceAccessPolicy) -> i32 {
    match policy {
        WorkspaceAccessPolicy::InviteOnly => WireWorkspaceAccessPolicy::InviteOnly as i32,
        WorkspaceAccessPolicy::RequestAccess => WireWorkspaceAccessPolicy::RequestAccess as i32,
        WorkspaceAccessPolicy::Discoverable => WireWorkspaceAccessPolicy::Discoverable as i32,
    }
}

pub(crate) fn access_policy_from_wire(policy: i32) -> Result<WorkspaceAccessPolicy, WireError> {
    match WireWorkspaceAccessPolicy::try_from(policy)
        .map_err(|_| WireError::WorkspaceAccessPolicy(policy))?
    {
        WireWorkspaceAccessPolicy::InviteOnly => Ok(WorkspaceAccessPolicy::InviteOnly),
        WireWorkspaceAccessPolicy::RequestAccess => Ok(WorkspaceAccessPolicy::RequestAccess),
        WireWorkspaceAccessPolicy::Discoverable => Ok(WorkspaceAccessPolicy::Discoverable),
        WireWorkspaceAccessPolicy::Unspecified => Err(WireError::WorkspaceAccessPolicy(policy)),
    }
}

pub(crate) fn invite_resolution_to_wire(resolution: WorkspaceInviteResolution) -> i32 {
    match resolution {
        WorkspaceInviteResolution::Revoked => WireWorkspaceInviteResolution::Revoked as i32,
    }
}

pub(crate) fn invite_resolution_from_wire(
    resolution: i32,
) -> Result<WorkspaceInviteResolution, WireError> {
    match WireWorkspaceInviteResolution::try_from(resolution)
        .map_err(|_| WireError::WorkspaceInviteResolution(resolution))?
    {
        WireWorkspaceInviteResolution::Revoked => Ok(WorkspaceInviteResolution::Revoked),
        WireWorkspaceInviteResolution::Unspecified => {
            Err(WireError::WorkspaceInviteResolution(resolution))
        }
    }
}

pub(crate) fn join_request_resolution_to_wire(resolution: WorkspaceJoinRequestResolution) -> i32 {
    match resolution {
        WorkspaceJoinRequestResolution::Approved => {
            WireWorkspaceJoinRequestResolution::Approved as i32
        }
        WorkspaceJoinRequestResolution::Declined => {
            WireWorkspaceJoinRequestResolution::Declined as i32
        }
        WorkspaceJoinRequestResolution::Revoked => {
            WireWorkspaceJoinRequestResolution::Revoked as i32
        }
    }
}

pub(crate) fn join_request_resolution_from_wire(
    resolution: i32,
) -> Result<WorkspaceJoinRequestResolution, WireError> {
    match WireWorkspaceJoinRequestResolution::try_from(resolution)
        .map_err(|_| WireError::WorkspaceJoinRequestResolution(resolution))?
    {
        WireWorkspaceJoinRequestResolution::Approved => {
            Ok(WorkspaceJoinRequestResolution::Approved)
        }
        WireWorkspaceJoinRequestResolution::Declined => {
            Ok(WorkspaceJoinRequestResolution::Declined)
        }
        WireWorkspaceJoinRequestResolution::Revoked => Ok(WorkspaceJoinRequestResolution::Revoked),
        WireWorkspaceJoinRequestResolution::Unspecified => {
            Err(WireError::WorkspaceJoinRequestResolution(resolution))
        }
    }
}

pub(crate) fn encryption_to_wire(mode: &PayloadEncryption) -> i32 {
    match mode {
        PayloadEncryption::DevelopmentPlaintext => {
            WirePayloadEncryption::DevelopmentPlaintext as i32
        }
        PayloadEncryption::Aes256GcmSiv => WirePayloadEncryption::Aes256GcmSiv as i32,
        PayloadEncryption::OpenMlsPending => WirePayloadEncryption::OpenMlsPending as i32,
    }
}

pub(crate) fn encryption_from_wire(mode: i32) -> Result<PayloadEncryption, WireError> {
    match WirePayloadEncryption::try_from(mode).map_err(|_| WireError::PayloadEncryption(mode))? {
        WirePayloadEncryption::DevelopmentPlaintext => Ok(PayloadEncryption::DevelopmentPlaintext),
        WirePayloadEncryption::Aes256GcmSiv => Ok(PayloadEncryption::Aes256GcmSiv),
        WirePayloadEncryption::OpenMlsPending => Ok(PayloadEncryption::OpenMlsPending),
        WirePayloadEncryption::Unspecified => Err(WireError::PayloadEncryption(mode)),
    }
}
