use chaft_types::{
    AVATAR_ID_MAX_BYTES, ReplicaStorageClass, WorkspaceAccessPolicy, WorkspaceId,
    WorkspaceInviteResolution, WorkspaceJoinRequestResolution, WorkspaceRole,
    validate_avatar_id_str,
};
use serde::{Deserialize, Serialize};

use crate::{
    ChannelAccessProvisioningState, RuntimeError,
    content_keys::{RotatedChannelKey, RotatedWorkspaceKey, RotatedWorkspaceManualKeys},
    runtime_validation::validate_metadata_field_size,
};

pub(super) const PERSONAL_CHANNEL_NAME: &str = "dm-you";

pub(super) fn normalize_avatar_id(avatar_id: &str) -> Result<String, RuntimeError> {
    let avatar_id = avatar_id.trim().to_owned();
    validate_metadata_field_size("avatar ID", &avatar_id, AVATAR_ID_MAX_BYTES)?;
    validate_avatar_id_str(&avatar_id).map_err(|_| RuntimeError::InvalidAvatarId)?;
    Ok(avatar_id)
}

mod membership_and_messages;
mod workspace_ops;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedWorkspace {
    pub workspace_id: String,
    pub channel_id: String,
    pub owner_device_id: String,
    pub access_policy: WorkspaceAccessPolicy,
    pub workspace_event_id: String,
    pub access_policy_event_id: Option<String>,
    pub channel_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedChannel {
    pub workspace_id: String,
    pub channel_id: String,
    pub event_id: String,
    #[serde(default)]
    pub provisioning_state: ChannelAccessProvisioningState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provisioning_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedDeviceProfile {
    pub workspace_id: String,
    pub device_id: String,
    pub display_name: String,
    pub avatar_id: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedPersonProfile {
    pub workspace_id: String,
    pub person_id: String,
    pub device_id: String,
    pub display_name: String,
    pub avatar_id: String,
    pub link_event_id: Option<String>,
    pub profile_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedDeviceKeyPackage {
    pub workspace_id: String,
    pub device_id: String,
    pub key_package_id: String,
    pub protocol: String,
    pub byte_len: usize,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishedPeerEndpoint {
    pub workspace_id: String,
    pub device_id: String,
    pub endpoint_id: String,
    pub endpoint: String,
    pub transport: String,
    pub is_backup_peer: bool,
    pub expires_at_ms: Option<i64>,
    pub replica_storage_class: Option<ReplicaStorageClass>,
    pub replica_retention_hint: Option<String>,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishPeerEndpointRequest {
    pub workspace_id: WorkspaceId,
    pub endpoint_id: String,
    pub endpoint: String,
    pub transport: String,
    pub is_backup_peer: bool,
    pub expires_at_ms: Option<i64>,
    pub replica_storage_class: Option<ReplicaStorageClass>,
    pub replica_retention_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedMessage {
    pub workspace_id: String,
    pub channel_id: String,
    pub message_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to_message_id: Option<String>,
    pub event_id: String,
    pub encrypted: bool,
    pub attachment_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedAttachment {
    pub workspace_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub blob_hash: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub attachment_id: String,
    pub display_name: String,
    pub media_type: String,
    pub byte_len: u64,
    pub output_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrunedBlobCache {
    #[serde(default)]
    pub workspace_count: usize,
    pub workspace_ids: Vec<String>,
    #[serde(default)]
    pub referenced_blob_count: usize,
    pub referenced_blob_hashes: Vec<String>,
    #[serde(default)]
    pub removed_blob_count: usize,
    pub removed_blob_hashes: Vec<String>,
    #[serde(default)]
    pub removed_manifest_count: usize,
    pub removed_manifest_hashes: Vec<String>,
    #[serde(default)]
    pub removed_chunk_count: usize,
    pub removed_chunk_hashes: Vec<String>,
    #[serde(default)]
    pub removed_temp_file_count: usize,
    #[serde(default)]
    pub removed_temp_file_paths: Vec<String>,
}

impl PrunedBlobCache {
    pub(crate) fn from_parts(
        workspace_ids: Vec<String>,
        referenced_blob_hashes: Vec<String>,
        removed_blob_hashes: Vec<String>,
        removed_manifest_hashes: Vec<String>,
        removed_chunk_hashes: Vec<String>,
        removed_temp_file_paths: Vec<String>,
    ) -> Self {
        Self {
            workspace_count: workspace_ids.len(),
            workspace_ids,
            referenced_blob_count: referenced_blob_hashes.len(),
            referenced_blob_hashes,
            removed_blob_count: removed_blob_hashes.len(),
            removed_blob_hashes,
            removed_manifest_count: removed_manifest_hashes.len(),
            removed_manifest_hashes,
            removed_chunk_count: removed_chunk_hashes.len(),
            removed_chunk_hashes,
            removed_temp_file_count: removed_temp_file_paths.len(),
            removed_temp_file_paths,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditedMessage {
    pub workspace_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub event_id: String,
    pub encrypted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedChannelDetails {
    pub workspace_id: String,
    pub channel_id: String,
    pub name: Option<String>,
    pub topic: Option<String>,
    pub archived: Option<bool>,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedMessage {
    pub workspace_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedReaction {
    pub workspace_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub reaction: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedReaction {
    pub workspace_id: String,
    pub channel_id: String,
    pub message_id: String,
    pub reaction: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkedChannelRead {
    pub workspace_id: String,
    pub channel_id: String,
    pub read_through_event_id: String,
    pub marker_event_id: Option<String>,
    pub already_read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitedMember {
    pub workspace_id: String,
    pub invitee_device_id: String,
    pub role: WorkspaceRole,
    pub event_id: String,
    pub openmls_member_add_event_id: Option<String>,
    pub openmls_epoch: Option<u64>,
    pub openmls_member_count: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedWorkspaceInvite {
    pub workspace_id: String,
    pub invite_id: String,
    pub invitee_device_id: String,
    pub display_name: String,
    pub role: WorkspaceRole,
    pub request_id: Option<String>,
    pub expires_at: String,
    pub approval_policy: String,
    pub sync_expectation: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedWorkspaceInvite {
    pub workspace_id: String,
    pub invite_id: String,
    pub resolution: WorkspaceInviteResolution,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedWorkspaceJoinRequest {
    pub workspace_id: String,
    pub request_id: String,
    pub requester_device_id: String,
    pub display_name: String,
    pub note: String,
    pub source_type: String,
    pub source_invite_id: String,
    pub source_display_name: String,
    pub source_approval_policy: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedWorkspaceJoinRequest {
    pub workspace_id: String,
    pub request_id: String,
    pub resolution: WorkspaceJoinRequestResolution,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedMemberRole {
    pub workspace_id: String,
    pub member_device_id: String,
    pub role: WorkspaceRole,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedWorkspaceAccessPolicy {
    pub workspace_id: String,
    pub access_policy: WorkspaceAccessPolicy,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedMember {
    pub workspace_id: String,
    pub removed_device_id: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedMemberWithOpenMls {
    pub workspace_id: String,
    pub removed_device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_event_id: Option<String>,
    pub removal_event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_epoch: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_member_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_private_group_state_path: Option<String>,
    #[serde(default)]
    pub channel_openmls_removal_count: usize,
    #[serde(default)]
    pub channel_openmls_event_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_key_rotation: Option<RotatedWorkspaceManualKeys>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedMemberWithKeyRotation {
    pub workspace_id: String,
    pub removed_device_id: String,
    pub removal_event_id: String,
    pub workspace_key_rotation: RotatedWorkspaceKey,
    #[serde(default)]
    pub channel_key_rotation_count: usize,
    pub channel_key_rotations: Vec<RotatedChannelKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedChannelMember {
    pub workspace_id: String,
    pub channel_id: String,
    pub member_device_id: String,
    pub event_id: String,
    pub openmls_member_add_event_id: Option<String>,
    pub openmls_epoch: Option<u64>,
    pub openmls_member_count: Option<usize>,
    #[serde(default)]
    pub provisioning_state: ChannelAccessProvisioningState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provisioning_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedChannelMember {
    pub workspace_id: String,
    pub channel_id: String,
    pub member_device_id: String,
    pub event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedChannelMemberWithOpenMls {
    pub workspace_id: String,
    pub channel_id: String,
    pub member_device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_event_id: Option<String>,
    pub removal_event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_epoch: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_member_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openmls_private_group_state_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_key_rotation: Option<RotatedChannelKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedChannelMemberWithKeyRotation {
    pub workspace_id: String,
    pub channel_id: String,
    pub member_device_id: String,
    pub removal_event_id: String,
    pub channel_key_rotation: RotatedChannelKey,
}
