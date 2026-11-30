use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use chaft_app::{
    ChannelSnapshot, WorkspaceChannelPage, WorkspaceChannelSearch, WorkspaceMemberPage,
    query_has_channel_search_terms,
};
use chaft_core::{
    AuthorizationError, CoreError, MaterializationReport, MessageView, WorkspaceState,
    authorize_event_with_history,
};
use chaft_crypto::CryptoError;
use chaft_identity::{DeviceIdentity, IdentityError, verify_self_contained_event};
use chaft_media::MediaError;
use chaft_mls::{MlsError, OPENMLS_KEY_PACKAGE_PROTOCOL};
use chaft_net::NetError;
use chaft_search::SearchError;
use chaft_store::{EventStore, StoreError};
use chaft_sync::SyncError;
use chaft_types::{
    AttachmentRef, ChannelId, ContentKeyScope, DeviceId, DeviceKeyPackageId, EventBody, EventId,
    MessageId, SignableEvent, SignedEvent, WorkspaceId, WorkspaceRole,
};
pub use chaft_types::{
    PEER_ENDPOINT_ID_MAX_BYTES, PEER_ENDPOINT_LIST_MAX_ITEMS, PEER_ENDPOINT_MAX_BYTES,
};
use thiserror::Error;
use zeroize::Zeroizing;

mod attachment_runtime;
mod blob_transfer;
mod blob_transfer_planning;
mod blob_transfer_runtime;
mod compromise;
mod compromise_runtime;
mod content_keys;
mod full_backup;
mod local_file_io;
mod local_secret;
mod local_secret_store;
mod materialization_health;
mod openmls_actions;
mod openmls_provisioning;
mod paths;
mod pending_commit;
mod portable_export;
mod publish_queue;
mod recovery_bundle;
mod runtime_validation;
mod search_results;
mod search_runtime;
mod snapshot_runtime;
mod storage_diagnostics;
mod storage_format;
mod sync_results;
mod sync_runtime;
mod trust_snapshot;
mod workspace_actions;
mod workspace_invites;
mod workspace_listing;

pub(crate) use attachment_runtime::PendingAttachment;
#[cfg(test)]
pub(crate) use attachment_runtime::{
    ATTACHMENT_FILE_MAX_BYTES, read_attachment_file_with_limit, write_attachment_export_file,
};
pub(crate) use blob_transfer::{
    BLOB_TRANSFER_ATTEMPT_ERROR_MAX_BYTES, BLOB_TRANSFER_ATTEMPT_ID_MAX_BYTES,
    BLOB_TRANSFER_LEDGER_MAX_BYTES, BLOB_TRANSFER_LEDGER_MAX_ENTRIES,
    BLOB_TRANSFER_LEDGER_SCHEMA_VERSION, blob_transfer_peer_error,
};
pub use blob_transfer::{
    BlobTransferAttempt, BlobTransferLedger, BlobTransferMode, BlobTransferPeerError,
    BlobTransferRetryReport, BlobTransferStatus,
};
pub(crate) use blob_transfer_planning::{planned_chunk_upload, planned_retry_peers};
pub(crate) use compromise::{
    COMPROMISE_ACTION_REVIEW_INVALID_SIGNATURES,
    COMPROMISE_ACTION_ROTATE_WORKSPACE_FOR_SUSPECTED_COMPROMISE,
    COMPROMISE_RESPONSE_LEDGER_MAX_BYTES, COMPROMISE_RESPONSE_SKIPPED_LOCAL_SECRET_STATE_MISSING,
    COMPROMISE_RESPONSE_SKIPPED_LOCAL_SIGNALS_ALREADY_HANDLED,
    COMPROMISE_RESPONSE_SKIPPED_NO_SIGNALS,
    COMPROMISE_RESPONSE_SKIPPED_REMOTE_SIGNALS_REQUIRE_REVIEW,
    COMPROMISE_SIGNAL_INVALID_SELF_CONTAINED_SIGNATURE, CompromiseResponseLedger,
    workspace_compromise_signal_from_event,
};
pub use compromise::{
    RotatedWorkspaceForSuspectedCompromise, WorkspaceCompromiseReport, WorkspaceCompromiseResponse,
    WorkspaceCompromiseSignal,
};
#[cfg(test)]
pub(crate) use content_keys::CONTENT_KEY_EXPORT_SCHEMA_VERSION;
pub(crate) use content_keys::{
    ChannelKey, ResolvedContentKey, WORKSPACE_KEY_LEN, WorkspaceKey, content_key_from_mls_export,
};
pub use content_keys::{
    ChannelKeyExport, ExportedContentKeyMaterial, ImportedChannelKey, ImportedWorkspaceKey,
    RotatedChannelKey, RotatedWorkspaceKey, RotatedWorkspaceManualKeys, WorkspaceKeyExport,
};
pub use full_backup::{
    EncryptedBackupExportSummary, EncryptedBackupRestoreSummary, FULL_BACKUP_KIND,
    FULL_BACKUP_SCHEMA_VERSION,
};
pub(crate) use local_file_io::{
    read_local_metadata_file_with_limit, remove_secret_file, write_derived_cache_file,
    write_secret_file,
};
#[cfg(test)]
pub(crate) use local_secret::LOCAL_SECRET_STORAGE;
pub(crate) use local_secret::{
    LOCAL_SECRET_FILE_MAX_BYTES, LOCAL_SECRET_KIND_CHANNEL_KEY,
    LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP, LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE,
    LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP, LOCAL_SECRET_KIND_WORKSPACE_KEY,
    encrypt_local_secret, open_serialized_local_secret, openmls_group_secret_kind,
};
pub(crate) use openmls_actions::validate_openmls_key_package_for_publisher;
pub use openmls_actions::{
    AddedOpenMlsChannelGroupMember, AddedOpenMlsWorkspaceGroupMember,
    AppliedOpenMlsChannelGroupCommits, AppliedOpenMlsWorkspaceGroupCommits,
    CreatedOpenMlsChannelGroup, CreatedOpenMlsWorkspaceGroup, JoinedOpenMlsChannelGroup,
    JoinedOpenMlsWorkspaceGroup, PublishedOpenMlsKeyPackage, RemovedOpenMlsChannelGroupMember,
    RemovedOpenMlsWorkspaceGroupMember, UpdatedOpenMlsChannelGroup, UpdatedOpenMlsWorkspaceGroup,
    UpdatedWorkspaceOpenMlsGroups,
};
pub use openmls_provisioning::{ChannelAccessProvisioningOutcome, ChannelAccessProvisioningState};
pub(crate) use openmls_provisioning::{
    OpenMlsAutoProvisionIndex, ProvisionedOpenMlsChannelMembers,
    current_private_channel_member_ids_from_events, private_channel_creator_device_id_from_events,
    workspace_creator_device_id_from_events,
};
pub use paths::RuntimePaths;
#[cfg(test)]
pub(crate) use paths::{RUNTIME_PASSPHRASE_MAX_BYTES, RUNTIME_PATH_MAX_BYTES};
pub(crate) use paths::{
    normalize_runtime_identity_passphrase, validate_runtime_path, validate_runtime_paths,
};
pub use portable_export::{
    PORTABLE_EXPORT_KIND, PORTABLE_EXPORT_SCHEMA_VERSION, PortableWorkspaceExport,
};
pub(crate) use publish_queue::{
    MAX_PUBLISH_QUEUE_BLOB_HASH_SAMPLE_ROWS, MAX_PUBLISH_QUEUE_EVENT_ID_SAMPLE_ROWS,
    MAX_PUBLISH_QUEUE_SKIPPED_GAP_SAMPLE_ROWS, attachment_blob_hashes,
    workspace_publish_queue_summary,
};
pub use publish_queue::{
    WorkspacePublishQueue, WorkspacePublishQueueChannelSummary, WorkspacePublishQueueSummary,
};
pub use recovery_bundle::{
    ImportedWorkspaceRecoveryBundle, WorkspaceRecoveryBundle, WorkspaceRecoveryBundleKdf,
};
#[cfg(test)]
pub(crate) use recovery_bundle::{
    RECOVERY_BUNDLE_ARGON2_MEMORY_COST_KIB, RECOVERY_BUNDLE_ARGON2_PARALLELISM,
    RECOVERY_BUNDLE_ARGON2_TIME_COST, RECOVERY_BUNDLE_KDF_ARGON2ID,
    RECOVERY_BUNDLE_KDF_BLAKE3_DERIVE_KEY, RECOVERY_BUNDLE_KDF_CONTEXT,
    RECOVERY_BUNDLE_KDF_OUTPUT_LEN, RECOVERY_BUNDLE_SALT_LEN, RECOVERY_BUNDLE_SCHEMA_VERSION,
    WorkspaceRecoveryBundlePlaintext, derive_recovery_bundle_key, recovery_bundle_aad,
    recovery_bundle_key_id,
};
#[cfg(test)]
pub(crate) use runtime_validation::DEVICE_ID_REFERENCE_MAX_BYTES;
pub(crate) use runtime_validation::{
    validate_channel_id_reference, validate_device_key_package_id_reference,
    validate_event_id_reference, validate_message_id_reference, validate_message_markdown_size,
    validate_peer_address, validate_peer_addresses, validate_search_query_size,
    validate_workspace_id_reference,
};
#[cfg(test)]
pub(crate) use search_results::LOCAL_SEARCH_VISIBLE_HIT_LIMIT;
pub use search_results::{IndexedWorkspaceSearch, SearchedWorkspace, WorkspaceSearchHit};
pub(crate) use search_results::{LOCAL_SEARCH_RAW_HIT_LIMIT, SEARCH_QUERY_MAX_BYTES};
pub use storage_diagnostics::{WorkspaceStorageHealth, WorkspaceStorageRepair};
pub use storage_format::{
    CURRENT_MIN_READER_STORAGE_FORMAT_VERSION, CURRENT_OPENMLS_STORAGE_VERSION,
    CURRENT_STORAGE_FORMAT_VERSION, PreUpgradeSnapshotFileEntry, PreUpgradeSnapshotManifest,
    STORAGE_FORMAT_ENVELOPE_VERSION, StorageFormatEnvelope, StorageFormatStatus,
};
pub(crate) use sync_results::merge_published_workspace;
pub use sync_results::{
    PublishedWorkspace, PulledOpenMlsCatchup, PulledOpenMlsChannelCatchup, PulledWorkspace,
    PulledWorkspaceGap, SyncedWorkspace,
};
pub use workspace_actions::{
    AddedChannelMember, AddedReaction, CreatedChannel, CreatedMessage, CreatedWorkspace,
    DeletedMessage, EditedMessage, InvitedMember, MarkedChannelRead, PrunedBlobCache,
    PublishPeerEndpointRequest, PublishedDeviceKeyPackage, PublishedPeerEndpoint,
    RecordedWorkspaceInvite, RecordedWorkspaceJoinRequest, RemovedChannelMember,
    RemovedChannelMemberWithKeyRotation, RemovedChannelMemberWithOpenMls, RemovedMember,
    RemovedMemberWithKeyRotation, RemovedMemberWithOpenMls, RemovedReaction,
    ResolvedWorkspaceInvite, ResolvedWorkspaceJoinRequest, SavedAttachment, UpdatedChannelDetails,
    UpdatedDeviceProfile, UpdatedMemberRole, UpdatedPersonProfile, UpdatedWorkspaceAccessPolicy,
};
pub use workspace_invites::{
    ClaimedWorkspaceInvite, CreatedWorkspaceInvite, ImportedWorkspaceInviteResponse,
    WorkspaceInviteArtifact, WorkspaceInviteClaim, WorkspaceInviteResponse,
};
#[cfg(test)]
pub(crate) use workspace_listing::MAX_WORKSPACE_SUMMARY_PAGE_ROWS;
pub use workspace_listing::{
    LocalWorkspaceSummary, LocalWorkspaceSummaryPage, LocalWorkspaceUnreadChannelSummary,
};

#[cfg(test)]
use chaft_app::WorkspaceSnapshotOptions;
#[cfg(test)]
use chaft_crypto::seal_message_markdown;
#[cfg(test)]
use chaft_media::{BLOB_DESCRIPTOR_MAX_CHUNKS, BlobAvailability};
#[cfg(test)]
use chaft_net_direct::{
    AuthorizedPublishTransport, BlobSyncTransport, MAX_PUBLISH_EVENTS_PER_REQUEST,
};
#[cfg(test)]
use chaft_types::{AVATAR_ID_MAX_BYTES, MESSAGE_MARKDOWN_MAX_BYTES, REACTION_TEXT_MAX_BYTES};

const DIRECT_WHOLE_BLOB_SYNC_LIMIT: usize = 4 * 1024 * 1024;
const DIRECT_BLOB_CHUNK_SIZE: usize = 4 * 1024 * 1024;
pub(crate) const DEVICE_KEY_PACKAGE_MAX_LEN: usize = 64 * 1024;
const MAX_WORKSPACE_MEMBER_PAGE_ROWS: usize = 128;
const MAX_WORKSPACE_CHANNEL_PAGE_ROWS: usize = 128;
const MAX_WORKSPACE_CHANNEL_SEARCH_ROWS: usize = 128;
const CONTENT_KEY_ALGORITHM_AES_256_GCM_SIV: &str = "aes-256-gcm-siv";
#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("identity error: {0}")]
    Identity(#[from] IdentityError),
    #[error("event store error: {0}")]
    Store(#[from] StoreError),
    #[error("crypto error: {0}")]
    Crypto(#[from] CryptoError),
    #[error("runtime metadata serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("portable export archive error: {0}")]
    PortableExportArchive(#[from] zip::result::ZipError),
    #[error("portable export destination must be outside Chaft runtime and identity storage")]
    PortableExportDestinationInsideRuntime,
    #[error("portable export destination cannot replace a symbolic link or directory")]
    PortableExportDestinationUnsafe,
    #[error("workspace materialization error: {0}")]
    Core(#[from] CoreError),
    #[error("workspace authorization error: {0}")]
    Authorization(#[from] AuthorizationError),
    #[error("network error: {0}")]
    Net(#[from] NetError),
    #[error("sync error: {0}")]
    Sync(#[from] SyncError),
    #[error("search index error: {0}")]
    Search(#[from] SearchError),
    #[error("media storage error: {0}")]
    Media(#[from] MediaError),
    #[error("MLS error: {0}")]
    Mls(#[from] MlsError),
    #[error("recovery bundle KDF failed: {0}")]
    RecoveryBundleKdf(String),
    #[error("workspace {workspace_id:?} has no local events")]
    WorkspaceHasNoEvents { workspace_id: WorkspaceId },
    #[error("workspace invite {invite_id} was not found")]
    WorkspaceInviteNotFound { invite_id: String },
    #[error("workspace invite {invite_id} is not claimable")]
    WorkspaceInviteNotClaimable { invite_id: String },
    #[error("workspace invite {invite_id} has expired")]
    WorkspaceInviteExpired { invite_id: String },
    #[error("workspace invite {invite_id} has already been claimed")]
    WorkspaceInviteAlreadyClaimed { invite_id: String },
    #[error("workspace invite claim is invalid")]
    InvalidWorkspaceInviteClaim,
    #[error("workspace invite response is invalid")]
    InvalidWorkspaceInviteResponse,
    #[error("message {message_id:?} was not found in workspace {workspace_id:?}")]
    MessageNotFound {
        workspace_id: WorkspaceId,
        message_id: MessageId,
    },
    #[error("event {event_id:?} was not found in workspace {workspace_id:?}")]
    EventNotFound {
        workspace_id: WorkspaceId,
        event_id: EventId,
    },
    #[error(
        "attachment {blob_hash} was not found on message {message_id:?} in workspace {workspace_id:?}"
    )]
    AttachmentNotFound {
        workspace_id: WorkspaceId,
        message_id: MessageId,
        blob_hash: String,
    },
    #[error("attachment blob {blob_hash} is not available in the local blob store")]
    AttachmentBlobMissing { blob_hash: String },
    #[error("attachment {blob_hash} does not include encryption metadata")]
    AttachmentNotEncrypted { blob_hash: String },
    #[error("channel {channel_id:?} was not found in workspace {workspace_id:?}")]
    ChannelNotFound {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    },
    #[error(
        "device {device_id:?} cannot access channel {channel_id:?} in workspace {workspace_id:?}"
    )]
    ChannelAccessDenied {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        device_id: DeviceId,
    },
    #[error("reaction is required")]
    ReactionRequired,
    #[error("message markdown is too large ({actual_bytes} bytes, max {max_bytes})")]
    MessageMarkdownTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("{field} is too large ({actual_bytes} bytes, max {max_bytes})")]
    MetadataFieldTooLarge {
        field: &'static str,
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("{field} is required")]
    MetadataFieldRequired { field: &'static str },
    #[error("search query is too large ({actual_bytes} bytes, max {max_bytes})")]
    SearchQueryTooLarge {
        actual_bytes: usize,
        max_bytes: usize,
    },
    #[error("attachment file is too large ({actual_bytes} bytes, max {max_bytes})")]
    AttachmentFileTooLarge { actual_bytes: u64, max_bytes: u64 },
    #[error("display name is required")]
    DisplayNameRequired,
    #[error("avatar ID is invalid")]
    InvalidAvatarId,
    #[error("device key package protocol is required")]
    DeviceKeyPackageProtocolRequired,
    #[error("device key package bytes are required")]
    DeviceKeyPackageRequired,
    #[error("device key package is too large")]
    DeviceKeyPackageTooLarge,
    #[error("peer endpoint id is required")]
    PeerEndpointIdRequired,
    #[error("peer endpoint is required")]
    PeerEndpointRequired,
    #[error("peer endpoint uses an unsupported P2P route")]
    UnsupportedPeerEndpoint,
    #[error("peer endpoint transport is required")]
    PeerEndpointTransportRequired,
    #[error("peer endpoint transport does not match its route")]
    PeerEndpointTransportMismatch,
    #[error("replica capability metadata requires a backup peer endpoint")]
    ReplicaCapabilityRequiresBackupPeer,
    #[error("peer endpoint list is too large ({actual_count} endpoints, max {max_count})")]
    PeerEndpointListTooLarge {
        actual_count: usize,
        max_count: usize,
    },
    #[error("OpenMLS workspace group already exists for {workspace_id:?}")]
    OpenMlsWorkspaceGroupAlreadyExists { workspace_id: WorkspaceId },
    #[error("OpenMLS workspace group is missing for {workspace_id:?}")]
    OpenMlsWorkspaceGroupMissing { workspace_id: WorkspaceId },
    #[error("no local OpenMLS group state exists for {workspace_id:?}")]
    OpenMlsLocalGroupMissing { workspace_id: WorkspaceId },
    #[error("OpenMLS channel group already exists for {channel_id:?} in {workspace_id:?}")]
    OpenMlsChannelGroupAlreadyExists {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    },
    #[error("OpenMLS channel group is missing for {channel_id:?} in {workspace_id:?}")]
    OpenMlsChannelGroupMissing {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    },
    #[error("only the workspace creator can create its initial OpenMLS group in {workspace_id:?}")]
    OpenMlsWorkspaceGroupCreatorRequired { workspace_id: WorkspaceId },
    #[error(
        "only the channel creator can create its initial OpenMLS group for {channel_id:?} in {workspace_id:?}"
    )]
    OpenMlsChannelGroupCreatorRequired {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    },
    #[error(
        "cannot remove {device_id:?} from workspace {workspace_id:?} while OpenMLS workspace access is active; revoke OpenMLS access first"
    )]
    OpenMlsWorkspaceRevocationPending {
        workspace_id: WorkspaceId,
        device_id: DeviceId,
    },
    #[error(
        "cannot remove {device_id:?} from channel {channel_id:?} while OpenMLS channel access is active; revoke OpenMLS access first"
    )]
    OpenMlsChannelRevocationPending {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        device_id: DeviceId,
    },
    #[error("device key package {key_package_id:?} was not found in workspace {workspace_id:?}")]
    DeviceKeyPackageNotFound {
        workspace_id: WorkspaceId,
        key_package_id: DeviceKeyPackageId,
    },
    #[error(
        "device key package {key_package_id:?} in workspace {workspace_id:?} uses protocol {actual_protocol}, not the OpenMLS key-package protocol"
    )]
    OpenMlsKeyPackageProtocolMismatch {
        workspace_id: WorkspaceId,
        key_package_id: DeviceKeyPackageId,
        actual_protocol: String,
    },
    #[error(
        "OpenMLS key-package credential identity {package_identity} does not match publishing device {publisher_device_id:?}"
    )]
    OpenMlsKeyPackagePublisherMismatch {
        publisher_device_id: DeviceId,
        package_identity: String,
    },
    #[error(
        "OpenMLS key package {key_package_id:?} did not produce its validated identity and reference"
    )]
    OpenMlsKeyPackageValidationMismatch { key_package_id: DeviceKeyPackageId },
    #[error(
        "OpenMLS private key package {key_package_ref} is missing in workspace {workspace_id:?}"
    )]
    OpenMlsPrivateKeyPackageMissing {
        workspace_id: WorkspaceId,
        key_package_ref: String,
    },
    #[error("OpenMLS workspace group invite was not found for {device_id:?} in {workspace_id:?}")]
    OpenMlsWorkspaceGroupInviteNotFound {
        workspace_id: WorkspaceId,
        device_id: DeviceId,
    },
    #[error("OpenMLS channel group invite was not found for {device_id:?} in {channel_id:?}")]
    OpenMlsChannelGroupInviteNotFound {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        device_id: DeviceId,
    },
    #[error("workspace content key is invalid")]
    InvalidWorkspaceKey,
    #[error("workspace key export schema version is unsupported")]
    UnsupportedWorkspaceKeyExport,
    #[error("channel content key is missing for {channel_id:?} in workspace {workspace_id:?}")]
    ChannelKeyMissing {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
    },
    #[error("channel content key is invalid")]
    InvalidChannelKey,
    #[error("channel key export schema version is unsupported")]
    UnsupportedChannelKeyExport,
    #[error("recovery bundle passphrase is required")]
    RecoveryBundlePassphraseRequired,
    #[error("workspace recovery bundle schema or KDF is unsupported")]
    UnsupportedWorkspaceRecoveryBundle,
    #[error("workspace recovery bundle contents do not match bundle metadata")]
    InvalidWorkspaceRecoveryBundle,
    #[error("local secret file passphrase is required")]
    LocalSecretPassphraseRequired,
    #[error("local secret file schema or KDF is unsupported")]
    UnsupportedLocalSecretFile,
    #[error("local secret file contents do not match metadata")]
    InvalidLocalSecretFile,
    #[error("local secret file KDF failed: {0}")]
    LocalSecretKdf(String),
    #[error(
        "content key {key_id} is missing for channel {channel_id:?} in workspace {workspace_id:?}"
    )]
    ContentKeyMissing {
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        key_id: String,
    },
    #[error(
        "local data format version {found_format_version} (min reader {min_reader_version}, last written by {last_writer_app_version}) is newer than this build supports (max {max_supported_version}); please upgrade Chaft"
    )]
    NewerStorageFormat {
        found_format_version: u32,
        min_reader_version: u32,
        max_supported_version: u32,
        last_writer_app_version: String,
    },
    #[error("encrypted backup schema or KDF is unsupported")]
    UnsupportedEncryptedBackup,
    #[error("encrypted backup archive failed integrity verification")]
    InvalidEncryptedBackup,
    #[error("backup restore target directory must be empty")]
    BackupRestoreTargetNotEmpty,
}

impl RuntimeError {
    pub fn is_peer_protocol_error(&self) -> bool {
        matches!(
            self,
            RuntimeError::Net(NetError::Protocol(_))
                | RuntimeError::Sync(SyncError::Net(NetError::Protocol(_)))
        )
    }

    pub fn peer_protocol_error_message(&self) -> Option<String> {
        match self {
            RuntimeError::Net(NetError::Protocol(message))
            | RuntimeError::Sync(SyncError::Net(NetError::Protocol(message))) => {
                Some(format!("protocol error: {message}"))
            }
            _ => None,
        }
    }
}

pub struct LocalRuntime {
    paths: RuntimePaths,
    identity: DeviceIdentity,
    identity_passphrase: Option<Zeroizing<String>>,
    store: EventStore,
}

const IROH_ENDPOINT_SECRET_DERIVATION_CONTEXT: &str = "dev.chaft.iroh-endpoint-secret.v1";
const AUTO_OPENMLS_KEY_PACKAGE_SPARE_COUNT: usize = 4;
const AUTO_OPENMLS_KEY_PACKAGE_MAX_UNUSED: usize = 32;

struct WorkspaceWriteContext {
    events: Vec<SignedEvent>,
    state: WorkspaceState,
    report: MaterializationReport,
    head_event_ids: Vec<EventId>,
}

fn now_unix_ms() -> u64 {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    millis.min(u128::from(u64::MAX)) as u64
}

fn truncate_string_bytes(value: &mut String, max_bytes: usize) {
    if value.len() <= max_bytes {
        return;
    }
    let mut boundary = max_bytes;
    while boundary > 0 && !value.is_char_boundary(boundary) {
        boundary -= 1;
    }
    value.truncate(boundary);
}

fn truncate_string_option_bytes(value: &mut Option<String>, max_bytes: usize) {
    if let Some(value) = value {
        truncate_string_bytes(value, max_bytes);
    }
}

fn truncate_string_list_bytes(values: &mut [String], max_bytes: usize) {
    for value in values {
        truncate_string_bytes(value, max_bytes);
    }
}

fn workspace_openmls_commit_event(event: &SignedEvent) -> Option<(&str, u64, &[u8])> {
    match &event.event.body {
        EventBody::OpenMlsWorkspaceGroupMemberAdded {
            group_id,
            epoch,
            commit,
            ..
        }
        | EventBody::OpenMlsWorkspaceGroupMemberRemoved {
            group_id,
            epoch,
            commit,
            ..
        }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated {
            group_id,
            epoch,
            commit,
            ..
        } => Some((group_id.as_str(), *epoch, commit.as_slice())),
        _ => None,
    }
}

fn channel_openmls_commit_event<'a>(
    event: &'a SignedEvent,
    expected_channel_id: &ChannelId,
) -> Option<(&'a str, u64, &'a [u8])> {
    match &event.event.body {
        EventBody::OpenMlsChannelGroupMemberAdded {
            channel_id,
            group_id,
            epoch,
            commit,
            ..
        }
        | EventBody::OpenMlsChannelGroupMemberRemoved {
            channel_id,
            group_id,
            epoch,
            commit,
            ..
        }
        | EventBody::OpenMlsChannelGroupSelfUpdated {
            channel_id,
            group_id,
            epoch,
            commit,
            ..
        } if channel_id == expected_channel_id => {
            Some((group_id.as_str(), *epoch, commit.as_slice()))
        }
        _ => None,
    }
}

fn is_backup_slice_event(event: &SignedEvent) -> bool {
    matches!(
        &event.event.body,
        EventBody::MessageCreatedEncrypted { .. }
            | EventBody::MessageReplyCreatedEncrypted { .. }
            | EventBody::MessageEditedEncrypted { .. }
            | EventBody::MessageDeleted { .. }
            | EventBody::ReactionAdded { .. }
            | EventBody::ReactionRemoved { .. }
            | EventBody::MemberRemoved { .. }
            | EventBody::ChannelMemberRemoved { .. }
            | EventBody::DeviceProfileUpdated { .. }
            | EventBody::DeviceKeyPackagePublished { .. }
            | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
            | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
            | EventBody::OpenMlsChannelGroupMemberAdded { .. }
            | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
            | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. }
            | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
            | EventBody::ContentKeyEpochPublished { .. }
            | EventBody::ReadMarkerUpdated { .. }
    )
}

fn latest_manual_content_key_id<'a>(
    events: &'a [SignedEvent],
    channel_id: Option<&ChannelId>,
) -> Option<&'a str> {
    events
        .iter()
        .filter_map(|event| match &event.event.body {
            EventBody::ContentKeyEpochPublished {
                scope,
                epoch,
                key_id,
                ..
            } if matches!(
                (scope, channel_id),
                (ContentKeyScope::Workspace, None)
            ) || matches!(
                (scope, channel_id),
                (ContentKeyScope::Channel { channel_id: scope_channel_id }, Some(expected_channel_id))
                    if scope_channel_id == expected_channel_id
            ) => Some((*epoch, key_id.as_str())),
            _ => None,
        })
        .max_by_key(|(epoch, _)| *epoch)
        .map(|(_, key_id)| key_id)
}

impl LocalRuntime {
    pub fn open(
        data_dir: impl AsRef<Path>,
        identity_file: Option<PathBuf>,
    ) -> Result<Self, RuntimeError> {
        Self::open_with_identity_passphrase(data_dir, identity_file, None)
    }

    pub fn open_with_identity_passphrase(
        data_dir: impl AsRef<Path>,
        identity_file: Option<PathBuf>,
        identity_passphrase: Option<&str>,
    ) -> Result<Self, RuntimeError> {
        let paths = RuntimePaths::new(data_dir, identity_file);
        validate_runtime_paths(&paths)?;
        let identity_passphrase = normalize_runtime_identity_passphrase(identity_passphrase)?;
        let prepared_format = storage_format::prepare_and_guard_data_dir(&paths)?;
        fs::create_dir_all(&paths.data_dir)?;
        fs::create_dir_all(&paths.workspace_keys_dir)?;
        let identity = DeviceIdentity::load_or_generate_with_passphrase(
            &paths.identity_file,
            identity_passphrase
                .as_ref()
                .map(|passphrase| passphrase.as_str()),
        )?;
        let store = EventStore::open(&paths.event_store)?;
        pending_commit::reconcile_pending_key_commits(&paths, &store)?;
        storage_format::commit_storage_format_envelope(&paths, &prepared_format)?;

        Ok(Self {
            paths,
            identity,
            identity_passphrase,
            store,
        })
    }

    pub fn storage_format_status(&self) -> Result<StorageFormatStatus, RuntimeError> {
        storage_format::inspect_storage_format_status(&self.paths)
    }

    pub fn prepare_for_upgrade_shutdown(&self) -> Result<(), RuntimeError> {
        self.store.checkpoint_truncate()?;
        Ok(())
    }

    pub fn paths(&self) -> &RuntimePaths {
        &self.paths
    }

    pub fn device_id(&self) -> &DeviceId {
        self.identity.device_id()
    }

    pub fn iroh_endpoint_secret_key_bytes(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new_derive_key(IROH_ENDPOINT_SECRET_DERIVATION_CONTEXT);
        hasher.update(&self.identity.signing_key_bytes());
        *hasher.finalize().as_bytes()
    }

    pub fn list_workspace_member_page(
        &self,
        workspace_id: WorkspaceId,
        start_index: usize,
        limit: usize,
    ) -> Result<WorkspaceMemberPage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let limit = limit.min(MAX_WORKSPACE_MEMBER_PAGE_ROWS);
        let events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        Ok(WorkspaceMemberPage::from_events(
            workspace_id,
            &events,
            start_index,
            limit,
        )?)
    }

    pub fn list_workspace_channel_page(
        &self,
        workspace_id: WorkspaceId,
        start_index: usize,
        limit: usize,
    ) -> Result<WorkspaceChannelPage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let limit = limit.min(MAX_WORKSPACE_CHANNEL_PAGE_ROWS);
        let workspace_key = self.load_workspace_key(&workspace_id)?;
        if workspace_key.is_none() && !self.has_openmls_group_state(&workspace_id) {
            self.read_local_secret_file(
                &self.workspace_key_path(&workspace_id),
                LOCAL_SECRET_KIND_WORKSPACE_KEY,
            )?;
        }
        let raw_events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let events = verified_local_events_for_runtime(&raw_events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&events)?;
        let empty_body_overrides = HashMap::new();
        let raw_page = WorkspaceChannelPage::from_state_report_for_device_and_body_overrides(
            &state,
            &report,
            &raw_events,
            self.identity.device_id(),
            &empty_body_overrides,
            start_index,
            limit,
        );
        let body_override_event_ids = Self::channel_page_body_override_event_ids(&state, &raw_page);
        let body_overrides = self.decrypted_body_overrides_for_event_ids(
            &workspace_id,
            &state,
            workspace_key.as_ref(),
            &body_override_event_ids,
        )?;

        let mut page = WorkspaceChannelPage::from_state_report_for_device_and_body_overrides(
            &state,
            &report,
            &raw_events,
            self.identity.device_id(),
            &body_overrides,
            start_index,
            limit,
        );
        self.annotate_channel_content_readiness(&workspace_id, &mut page.channels)?;
        Ok(page)
    }

    pub fn list_workspace_channel_page_containing(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        limit: usize,
    ) -> Result<WorkspaceChannelPage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_channel_id_reference(&channel_id)?;
        let limit = limit.min(MAX_WORKSPACE_CHANNEL_PAGE_ROWS);
        let workspace_key = self.load_workspace_key(&workspace_id)?;
        if workspace_key.is_none() && !self.has_openmls_group_state(&workspace_id) {
            self.read_local_secret_file(
                &self.workspace_key_path(&workspace_id),
                LOCAL_SECRET_KIND_WORKSPACE_KEY,
            )?;
        }
        let raw_events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let events = verified_local_events_for_runtime(&raw_events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&events)?;
        if !state.channels.contains_key(&channel_id) {
            return Err(RuntimeError::ChannelNotFound {
                workspace_id,
                channel_id,
            });
        }
        if !state.channel_accessible_to(&channel_id, self.identity.device_id()) {
            return Err(RuntimeError::ChannelAccessDenied {
                workspace_id,
                channel_id,
                device_id: self.identity.device_id().clone(),
            });
        }

        let empty_body_overrides = HashMap::new();
        let raw_page =
            WorkspaceChannelPage::from_state_report_for_device_and_body_overrides_containing_channel(
                &state,
                &report,
                &raw_events,
                self.identity.device_id(),
                &empty_body_overrides,
                &channel_id,
                limit,
            )
            .ok_or_else(|| RuntimeError::ChannelNotFound {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            })?;
        let body_override_event_ids = Self::channel_page_body_override_event_ids(&state, &raw_page);
        let body_overrides = self.decrypted_body_overrides_for_event_ids(
            &workspace_id,
            &state,
            workspace_key.as_ref(),
            &body_override_event_ids,
        )?;

        let mut page = WorkspaceChannelPage::from_state_report_for_device_and_body_overrides_containing_channel(
            &state,
            &report,
            &raw_events,
            self.identity.device_id(),
            &body_overrides,
            &channel_id,
            limit,
        )
        .ok_or(RuntimeError::ChannelNotFound {
            workspace_id: workspace_id.clone(),
            channel_id,
        })?;
        self.annotate_channel_content_readiness(&workspace_id, &mut page.channels)?;
        Ok(page)
    }

    pub fn search_workspace_channels(
        &self,
        workspace_id: WorkspaceId,
        query: impl AsRef<str>,
        limit: usize,
    ) -> Result<WorkspaceChannelSearch, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let limit = limit.min(MAX_WORKSPACE_CHANNEL_SEARCH_ROWS);
        let query = query.as_ref().trim().to_owned();
        validate_search_query_size(&query)?;
        if !query_has_channel_search_terms(&query) {
            return Ok(WorkspaceChannelSearch {
                query,
                item_count: 0,
                total_count: 0,
                channels: Vec::new(),
            });
        }

        let workspace_key = self.load_workspace_key(&workspace_id)?;
        if workspace_key.is_none() && !self.has_openmls_group_state(&workspace_id) {
            self.read_local_secret_file(
                &self.workspace_key_path(&workspace_id),
                LOCAL_SECRET_KIND_WORKSPACE_KEY,
            )?;
        }
        let raw_events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let events = verified_local_events_for_runtime(&raw_events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&events)?;
        let empty_body_overrides = HashMap::new();
        let raw_search = WorkspaceChannelSearch::from_state_report_for_device_and_body_overrides(
            &state,
            &report,
            &raw_events,
            self.identity.device_id(),
            &empty_body_overrides,
            &query,
            limit,
        );
        let body_override_event_ids =
            Self::channel_rows_body_override_event_ids(&state, &raw_search.channels);
        let body_overrides = self.decrypted_body_overrides_for_event_ids(
            &workspace_id,
            &state,
            workspace_key.as_ref(),
            &body_override_event_ids,
        )?;

        let mut search = WorkspaceChannelSearch::from_state_report_for_device_and_body_overrides(
            &state,
            &report,
            &raw_events,
            self.identity.device_id(),
            &body_overrides,
            &query,
            limit,
        );
        self.annotate_channel_content_readiness(&workspace_id, &mut search.channels)?;
        Ok(search)
    }

    pub(crate) fn annotate_channel_content_readiness(
        &self,
        workspace_id: &WorkspaceId,
        channels: &mut [ChannelSnapshot],
    ) -> Result<(), RuntimeError> {
        for channel in channels {
            if !channel.is_private {
                channel.local_content_ready = true;
                channel.access_state = "ready".to_owned();
                continue;
            }

            let channel_id = ChannelId(channel.channel_id.clone());
            let ready = self
                .openmls_channel_content_key(workspace_id, &channel_id)?
                .is_some()
                || self.load_channel_key(workspace_id, &channel_id)?.is_some();
            channel.local_content_ready = ready;
            channel.access_state = if ready { "ready" } else { "key_pending" }.to_owned();
        }
        Ok(())
    }

    fn local_openmls_workspace_group_id(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<String>, RuntimeError> {
        let path = self.openmls_workspace_group_path(workspace_id);
        if !path.exists() {
            return Ok(None);
        }
        let bytes =
            self.read_openmls_secret_file(&path, LOCAL_SECRET_KIND_OPENMLS_WORKSPACE_GROUP)?;
        Ok(Some(
            chaft_mls::validate_private_workspace_group_state(&bytes)?.group_id,
        ))
    }

    fn local_openmls_channel_group_id(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
    ) -> Result<Option<String>, RuntimeError> {
        let path = self.openmls_channel_group_path(workspace_id, channel_id);
        if !path.exists() {
            return Ok(None);
        }
        let bytes =
            self.read_openmls_secret_file(&path, LOCAL_SECRET_KIND_OPENMLS_CHANNEL_GROUP)?;
        Ok(Some(
            chaft_mls::validate_private_workspace_group_state(&bytes)?.group_id,
        ))
    }

    pub fn ensure_openmls_device_key_packages(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<Vec<PublishedOpenMlsKeyPackage>, RuntimeError> {
        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        if !state.members.contains_key(self.identity.device_id()) {
            return Ok(Vec::new());
        }

        let index = OpenMlsAutoProvisionIndex::from_events(&events);
        let pending_private_group_count = state
            .channels
            .values()
            .filter(|channel| {
                channel.is_private
                    && state.channel_accessible_to(&channel.channel_id, self.identity.device_id())
                    && private_channel_creator_device_id_from_events(&events, &channel.channel_id)
                        .as_ref()
                        != Some(self.identity.device_id())
                    && !index
                        .channel_group_has_device(&channel.channel_id, self.identity.device_id())
            })
            .count();
        let desired_unused = AUTO_OPENMLS_KEY_PACKAGE_SPARE_COUNT
            .saturating_add(pending_private_group_count)
            .min(AUTO_OPENMLS_KEY_PACKAGE_MAX_UNUSED);

        let usable_unused = events
            .iter()
            .filter_map(|event| match &event.event.body {
                EventBody::DeviceKeyPackagePublished {
                    key_package_id,
                    protocol,
                    key_package,
                } if event.event.author_device_id == *self.identity.device_id()
                    && protocol == OPENMLS_KEY_PACKAGE_PROTOCOL
                    && !index.key_package_is_used(key_package_id) =>
                {
                    Some(key_package)
                }
                _ => None,
            })
            .filter(|key_package| {
                let Ok(public) = chaft_mls::validate_key_package(key_package) else {
                    return false;
                };
                if public.identity != self.identity.device_id().0 {
                    return false;
                }
                let private_bundle_path =
                    self.openmls_key_package_path(&workspace_id, &public.key_package_ref);
                let Ok(private_bundle) = self.read_openmls_secret_file(
                    &private_bundle_path,
                    LOCAL_SECRET_KIND_OPENMLS_KEY_PACKAGE,
                ) else {
                    return false;
                };
                let Ok(private) = chaft_mls::validate_private_key_package_bundle(&private_bundle)
                else {
                    return false;
                };
                private == public
            })
            .count();

        let mut published = Vec::with_capacity(desired_unused.saturating_sub(usable_unused));
        for _ in usable_unused..desired_unused {
            published.push(self.publish_openmls_device_key_package(workspace_id.clone())?);
        }
        Ok(published)
    }

    fn auto_add_openmls_workspace_member_if_ready(
        &self,
        workspace_id: &WorkspaceId,
        device_id: &DeviceId,
    ) -> Option<AddedOpenMlsWorkspaceGroupMember> {
        let events = self.materialized_workspace_events(workspace_id).ok()?;
        let mut index = OpenMlsAutoProvisionIndex::from_events(&events);
        self.auto_add_openmls_workspace_member_if_ready_with_index(
            workspace_id,
            device_id,
            &mut index,
        )
    }

    fn auto_add_openmls_workspace_member_if_ready_with_index(
        &self,
        workspace_id: &WorkspaceId,
        device_id: &DeviceId,
        index: &mut OpenMlsAutoProvisionIndex,
    ) -> Option<AddedOpenMlsWorkspaceGroupMember> {
        if device_id == self.identity.device_id() {
            return None;
        }
        if index.workspace_device_is_revoked(device_id) {
            return None;
        }
        let local_group_id = self.local_openmls_workspace_group_id(workspace_id).ok()??;
        if index.workspace_group_has_device_in_group(&local_group_id, device_id) {
            return None;
        }

        let key_package_id = index.latest_unused_key_package_id_for_device(device_id)?;
        let added = self
            .add_openmls_workspace_group_member(workspace_id.clone(), key_package_id)
            .ok()?;
        index.mark_workspace_group_member_added(
            &added.group_id,
            &added.invitee_device_id,
            &added.invitee_key_package_id,
        );
        Some(added)
    }

    fn openmls_channel_member_provisioning_outcome_with_index(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        device_id: &DeviceId,
        index: &mut OpenMlsAutoProvisionIndex,
    ) -> ChannelAccessProvisioningOutcome {
        let mut outcome = ChannelAccessProvisioningOutcome {
            channel_id: channel_id.0.clone(),
            member_device_id: device_id.0.clone(),
            provisioning_state: ChannelAccessProvisioningState::Ready,
            event_id: None,
            openmls_epoch: None,
            openmls_member_count: None,
            provisioning_error: None,
        };
        if device_id == self.identity.device_id() {
            return outcome;
        }
        if index.channel_device_is_revoked(channel_id, device_id) {
            outcome.provisioning_state = ChannelAccessProvisioningState::RevocationPending;
            return outcome;
        }
        let local_group_id = match self.local_openmls_channel_group_id(workspace_id, channel_id) {
            Ok(Some(group_id)) => group_id,
            Ok(None) => {
                outcome.provisioning_state = ChannelAccessProvisioningState::GroupPending;
                return outcome;
            }
            Err(error) => {
                outcome.provisioning_state = ChannelAccessProvisioningState::Failed;
                outcome.provisioning_error = Some(error.to_string());
                return outcome;
            }
        };
        if index.channel_group_has_device_in_group(channel_id, &local_group_id, device_id) {
            return outcome;
        }
        if !self
            .openmls_channel_group_path(workspace_id, channel_id)
            .exists()
        {
            outcome.provisioning_state = ChannelAccessProvisioningState::GroupPending;
            return outcome;
        }

        let Some(key_package_id) = index.latest_unused_key_package_id_for_device(device_id) else {
            outcome.provisioning_state = ChannelAccessProvisioningState::KeyPackagePending;
            return outcome;
        };
        match self.add_openmls_channel_group_member(
            workspace_id.clone(),
            channel_id.clone(),
            key_package_id,
        ) {
            Ok(added) => {
                index.mark_channel_group_member_added(
                    &added.channel_id,
                    &added.group_id,
                    &added.invitee_device_id,
                    &added.invitee_key_package_id,
                );
                outcome.provisioning_state = ChannelAccessProvisioningState::MlsWelcomePublished;
                outcome.event_id = Some(added.event_id);
                outcome.openmls_epoch = Some(added.epoch);
                outcome.openmls_member_count = Some(added.member_count);
            }
            Err(error) => {
                outcome.provisioning_state = ChannelAccessProvisioningState::Failed;
                outcome.provisioning_error = Some(error.to_string());
            }
        }
        outcome
    }

    fn auto_provision_openmls_workspace_members(&self, workspace_id: &WorkspaceId) -> Vec<String> {
        if !self.openmls_workspace_group_path(workspace_id).exists() {
            return Vec::new();
        }

        let Ok(events) = self.materialized_workspace_events(workspace_id) else {
            return Vec::new();
        };
        let mut state = WorkspaceState::new(workspace_id.clone());
        if state.apply_batch(&events).is_err() {
            return Vec::new();
        }
        let Some(_) = state.members.get(self.identity.device_id()) else {
            return Vec::new();
        };
        if workspace_creator_device_id_from_events(&events).as_ref()
            != Some(self.identity.device_id())
        {
            return Vec::new();
        }

        let mut provision_index = OpenMlsAutoProvisionIndex::from_events(&events);
        let mut device_ids = state.members.keys().cloned().collect::<Vec<_>>();
        device_ids.sort_by(|left, right| left.0.cmp(&right.0));

        device_ids
            .into_iter()
            .filter_map(|device_id| {
                self.auto_add_openmls_workspace_member_if_ready_with_index(
                    workspace_id,
                    &device_id,
                    &mut provision_index,
                )
                .map(|added| added.event_id)
            })
            .collect()
    }

    fn auto_provision_openmls_channel_members(
        &self,
        workspace_id: &WorkspaceId,
        events: &[SignedEvent],
    ) -> Result<(Vec<String>, Vec<ProvisionedOpenMlsChannelMembers>), RuntimeError> {
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(events)?;
        let mut provision_index = OpenMlsAutoProvisionIndex::from_events(events);
        let mut channel_ids = state
            .channels
            .values()
            .filter(|channel| channel.is_private)
            .map(|channel| channel.channel_id.clone())
            .filter(|channel_id| {
                let local_is_creator =
                    private_channel_creator_device_id_from_events(events, channel_id).as_ref()
                        == Some(self.identity.device_id());
                local_is_creator
                    && state.channel_accessible_to(channel_id, self.identity.device_id())
            })
            .collect::<Vec<_>>();
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));

        let mut created_channel_group_ids = Vec::new();
        let mut provisioned = Vec::new();
        for channel_id in channel_ids {
            let mut device_ids =
                current_private_channel_member_ids_from_events(events, &channel_id)
                    .into_iter()
                    .map(DeviceId)
                    .filter(|device_id| device_id != self.identity.device_id())
                    .collect::<Vec<_>>();
            device_ids.sort_by(|left, right| left.0.cmp(&right.0));

            let group_path = self.openmls_channel_group_path(workspace_id, &channel_id);
            if device_ids.is_empty() {
                if !group_path.exists() && !provision_index.channel_group_has_events(&channel_id) {
                    self.create_openmls_channel_group(workspace_id.clone(), channel_id.clone())?;
                    created_channel_group_ids.push(channel_id.0.clone());
                }
                continue;
            }

            if !group_path.exists() {
                if provision_index.channel_group_has_events(&channel_id) {
                    provisioned.push(ProvisionedOpenMlsChannelMembers {
                        channel_id: channel_id.0.clone(),
                        event_ids: Vec::new(),
                        outcomes: device_ids
                            .into_iter()
                            .map(|device_id| ChannelAccessProvisioningOutcome {
                                channel_id: channel_id.0.clone(),
                                member_device_id: device_id.0,
                                provisioning_state: ChannelAccessProvisioningState::Failed,
                                event_id: None,
                                openmls_epoch: None,
                                openmls_member_count: None,
                                provisioning_error: Some(
                                    "local private-room MLS state is missing".to_owned(),
                                ),
                            })
                            .collect(),
                    });
                    continue;
                }

                let missing_package_device_ids = device_ids
                    .iter()
                    .filter(|device_id| {
                        provision_index
                            .latest_unused_key_package_id_for_device(device_id)
                            .is_none()
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                if !missing_package_device_ids.is_empty() {
                    provisioned.push(ProvisionedOpenMlsChannelMembers {
                        channel_id: channel_id.0.clone(),
                        event_ids: Vec::new(),
                        outcomes: missing_package_device_ids
                            .into_iter()
                            .map(|device_id| ChannelAccessProvisioningOutcome {
                                channel_id: channel_id.0.clone(),
                                member_device_id: device_id.0,
                                provisioning_state:
                                    ChannelAccessProvisioningState::KeyPackagePending,
                                event_id: None,
                                openmls_epoch: None,
                                openmls_member_count: None,
                                provisioning_error: None,
                            })
                            .collect(),
                    });
                    continue;
                }

                if let Err(error) =
                    self.create_openmls_channel_group(workspace_id.clone(), channel_id.clone())
                {
                    provisioned.push(ProvisionedOpenMlsChannelMembers {
                        channel_id: channel_id.0.clone(),
                        event_ids: Vec::new(),
                        outcomes: device_ids
                            .into_iter()
                            .map(|device_id| ChannelAccessProvisioningOutcome {
                                channel_id: channel_id.0.clone(),
                                member_device_id: device_id.0,
                                provisioning_state: ChannelAccessProvisioningState::Failed,
                                event_id: None,
                                openmls_epoch: None,
                                openmls_member_count: None,
                                provisioning_error: Some(error.to_string()),
                            })
                            .collect(),
                    });
                    continue;
                }
                created_channel_group_ids.push(channel_id.0.clone());
            }

            let outcomes = device_ids
                .into_iter()
                .map(|device_id| {
                    self.openmls_channel_member_provisioning_outcome_with_index(
                        workspace_id,
                        &channel_id,
                        &device_id,
                        &mut provision_index,
                    )
                })
                .collect::<Vec<_>>();
            let event_ids = outcomes
                .iter()
                .filter_map(|outcome| outcome.event_id.clone())
                .collect::<Vec<_>>();

            if !outcomes.is_empty() {
                provisioned.push(ProvisionedOpenMlsChannelMembers {
                    channel_id: channel_id.0,
                    event_ids,
                    outcomes,
                });
            }
        }

        Ok((created_channel_group_ids, provisioned))
    }

    fn materialized_workspace_events(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<SignedEvent>, RuntimeError> {
        Ok(self
            .materialized_workspace_events_with_gaps(workspace_id)?
            .0)
    }

    fn materialized_workspace_events_with_gaps(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<(Vec<SignedEvent>, Vec<PulledWorkspaceGap>), RuntimeError> {
        validate_workspace_id_reference(workspace_id)?;
        let events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let events = verified_local_events_for_runtime(&events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&events)?;
        let mut events_by_id = events
            .iter()
            .cloned()
            .map(|event| (event.event_id.clone(), event))
            .collect::<HashMap<_, _>>();

        let applied_events = report
            .applied_events
            .into_iter()
            .filter_map(|event_id| events_by_id.remove(&event_id))
            .collect();
        let gaps = report
            .gaps
            .into_iter()
            .map(|gap| PulledWorkspaceGap {
                event_id: gap.event_id.0,
                missing_parent_ids: gap
                    .missing_parent_ids
                    .into_iter()
                    .map(|event_id| event_id.0)
                    .collect(),
            })
            .collect();

        Ok((applied_events, gaps))
    }

    fn content_key_for_local_write_in_state(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        state: &WorkspaceState,
        events: &[SignedEvent],
    ) -> Result<ResolvedContentKey, RuntimeError> {
        let channel = state.channels.get(channel_id).ok_or_else(|| {
            RuntimeError::Authorization(AuthorizationError::ChannelNotFound {
                channel_id: channel_id.clone(),
            })
        })?;

        if channel.is_private {
            if !state.channel_accessible_to(channel_id, self.identity.device_id()) {
                return Err(RuntimeError::Authorization(
                    AuthorizationError::PrivateChannelAccessDenied {
                        channel_id: channel_id.clone(),
                        device_id: self.identity.device_id().clone(),
                    },
                ));
            }
            if let Some(content_key) = self.openmls_channel_content_key(workspace_id, channel_id)? {
                return Ok(content_key);
            }
            let channel_key = self.load_channel_key(workspace_id, channel_id)?;
            let channel_key = channel_key.ok_or_else(|| RuntimeError::ChannelKeyMissing {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            })?;
            if latest_manual_content_key_id(events, Some(channel_id))
                .is_some_and(|key_id| key_id != channel_key.key_id)
            {
                return Err(RuntimeError::ChannelKeyMissing {
                    workspace_id: workspace_id.clone(),
                    channel_id: channel_id.clone(),
                });
            }
            return Ok(channel_key.into());
        }

        if let Some(content_key) = self.openmls_workspace_content_key(workspace_id)? {
            return Ok(content_key);
        }
        let workspace_key = self
            .load_workspace_key(workspace_id)?
            .ok_or(RuntimeError::InvalidWorkspaceKey)?;
        if latest_manual_content_key_id(events, None)
            .is_some_and(|key_id| key_id != workspace_key.key_id)
        {
            return Err(RuntimeError::InvalidWorkspaceKey);
        }
        Ok(workspace_key.into())
    }

    fn content_key_for_materialized_payload(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        state: &WorkspaceState,
        workspace_key: Option<&WorkspaceKey>,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let Some(channel) = state.channels.get(channel_id) else {
            return Ok(None);
        };
        if channel.is_private {
            if let Some(openmls_key) =
                self.openmls_channel_content_key_for_key_id(workspace_id, channel_id, key_id)?
            {
                return Ok(Some(openmls_key));
            }
            return self
                .load_channel_key(workspace_id, channel_id)
                .map(|key| key.and_then(|key| key.resolve_content_key(key_id)));
        }

        if let Some(openmls_key) =
            self.openmls_workspace_content_key_for_key_id(workspace_id, key_id)?
        {
            return Ok(Some(openmls_key));
        }

        Ok(workspace_key.and_then(|key| key.resolve_content_key(key_id)))
    }

    fn openmls_workspace_content_key(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_workspace_group_path(workspace_id);
        self.openmls_group_content_key(&private_group_state_path)
    }

    fn openmls_channel_content_key(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_channel_group_path(workspace_id, channel_id);
        self.openmls_group_content_key(&private_group_state_path)
    }

    fn openmls_workspace_content_key_for_key_id(
        &self,
        workspace_id: &WorkspaceId,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_workspace_group_path(workspace_id);
        self.openmls_group_content_key_for_key_id(&private_group_state_path, key_id)
    }

    fn openmls_channel_content_key_for_key_id(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let private_group_state_path = self.openmls_channel_group_path(workspace_id, channel_id);
        self.openmls_group_content_key_for_key_id(&private_group_state_path, key_id)
    }

    fn openmls_group_content_key(
        &self,
        private_group_state_path: &Path,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let Some(private_group_state) = self.read_optional_openmls_secret_file(
            private_group_state_path,
            openmls_group_secret_kind(private_group_state_path),
        )?
        else {
            return Ok(None);
        };
        let exported = chaft_mls::export_group_content_key(&private_group_state)?;
        let content_key = content_key_from_mls_export(&exported.content_key)?;

        Ok(Some(ResolvedContentKey::new(
            exported.key_id.clone(),
            content_key,
        )))
    }

    fn openmls_group_content_key_for_key_id(
        &self,
        private_group_state_path: &Path,
        key_id: &str,
    ) -> Result<Option<ResolvedContentKey>, RuntimeError> {
        let Some(private_group_state) = self.read_optional_openmls_secret_file(
            private_group_state_path,
            openmls_group_secret_kind(private_group_state_path),
        )?
        else {
            return Ok(None);
        };
        let Some(exported) =
            chaft_mls::export_group_content_key_for_key_id(&private_group_state, key_id)?
        else {
            return Ok(None);
        };
        let content_key = content_key_from_mls_export(&exported.content_key)?;

        Ok(Some(ResolvedContentKey::new(
            exported.key_id.clone(),
            content_key,
        )))
    }

    fn has_openmls_group_state(&self, workspace_id: &WorkspaceId) -> bool {
        self.openmls_workspace_group_path(workspace_id).exists()
            || self
                .openmls_channel_groups_dir(workspace_id)
                .read_dir()
                .map(|mut entries| entries.next().is_some())
                .unwrap_or(false)
    }

    fn local_openmls_channel_group_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let channel_groups_dir = self.openmls_channel_groups_dir(workspace_id);
        if !channel_groups_dir.exists() {
            return Ok(Vec::new());
        }

        let mut channel_ids = Vec::new();
        for entry in channel_groups_dir.read_dir()? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let path = entry.path();
            let Some(file_stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if file_stem.is_empty() {
                continue;
            }
            channel_ids.push(ChannelId(file_stem.to_owned()));
        }
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));
        channel_ids.dedup_by(|left, right| left.0 == right.0);
        Ok(channel_ids)
    }

    fn local_updatable_openmls_channel_group_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        let mut channel_ids = state
            .channels
            .values()
            .filter(|channel| {
                channel.is_private
                    && state.channel_accessible_to(&channel.channel_id, self.identity.device_id())
                    && self
                        .openmls_channel_group_path(workspace_id, &channel.channel_id)
                        .exists()
            })
            .map(|channel| channel.channel_id.clone())
            .collect::<Vec<_>>();
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(channel_ids)
    }

    fn joinable_openmls_channel_group_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut channel_ids = BTreeSet::new();
        for event in events {
            let EventBody::OpenMlsChannelGroupMemberAdded {
                channel_id,
                invitee_device_id,
                ..
            } = event.event.body
            else {
                continue;
            };
            if invitee_device_id != *self.identity.device_id() {
                continue;
            }
            if self
                .openmls_channel_group_path(workspace_id, &channel_id)
                .exists()
            {
                continue;
            }
            channel_ids.insert(channel_id.0);
        }
        Ok(channel_ids.into_iter().map(ChannelId).collect())
    }

    fn local_private_channel_key_ids(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<Vec<ChannelId>, RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        let mut channel_ids = state
            .channels
            .values()
            .filter(|channel| {
                channel.is_private
                    && self
                        .channel_key_path(workspace_id, &channel.channel_id)
                        .exists()
            })
            .map(|channel| channel.channel_id.clone())
            .collect::<Vec<_>>();
        channel_ids.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(channel_ids)
    }

    fn message_channel_id_from_state(
        state: &WorkspaceState,
        workspace_id: &WorkspaceId,
        message_id: &MessageId,
    ) -> Result<ChannelId, RuntimeError> {
        Ok(
            Self::message_view_from_state(state, workspace_id, message_id)?
                .channel_id
                .clone(),
        )
    }

    fn message_view_from_state<'a>(
        state: &'a WorkspaceState,
        workspace_id: &WorkspaceId,
        message_id: &MessageId,
    ) -> Result<&'a MessageView, RuntimeError> {
        validate_message_id_reference(message_id)?;
        state
            .messages
            .get(message_id)
            .ok_or_else(|| RuntimeError::MessageNotFound {
                workspace_id: workspace_id.clone(),
                message_id: message_id.clone(),
            })
    }

    fn message_attachment_from_state(
        state: &WorkspaceState,
        device_id: &DeviceId,
        workspace_id: &WorkspaceId,
        message_id: &MessageId,
        attachment_selector: &str,
    ) -> Result<(ChannelId, AttachmentRef, usize), RuntimeError> {
        validate_message_id_reference(message_id)?;
        let message =
            state
                .messages
                .get(message_id)
                .ok_or_else(|| RuntimeError::MessageNotFound {
                    workspace_id: workspace_id.clone(),
                    message_id: message_id.clone(),
                })?;
        if !state.channel_accessible_to(&message.channel_id, device_id) {
            return Err(RuntimeError::ChannelAccessDenied {
                workspace_id: workspace_id.clone(),
                channel_id: message.channel_id.clone(),
                device_id: device_id.clone(),
            });
        }
        let (attachment_index, attachment) = message
            .attachments
            .iter()
            .enumerate()
            .find(|(_, attachment)| {
                !attachment.attachment_id.is_empty()
                    && attachment.attachment_id == attachment_selector
            })
            .or_else(|| {
                message
                    .attachments
                    .iter()
                    .enumerate()
                    .find(|(_, attachment)| attachment.blob_hash == attachment_selector)
            })
            .ok_or_else(|| RuntimeError::AttachmentNotFound {
                workspace_id: workspace_id.clone(),
                message_id: message_id.clone(),
                blob_hash: attachment_selector.to_owned(),
            })?;

        Ok((
            message.channel_id.clone(),
            attachment.clone(),
            attachment_index,
        ))
    }

    fn latest_channel_read_event_id_from_context(
        context: &WorkspaceWriteContext,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
    ) -> Result<EventId, RuntimeError> {
        validate_channel_id_reference(channel_id)?;
        if !context.state.channels.contains_key(channel_id) {
            return Err(RuntimeError::ChannelNotFound {
                workspace_id: workspace_id.clone(),
                channel_id: channel_id.clone(),
            });
        }

        for event_id in context.report.applied_events.iter().rev() {
            let Some(event) = context
                .events
                .iter()
                .find(|event| event.event_id == *event_id)
            else {
                continue;
            };
            match &event.event.body {
                EventBody::MessageCreated { .. }
                | EventBody::MessageCreatedEncrypted { .. }
                | EventBody::MessageReplyCreated { .. }
                | EventBody::MessageReplyCreatedEncrypted { .. }
                    if event.event.channel_id.as_ref() == Some(channel_id) =>
                {
                    return Ok(event_id.clone());
                }
                EventBody::ChannelCreated {
                    channel_id: created_channel_id,
                    ..
                } if created_channel_id == channel_id => {
                    return Ok(event_id.clone());
                }
                EventBody::DirectMessageChannelCreated {
                    channel_id: created_channel_id,
                    ..
                } if created_channel_id == channel_id => {
                    return Ok(event_id.clone());
                }
                _ => {}
            }
        }

        Err(RuntimeError::ChannelNotFound {
            workspace_id: workspace_id.clone(),
            channel_id: channel_id.clone(),
        })
    }

    fn channel_is_read_through_in_state(
        state: &WorkspaceState,
        device_id: &DeviceId,
        channel_id: &ChannelId,
        read_through_event_id: &EventId,
    ) -> bool {
        state
            .read_markers
            .get(device_id)
            .and_then(|channels| channels.get(channel_id))
            == Some(read_through_event_id)
    }

    fn workspace_write_context(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<WorkspaceWriteContext, RuntimeError> {
        validate_workspace_id_reference(workspace_id)?;
        let raw_events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        if raw_events.is_empty() {
            return Err(RuntimeError::WorkspaceHasNoEvents {
                workspace_id: workspace_id.clone(),
            });
        }

        let verified_events = verified_local_events_for_runtime(&raw_events);
        Self::workspace_write_context_from_materialized_events(workspace_id, verified_events)
    }

    fn materialized_workspace_write_context(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<WorkspaceWriteContext, RuntimeError> {
        validate_workspace_id_reference(workspace_id)?;
        let raw_events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let verified_events = verified_local_events_for_runtime(&raw_events);
        Self::workspace_write_context_from_materialized_events(workspace_id, verified_events)
    }

    fn workspace_write_context_from_materialized_events(
        workspace_id: &WorkspaceId,
        verified_events: Cow<'_, [SignedEvent]>,
    ) -> Result<WorkspaceWriteContext, RuntimeError> {
        validate_workspace_id_reference(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&verified_events)?;
        if report.applied_events.is_empty() {
            return Err(RuntimeError::WorkspaceHasNoEvents {
                workspace_id: workspace_id.clone(),
            });
        }

        let mut events_by_id = verified_events
            .iter()
            .cloned()
            .map(|event| (event.event_id.clone(), event))
            .collect::<HashMap<_, _>>();
        let events = report
            .applied_events
            .iter()
            .filter_map(|event_id| events_by_id.remove(event_id))
            .collect::<Vec<_>>();
        let head_event_ids = Self::workspace_head_event_ids_from_materialization(&events, &report);

        Ok(WorkspaceWriteContext {
            events,
            state,
            report,
            head_event_ids,
        })
    }

    fn workspace_head_event_ids_from_materialization(
        events: &[SignedEvent],
        report: &MaterializationReport,
    ) -> Vec<EventId> {
        let applied_event_ids = report
            .applied_events
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut referenced_parent_ids = BTreeSet::new();
        for event in events
            .iter()
            .filter(|event| applied_event_ids.contains(&event.event_id))
        {
            referenced_parent_ids.extend(
                event
                    .event
                    .parents
                    .iter()
                    .filter(|parent_id| applied_event_ids.contains(parent_id))
                    .cloned(),
            );
        }
        let heads = report
            .applied_events
            .iter()
            .filter(|event_id| !referenced_parent_ids.contains(event_id))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();

        if heads.is_empty() {
            return vec![
                report
                    .applied_events
                    .last()
                    .expect("applied events is not empty")
                    .clone(),
            ];
        }

        heads
    }

    fn require_local_channel_access(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
    ) -> Result<(), RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        self.require_local_channel_access_in_state(&state, channel_id)
    }

    fn require_local_channel_access_in_state(
        &self,
        state: &WorkspaceState,
        channel_id: &ChannelId,
    ) -> Result<(), RuntimeError> {
        if !state.channels.contains_key(channel_id) {
            return Err(AuthorizationError::ChannelNotFound {
                channel_id: channel_id.clone(),
            }
            .into());
        }
        if !state.channel_accessible_to(channel_id, self.identity.device_id()) {
            return Err(AuthorizationError::PrivateChannelAccessDenied {
                channel_id: channel_id.clone(),
                device_id: self.identity.device_id().clone(),
            }
            .into());
        }
        Ok(())
    }

    fn require_workspace_admin(
        &self,
        workspace_id: &WorkspaceId,
        action: &'static str,
    ) -> Result<(), RuntimeError> {
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        self.require_workspace_admin_in_state(&state, action)
    }

    fn require_workspace_admin_in_state(
        &self,
        state: &WorkspaceState,
        action: &'static str,
    ) -> Result<(), RuntimeError> {
        let role = state
            .members
            .get(self.identity.device_id())
            .map(|member| member.role)
            .ok_or_else(|| AuthorizationError::NotAMember {
                device_id: self.identity.device_id().clone(),
            })?;

        if matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin) {
            Ok(())
        } else {
            Err(AuthorizationError::InsufficientRole { role, action }.into())
        }
    }

    fn sign_authorize_and_append(&self, event: SignableEvent) -> Result<SignedEvent, RuntimeError> {
        let history = self
            .store
            .list_parseable_events_for_workspace(&event.workspace_id.0)?;
        self.sign_authorize_and_append_with_history(event, &history)
    }

    fn sign_authorize_and_append_with_history(
        &self,
        event: SignableEvent,
        history: &[SignedEvent],
    ) -> Result<SignedEvent, RuntimeError> {
        let signed = self.identity.sign_event(event);
        authorize_event_with_history(history, &signed)?;
        self.store.append_event(&signed)?;
        Ok(signed)
    }

    fn sign_authorize_save_key_and_append_with_history<F>(
        &self,
        event: SignableEvent,
        history: &[SignedEvent],
        target_key_path: &Path,
        save_key: F,
    ) -> Result<SignedEvent, RuntimeError>
    where
        F: FnOnce(&Self) -> Result<(), RuntimeError>,
    {
        let signed = self.identity.sign_event(event);
        authorize_event_with_history(history, &signed)?;
        let guard = pending_commit::PendingKeyCommitGuard::begin(
            &self.paths,
            &signed.event_id,
            target_key_path,
        )?;
        if let Err(error) = save_key(self) {
            guard.rollback();
            return Err(error);
        }
        if let Err(error) = self.store.append_event(&signed) {
            guard.rollback();
            return Err(error.into());
        }
        guard.commit();
        Ok(signed)
    }
}

fn verified_local_events_for_runtime(events: &[SignedEvent]) -> Cow<'_, [SignedEvent]> {
    let mut verified_events = Vec::new();
    let mut found_invalid = false;

    for (index, event) in events.iter().enumerate() {
        let invalid_self_contained_signature =
            !event.author_public_key.is_empty() && verify_self_contained_event(event).is_err();
        if invalid_self_contained_signature {
            if !found_invalid {
                verified_events.extend_from_slice(&events[..index]);
                found_invalid = true;
            }
        } else if found_invalid {
            verified_events.push(event.clone());
        }
    }

    if found_invalid {
        Cow::Owned(verified_events)
    } else {
        Cow::Borrowed(events)
    }
}

#[cfg(test)]
mod tests;
