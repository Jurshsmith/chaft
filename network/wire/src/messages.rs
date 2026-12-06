use prost::{Enumeration, Message, Oneof};

#[derive(Clone, PartialEq, Message)]
pub struct WireEventEnvelope {
    #[prost(string, tag = "1")]
    pub event_id: String,
    #[prost(string, tag = "2")]
    pub workspace_id: String,
    #[prost(string, optional, tag = "3")]
    pub channel_id: Option<String>,
    #[prost(string, tag = "4")]
    pub author_device_id: String,
    #[prost(int64, tag = "5")]
    pub physical_ms: i64,
    #[prost(uint32, tag = "6")]
    pub logical: u32,
    #[prost(bytes, repeated, tag = "7")]
    pub parent_ids: Vec<Vec<u8>>,
    #[prost(bytes, tag = "8")]
    pub body_json: Vec<u8>,
    #[prost(bytes, tag = "9")]
    pub signature: Vec<u8>,
    #[prost(bytes, tag = "10")]
    pub author_public_key: Vec<u8>,
    #[prost(message, optional, tag = "11")]
    pub body: Option<WireEventBody>,
    #[prost(uint32, optional, tag = "12")]
    pub schema_version: Option<u32>,
    #[prost(bytes = "vec", optional, tag = "13")]
    pub raw_signable_bytes: Option<Vec<u8>>,
    #[prost(uint64, optional, tag = "14")]
    pub author_seq: Option<u64>,
    #[prost(string, optional, tag = "15")]
    pub author_prev_event_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enumeration)]
#[repr(i32)]
pub enum WireWorkspaceRole {
    Unspecified = 0,
    Owner = 1,
    Admin = 2,
    Member = 3,
    Guest = 4,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enumeration)]
#[repr(i32)]
pub enum WireWorkspaceAccessPolicy {
    Unspecified = 0,
    InviteOnly = 1,
    RequestAccess = 2,
    Discoverable = 3,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enumeration)]
#[repr(i32)]
pub enum WireWorkspaceJoinRequestResolution {
    Unspecified = 0,
    Approved = 1,
    Declined = 2,
    Revoked = 3,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enumeration)]
#[repr(i32)]
pub enum WireWorkspaceInviteResolution {
    Unspecified = 0,
    Revoked = 1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enumeration)]
#[repr(i32)]
pub enum WirePayloadEncryption {
    Unspecified = 0,
    DevelopmentPlaintext = 1,
    Aes256GcmSiv = 2,
    OpenMlsPending = 3,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceScope {}

#[derive(Clone, PartialEq, Message)]
pub struct WireContentKeyScope {
    #[prost(oneof = "wire_content_key_scope::Kind", tags = "1, 2")]
    pub kind: Option<wire_content_key_scope::Kind>,
}

pub mod wire_content_key_scope {
    use super::*;

    #[derive(Clone, PartialEq, Oneof)]
    pub enum Kind {
        #[prost(message, tag = "1")]
        Workspace(WireWorkspaceScope),
        #[prost(string, tag = "2")]
        ChannelId(String),
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct WireEncryptedBlobRef {
    #[prost(enumeration = "WirePayloadEncryption", tag = "1")]
    pub mode: i32,
    #[prost(string, tag = "2")]
    pub key_id: String,
    #[prost(bytes, tag = "3")]
    pub nonce: Vec<u8>,
    #[prost(bytes, tag = "4")]
    pub aad: Vec<u8>,
    #[prost(uint64, tag = "5")]
    pub plaintext_byte_len: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireSealedPayload {
    #[prost(enumeration = "WirePayloadEncryption", tag = "1")]
    pub mode: i32,
    #[prost(string, tag = "2")]
    pub key_id: String,
    #[prost(bytes, tag = "3")]
    pub nonce: Vec<u8>,
    #[prost(bytes, tag = "4")]
    pub aad: Vec<u8>,
    #[prost(bytes, tag = "5")]
    pub bytes: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireAttachmentRef {
    #[prost(string, tag = "1")]
    pub blob_hash: String,
    #[prost(string, tag = "2")]
    pub media_type: String,
    #[prost(uint64, tag = "3")]
    pub byte_len: u64,
    #[prost(string, tag = "4")]
    pub display_name: String,
    #[prost(message, optional, tag = "5")]
    pub encryption: Option<WireEncryptedBlobRef>,
    #[prost(string, tag = "6")]
    pub attachment_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceCreated {
    #[prost(string, tag = "1")]
    pub name: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceDetailsUpdated {
    #[prost(string, tag = "1")]
    pub name: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceDeleted {}

#[derive(Clone, PartialEq, Message)]
pub struct WireMemberInvited {
    #[prost(string, tag = "1")]
    pub invitee_device_id: String,
    #[prost(enumeration = "WireWorkspaceRole", tag = "2")]
    pub role: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMemberRoleUpdated {
    #[prost(string, tag = "1")]
    pub member_device_id: String,
    #[prost(enumeration = "WireWorkspaceRole", tag = "2")]
    pub role: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceAccessPolicyUpdated {
    #[prost(enumeration = "WireWorkspaceAccessPolicy", tag = "1")]
    pub policy: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceJoinRequestRecorded {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(string, tag = "2")]
    pub requester_device_id: String,
    #[prost(string, tag = "3")]
    pub display_name: String,
    #[prost(string, tag = "4")]
    pub note: String,
    #[prost(string, tag = "5")]
    pub source_type: String,
    #[prost(string, tag = "6")]
    pub source_invite_id: String,
    #[prost(string, tag = "7")]
    pub source_display_name: String,
    #[prost(string, tag = "8")]
    pub source_approval_policy: String,
    #[prost(string, tag = "9")]
    pub response_peer_endpoint: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceInviteRecorded {
    #[prost(string, tag = "1")]
    pub invite_id: String,
    #[prost(string, tag = "2")]
    pub invitee_device_id: String,
    #[prost(string, tag = "3")]
    pub display_name: String,
    #[prost(enumeration = "WireWorkspaceRole", tag = "4")]
    pub role: i32,
    #[prost(string, optional, tag = "5")]
    pub request_id: Option<String>,
    #[prost(string, tag = "6")]
    pub expires_at: String,
    #[prost(string, tag = "7")]
    pub approval_policy: String,
    #[prost(string, tag = "8")]
    pub sync_expectation: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceInviteResolved {
    #[prost(string, tag = "1")]
    pub invite_id: String,
    #[prost(enumeration = "WireWorkspaceInviteResolution", tag = "2")]
    pub resolution: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceInviteCapabilityCreated {
    #[prost(string, tag = "1")]
    pub invite_id: String,
    #[prost(string, tag = "2")]
    pub display_name: String,
    #[prost(enumeration = "WireWorkspaceRole", tag = "3")]
    pub role: i32,
    #[prost(string, tag = "4")]
    pub expires_at: String,
    #[prost(string, tag = "5")]
    pub capability_public_key: String,
    #[prost(string, tag = "6")]
    pub sync_expectation: String,
    #[prost(uint32, optional, tag = "7")]
    pub max_claims: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceInviteClaimed {
    #[prost(string, tag = "1")]
    pub invite_id: String,
    #[prost(string, tag = "2")]
    pub invitee_device_id: String,
    #[prost(string, tag = "3")]
    pub request_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspacePeerInviteCreated {
    #[prost(string, tag = "1")]
    pub invite_id: String,
    #[prost(string, tag = "2")]
    pub display_name: String,
    #[prost(string, tag = "3")]
    pub expires_at: String,
    #[prost(string, tag = "4")]
    pub capability_public_key: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspacePeerInviteRedeemed {
    #[prost(string, tag = "1")]
    pub invite_id: String,
    #[prost(string, tag = "2")]
    pub request_id: String,
    #[prost(string, tag = "3")]
    pub invitee_device_id: String,
    #[prost(uint64, tag = "4")]
    pub redeemed_at_ms: u64,
    #[prost(string, tag = "5")]
    pub proof_json: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireWorkspaceJoinRequestResolved {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(enumeration = "WireWorkspaceJoinRequestResolution", tag = "2")]
    pub resolution: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMemberRemoved {
    #[prost(string, tag = "1")]
    pub removed_device_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireChannelCreated {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(bool, tag = "3")]
    pub is_private: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireDirectMessageChannelCreated {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(string, repeated, tag = "3")]
    pub participant_device_ids: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireChannelDetailsUpdated {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, optional, tag = "2")]
    pub name: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub topic: Option<String>,
    #[prost(bool, optional, tag = "4")]
    pub archived: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireChannelMemberChanged {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, tag = "2")]
    pub member_device_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireDeviceProfileUpdated {
    #[prost(string, tag = "1")]
    pub display_name: String,
    #[prost(string, tag = "2")]
    pub avatar_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WirePersonDeviceLinked {
    #[prost(string, tag = "1")]
    pub person_id: String,
    #[prost(string, tag = "2")]
    pub device_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WirePersonProfileUpdated {
    #[prost(string, tag = "1")]
    pub person_id: String,
    #[prost(string, tag = "2")]
    pub display_name: String,
    #[prost(string, tag = "3")]
    pub avatar_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireDeviceKeyPackagePublished {
    #[prost(string, tag = "1")]
    pub key_package_id: String,
    #[prost(string, tag = "2")]
    pub protocol: String,
    #[prost(bytes, tag = "3")]
    pub key_package: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WirePeerEndpointPublished {
    #[prost(string, tag = "1")]
    pub endpoint_id: String,
    #[prost(string, tag = "2")]
    pub endpoint: String,
    #[prost(string, tag = "3")]
    pub transport: String,
    #[prost(bool, tag = "4")]
    pub is_backup_peer: bool,
    #[prost(int64, optional, tag = "5")]
    pub expires_at_ms: Option<i64>,
    #[prost(string, optional, tag = "6")]
    pub replica_storage_class: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub replica_retention_hint: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireOpenMlsWorkspaceGroupMemberAdded {
    #[prost(string, tag = "1")]
    pub invitee_device_id: String,
    #[prost(string, tag = "2")]
    pub invitee_key_package_id: String,
    #[prost(string, tag = "3")]
    pub invitee_key_package_ref: String,
    #[prost(string, tag = "4")]
    pub protocol: String,
    #[prost(string, tag = "5")]
    pub ciphersuite: String,
    #[prost(string, tag = "6")]
    pub group_id: String,
    #[prost(uint64, tag = "7")]
    pub epoch: u64,
    #[prost(bytes, tag = "8")]
    pub commit: Vec<u8>,
    #[prost(bytes, tag = "9")]
    pub welcome: Vec<u8>,
    #[prost(bytes, tag = "10")]
    pub ratchet_tree: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireOpenMlsWorkspaceGroupMemberRemoved {
    #[prost(string, tag = "1")]
    pub removed_device_id: String,
    #[prost(string, tag = "2")]
    pub protocol: String,
    #[prost(string, tag = "3")]
    pub ciphersuite: String,
    #[prost(string, tag = "4")]
    pub group_id: String,
    #[prost(uint64, tag = "5")]
    pub epoch: u64,
    #[prost(bytes, tag = "6")]
    pub commit: Vec<u8>,
    #[prost(bytes, tag = "7")]
    pub ratchet_tree: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireOpenMlsChannelGroupMemberAdded {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, tag = "2")]
    pub invitee_device_id: String,
    #[prost(string, tag = "3")]
    pub invitee_key_package_id: String,
    #[prost(string, tag = "4")]
    pub invitee_key_package_ref: String,
    #[prost(string, tag = "5")]
    pub protocol: String,
    #[prost(string, tag = "6")]
    pub ciphersuite: String,
    #[prost(string, tag = "7")]
    pub group_id: String,
    #[prost(uint64, tag = "8")]
    pub epoch: u64,
    #[prost(bytes, tag = "9")]
    pub commit: Vec<u8>,
    #[prost(bytes, tag = "10")]
    pub welcome: Vec<u8>,
    #[prost(bytes, tag = "11")]
    pub ratchet_tree: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireOpenMlsChannelGroupMemberRemoved {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, tag = "2")]
    pub removed_device_id: String,
    #[prost(string, tag = "3")]
    pub protocol: String,
    #[prost(string, tag = "4")]
    pub ciphersuite: String,
    #[prost(string, tag = "5")]
    pub group_id: String,
    #[prost(uint64, tag = "6")]
    pub epoch: u64,
    #[prost(bytes, tag = "7")]
    pub commit: Vec<u8>,
    #[prost(bytes, tag = "8")]
    pub ratchet_tree: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireOpenMlsWorkspaceGroupSelfUpdated {
    #[prost(string, tag = "1")]
    pub protocol: String,
    #[prost(string, tag = "2")]
    pub ciphersuite: String,
    #[prost(string, tag = "3")]
    pub group_id: String,
    #[prost(uint64, tag = "4")]
    pub epoch: u64,
    #[prost(bytes, tag = "5")]
    pub commit: Vec<u8>,
    #[prost(bytes, tag = "6")]
    pub ratchet_tree: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireOpenMlsChannelGroupSelfUpdated {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, tag = "2")]
    pub protocol: String,
    #[prost(string, tag = "3")]
    pub ciphersuite: String,
    #[prost(string, tag = "4")]
    pub group_id: String,
    #[prost(uint64, tag = "5")]
    pub epoch: u64,
    #[prost(bytes, tag = "6")]
    pub commit: Vec<u8>,
    #[prost(bytes, tag = "7")]
    pub ratchet_tree: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireContentKeyEpochPublished {
    #[prost(message, optional, tag = "1")]
    pub scope: Option<WireContentKeyScope>,
    #[prost(uint64, tag = "2")]
    pub epoch: u64,
    #[prost(string, tag = "3")]
    pub key_id: String,
    #[prost(string, optional, tag = "4")]
    pub previous_key_id: Option<String>,
    #[prost(string, tag = "5")]
    pub algorithm: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMessageCreated {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(string, tag = "2")]
    pub markdown: String,
    #[prost(message, repeated, tag = "3")]
    pub attachments: Vec<WireAttachmentRef>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMessageReplyCreated {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(string, tag = "2")]
    pub reply_to_message_id: String,
    #[prost(string, tag = "3")]
    pub markdown: String,
    #[prost(message, repeated, tag = "4")]
    pub attachments: Vec<WireAttachmentRef>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMessageCreatedEncrypted {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(message, optional, tag = "2")]
    pub sealed_markdown: Option<WireSealedPayload>,
    #[prost(message, repeated, tag = "3")]
    pub attachments: Vec<WireAttachmentRef>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMessageReplyCreatedEncrypted {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(string, tag = "2")]
    pub reply_to_message_id: String,
    #[prost(message, optional, tag = "3")]
    pub sealed_markdown: Option<WireSealedPayload>,
    #[prost(message, repeated, tag = "4")]
    pub attachments: Vec<WireAttachmentRef>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMessageEdited {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(string, tag = "2")]
    pub markdown: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMessageEditedEncrypted {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(message, optional, tag = "2")]
    pub sealed_markdown: Option<WireSealedPayload>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireMessageDeleted {
    #[prost(string, tag = "1")]
    pub message_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireReactionAdded {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(string, tag = "2")]
    pub reaction: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireReactionRemoved {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(string, tag = "2")]
    pub reaction: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireReadMarkerUpdated {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(string, tag = "2")]
    pub event_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTransferRootOwnershipAction {
    #[prost(string, tag = "1")]
    pub new_owner_device_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireEmergencyGuardianRecoveryAction {
    #[prost(string, tag = "1")]
    pub target_device_id: String,
    #[prost(bytes, tag = "2")]
    pub recovery_public_key: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireThresholdGovernanceAction {
    #[prost(oneof = "wire_threshold_governance_action::Kind", tags = "1, 2")]
    pub kind: Option<wire_threshold_governance_action::Kind>,
}

pub mod wire_threshold_governance_action {
    use super::*;

    #[derive(Clone, PartialEq, Oneof)]
    pub enum Kind {
        #[prost(message, tag = "1")]
        TransferRootOwnership(WireTransferRootOwnershipAction),
        #[prost(message, tag = "2")]
        EmergencyGuardianRecovery(WireEmergencyGuardianRecoveryAction),
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct WireThresholdGovernancePolicyConfigured {
    #[prost(string, tag = "1")]
    pub policy_id: String,
    #[prost(uint32, tag = "2")]
    pub threshold: u32,
    #[prost(string, repeated, tag = "3")]
    pub guardian_device_ids: Vec<String>,
    #[prost(bytes, tag = "4")]
    pub group_verifying_key: Vec<u8>,
    #[prost(bytes, repeated, tag = "5")]
    pub guardian_public_shares: Vec<Vec<u8>>,
    #[prost(uint64, tag = "6")]
    pub governance_epoch: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireThresholdGovernanceProposalCreated {
    #[prost(string, tag = "1")]
    pub proposal_id: String,
    #[prost(message, optional, tag = "2")]
    pub action: Option<WireThresholdGovernanceAction>,
    #[prost(uint64, tag = "3")]
    pub governance_epoch: u64,
    #[prost(int64, tag = "4")]
    pub expires_at_ms: i64,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireThresholdGovernanceShareSubmitted {
    #[prost(string, tag = "1")]
    pub proposal_id: String,
    #[prost(string, tag = "2")]
    pub guardian_device_id: String,
    #[prost(bytes, tag = "3")]
    pub commitment_and_share: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub governance_epoch: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireThresholdGovernanceFinalized {
    #[prost(string, tag = "1")]
    pub proposal_id: String,
    #[prost(message, optional, tag = "2")]
    pub action: Option<WireThresholdGovernanceAction>,
    #[prost(bytes, tag = "3")]
    pub aggregate_signature: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub governance_epoch: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireEventBody {
    #[prost(
        oneof = "wire_event_body::Kind",
        tags = "1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 45, 46, 47"
    )]
    pub kind: Option<wire_event_body::Kind>,
}

pub mod wire_event_body {
    use super::*;

    #[allow(clippy::large_enum_variant)]
    #[derive(Clone, PartialEq, Oneof)]
    pub enum Kind {
        #[prost(message, tag = "1")]
        WorkspaceCreated(WireWorkspaceCreated),
        #[prost(message, tag = "2")]
        MemberInvited(WireMemberInvited),
        #[prost(message, tag = "3")]
        MemberRemoved(WireMemberRemoved),
        #[prost(message, tag = "4")]
        ChannelCreated(WireChannelCreated),
        #[prost(message, tag = "5")]
        ChannelMemberAdded(WireChannelMemberChanged),
        #[prost(message, tag = "6")]
        ChannelMemberRemoved(WireChannelMemberChanged),
        #[prost(message, tag = "7")]
        DeviceProfileUpdated(WireDeviceProfileUpdated),
        #[prost(message, tag = "8")]
        DeviceKeyPackagePublished(WireDeviceKeyPackagePublished),
        #[prost(message, tag = "9")]
        OpenMlsWorkspaceGroupMemberAdded(WireOpenMlsWorkspaceGroupMemberAdded),
        #[prost(message, tag = "10")]
        OpenMlsWorkspaceGroupMemberRemoved(WireOpenMlsWorkspaceGroupMemberRemoved),
        #[prost(message, tag = "11")]
        OpenMlsChannelGroupMemberAdded(WireOpenMlsChannelGroupMemberAdded),
        #[prost(message, tag = "12")]
        OpenMlsChannelGroupMemberRemoved(WireOpenMlsChannelGroupMemberRemoved),
        #[prost(message, tag = "13")]
        OpenMlsWorkspaceGroupSelfUpdated(WireOpenMlsWorkspaceGroupSelfUpdated),
        #[prost(message, tag = "14")]
        OpenMlsChannelGroupSelfUpdated(WireOpenMlsChannelGroupSelfUpdated),
        #[prost(message, tag = "15")]
        ContentKeyEpochPublished(WireContentKeyEpochPublished),
        #[prost(message, tag = "16")]
        MessageCreated(WireMessageCreated),
        #[prost(message, tag = "17")]
        MessageCreatedEncrypted(WireMessageCreatedEncrypted),
        #[prost(message, tag = "18")]
        MessageEdited(WireMessageEdited),
        #[prost(message, tag = "19")]
        MessageEditedEncrypted(WireMessageEditedEncrypted),
        #[prost(message, tag = "20")]
        MessageDeleted(WireMessageDeleted),
        #[prost(message, tag = "21")]
        ReactionAdded(WireReactionAdded),
        #[prost(message, tag = "22")]
        ReadMarkerUpdated(WireReadMarkerUpdated),
        #[prost(message, tag = "23")]
        MessageReplyCreated(WireMessageReplyCreated),
        #[prost(message, tag = "24")]
        MessageReplyCreatedEncrypted(WireMessageReplyCreatedEncrypted),
        #[prost(message, tag = "25")]
        ReactionRemoved(WireReactionRemoved),
        #[prost(message, tag = "26")]
        PeerEndpointPublished(WirePeerEndpointPublished),
        #[prost(message, tag = "27")]
        DirectMessageChannelCreated(WireDirectMessageChannelCreated),
        #[prost(message, tag = "28")]
        ChannelDetailsUpdated(WireChannelDetailsUpdated),
        #[prost(message, tag = "29")]
        MemberRoleUpdated(WireMemberRoleUpdated),
        #[prost(message, tag = "30")]
        WorkspaceJoinRequestRecorded(WireWorkspaceJoinRequestRecorded),
        #[prost(message, tag = "31")]
        WorkspaceJoinRequestResolved(WireWorkspaceJoinRequestResolved),
        #[prost(message, tag = "32")]
        WorkspaceInviteRecorded(WireWorkspaceInviteRecorded),
        #[prost(message, tag = "33")]
        WorkspaceInviteResolved(WireWorkspaceInviteResolved),
        #[prost(message, tag = "34")]
        WorkspaceAccessPolicyUpdated(WireWorkspaceAccessPolicyUpdated),
        #[prost(message, tag = "35")]
        PersonDeviceLinked(WirePersonDeviceLinked),
        #[prost(message, tag = "36")]
        PersonProfileUpdated(WirePersonProfileUpdated),
        #[prost(message, tag = "37")]
        WorkspaceInviteCapabilityCreated(WireWorkspaceInviteCapabilityCreated),
        #[prost(message, tag = "38")]
        WorkspaceInviteClaimed(WireWorkspaceInviteClaimed),
        #[prost(message, tag = "39")]
        ThresholdGovernancePolicyConfigured(WireThresholdGovernancePolicyConfigured),
        #[prost(message, tag = "40")]
        ThresholdGovernanceProposalCreated(WireThresholdGovernanceProposalCreated),
        #[prost(message, tag = "41")]
        ThresholdGovernanceShareSubmitted(WireThresholdGovernanceShareSubmitted),
        #[prost(message, tag = "42")]
        ThresholdGovernanceFinalized(WireThresholdGovernanceFinalized),
        #[prost(message, tag = "43")]
        WorkspaceDetailsUpdated(WireWorkspaceDetailsUpdated),
        #[prost(message, tag = "45")]
        WorkspacePeerInviteCreated(WireWorkspacePeerInviteCreated),
        #[prost(message, tag = "46")]
        WorkspacePeerInviteRedeemed(WireWorkspacePeerInviteRedeemed),
        #[prost(message, tag = "47")]
        WorkspaceDeleted(WireWorkspaceDeleted),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Enumeration)]
#[repr(i32)]
pub enum WireSyncRequestKind {
    Unspecified = 0,
    Inventory = 1,
    FetchEvents = 2,
    PublishEvents = 3,
    PutBlobs = 4,
    FetchBlobs = 5,
    FetchBlobAvailability = 6,
    SubmitJoinRequest = 7,
    SubmitJoinResponse = 8,
    FetchJoinRequests = 9,
    FetchJoinResponses = 10,
    RbsrReconcile = 11,
    PeerHello = 12,
}

#[derive(Clone, PartialEq, Message)]
pub struct WirePeerCapabilities {
    #[prost(uint32, tag = "1")]
    pub protocol_version: u32,
    #[prost(uint32, tag = "2")]
    pub min_supported_protocol_version: u32,
    #[prost(string, tag = "3")]
    pub app_version: String,
    #[prost(uint32, tag = "4")]
    pub max_event_schema_version: u32,
    #[prost(uint32, tag = "5")]
    pub storage_format_version: u32,
    #[prost(string, repeated, tag = "6")]
    pub capabilities: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireBlobEnvelope {
    #[prost(string, tag = "1")]
    pub hash: String,
    #[prost(bytes, tag = "2")]
    pub bytes: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireBlobDescriptor {
    #[prost(string, tag = "1")]
    pub hash: String,
    #[prost(uint64, tag = "2")]
    pub byte_len: u64,
    #[prost(uint64, tag = "3")]
    pub chunk_size: u64,
    #[prost(string, repeated, tag = "4")]
    pub chunk_hashes: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireBlobAvailability {
    #[prost(string, tag = "1")]
    pub hash: String,
    #[prost(bool, tag = "2")]
    pub has_whole_blob: bool,
    #[prost(message, optional, tag = "3")]
    pub descriptor: Option<WireBlobDescriptor>,
    #[prost(string, repeated, tag = "4")]
    pub available_chunk_hashes: Vec<String>,
    #[prost(string, repeated, tag = "5")]
    pub missing_chunk_hashes: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireRbsrBound {
    #[prost(int64, tag = "1")]
    pub physical_ms: i64,
    #[prost(string, tag = "2")]
    pub event_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireRbsrRange {
    #[prost(message, optional, tag = "1")]
    pub lower_bound: Option<WireRbsrBound>,
    #[prost(message, optional, tag = "2")]
    pub upper_bound: Option<WireRbsrBound>,
    #[prost(bytes, tag = "3")]
    pub fingerprint: Vec<u8>,
    #[prost(uint64, tag = "4")]
    pub count: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireRbsrRangeResult {
    #[prost(message, optional, tag = "1")]
    pub lower_bound: Option<WireRbsrBound>,
    #[prost(message, optional, tag = "2")]
    pub upper_bound: Option<WireRbsrBound>,
    #[prost(bool, tag = "3")]
    pub matched: bool,
    #[prost(bytes, tag = "4")]
    pub fingerprint: Vec<u8>,
    #[prost(uint64, tag = "5")]
    pub count: u64,
    #[prost(message, repeated, tag = "6")]
    pub subranges: Vec<WireRbsrRange>,
    #[prost(string, repeated, tag = "7")]
    pub event_ids: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireSyncRequest {
    #[prost(enumeration = "WireSyncRequestKind", tag = "1")]
    pub kind: i32,
    #[prost(string, repeated, tag = "2")]
    pub event_ids: Vec<String>,
    #[prost(bytes, repeated, tag = "3")]
    pub events: Vec<Vec<u8>>,
    #[prost(bytes, repeated, tag = "4")]
    pub authorization_events: Vec<Vec<u8>>,
    #[prost(string, repeated, tag = "5")]
    pub blob_hashes: Vec<String>,
    #[prost(message, repeated, tag = "6")]
    pub blobs: Vec<WireBlobEnvelope>,
    #[prost(message, repeated, tag = "7")]
    pub blob_descriptors: Vec<WireBlobDescriptor>,
    #[prost(string, optional, tag = "8")]
    pub workspace_id: Option<String>,
    #[prost(bytes, repeated, tag = "9")]
    pub authorization_snapshots: Vec<Vec<u8>>,
    #[prost(message, repeated, tag = "10")]
    pub event_envelopes: Vec<WireEventEnvelope>,
    #[prost(message, repeated, tag = "11")]
    pub authorization_event_envelopes: Vec<WireEventEnvelope>,
    #[prost(message, repeated, tag = "12")]
    pub authorization_snapshot_envelopes: Vec<WireSignedTrustSnapshot>,
    #[prost(uint64, optional, tag = "13")]
    pub inventory_start_index: Option<u64>,
    #[prost(uint64, optional, tag = "14")]
    pub inventory_limit: Option<u64>,
    #[prost(uint64, optional, tag = "15")]
    pub inventory_after_rowid: Option<u64>,
    #[prost(message, repeated, tag = "16")]
    pub rbsr_ranges: Vec<WireRbsrRange>,
    #[prost(message, optional, tag = "17")]
    pub peer_capabilities: Option<WirePeerCapabilities>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotRole {
    #[prost(string, tag = "1")]
    pub device_id: String,
    #[prost(enumeration = "WireWorkspaceRole", tag = "2")]
    pub role: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotChannel {
    #[prost(string, tag = "1")]
    pub channel_id: String,
    #[prost(bool, tag = "2")]
    pub is_private: bool,
    #[prost(string, tag = "3")]
    pub creator_device_id: String,
    #[prost(string, repeated, tag = "4")]
    pub member_device_ids: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotMessage {
    #[prost(string, tag = "1")]
    pub message_id: String,
    #[prost(string, tag = "2")]
    pub channel_id: String,
    #[prost(string, optional, tag = "3")]
    pub author_device_id: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotEventChannel {
    #[prost(string, tag = "1")]
    pub event_id: String,
    #[prost(string, tag = "2")]
    pub channel_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotPersonDeviceLink {
    #[prost(string, tag = "1")]
    pub person_id: String,
    #[prost(string, tag = "2")]
    pub device_id: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotInvite {
    #[prost(string, tag = "1")]
    pub invite_id: String,
    #[prost(uint32, tag = "2")]
    pub max_claims: u32,
    #[prost(uint32, tag = "3")]
    pub claim_count: u32,
    #[prost(bool, tag = "4")]
    pub revoked: bool,
    #[prost(string, optional, tag = "5")]
    pub invitee_device_id: Option<String>,
    #[prost(string, repeated, tag = "6")]
    pub claimed_device_ids: Vec<String>,
    #[prost(string, repeated, tag = "7")]
    pub claimed_request_ids: Vec<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotJoinRequest {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(string, tag = "2")]
    pub requester_device_id: String,
    #[prost(
        enumeration = "WireWorkspaceJoinRequestResolution",
        optional,
        tag = "3"
    )]
    pub resolved: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotThresholdPolicy {
    #[prost(string, tag = "1")]
    pub policy_id: String,
    #[prost(uint32, tag = "2")]
    pub threshold: u32,
    #[prost(string, repeated, tag = "3")]
    pub guardian_device_ids: Vec<String>,
    #[prost(bytes, tag = "4")]
    pub group_verifying_key: Vec<u8>,
    #[prost(bytes, repeated, tag = "5")]
    pub guardian_public_shares: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotThresholdShare {
    #[prost(string, tag = "1")]
    pub guardian_device_id: String,
    #[prost(bytes, tag = "2")]
    pub commitment_and_share: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotThresholdProposal {
    #[prost(string, tag = "1")]
    pub proposal_id: String,
    #[prost(message, optional, tag = "2")]
    pub action: Option<WireThresholdGovernanceAction>,
    #[prost(uint64, tag = "3")]
    pub governance_epoch: u64,
    #[prost(int64, tag = "4")]
    pub expires_at_ms: i64,
    #[prost(message, repeated, tag = "5")]
    pub submitted_shares: Vec<WireTrustSnapshotThresholdShare>,
    #[prost(bool, tag = "6")]
    pub finalized: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshotThresholdRecovery {
    #[prost(string, tag = "1")]
    pub target_device_id: String,
    #[prost(bytes, tag = "2")]
    pub recovery_public_key: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireTrustSnapshot {
    #[prost(uint32, tag = "1")]
    pub schema_version: u32,
    #[prost(string, tag = "2")]
    pub workspace_id: String,
    #[prost(string, tag = "3")]
    pub root_event_id: String,
    #[prost(string, tag = "4")]
    pub root_author_device_id: String,
    #[prost(message, repeated, tag = "5")]
    pub roles: Vec<WireTrustSnapshotRole>,
    #[prost(message, repeated, tag = "6")]
    pub channels: Vec<WireTrustSnapshotChannel>,
    #[prost(message, repeated, tag = "7")]
    pub messages: Vec<WireTrustSnapshotMessage>,
    #[prost(message, repeated, tag = "8")]
    pub event_channels: Vec<WireTrustSnapshotEventChannel>,
    #[prost(message, repeated, tag = "9")]
    pub person_device_links: Vec<WireTrustSnapshotPersonDeviceLink>,
    #[prost(message, repeated, tag = "10")]
    pub invites: Vec<WireTrustSnapshotInvite>,
    #[prost(message, repeated, tag = "11")]
    pub join_requests: Vec<WireTrustSnapshotJoinRequest>,
    #[prost(string, repeated, tag = "12")]
    pub removed_device_ids: Vec<String>,
    #[prost(string, optional, tag = "13")]
    pub effective_root_owner_device_id: Option<String>,
    #[prost(uint64, optional, tag = "14")]
    pub snapshot_sequence: Option<u64>,
    #[prost(uint64, optional, tag = "15")]
    pub threshold_governance_epoch: Option<u64>,
    #[prost(message, optional, tag = "16")]
    pub threshold_governance_policy: Option<WireTrustSnapshotThresholdPolicy>,
    #[prost(message, repeated, tag = "17")]
    pub threshold_governance_proposals: Vec<WireTrustSnapshotThresholdProposal>,
    #[prost(message, repeated, tag = "18")]
    pub threshold_recovery_authorizations: Vec<WireTrustSnapshotThresholdRecovery>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireSignedTrustSnapshot {
    #[prost(message, optional, tag = "1")]
    pub snapshot: Option<WireTrustSnapshot>,
    #[prost(message, optional, tag = "2")]
    pub root_event: Option<WireEventEnvelope>,
    #[prost(bytes, tag = "3")]
    pub author_public_key: Vec<u8>,
    #[prost(bytes, tag = "4")]
    pub signature: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct WireSyncResponse {
    #[prost(string, repeated, tag = "1")]
    pub event_ids: Vec<String>,
    #[prost(bytes, repeated, tag = "2")]
    pub events: Vec<Vec<u8>>,
    #[prost(string, optional, tag = "3")]
    pub error: Option<String>,
    #[prost(message, repeated, tag = "4")]
    pub blobs: Vec<WireBlobEnvelope>,
    #[prost(message, repeated, tag = "5")]
    pub blob_descriptors: Vec<WireBlobDescriptor>,
    #[prost(message, repeated, tag = "6")]
    pub blob_availability: Vec<WireBlobAvailability>,
    #[prost(message, repeated, tag = "7")]
    pub event_envelopes: Vec<WireEventEnvelope>,
    #[prost(uint64, optional, tag = "8")]
    pub inventory_total_count: Option<u64>,
    #[prost(uint64, optional, tag = "9")]
    pub inventory_next_cursor: Option<u64>,
    #[prost(message, repeated, tag = "10")]
    pub rbsr_results: Vec<WireRbsrRangeResult>,
    #[prost(message, optional, tag = "11")]
    pub peer_capabilities: Option<WirePeerCapabilities>,
}
