use std::{
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::endpoints::ReplicaStorageClass;
use crate::ids::{
    CHANNEL_ID_MAX_BYTES, ChannelId, DEVICE_ID_MAX_BYTES, DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
    DeviceId, DeviceKeyPackageId, EVENT_ID_MAX_BYTES, EventId, MESSAGE_ID_MAX_BYTES, MessageId,
    PERSON_ID_MAX_BYTES, PersonId, StrictIdValidationError,
    THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES, THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
    WORKSPACE_ID_MAX_BYTES, WORKSPACE_INVITE_ID_MAX_BYTES, WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
    WorkspaceId, validate_strict_id_str,
};

pub const SIGNABLE_EVENT_SCHEMA_VERSION_V2: u32 = 2;
pub const MAX_SUPPORTED_SIGNABLE_EVENT_SCHEMA_VERSION: u32 = SIGNABLE_EVENT_SCHEMA_VERSION_V2;
pub const EVENT_V2_SIGNING_DOMAIN: &[u8] = b"chaft:v2:event\0";
pub const EVENT_V2_ID_DOMAIN: &[u8] = b"chaft:v2:event_id\0";

static HLC_STATE: Mutex<(i64, u32)> = Mutex::new((0, 0));

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum ContentKeyScope {
    Workspace,
    Channel { channel_id: ChannelId },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HybridTimestamp {
    pub physical_ms: i64,
    pub logical: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRef {
    pub blob_hash: String,
    pub media_type: String,
    pub byte_len: u64,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub attachment_id: String,
    pub encryption: Option<EncryptedBlobRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedBlobRef {
    pub mode: PayloadEncryption,
    pub key_id: String,
    pub nonce: Vec<u8>,
    pub aad: Vec<u8>,
    pub plaintext_byte_len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadEncryption {
    DevelopmentPlaintext,
    Aes256GcmSiv,
    OpenMlsPending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPayload {
    pub mode: PayloadEncryption,
    pub key_id: String,
    pub nonce: Vec<u8>,
    pub aad: Vec<u8>,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ThresholdGovernanceAction {
    TransferRootOwnership {
        new_owner_device_id: DeviceId,
    },
    EmergencyGuardianRecovery {
        target_device_id: DeviceId,
        recovery_public_key: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventBody {
    WorkspaceCreated {
        name: String,
    },
    WorkspaceDetailsUpdated {
        name: String,
    },
    WorkspaceDeleted {},
    MemberInvited {
        invitee_device_id: DeviceId,
        role: WorkspaceRole,
    },
    MemberRoleUpdated {
        member_device_id: DeviceId,
        role: WorkspaceRole,
    },
    WorkspaceAccessPolicyUpdated {
        policy: WorkspaceAccessPolicy,
    },
    WorkspaceInviteRecorded {
        invite_id: String,
        invitee_device_id: DeviceId,
        display_name: String,
        role: WorkspaceRole,
        request_id: Option<String>,
        expires_at: String,
        approval_policy: String,
        sync_expectation: String,
    },
    WorkspaceInviteCapabilityCreated {
        invite_id: String,
        /// Inviter-defined label for organizing the invite. The legacy wire field is named
        /// `display_name`; it is not the claimant's member display name.
        display_name: String,
        role: WorkspaceRole,
        expires_at: String,
        capability_public_key: String,
        sync_expectation: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_claims: Option<u32>,
    },
    WorkspaceInviteClaimed {
        invite_id: String,
        invitee_device_id: DeviceId,
        request_id: String,
    },
    WorkspacePeerInviteCreated {
        invite_id: String,
        display_name: String,
        expires_at: String,
        capability_public_key: String,
    },
    WorkspacePeerInviteRedeemed {
        invite_id: String,
        request_id: String,
        invitee_device_id: DeviceId,
        redeemed_at_ms: u64,
        proof_json: String,
    },
    WorkspaceInviteResolved {
        invite_id: String,
        resolution: WorkspaceInviteResolution,
    },
    WorkspaceJoinRequestRecorded {
        request_id: String,
        requester_device_id: DeviceId,
        display_name: String,
        note: String,
        #[serde(default)]
        source_type: String,
        #[serde(default)]
        source_invite_id: String,
        #[serde(default)]
        source_display_name: String,
        #[serde(default)]
        source_approval_policy: String,
        #[serde(default)]
        response_peer_endpoint: String,
    },
    WorkspaceJoinRequestResolved {
        request_id: String,
        resolution: WorkspaceJoinRequestResolution,
    },
    MemberRemoved {
        removed_device_id: DeviceId,
    },
    ChannelCreated {
        channel_id: ChannelId,
        name: String,
        is_private: bool,
    },
    DirectMessageChannelCreated {
        channel_id: ChannelId,
        name: String,
        participant_device_ids: Vec<DeviceId>,
    },
    ChannelDetailsUpdated {
        channel_id: ChannelId,
        name: Option<String>,
        topic: Option<String>,
        archived: Option<bool>,
    },
    ChannelMemberAdded {
        channel_id: ChannelId,
        member_device_id: DeviceId,
    },
    ChannelMemberRemoved {
        channel_id: ChannelId,
        member_device_id: DeviceId,
    },
    DeviceProfileUpdated {
        display_name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        avatar_id: String,
    },
    PersonDeviceLinked {
        person_id: PersonId,
        device_id: DeviceId,
    },
    PersonProfileUpdated {
        person_id: PersonId,
        display_name: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        avatar_id: String,
    },
    DeviceKeyPackagePublished {
        key_package_id: DeviceKeyPackageId,
        protocol: String,
        key_package: Vec<u8>,
    },
    PeerEndpointPublished {
        endpoint_id: String,
        endpoint: String,
        transport: String,
        is_backup_peer: bool,
        expires_at_ms: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        replica_storage_class: Option<ReplicaStorageClass>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        replica_retention_hint: Option<String>,
    },
    OpenMlsWorkspaceGroupMemberAdded {
        invitee_device_id: DeviceId,
        invitee_key_package_id: DeviceKeyPackageId,
        invitee_key_package_ref: String,
        protocol: String,
        ciphersuite: String,
        group_id: String,
        epoch: u64,
        commit: Vec<u8>,
        welcome: Vec<u8>,
        ratchet_tree: Vec<u8>,
    },
    OpenMlsWorkspaceGroupMemberRemoved {
        removed_device_id: DeviceId,
        protocol: String,
        ciphersuite: String,
        group_id: String,
        epoch: u64,
        commit: Vec<u8>,
        ratchet_tree: Vec<u8>,
    },
    OpenMlsChannelGroupMemberAdded {
        channel_id: ChannelId,
        invitee_device_id: DeviceId,
        invitee_key_package_id: DeviceKeyPackageId,
        invitee_key_package_ref: String,
        protocol: String,
        ciphersuite: String,
        group_id: String,
        epoch: u64,
        commit: Vec<u8>,
        welcome: Vec<u8>,
        ratchet_tree: Vec<u8>,
    },
    OpenMlsChannelGroupMemberRemoved {
        channel_id: ChannelId,
        removed_device_id: DeviceId,
        protocol: String,
        ciphersuite: String,
        group_id: String,
        epoch: u64,
        commit: Vec<u8>,
        ratchet_tree: Vec<u8>,
    },
    OpenMlsWorkspaceGroupSelfUpdated {
        protocol: String,
        ciphersuite: String,
        group_id: String,
        epoch: u64,
        commit: Vec<u8>,
        ratchet_tree: Vec<u8>,
    },
    OpenMlsChannelGroupSelfUpdated {
        channel_id: ChannelId,
        protocol: String,
        ciphersuite: String,
        group_id: String,
        epoch: u64,
        commit: Vec<u8>,
        ratchet_tree: Vec<u8>,
    },
    ContentKeyEpochPublished {
        scope: ContentKeyScope,
        epoch: u64,
        key_id: String,
        previous_key_id: Option<String>,
        algorithm: String,
    },
    MessageCreated {
        message_id: MessageId,
        markdown: String,
        attachments: Vec<AttachmentRef>,
    },
    MessageReplyCreated {
        message_id: MessageId,
        reply_to_message_id: MessageId,
        markdown: String,
        attachments: Vec<AttachmentRef>,
    },
    MessageCreatedEncrypted {
        message_id: MessageId,
        sealed_markdown: SealedPayload,
        attachments: Vec<AttachmentRef>,
    },
    MessageReplyCreatedEncrypted {
        message_id: MessageId,
        reply_to_message_id: MessageId,
        sealed_markdown: SealedPayload,
        attachments: Vec<AttachmentRef>,
    },
    MessageEdited {
        message_id: MessageId,
        markdown: String,
    },
    MessageEditedEncrypted {
        message_id: MessageId,
        sealed_markdown: SealedPayload,
    },
    MessageDeleted {
        message_id: MessageId,
    },
    ReactionAdded {
        message_id: MessageId,
        reaction: String,
    },
    ReactionRemoved {
        message_id: MessageId,
        reaction: String,
    },
    ReadMarkerUpdated {
        channel_id: ChannelId,
        event_id: EventId,
    },
    ThresholdGovernancePolicyConfigured {
        policy_id: String,
        threshold: u32,
        guardian_device_ids: Vec<DeviceId>,
        group_verifying_key: Vec<u8>,
        guardian_public_shares: Vec<Vec<u8>>,
        governance_epoch: u64,
    },
    ThresholdGovernanceProposalCreated {
        proposal_id: String,
        action: ThresholdGovernanceAction,
        governance_epoch: u64,
        expires_at_ms: i64,
    },
    ThresholdGovernanceShareSubmitted {
        proposal_id: String,
        guardian_device_id: DeviceId,
        commitment_and_share: Vec<u8>,
        governance_epoch: u64,
    },
    ThresholdGovernanceFinalized {
        proposal_id: String,
        action: ThresholdGovernanceAction,
        aggregate_signature: Vec<u8>,
        governance_epoch: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceRole {
    Owner,
    Admin,
    Member,
    Guest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceAccessPolicy {
    InviteOnly,
    RequestAccess,
    Discoverable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceInviteResolution {
    Revoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceJoinRequestResolution {
    Approved,
    Declined,
    Revoked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignableEvent {
    pub schema_version: u32,
    pub workspace_id: WorkspaceId,
    pub channel_id: Option<ChannelId>,
    pub author_device_id: DeviceId,
    pub timestamp: HybridTimestamp,
    pub parents: Vec<EventId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_prev_event_id: Option<EventId>,
    pub body: EventBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedEvent {
    pub event_id: EventId,
    pub event: SignableEvent,
    pub author_public_key: Vec<u8>,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotRole {
    pub device_id: DeviceId,
    pub role: WorkspaceRole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotChannel {
    pub channel_id: ChannelId,
    pub is_private: bool,
    pub creator_device_id: DeviceId,
    pub member_device_ids: Vec<DeviceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotMessage {
    pub message_id: MessageId,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_device_id: Option<DeviceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotEventChannel {
    pub event_id: EventId,
    pub channel_id: ChannelId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotPersonDeviceLink {
    pub person_id: PersonId,
    pub device_id: DeviceId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotInvite {
    pub invite_id: String,
    pub max_claims: u32,
    pub claim_count: u32,
    pub revoked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invitee_device_id: Option<DeviceId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claimed_device_ids: Vec<DeviceId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claimed_request_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotJoinRequest {
    pub request_id: String,
    pub requester_device_id: DeviceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<WorkspaceJoinRequestResolution>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotThresholdPolicy {
    pub policy_id: String,
    pub threshold: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guardian_device_ids: Vec<DeviceId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group_verifying_key: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guardian_public_shares: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotThresholdShare {
    pub guardian_device_id: DeviceId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commitment_and_share: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotThresholdProposal {
    pub proposal_id: String,
    pub action: ThresholdGovernanceAction,
    pub governance_epoch: u64,
    pub expires_at_ms: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub submitted_shares: Vec<TrustSnapshotThresholdShare>,
    #[serde(default)]
    pub finalized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshotThresholdRecovery {
    pub target_device_id: DeviceId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recovery_public_key: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSnapshot {
    pub schema_version: u32,
    pub workspace_id: WorkspaceId,
    pub root_event_id: EventId,
    pub root_author_device_id: DeviceId,
    pub roles: Vec<TrustSnapshotRole>,
    pub channels: Vec<TrustSnapshotChannel>,
    pub messages: Vec<TrustSnapshotMessage>,
    pub event_channels: Vec<TrustSnapshotEventChannel>,
    #[serde(default)]
    pub person_device_links: Vec<TrustSnapshotPersonDeviceLink>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invites: Vec<TrustSnapshotInvite>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub join_requests: Vec<TrustSnapshotJoinRequest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed_device_ids: Vec<DeviceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_root_owner_device_id: Option<DeviceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_sequence: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_governance_epoch: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_governance_policy: Option<TrustSnapshotThresholdPolicy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threshold_governance_proposals: Vec<TrustSnapshotThresholdProposal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threshold_recovery_authorizations: Vec<TrustSnapshotThresholdRecovery>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedTrustSnapshot {
    pub snapshot: TrustSnapshot,
    pub root_event: SignedEvent,
    pub author_public_key: Vec<u8>,
    pub signature: Vec<u8>,
}

fn system_physical_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

impl HybridTimestamp {
    pub fn now() -> Self {
        Self::now_monotonic()
    }

    pub fn now_monotonic() -> Self {
        Self::advance_hlc(system_physical_ms(), None)
    }

    pub fn observe(remote: Self) -> Self {
        Self::advance_hlc(system_physical_ms(), Some(remote))
    }

    pub(crate) fn step_hlc(
        last_ms: i64,
        last_logical: u32,
        wall_ms: i64,
        remote: Option<Self>,
    ) -> Self {
        let max_remote_ms = wall_ms.saturating_add(crate::HLC_MAX_FORWARD_DRIFT_MS);
        let (mut next_ms, mut next_logical) = match remote {
            None => {
                if wall_ms > last_ms {
                    (wall_ms, 0)
                } else {
                    match last_logical.checked_add(1) {
                        Some(logical) => (last_ms, logical),
                        None => match last_ms.checked_add(1) {
                            Some(ms) => (ms, 0),
                            None => (i64::MAX, u32::MAX),
                        },
                    }
                }
            }
            Some(remote) => {
                let bounded_remote_ms = remote.physical_ms.min(max_remote_ms);
                let remote_clamped = bounded_remote_ms != remote.physical_ms;
                let candidate_ms = wall_ms.max(last_ms).max(bounded_remote_ms);
                let next_logical = if candidate_ms == last_ms
                    && !remote_clamped
                    && candidate_ms == bounded_remote_ms
                {
                    last_logical.max(remote.logical).checked_add(1)
                } else if candidate_ms == last_ms {
                    last_logical.checked_add(1)
                } else if !remote_clamped && candidate_ms == bounded_remote_ms {
                    remote.logical.checked_add(1)
                } else {
                    Some(0)
                };
                match next_logical {
                    Some(logical) => (candidate_ms, logical),
                    None => match candidate_ms.checked_add(1) {
                        Some(ms) => (ms, 0),
                        None => (i64::MAX, u32::MAX),
                    },
                }
            }
        };
        if (next_ms, next_logical) <= (last_ms, last_logical) {
            next_ms = last_ms;
            next_logical = match last_logical.checked_add(1) {
                Some(logical) => logical,
                None => match last_ms.checked_add(1) {
                    Some(ms) => {
                        next_ms = ms;
                        0
                    }
                    None => u32::MAX,
                },
            };
        }
        Self {
            physical_ms: next_ms,
            logical: next_logical,
        }
    }

    fn advance_hlc(wall_ms: i64, remote: Option<Self>) -> Self {
        let mut guard = HLC_STATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (last_ms, last_logical) = *guard;
        let next = Self::step_hlc(last_ms, last_logical, wall_ms, remote);
        *guard = (next.physical_ms, next.logical);
        next
    }
}

fn canonicalize_json_value(value: Value) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.into_iter().map(canonicalize_json_value).collect())
        }
        Value::Object(map) => {
            let mut entries = map
                .into_iter()
                .map(|(key, val)| (key, canonicalize_json_value(val)))
                .collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            let mut canonical = Map::with_capacity(entries.len());
            for (key, val) in entries {
                canonical.insert(key, val);
            }
            Value::Object(canonical)
        }
        other => other,
    }
}

impl SignableEvent {
    pub fn new(
        workspace_id: WorkspaceId,
        channel_id: Option<ChannelId>,
        author_device_id: DeviceId,
        body: EventBody,
    ) -> Self {
        Self {
            schema_version: 1,
            workspace_id,
            channel_id,
            author_device_id,
            timestamp: HybridTimestamp::now(),
            parents: Vec::new(),
            author_seq: None,
            author_prev_event_id: None,
            body,
        }
    }

    pub fn with_schema_version(mut self, schema_version: u32) -> Self {
        self.schema_version = schema_version;
        self
    }

    pub fn with_author_chain(
        mut self,
        author_seq: u64,
        author_prev_event_id: Option<EventId>,
    ) -> Self {
        self.author_seq = Some(author_seq);
        self.author_prev_event_id = author_prev_event_id;
        self
    }

    pub fn canonical_signable_bytes(&self) -> Vec<u8> {
        let value = serde_json::to_value(self).expect("signable event serialization is infallible");
        let canonical = canonicalize_json_value(value);
        serde_json::to_vec(&canonical)
            .expect("canonical signable event serialization is infallible")
    }

    pub fn signing_bytes_with_version(&self) -> Vec<u8> {
        if self.schema_version == SIGNABLE_EVENT_SCHEMA_VERSION_V2 {
            let canonical = self.canonical_signable_bytes();
            let mut out = Vec::with_capacity(EVENT_V2_SIGNING_DOMAIN.len() + canonical.len());
            out.extend_from_slice(EVENT_V2_SIGNING_DOMAIN);
            out.extend_from_slice(&canonical);
            out
        } else {
            serde_json::to_vec(self).expect("signable event serialization is infallible")
        }
    }

    pub fn signing_bytes(&self) -> Vec<u8> {
        self.signing_bytes_with_version()
    }
}

impl TrustSnapshot {
    pub fn signing_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("trust snapshot serialization is infallible")
    }
}

fn update_len_prefixed_field(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    hasher.update(&len.to_le_bytes());
    hasher.update(bytes);
}

impl SignedEvent {
    pub fn from_signed_bytes(event: SignableEvent, signature: Vec<u8>) -> Self {
        Self::from_author_signature(event, Vec::new(), signature)
    }

    pub fn from_author_signature(
        event: SignableEvent,
        author_public_key: Vec<u8>,
        signature: Vec<u8>,
    ) -> Self {
        let signable = event.signing_bytes();
        let mut hasher = blake3::Hasher::new();
        if event.schema_version == SIGNABLE_EVENT_SCHEMA_VERSION_V2 {
            hasher.update(EVENT_V2_ID_DOMAIN);
            update_len_prefixed_field(&mut hasher, &author_public_key);
            update_len_prefixed_field(&mut hasher, &signable);
            update_len_prefixed_field(&mut hasher, &signature);
        } else {
            hasher.update(&signable);
            hasher.update(&signature);
        }
        let event_id = EventId(format!("evt_{}", hasher.finalize().to_hex()));

        Self {
            event_id,
            event,
            author_public_key,
            signature,
        }
    }
}

/// Validates all identifiers on a `SignedEvent` using strict v2 charset rules.
pub fn validate_strict_signed_event_ids(
    event: &SignedEvent,
) -> Result<(), StrictIdValidationError> {
    validate_strict_id_str(
        "workspace ID",
        &event.event.workspace_id.0,
        WORKSPACE_ID_MAX_BYTES,
    )?;
    if let Some(channel_id) = &event.event.channel_id {
        validate_strict_id_str("event channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)?;
    }
    validate_strict_id_str(
        "author device ID",
        &event.event.author_device_id.0,
        DEVICE_ID_MAX_BYTES,
    )?;
    validate_strict_id_str("event ID", &event.event_id.0, EVENT_ID_MAX_BYTES)?;
    for parent_id in &event.event.parents {
        validate_strict_id_str("parent event ID", &parent_id.0, EVENT_ID_MAX_BYTES)?;
    }
    if let Some(prev_event_id) = &event.event.author_prev_event_id {
        validate_strict_id_str(
            "author previous event ID",
            &prev_event_id.0,
            EVENT_ID_MAX_BYTES,
        )?;
    }
    validate_strict_event_body_ids(&event.event.body)
}

fn validate_strict_event_body_ids(body: &EventBody) -> Result<(), StrictIdValidationError> {
    match body {
        EventBody::WorkspaceCreated { .. }
        | EventBody::WorkspaceDetailsUpdated { .. }
        | EventBody::WorkspaceDeleted { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => Ok(()),
        EventBody::MemberInvited {
            invitee_device_id, ..
        } => validate_strict_id_str(
            "invitee device ID",
            &invitee_device_id.0,
            DEVICE_ID_MAX_BYTES,
        ),
        EventBody::MemberRoleUpdated {
            member_device_id, ..
        } => validate_strict_id_str("member device ID", &member_device_id.0, DEVICE_ID_MAX_BYTES),
        EventBody::MemberRemoved { removed_device_id } => validate_strict_id_str(
            "removed device ID",
            &removed_device_id.0,
            DEVICE_ID_MAX_BYTES,
        ),
        EventBody::WorkspaceInviteRecorded {
            invite_id,
            invitee_device_id,
            request_id,
            ..
        } => {
            validate_strict_id_str("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
            validate_strict_id_str(
                "invitee device ID",
                &invitee_device_id.0,
                DEVICE_ID_MAX_BYTES,
            )?;
            if let Some(request_id) = request_id {
                validate_strict_id_str(
                    "join request ID",
                    request_id,
                    WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
                )?;
            }
            Ok(())
        }
        EventBody::WorkspaceInviteCapabilityCreated { invite_id, .. }
        | EventBody::WorkspacePeerInviteCreated { invite_id, .. }
        | EventBody::WorkspaceInviteResolved { invite_id, .. } => {
            validate_strict_id_str("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)
        }
        EventBody::WorkspaceInviteClaimed {
            invite_id,
            invitee_device_id,
            request_id,
        }
        | EventBody::WorkspacePeerInviteRedeemed {
            invite_id,
            invitee_device_id,
            request_id,
            ..
        } => {
            validate_strict_id_str("invite ID", invite_id, WORKSPACE_INVITE_ID_MAX_BYTES)?;
            validate_strict_id_str(
                "invitee device ID",
                &invitee_device_id.0,
                DEVICE_ID_MAX_BYTES,
            )?;
            validate_strict_id_str(
                "join request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )
        }
        EventBody::WorkspaceJoinRequestRecorded {
            request_id,
            requester_device_id,
            source_invite_id,
            ..
        } => {
            validate_strict_id_str(
                "join request ID",
                request_id,
                WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
            )?;
            validate_strict_id_str(
                "requester device ID",
                &requester_device_id.0,
                DEVICE_ID_MAX_BYTES,
            )?;
            if !source_invite_id.is_empty() {
                validate_strict_id_str(
                    "source invite ID",
                    source_invite_id,
                    WORKSPACE_INVITE_ID_MAX_BYTES,
                )?;
            }
            Ok(())
        }
        EventBody::WorkspaceJoinRequestResolved { request_id, .. } => validate_strict_id_str(
            "join request ID",
            request_id,
            WORKSPACE_JOIN_REQUEST_ID_MAX_BYTES,
        ),
        EventBody::ChannelCreated { channel_id, .. }
        | EventBody::ChannelDetailsUpdated { channel_id, .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. } => {
            validate_strict_id_str("channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)
        }
        EventBody::DirectMessageChannelCreated {
            channel_id,
            participant_device_ids,
            ..
        } => {
            validate_strict_id_str("channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)?;
            for participant_device_id in participant_device_ids {
                validate_strict_id_str(
                    "direct message participant device ID",
                    &participant_device_id.0,
                    DEVICE_ID_MAX_BYTES,
                )?;
            }
            Ok(())
        }
        EventBody::ChannelMemberAdded {
            channel_id,
            member_device_id,
        }
        | EventBody::ChannelMemberRemoved {
            channel_id,
            member_device_id,
        } => {
            validate_strict_id_str("channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)?;
            validate_strict_id_str("member device ID", &member_device_id.0, DEVICE_ID_MAX_BYTES)
        }
        EventBody::PersonDeviceLinked {
            person_id,
            device_id,
        } => {
            validate_strict_id_str("person ID", &person_id.0, PERSON_ID_MAX_BYTES)?;
            validate_strict_id_str("linked device ID", &device_id.0, DEVICE_ID_MAX_BYTES)
        }
        EventBody::PersonProfileUpdated { person_id, .. } => {
            validate_strict_id_str("person ID", &person_id.0, PERSON_ID_MAX_BYTES)
        }
        EventBody::DeviceKeyPackagePublished { key_package_id, .. } => validate_strict_id_str(
            "device key package ID",
            &key_package_id.0,
            DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
        ),
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            invitee_device_id,
            invitee_key_package_id,
            ..
        } => {
            validate_strict_id_str(
                "invitee device ID",
                &invitee_device_id.0,
                DEVICE_ID_MAX_BYTES,
            )?;
            validate_strict_id_str(
                "invitee device key package ID",
                &invitee_key_package_id.0,
                DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
            )
        }
        EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            removed_device_id, ..
        } => validate_strict_id_str(
            "removed device ID",
            &removed_device_id.0,
            DEVICE_ID_MAX_BYTES,
        ),
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id,
            invitee_device_id,
            invitee_key_package_id,
            ..
        } => {
            validate_strict_id_str("channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)?;
            validate_strict_id_str(
                "invitee device ID",
                &invitee_device_id.0,
                DEVICE_ID_MAX_BYTES,
            )?;
            validate_strict_id_str(
                "invitee device key package ID",
                &invitee_key_package_id.0,
                DEVICE_KEY_PACKAGE_ID_MAX_BYTES,
            )
        }
        EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id,
            removed_device_id,
            ..
        } => {
            validate_strict_id_str("channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)?;
            validate_strict_id_str(
                "removed device ID",
                &removed_device_id.0,
                DEVICE_ID_MAX_BYTES,
            )
        }
        EventBody::ContentKeyEpochPublished { scope, .. } => match scope {
            ContentKeyScope::Workspace => Ok(()),
            ContentKeyScope::Channel { channel_id } => {
                validate_strict_id_str("channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)
            }
        },
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. }
        | EventBody::MessageDeleted { message_id }
        | EventBody::ReactionAdded { message_id, .. }
        | EventBody::ReactionRemoved { message_id, .. } => {
            validate_strict_id_str("message ID", &message_id.0, MESSAGE_ID_MAX_BYTES)
        }
        EventBody::MessageReplyCreated {
            message_id,
            reply_to_message_id,
            ..
        }
        | EventBody::MessageReplyCreatedEncrypted {
            message_id,
            reply_to_message_id,
            ..
        } => {
            validate_strict_id_str("message ID", &message_id.0, MESSAGE_ID_MAX_BYTES)?;
            validate_strict_id_str(
                "reply target message ID",
                &reply_to_message_id.0,
                MESSAGE_ID_MAX_BYTES,
            )
        }
        EventBody::ReadMarkerUpdated {
            channel_id,
            event_id,
        } => {
            validate_strict_id_str("channel ID", &channel_id.0, CHANNEL_ID_MAX_BYTES)?;
            validate_strict_id_str(
                "read marker target event ID",
                &event_id.0,
                EVENT_ID_MAX_BYTES,
            )
        }
        EventBody::ThresholdGovernancePolicyConfigured {
            policy_id,
            guardian_device_ids,
            ..
        } => {
            validate_strict_id_str(
                "threshold governance policy ID",
                policy_id,
                THRESHOLD_GOVERNANCE_POLICY_ID_MAX_BYTES,
            )?;
            for guardian_device_id in guardian_device_ids {
                validate_strict_id_str(
                    "guardian device ID",
                    &guardian_device_id.0,
                    DEVICE_ID_MAX_BYTES,
                )?;
            }
            Ok(())
        }
        EventBody::ThresholdGovernanceProposalCreated {
            proposal_id,
            action,
            ..
        }
        | EventBody::ThresholdGovernanceFinalized {
            proposal_id,
            action,
            ..
        } => {
            validate_strict_id_str(
                "threshold governance proposal ID",
                proposal_id,
                THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
            )?;
            match action {
                ThresholdGovernanceAction::TransferRootOwnership {
                    new_owner_device_id,
                } => validate_strict_id_str(
                    "new owner device ID",
                    &new_owner_device_id.0,
                    DEVICE_ID_MAX_BYTES,
                ),
                ThresholdGovernanceAction::EmergencyGuardianRecovery {
                    target_device_id, ..
                } => validate_strict_id_str(
                    "recovery target device ID",
                    &target_device_id.0,
                    DEVICE_ID_MAX_BYTES,
                ),
            }
        }
        EventBody::ThresholdGovernanceShareSubmitted {
            proposal_id,
            guardian_device_id,
            ..
        } => {
            validate_strict_id_str(
                "threshold governance proposal ID",
                proposal_id,
                THRESHOLD_GOVERNANCE_PROPOSAL_ID_MAX_BYTES,
            )?;
            validate_strict_id_str(
                "guardian device ID",
                &guardian_device_id.0,
                DEVICE_ID_MAX_BYTES,
            )
        }
    }
}
