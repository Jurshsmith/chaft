use chaft_core::{AuthorizationError, CoreError};
use chaft_crypto::CryptoError;
use chaft_identity::IdentityError;
use chaft_media::MediaError;
use chaft_mls::MlsError;
use chaft_net::NetError;
use chaft_search::SearchError;
use chaft_store::StoreError;
use chaft_sync::SyncError;
use chaft_types::{ChannelId, DeviceId, DeviceKeyPackageId, EventId, MessageId, WorkspaceId};
use thiserror::Error;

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
    #[error(
        "Teammates can only complete Member invites in workspaces without advanced MLS access. Create an inviter-served invite instead."
    )]
    WorkspacePeerInviteUnsupported,
    #[error("workspace invite {invite_id} has expired")]
    WorkspaceInviteExpired { invite_id: String },
    #[error("workspace invite {invite_id} has already been claimed")]
    WorkspaceInviteAlreadyClaimed { invite_id: String },
    #[error("workspace invite claim is invalid")]
    InvalidWorkspaceInviteClaim,
    #[error("workspace invite response is invalid")]
    InvalidWorkspaceInviteResponse,
    #[error("This device or its role changed. Review the member before granting ownership.")]
    WorkspaceOwnerCandidateChanged,
    #[error("This ownership change is no longer available. Sync the workspace and try again.")]
    WorkspaceOwnerGrantUnavailable,
    #[error(
        "This acknowledgement does not match the selected workspace and device. Ask the recipient to copy it again."
    )]
    WorkspaceOwnerReceiptInvalid,
    #[error("Only the current primary owner can propose or complete this transfer.")]
    WorkspacePrimaryOwnerRequired,
    #[error(
        "Review the recipient’s signed co-owner acknowledgement before completing this transfer."
    )]
    WorkspacePrimaryTransferReceiptRequired,
    #[error("There are fewer active guardians than the workspace policy requires.")]
    WorkspacePrimaryTransferGuardiansUnavailable,
    #[error(
        "This primary ownership proposal changed, expired, or no longer matches the selected device. Sync and review the current proposal."
    )]
    WorkspacePrimaryTransferProposalUnavailable,
    #[error("Transfer primary ownership before requesting removal of this device.")]
    WorkspacePrimaryOwnerCannotDepart,
    #[error("Only the primary owner can delete this workspace.")]
    WorkspaceDeletionPrimaryOwnerRequired,
    #[error("Only the current primary owner can review a device departure.")]
    WorkspaceDepartureOwnerRequired,
    #[error("This request does not contain a valid signature for this workspace.")]
    WorkspaceDepartureInvalid,
    #[error("This request has expired. Ask the teammate to copy a new request.")]
    WorkspaceDepartureExpired,
    #[error(
        "The device’s membership or primary owner changed. Ask the teammate to copy a new request."
    )]
    WorkspaceDepartureChanged,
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
    #[error("This file cannot be previewed. Save a copy to open it.")]
    AttachmentPreviewUnavailable,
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
    #[error("encrypted backup destination must be outside Chaft runtime and identity storage")]
    BackupDestinationInsideRuntime,
    #[error("encrypted backup destination cannot replace a symbolic link or directory")]
    BackupDestinationUnsafe,
    #[error("backup restore target directory must be empty")]
    BackupRestoreTargetNotEmpty,
    #[error("update policy error: {0}")]
    UpdatePolicy(String),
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
