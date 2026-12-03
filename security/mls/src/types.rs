use std::fmt;

use openmls::prelude::KeyPackageBundle;
use openmls_basic_credential::SignatureKeyPair;
use serde::{
    Deserialize as SerdeDeserialize, Deserializer, Serialize as SerdeSerialize, Serializer,
};
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::codec::{
    OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL, OPENMLS_CHANNEL_GROUP_PROTOCOL,
    OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL, base64_decode, base64_encode,
};

pub const MAX_RETAINED_MLS_CONTENT_KEYS: usize = 8_192;
pub const MAX_RETAINED_BRANCH_SNAPSHOTS: usize = 16;
pub(crate) const MAX_RETAINED_COMMIT_EVENT_IDS: usize = 256;

pub(crate) const PERSISTED_KEY_PACKAGE_SCHEMA_VERSION: u32 = 1;
pub(crate) const PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V1: u32 = 1;
pub(crate) const PERSISTED_WORKSPACE_GROUP_SCHEMA_VERSION_V2: u32 = 2;

#[derive(Debug, Error)]
pub enum MlsError {
    #[error("OpenMLS key package error: {0}")]
    KeyPackage(String),
    #[error("OpenMLS credential error: {0}")]
    Credential(String),
    #[error("OpenMLS group error: {0}")]
    Group(String),
    #[error("OpenMLS storage error: {0}")]
    Storage(String),
    #[error("OpenMLS TLS codec error: {0}")]
    TlsCodec(String),
    #[error("OpenMLS {label} contains {trailing_bytes} trailing TLS bytes")]
    TrailingTlsBytes {
        label: &'static str,
        trailing_bytes: usize,
    },
    #[error("OpenMLS private bundle serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("OpenMLS persisted hex data is invalid")]
    InvalidHex,
    #[error("OpenMLS persisted base64 data is invalid")]
    InvalidBase64,
    #[error("OpenMLS key package identity is not valid UTF-8: {0}")]
    InvalidIdentityUtf8(#[from] std::string::FromUtf8Error),
    #[error("OpenMLS private bundle schema version is unsupported")]
    UnsupportedPersistedSchema,
    #[error("OpenMLS private workspace group schema version is unsupported")]
    UnsupportedPersistedWorkspaceGroupSchema,
    #[error("OpenMLS private bundle does not match its public key package")]
    PersistedBundleMismatch,
    #[error("OpenMLS private workspace group does not contain a loadable group")]
    PersistedWorkspaceGroupMissing,
    #[error("OpenMLS private workspace group does not match its metadata")]
    PersistedWorkspaceGroupMismatch,
    #[error("OpenMLS group protocol does not match group ID domain")]
    ProtocolGroupMismatch,
    #[error("OpenMLS message is not a welcome message")]
    ExpectedWelcomeMessage,
    #[error("OpenMLS message is not a commit message")]
    ExpectedCommitMessage,
    #[error("OpenMLS commit authorization failed: {0}")]
    CommitAuthorization(String),
    #[error("OpenMLS group member {identity} is already in the group")]
    MemberAlreadyInGroup { identity: String },
    #[error("OpenMLS group member {identity} was not found")]
    GroupMemberNotFound { identity: String },
    #[error(
        "OpenMLS group state write rejected for stale epoch {attempted_epoch} (current {current_epoch})"
    )]
    StaleEpoch {
        current_epoch: u64,
        attempted_epoch: u64,
    },
    #[error("OpenMLS pre-commit branch snapshot not found for epoch {epoch}")]
    BranchSnapshotNotFound { epoch: u64 },
    #[error("OpenMLS {label} is too large ({actual_bytes} bytes, max {max_bytes})")]
    PayloadTooLarge {
        label: &'static str,
        actual_bytes: usize,
        max_bytes: usize,
    },
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedMlsKeyPackage {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub key_package_ref: String,
    #[zeroize(skip)]
    pub identity: String,
    #[zeroize(skip)]
    pub key_package: Vec<u8>,
    pub private_bundle: Vec<u8>,
}

impl fmt::Debug for GeneratedMlsKeyPackage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GeneratedMlsKeyPackage")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("key_package_ref", &self.key_package_ref)
            .field("identity", &self.identity)
            .field("key_package_len", &self.key_package.len())
            .field("private_bundle", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidatedMlsKeyPackage {
    pub protocol: String,
    pub ciphersuite: String,
    pub key_package_ref: String,
    pub identity: String,
    pub signature_public_key: Vec<u8>,
    pub byte_len: usize,
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct CreatedMlsWorkspaceGroup {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub group_id: String,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub identity: String,
    #[zeroize(skip)]
    pub member_count: usize,
    pub private_group_state: Vec<u8>,
}

impl fmt::Debug for CreatedMlsWorkspaceGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreatedMlsWorkspaceGroup")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("identity", &self.identity)
            .field("member_count", &self.member_count)
            .field("private_group_state", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidatedMlsWorkspaceGroup {
    pub protocol: String,
    pub ciphersuite: String,
    pub group_id: String,
    pub epoch: u64,
    pub identity: String,
    pub member_count: usize,
    pub storage_entry_count: usize,
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct AddedMlsWorkspaceGroupMember {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub group_id: String,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub member_count: usize,
    #[zeroize(skip)]
    pub invitee_identity: String,
    #[zeroize(skip)]
    pub invitee_key_package_ref: String,
    #[zeroize(skip)]
    pub commit: Vec<u8>,
    #[zeroize(skip)]
    pub welcome: Vec<u8>,
    #[zeroize(skip)]
    pub ratchet_tree: Vec<u8>,
    pub updated_private_group_state: Vec<u8>,
    #[serde(default, skip_serializing_if = "is_zero")]
    #[zeroize(skip)]
    pub pruned_previous_content_keys: usize,
}

impl fmt::Debug for AddedMlsWorkspaceGroupMember {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AddedMlsWorkspaceGroupMember")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("member_count", &self.member_count)
            .field("invitee_identity", &self.invitee_identity)
            .field("invitee_key_package_ref", &self.invitee_key_package_ref)
            .field("commit_len", &self.commit.len())
            .field("welcome_len", &self.welcome.len())
            .field("ratchet_tree_len", &self.ratchet_tree.len())
            .field("updated_private_group_state", &"[REDACTED]")
            .field(
                "pruned_previous_content_keys",
                &self.pruned_previous_content_keys,
            )
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct RemovedMlsWorkspaceGroupMember {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub group_id: String,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub member_count: usize,
    #[zeroize(skip)]
    pub removed_identity: String,
    #[zeroize(skip)]
    pub commit: Vec<u8>,
    #[zeroize(skip)]
    pub ratchet_tree: Vec<u8>,
    pub updated_private_group_state: Vec<u8>,
    #[serde(default, skip_serializing_if = "is_zero")]
    #[zeroize(skip)]
    pub pruned_previous_content_keys: usize,
}

impl fmt::Debug for RemovedMlsWorkspaceGroupMember {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemovedMlsWorkspaceGroupMember")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("member_count", &self.member_count)
            .field("removed_identity", &self.removed_identity)
            .field("commit_len", &self.commit.len())
            .field("ratchet_tree_len", &self.ratchet_tree.len())
            .field("updated_private_group_state", &"[REDACTED]")
            .field(
                "pruned_previous_content_keys",
                &self.pruned_previous_content_keys,
            )
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct JoinedMlsWorkspaceGroup {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub group_id: String,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub identity: String,
    #[zeroize(skip)]
    pub member_count: usize,
    pub private_group_state: Vec<u8>,
}

impl fmt::Debug for JoinedMlsWorkspaceGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinedMlsWorkspaceGroup")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("identity", &self.identity)
            .field("member_count", &self.member_count)
            .field("private_group_state", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct UpdatedMlsWorkspaceGroup {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub group_id: String,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub member_count: usize,
    #[zeroize(skip)]
    pub commit: Vec<u8>,
    #[zeroize(skip)]
    pub ratchet_tree: Vec<u8>,
    pub updated_private_group_state: Vec<u8>,
    #[serde(default, skip_serializing_if = "is_zero")]
    #[zeroize(skip)]
    pub pruned_previous_content_keys: usize,
}

impl fmt::Debug for UpdatedMlsWorkspaceGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdatedMlsWorkspaceGroup")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("member_count", &self.member_count)
            .field("commit_len", &self.commit.len())
            .field("ratchet_tree_len", &self.ratchet_tree.len())
            .field("updated_private_group_state", &"[REDACTED]")
            .field(
                "pruned_previous_content_keys",
                &self.pruned_previous_content_keys,
            )
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct AppliedMlsWorkspaceGroupCommit {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub group_id: String,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub identity: String,
    #[zeroize(skip)]
    pub member_count: usize,
    #[zeroize(skip)]
    pub self_removed: bool,
    pub updated_private_group_state: Vec<u8>,
    #[serde(default, skip_serializing_if = "is_zero")]
    #[zeroize(skip)]
    pub pruned_previous_content_keys: usize,
}

impl fmt::Debug for AppliedMlsWorkspaceGroupCommit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppliedMlsWorkspaceGroupCommit")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("identity", &self.identity)
            .field("member_count", &self.member_count)
            .field("self_removed", &self.self_removed)
            .field("updated_private_group_state", &"[REDACTED]")
            .field(
                "pruned_previous_content_keys",
                &self.pruned_previous_content_keys,
            )
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct ExportedMlsWorkspaceContentKey {
    #[zeroize(skip)]
    pub protocol: String,
    #[zeroize(skip)]
    pub ciphersuite: String,
    #[zeroize(skip)]
    pub group_id: String,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub key_id: String,
    pub content_key: Vec<u8>,
}

impl fmt::Debug for ExportedMlsWorkspaceContentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExportedMlsWorkspaceContentKey")
            .field("protocol", &self.protocol)
            .field("ciphersuite", &self.ciphersuite)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("key_id", &self.key_id)
            .field("content_key", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsGroupSnapshotMetadata {
    pub protocol: String,
    pub group_id: String,
    pub epoch: u64,
    pub group_context_hash: String,
    pub active_commit_event_id: Option<String>,
    pub applied_commit_event_ids: Vec<String>,
    pub resolved_commit_event_ids: Vec<String>,
    pub branch_snapshot_epochs: Vec<u64>,
    pub member_identities: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecoveredMlsProposal {
    Add {
        sender_identity: String,
        invitee_identity: String,
        invitee_key_package_ref: String,
        key_package: Vec<u8>,
    },
    Remove {
        sender_identity: String,
        removed_identity: String,
    },
    SelfUpdate {
        sender_identity: String,
    },
}

impl fmt::Debug for RecoveredMlsProposal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Add {
                sender_identity,
                invitee_identity,
                invitee_key_package_ref,
                key_package,
            } => f
                .debug_struct("RecoveredMlsProposal::Add")
                .field("sender_identity", sender_identity)
                .field("invitee_identity", invitee_identity)
                .field("invitee_key_package_ref", invitee_key_package_ref)
                .field("key_package_len", &key_package.len())
                .finish(),
            Self::Remove {
                sender_identity,
                removed_identity,
            } => f
                .debug_struct("RecoveredMlsProposal::Remove")
                .field("sender_identity", sender_identity)
                .field("removed_identity", removed_identity)
                .finish(),
            Self::SelfUpdate { sender_identity } => f
                .debug_struct("RecoveredMlsProposal::SelfUpdate")
                .field("sender_identity", sender_identity)
                .finish(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct ResolvedMlsFork {
    #[zeroize(skip)]
    pub winner_event_id: String,
    #[zeroize(skip)]
    pub rolled_back: bool,
    #[zeroize(skip)]
    pub self_removed: bool,
    #[zeroize(skip)]
    pub epoch: u64,
    #[zeroize(skip)]
    pub member_count: usize,
    pub updated_private_group_state: Vec<u8>,
    #[zeroize(skip)]
    pub recovered_proposals: Vec<RecoveredMlsProposal>,
    #[zeroize(skip)]
    pub resolved_losing_event_ids: Vec<String>,
    #[zeroize(skip)]
    pub rejected_losing_event_ids: Vec<String>,
}

impl fmt::Debug for ResolvedMlsFork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedMlsFork")
            .field("winner_event_id", &self.winner_event_id)
            .field("rolled_back", &self.rolled_back)
            .field("self_removed", &self.self_removed)
            .field("epoch", &self.epoch)
            .field("member_count", &self.member_count)
            .field("updated_private_group_state", &"[REDACTED]")
            .field("recovered_proposals", &self.recovered_proposals)
            .field("resolved_losing_event_ids", &self.resolved_losing_event_ids)
            .field("rejected_losing_event_ids", &self.rejected_losing_event_ids)
            .finish()
    }
}

#[derive(SerdeSerialize, SerdeDeserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedMlsKeyPackageBundle {
    pub(crate) schema_version: u32,
    pub(crate) protocol: String,
    pub(crate) ciphersuite: String,
    pub(crate) key_package_ref: String,
    pub(crate) identity: String,
    pub(crate) key_package: Vec<u8>,
    pub(crate) signature_key_pair: SignatureKeyPair,
    pub(crate) key_package_bundle: KeyPackageBundle,
}

impl fmt::Debug for PersistedMlsKeyPackageBundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedMlsKeyPackageBundle")
            .field("schema_version", &self.schema_version)
            .field("key_package_ref", &self.key_package_ref)
            .field("identity", &self.identity)
            .field("private_material", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedOpenMlsStorageEntry {
    pub(crate) key: String,
    pub(crate) value: String,
}

impl fmt::Debug for PersistedOpenMlsStorageEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedOpenMlsStorageEntry")
            .field("key_len", &self.key.len())
            .field("value", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, SerdeSerialize, SerdeDeserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedMlsBranchSnapshot {
    #[zeroize(skip)]
    pub(crate) epoch: u64,
    #[zeroize(skip)]
    pub(crate) group_context_hash: String,
    #[zeroize(skip)]
    pub(crate) commit_event_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[zeroize(skip)]
    pub(crate) active_commit_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[zeroize(skip)]
    pub(crate) own_proposal: Option<RecoveredMlsProposal>,
    pub(crate) storage_entries: Vec<PersistedOpenMlsStorageEntry>,
}

impl fmt::Debug for PersistedMlsBranchSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedMlsBranchSnapshot")
            .field("epoch", &self.epoch)
            .field("group_context_hash", &self.group_context_hash)
            .field("commit_event_id", &self.commit_event_id)
            .field("active_commit_event_id", &self.active_commit_event_id)
            .field("storage_entries_len", &self.storage_entries.len())
            .finish()
    }
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub(crate) struct PersistedMlsContentKey {
    #[zeroize(skip)]
    pub(crate) protocol: String,
    #[zeroize(skip)]
    pub(crate) ciphersuite: String,
    #[zeroize(skip)]
    pub(crate) group_id: String,
    #[zeroize(skip)]
    pub(crate) epoch: u64,
    #[zeroize(skip)]
    pub(crate) commit_event_id: Option<String>,
    #[zeroize(skip)]
    pub(crate) key_id: String,
    pub(crate) content_key: Vec<u8>,
}

impl fmt::Debug for PersistedMlsContentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedMlsContentKey")
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("commit_event_id", &self.commit_event_id)
            .field("key_id", &self.key_id)
            .field("content_key", &"[REDACTED]")
            .finish()
    }
}

#[derive(SerdeSerialize)]
struct CompactPersistedContentKeyRef<'a> {
    e: u64,
    k: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    c: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<&'a str>,
}

impl SerdeSerialize for PersistedMlsContentKey {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let canonical_id = derived_content_key_id(
            &self.protocol,
            &self.group_id,
            self.epoch,
            self.commit_event_id.as_deref(),
        );
        let id = if self.key_id == canonical_id {
            None
        } else {
            Some(self.key_id.as_str())
        };
        CompactPersistedContentKeyRef {
            e: self.epoch,
            k: base64_encode(&self.content_key),
            c: self.commit_event_id.as_deref(),
            id,
        }
        .serialize(serializer)
    }
}

#[derive(SerdeDeserialize)]
#[serde(untagged)]
enum LegacyContentKeyBytes {
    Array(Vec<u8>),
    Base64(String),
}

#[derive(SerdeDeserialize)]
#[serde(untagged)]
enum PersistedMlsContentKeyWire {
    Compact {
        e: u64,
        k: String,
        #[serde(default)]
        c: Option<String>,
        #[serde(default)]
        id: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Legacy {
        protocol: String,
        ciphersuite: String,
        group_id: String,
        epoch: u64,
        #[serde(default)]
        commit_event_id: Option<String>,
        key_id: String,
        content_key: LegacyContentKeyBytes,
    },
}

impl<'de> SerdeDeserialize<'de> for PersistedMlsContentKey {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match PersistedMlsContentKeyWire::deserialize(deserializer)? {
            PersistedMlsContentKeyWire::Compact { e, k, c, id } => {
                let content_key = base64_decode(&k).map_err(serde::de::Error::custom)?;
                Ok(Self {
                    protocol: String::new(),
                    ciphersuite: String::new(),
                    group_id: String::new(),
                    epoch: e,
                    commit_event_id: c,
                    key_id: id.unwrap_or_default(),
                    content_key,
                })
            }
            PersistedMlsContentKeyWire::Legacy {
                protocol,
                ciphersuite,
                group_id,
                epoch,
                commit_event_id,
                key_id,
                content_key,
            } => {
                let content_key = match content_key {
                    LegacyContentKeyBytes::Array(bytes) => bytes,
                    LegacyContentKeyBytes::Base64(encoded) => {
                        base64_decode(&encoded).map_err(serde::de::Error::custom)?
                    }
                };
                Ok(Self {
                    protocol,
                    ciphersuite,
                    group_id,
                    epoch,
                    commit_event_id,
                    key_id,
                    content_key,
                })
            }
        }
    }
}

#[derive(SerdeSerialize, SerdeDeserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedMlsWorkspaceGroupStateRaw {
    schema_version: u32,
    protocol: String,
    ciphersuite: String,
    group_id: String,
    epoch: u64,
    identity: String,
    signature_key_pair: SignatureKeyPair,
    #[serde(default)]
    group_context_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_commit_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    applied_commit_event_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    resolved_commit_event_ids: Vec<String>,
    #[serde(default)]
    previous_content_keys: Vec<PersistedMlsContentKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    branch_snapshots: Vec<PersistedMlsBranchSnapshot>,
    storage_entries: Vec<PersistedOpenMlsStorageEntry>,
}

#[derive(SerdeSerialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedMlsWorkspaceGroupState {
    pub(crate) schema_version: u32,
    pub(crate) protocol: String,
    pub(crate) ciphersuite: String,
    pub(crate) group_id: String,
    pub(crate) epoch: u64,
    pub(crate) identity: String,
    pub(crate) signature_key_pair: SignatureKeyPair,
    #[serde(default)]
    pub(crate) group_context_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) active_commit_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) applied_commit_event_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) resolved_commit_event_ids: Vec<String>,
    #[serde(default)]
    pub(crate) previous_content_keys: Vec<PersistedMlsContentKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) branch_snapshots: Vec<PersistedMlsBranchSnapshot>,
    pub(crate) storage_entries: Vec<PersistedOpenMlsStorageEntry>,
}

impl<'de> SerdeDeserialize<'de> for PersistedMlsWorkspaceGroupState {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let mut raw = PersistedMlsWorkspaceGroupStateRaw::deserialize(deserializer)?;
        for key in &mut raw.previous_content_keys {
            if key.protocol.is_empty() {
                key.protocol = content_key_protocol_for_group(&raw.protocol).to_owned();
            }
            if key.ciphersuite.is_empty() {
                key.ciphersuite = raw.ciphersuite.clone();
            }
            if key.group_id.is_empty() {
                key.group_id = raw.group_id.clone();
            }
            if key.key_id.is_empty() {
                key.key_id = derived_content_key_id(
                    &key.protocol,
                    &key.group_id,
                    key.epoch,
                    key.commit_event_id.as_deref(),
                );
            }
        }
        Ok(Self {
            schema_version: raw.schema_version,
            protocol: raw.protocol,
            ciphersuite: raw.ciphersuite,
            group_id: raw.group_id,
            epoch: raw.epoch,
            identity: raw.identity,
            signature_key_pair: raw.signature_key_pair,
            group_context_hash: raw.group_context_hash,
            active_commit_event_id: raw.active_commit_event_id,
            applied_commit_event_ids: raw.applied_commit_event_ids,
            resolved_commit_event_ids: raw.resolved_commit_event_ids,
            previous_content_keys: raw.previous_content_keys,
            branch_snapshots: raw.branch_snapshots,
            storage_entries: raw.storage_entries,
        })
    }
}

impl fmt::Debug for PersistedMlsWorkspaceGroupState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedMlsWorkspaceGroupState")
            .field("schema_version", &self.schema_version)
            .field("group_id", &self.group_id)
            .field("epoch", &self.epoch)
            .field("identity", &self.identity)
            .field("group_context_hash", &self.group_context_hash)
            .field("active_commit_event_id", &self.active_commit_event_id)
            .field(
                "previous_content_keys_len",
                &self.previous_content_keys.len(),
            )
            .field("branch_snapshots_len", &self.branch_snapshots.len())
            .field("storage_entries_len", &self.storage_entries.len())
            .finish()
    }
}

pub(crate) fn content_key_protocol_for_group(group_protocol: &str) -> &'static str {
    if group_protocol == OPENMLS_CHANNEL_GROUP_PROTOCOL {
        OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL
    } else {
        OPENMLS_WORKSPACE_CONTENT_KEY_PROTOCOL
    }
}

pub(crate) fn canonical_content_key_id(protocol: &str, group_id: &str, epoch: u64) -> String {
    if protocol == OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL
        || protocol == OPENMLS_CHANNEL_GROUP_PROTOCOL
    {
        format!("openmls:channel:{group_id}:content:v{epoch}")
    } else {
        format!("openmls:workspace:{group_id}:content:v{epoch}")
    }
}

pub(crate) fn derived_content_key_id(
    protocol: &str,
    group_id: &str,
    epoch: u64,
    commit_event_id: Option<&str>,
) -> String {
    if let Some(commit_id) =
        commit_event_id.filter(|id| !id.is_empty() && !id.starts_with("pending:"))
    {
        if protocol == OPENMLS_CHANNEL_CONTENT_KEY_PROTOCOL
            || protocol == OPENMLS_CHANNEL_GROUP_PROTOCOL
        {
            format!("openmls:channel:{group_id}:c:{commit_id}:content:v{epoch}")
        } else {
            format!("openmls:workspace:{group_id}:c:{commit_id}:content:v{epoch}")
        }
    } else {
        canonical_content_key_id(protocol, group_id, epoch)
    }
}
