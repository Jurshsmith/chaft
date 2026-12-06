use std::collections::{BTreeMap, HashMap};

use chaft_types::{ChannelId, DeviceId, WorkspaceAccessPolicy, WorkspaceRole};
use serde::{Deserialize, Serialize};

pub(crate) const MAX_KEY_PACKAGE_SNAPSHOT_ROWS_PER_DEVICE_PROTOCOL: usize = 4;
pub(crate) const MAX_CHANNEL_SNAPSHOT_ROWS: usize = 128;
pub(crate) const MAX_PROFILE_SNAPSHOT_ROWS: usize = 256;
pub(crate) const MAX_MEMBER_SNAPSHOT_ROWS: usize = 128;
pub(crate) const MAX_INVITE_SNAPSHOT_ROWS: usize = 64;
pub(crate) const MAX_JOIN_REQUEST_SNAPSHOT_ROWS: usize = 64;
pub(crate) const MAX_MISSING_HISTORY_SNAPSHOT_ROWS: usize = 64;
pub(crate) const MAX_INVALID_SIGNATURE_SNAPSHOT_ROWS: usize = 64;
pub(crate) const MAX_PEER_ENDPOINT_SNAPSHOT_ROWS_PER_KIND: usize = 32;
pub(crate) const MAX_CHANNEL_ACCESS_HISTORY_ROWS: usize = 8;
pub(crate) const MAX_UNREAD_NOTIFICATION_EVENTS: usize = 8;
pub const MAX_TIMELINE_WINDOW_ROWS: usize = 500;
pub(crate) const MAX_TIMELINE_ATTACHMENT_SNAPSHOT_ROWS: usize = 8;
pub(crate) const MAX_TIMELINE_REACTION_SNAPSHOT_ROWS: usize = 12;
pub(crate) const MAX_GROUPED_TIMELINE_ROW_GAP_MS: i64 = 300_000;
pub(crate) const MS_PER_UTC_DAY: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    pub workspace_id: String,
    pub name: String,
    pub access_policy: WorkspaceAccessPolicy,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    pub channels: Vec<ChannelSnapshot>,
    pub profiles: Vec<DeviceProfileSnapshot>,
    pub person_profiles: Vec<PersonProfileSnapshot>,
    pub person_device_links: Vec<PersonDeviceLinkSnapshot>,
    pub members: Vec<WorkspaceMemberSnapshot>,
    pub invites: Vec<WorkspaceInviteSnapshot>,
    pub join_requests: Vec<WorkspaceJoinRequestSnapshot>,
    pub key_packages: Vec<DeviceKeyPackageSnapshot>,
    pub peer_endpoints: Vec<PeerEndpointSnapshot>,
    pub channel_count: usize,
    pub profile_count: usize,
    pub person_profile_count: usize,
    pub person_device_link_count: usize,
    pub member_count: usize,
    pub invite_count: usize,
    pub join_request_count: usize,
    pub key_package_count: usize,
    pub peer_endpoint_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_channel_id: Option<String>,
    pub timeline_window: TimelineWindowSnapshot,
    pub timeline: Vec<TimelineItem>,
    pub gap_count: usize,
    pub gaps: Vec<MissingHistorySnapshot>,
    pub invalid_signature_count: usize,
    pub invalid_signatures: Vec<InvalidSignatureSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelSnapshot {
    pub channel_id: String,
    pub name: String,
    pub topic: String,
    pub archived: bool,
    pub is_private: bool,
    pub member_count: usize,
    pub member_device_ids: Vec<String>,
    pub direct_message: bool,
    pub direct_message_participant_device_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub personal_notes: bool,
    #[serde(default = "default_local_content_ready")]
    pub local_content_ready: bool,
    #[serde(default = "default_channel_access_state")]
    pub access_state: String,
    pub unread_count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_notification_events: Vec<UnreadNotificationEvent>,
    pub latest_activity: Option<ChannelActivitySnapshot>,
    #[serde(default)]
    pub access_history: Vec<ChannelAccessHistorySnapshot>,
}

pub(crate) fn default_local_content_ready() -> bool {
    true
}

pub(crate) fn default_channel_access_state() -> String {
    "ready".to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreadNotificationEvent {
    pub event_id: String,
    pub message_id: String,
    pub author_display_name: Option<String>,
    pub physical_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelAccessHistorySnapshot {
    pub event_id: String,
    pub kind: String,
    pub actor_device_id: String,
    pub actor_display_name: Option<String>,
    #[serde(default)]
    pub actor_avatar_id: String,
    pub target_device_id: Option<String>,
    pub target_display_name: Option<String>,
    #[serde(default)]
    pub target_avatar_id: String,
    pub physical_ms: i64,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceChannelPage {
    pub start_index: usize,
    pub item_count: usize,
    pub total_count: usize,
    pub has_more_before: bool,
    pub has_more_after: bool,
    pub channels: Vec<ChannelSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceChannelSearch {
    pub query: String,
    pub item_count: usize,
    pub total_count: usize,
    pub channels: Vec<ChannelSnapshot>,
}

pub fn query_has_channel_search_terms(query: &str) -> bool {
    query.chars().any(char::is_alphanumeric)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelActivitySnapshot {
    pub event_id: String,
    pub message_id: Option<String>,
    pub author_device_id: String,
    pub author_display_name: Option<String>,
    #[serde(default)]
    pub author_avatar_id: String,
    pub physical_ms: i64,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceProfileSnapshot {
    pub device_id: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_id: String,
    pub updated_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonProfileSnapshot {
    pub person_id: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_id: String,
    pub updated_event_id: String,
    pub updated_by_device_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonDeviceLinkSnapshot {
    pub person_id: String,
    pub person_display_name: Option<String>,
    #[serde(default)]
    pub person_avatar_id: String,
    pub device_id: String,
    pub device_display_name: Option<String>,
    #[serde(default)]
    pub device_avatar_id: String,
    pub linked_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceMemberSnapshot {
    pub device_id: String,
    pub role: WorkspaceRole,
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_id: String,
    pub profile_event_id: Option<String>,
    pub membership_event_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceJoinRequestSnapshot {
    pub request_id: String,
    pub requester_device_id: String,
    pub requester_display_name: Option<String>,
    #[serde(default)]
    pub requester_avatar_id: String,
    pub display_name: String,
    pub note: String,
    pub source_type: String,
    pub source_invite_id: String,
    pub source_display_name: String,
    pub source_approval_policy: String,
    pub response_peer_endpoint: String,
    pub status: String,
    pub requested_event_id: String,
    pub requested_by_device_id: String,
    pub requested_by_display_name: Option<String>,
    #[serde(default)]
    pub requested_by_avatar_id: String,
    pub requested_physical_ms: i64,
    pub resolved_event_id: Option<String>,
    pub resolved_by_device_id: Option<String>,
    pub resolved_by_display_name: Option<String>,
    #[serde(default)]
    pub resolved_by_avatar_id: String,
    pub resolved_physical_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInviteSnapshot {
    pub invite_id: String,
    pub invitee_device_id: String,
    pub invitee_display_name: Option<String>,
    #[serde(default)]
    pub invitee_avatar_id: String,
    /// Legacy recipient display name for device-targeted v1 invites.
    pub display_name: String,
    /// Inviter-defined label for v2 claimable invites; never a member display name.
    pub invite_label: String,
    pub role: WorkspaceRole,
    pub request_id: Option<String>,
    pub expires_at: String,
    pub approval_policy: String,
    pub sync_expectation: String,
    pub capability_public_key: String,
    #[serde(default)]
    pub peer_delegated: bool,
    pub max_claims: u32,
    pub claim_count: u32,
    pub remaining_claims: u32,
    pub claimable: bool,
    pub status: String,
    pub created_event_id: String,
    pub created_by_device_id: String,
    pub created_by_display_name: Option<String>,
    #[serde(default)]
    pub created_by_avatar_id: String,
    pub created_physical_ms: i64,
    pub accepted_event_id: Option<String>,
    pub accepted_physical_ms: Option<i64>,
    pub resolved_event_id: Option<String>,
    pub resolved_by_device_id: Option<String>,
    pub resolved_by_display_name: Option<String>,
    #[serde(default)]
    pub resolved_by_avatar_id: String,
    pub resolved_physical_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceMemberPage {
    pub start_index: usize,
    pub item_count: usize,
    pub total_count: usize,
    pub has_more_before: bool,
    pub has_more_after: bool,
    pub members: Vec<WorkspaceMemberSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceKeyPackageSnapshot {
    pub device_id: String,
    pub key_package_id: String,
    pub protocol: String,
    pub byte_len: usize,
    pub published_event_id: String,
    pub physical_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerEndpointSnapshot {
    pub device_id: String,
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_id: String,
    pub endpoint_id: String,
    pub endpoint: String,
    pub transport: String,
    pub is_backup_peer: bool,
    pub expires_at_ms: Option<i64>,
    pub replica_storage_class: Option<String>,
    pub replica_retention_hint: Option<String>,
    pub published_event_id: String,
    pub physical_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineItemKind {
    Message,
    EncryptedMessage,
    MissingHistoryGap,
    InvalidSignature,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineItem {
    pub kind: TimelineItemKind,
    pub event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_event_id: Option<String>,
    pub message_id: Option<String>,
    pub reply_to_message_id: Option<String>,
    pub reply_preview: Option<ReplyPreviewSnapshot>,
    pub thread_reply_count: u32,
    pub thread_latest_reply: Option<ReplyPreviewSnapshot>,
    pub thread_reply_previews: Vec<ReplyPreviewSnapshot>,
    pub channel_id: Option<String>,
    pub author_device_id: Option<String>,
    pub author_display_name: Option<String>,
    #[serde(default)]
    pub author_avatar_id: String,
    pub physical_ms: Option<i64>,
    pub body: String,
    #[serde(default)]
    pub attachment_count: usize,
    pub attachments: Vec<AttachmentSnapshot>,
    #[serde(default)]
    pub reaction_count: usize,
    pub reactions: BTreeMap<String, u32>,
    pub my_reactions: Vec<String>,
    pub encrypted: bool,
    pub deleted: bool,
    pub missing_parent_ids: Vec<String>,
    #[serde(default)]
    pub grouped_with_previous: bool,
    #[serde(default)]
    pub day_boundary: bool,
    #[serde(default)]
    pub body_decrypted: bool,
    #[serde(default)]
    pub can_edit: bool,
    #[serde(default)]
    pub can_delete: bool,
}

pub(crate) const THREAD_REPLY_PREVIEW_LIMIT: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyPreviewSnapshot {
    pub message_id: String,
    pub author_device_id: String,
    pub author_display_name: Option<String>,
    #[serde(default)]
    pub author_avatar_id: String,
    pub body: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentSnapshot {
    pub blob_hash: String,
    pub attachment_id: String,
    pub media_type: String,
    pub byte_len: u64,
    pub display_name: String,
    pub encrypted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_blob_available: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingHistorySnapshot {
    pub event_id: String,
    pub missing_parent_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvalidSignatureSnapshot {
    pub event_id: String,
    pub channel_id: Option<String>,
    pub author_device_id: String,
    pub physical_ms: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineWindowSnapshot {
    pub start_index: usize,
    pub item_count: usize,
    pub total_count: usize,
    pub has_more_before: bool,
    pub has_more_after: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSnapshotOptions {
    pub timeline_start: Option<usize>,
    pub timeline_limit: Option<usize>,
    pub timeline_channel_id: Option<ChannelId>,
}

impl WorkspaceSnapshotOptions {
    pub fn full() -> Self {
        Self {
            timeline_start: None,
            timeline_limit: None,
            timeline_channel_id: None,
        }
    }

    pub fn latest(timeline_limit: usize) -> Self {
        Self {
            timeline_start: None,
            timeline_limit: Some(timeline_limit.min(MAX_TIMELINE_WINDOW_ROWS)),
            timeline_channel_id: None,
        }
    }

    pub fn window(timeline_start: usize, timeline_limit: usize) -> Self {
        Self {
            timeline_start: Some(timeline_start),
            timeline_limit: Some(timeline_limit.min(MAX_TIMELINE_WINDOW_ROWS)),
            timeline_channel_id: None,
        }
    }

    pub fn latest_for_channel(channel_id: ChannelId, timeline_limit: usize) -> Self {
        Self {
            timeline_start: None,
            timeline_limit: Some(timeline_limit.min(MAX_TIMELINE_WINDOW_ROWS)),
            timeline_channel_id: Some(channel_id),
        }
    }

    pub fn window_for_channel(
        channel_id: ChannelId,
        timeline_start: usize,
        timeline_limit: usize,
    ) -> Self {
        Self {
            timeline_start: Some(timeline_start),
            timeline_limit: Some(timeline_limit.min(MAX_TIMELINE_WINDOW_ROWS)),
            timeline_channel_id: Some(channel_id),
        }
    }
}

pub(crate) struct SnapshotRenderOptions<'a> {
    pub(crate) reader_device_id: Option<&'a DeviceId>,
    pub(crate) body_overrides_by_event_id: &'a HashMap<String, String>,
    pub(crate) window: &'a WorkspaceSnapshotOptions,
    pub(crate) invalid_signatures: &'a [InvalidSignatureSnapshot],
}
