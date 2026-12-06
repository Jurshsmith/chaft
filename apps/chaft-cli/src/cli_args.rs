use std::path::PathBuf;

use chaft_types::{
    WorkspaceAccessPolicy, WorkspaceInviteResolution, WorkspaceJoinRequestResolution, WorkspaceRole,
};
use clap::{Parser, Subcommand, ValueEnum};

use crate::secret_input::Secret;

#[derive(Debug, Parser)]
#[command(name = "chaft", version)]
#[command(about = "Developer CLI for the Chaft local-first runtime")]
pub(crate) struct Cli {
    #[arg(long, global = true, default_value = "./data/chaft-cli")]
    pub(crate) data_dir: PathBuf,

    #[arg(long, global = true)]
    pub(crate) identity_file: Option<PathBuf>,

    #[arg(
        long,
        global = true,
        hide = true,
        conflicts_with_all = [
            "identity_passphrase_prompt",
            "identity_passphrase_stdin",
            "identity_passphrase_file"
        ]
    )]
    pub(crate) identity_passphrase: Option<Secret>,

    #[arg(
        long,
        global = true,
        conflicts_with_all = ["identity_passphrase_stdin", "identity_passphrase_file"]
    )]
    pub(crate) identity_passphrase_prompt: bool,

    #[arg(long, global = true, conflicts_with = "identity_passphrase_file")]
    pub(crate) identity_passphrase_stdin: bool,

    #[arg(long, global = true)]
    pub(crate) identity_passphrase_file: Option<PathBuf>,

    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    DeviceId,
    Paths,
    ListWorkspaces,
    InitWorkspace {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "general")]
        channel: String,
        #[arg(long, value_enum, default_value_t = CliWorkspaceAccessPolicy::InviteOnly)]
        access_policy: CliWorkspaceAccessPolicy,
    },
    UpdateWorkspaceAccessPolicy {
        #[arg(long)]
        workspace_id: String,
        #[arg(long, value_enum)]
        access_policy: CliWorkspaceAccessPolicy,
    },
    CreateChannel {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        name: String,
        #[arg(long = "private")]
        is_private: bool,
    },
    ArchiveChannel {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        restore: bool,
    },
    UpdateDeviceProfile {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        display_name: String,
    },
    PublishDeviceKeyPackage {
        #[arg(long)]
        workspace_id: String,
        #[arg(long, default_value = "openmls/key-package")]
        protocol: String,
        #[arg(long)]
        key_package_file: PathBuf,
    },
    PublishPeerEndpoint {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        endpoint_id: String,
        #[arg(long)]
        endpoint: String,
        #[arg(long, default_value = "auto")]
        transport: String,
        #[arg(long = "backup-peer")]
        is_backup_peer: bool,
        #[arg(long)]
        expires_at_ms: Option<i64>,
        #[arg(long)]
        replica_storage_class: Option<String>,
        #[arg(long)]
        replica_retention_hint: Option<String>,
    },
    PublishOpenMlsDeviceKeyPackage {
        #[arg(long)]
        workspace_id: String,
    },
    CreateOpenMlsWorkspaceGroup {
        #[arg(long)]
        workspace_id: String,
    },
    AddOpenMlsWorkspaceGroupMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        key_package_id: String,
    },
    RemoveOpenMlsWorkspaceGroupMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        device_id: String,
    },
    JoinOpenMlsWorkspaceGroup {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        source_event_id: Option<String>,
    },
    UpdateOpenMlsWorkspaceGroup {
        #[arg(long)]
        workspace_id: String,
    },
    UpdateWorkspaceOpenMlsGroups {
        #[arg(long)]
        workspace_id: String,
    },
    RotateWorkspaceForSuspectedCompromise {
        #[arg(long)]
        workspace_id: String,
    },
    DetectCompromise {
        #[arg(long)]
        workspace_id: String,
    },
    RespondCompromise {
        #[arg(long)]
        workspace_id: String,
    },
    ApplyOpenMlsWorkspaceGroupCommits {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        source_event_id: Option<String>,
    },
    CreateOpenMlsChannelGroup {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
    },
    AddOpenMlsChannelGroupMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        key_package_id: String,
    },
    RemoveOpenMlsChannelGroupMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        device_id: String,
    },
    JoinOpenMlsChannelGroup {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        source_event_id: Option<String>,
    },
    UpdateOpenMlsChannelGroup {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
    },
    ApplyOpenMlsChannelGroupCommits {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        source_event_id: Option<String>,
    },
    SendMessage {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        reply_to: Option<String>,
        #[arg(long)]
        text: String,
    },
    SendAttachment {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        reply_to: Option<String>,
        #[arg(long)]
        text: String,
        #[arg(long)]
        file: PathBuf,
        #[arg(long, default_value = "", hide_default_value = true)]
        media_type: String,
    },
    SaveAttachment {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        attachment_id: Option<String>,
        #[arg(long)]
        blob_hash: Option<String>,
        #[arg(long)]
        output: PathBuf,
    },
    /// Write a portable, decrypted workspace ZIP for offline use or migration.
    ExportPortableWorkspace {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        output: PathBuf,
    },
    PruneBlobs,
    EditMessage {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        text: String,
    },
    DeleteMessage {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        message_id: String,
    },
    AddReaction {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        reaction: String,
    },
    RemoveReaction {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        reaction: String,
    },
    MarkChannelRead {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
    },
    InviteMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        device_id: String,
        #[arg(long, value_enum, default_value_t = CliWorkspaceRole::Member)]
        role: CliWorkspaceRole,
    },
    RecordJoinRequest {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        request_id: String,
        #[arg(long)]
        device_id: String,
        #[arg(long, default_value = "")]
        display_name: String,
        #[arg(long, default_value = "")]
        note: String,
        #[arg(long, default_value = "")]
        source_type: String,
        #[arg(long, default_value = "")]
        source_invite_id: String,
        #[arg(long, default_value = "")]
        source_display_name: String,
        #[arg(long, default_value = "")]
        source_approval_policy: String,
    },
    RecordInvite {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        invite_id: String,
        #[arg(long)]
        device_id: String,
        #[arg(long, default_value = "")]
        display_name: String,
        #[arg(long, value_enum, default_value_t = CliWorkspaceRole::Member)]
        role: CliWorkspaceRole,
        #[arg(long)]
        request_id: Option<String>,
        #[arg(long, default_value = "")]
        expires_at: String,
        #[arg(long, default_value = "preapproved")]
        approval_policy: String,
        #[arg(long, default_value = "needs_reachable_teammate")]
        sync_expectation: String,
    },
    ResolveInvite {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        invite_id: String,
        #[arg(long, value_enum)]
        resolution: CliInviteResolution,
    },
    ResolveJoinRequest {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        request_id: String,
        #[arg(long, value_enum)]
        resolution: CliJoinRequestResolution,
    },
    UpdateMemberRole {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        device_id: String,
        #[arg(long, value_enum)]
        role: CliWorkspaceRole,
    },
    RemoveMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        device_id: String,
    },
    RemoveMemberWithOpenMls {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        device_id: String,
    },
    RemoveMemberWithKeyRotation {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        device_id: String,
    },
    AddChannelMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        device_id: String,
    },
    RemoveChannelMember {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        device_id: String,
    },
    RemoveChannelMemberWithOpenMls {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        device_id: String,
    },
    RemoveChannelMemberWithKeyRotation {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
        #[arg(long)]
        device_id: String,
    },
    Snapshot {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        decrypt: bool,
    },
    SearchWorkspace {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        query: String,
    },
    ReindexWorkspaceSearch {
        #[arg(long)]
        workspace_id: String,
    },
    PublishQueue {
        #[arg(long)]
        workspace_id: String,
    },
    StorageHealth {
        #[arg(long)]
        workspace_id: String,
    },
    RepairStorageMetadata {
        #[arg(long)]
        workspace_id: String,
    },
    PublishWorkspace {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        peer: String,
    },
    PublishEventWithTrustSnapshot {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        event_id: String,
        #[arg(long)]
        peer: String,
    },
    BackupWorkspace {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        peer: String,
    },
    PullWorkspace {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        peer: String,
    },
    SyncWorkspace {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        peer: String,
    },
    SubmitJoinRequest {
        #[arg(long)]
        peer: String,
        #[arg(long)]
        workspace_id: Option<String>,
        #[arg(long)]
        request_file: PathBuf,
    },
    SubmitJoinResponse {
        #[arg(long)]
        peer: String,
        #[arg(long)]
        workspace_id: Option<String>,
        #[arg(long)]
        response_file: PathBuf,
    },
    FetchJoinRequests {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        peer: String,
        #[arg(long, default_value_t = 20)]
        max_entries: usize,
    },
    FetchJoinResponses {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        peer: String,
        #[arg(long, default_value_t = 20)]
        max_entries: usize,
    },
    RetryBlobTransfers {
        #[arg(long)]
        workspace_id: String,
        #[arg(long = "peer", required = true)]
        peers: Vec<String>,
    },
    RotateWorkspaceManualKeys {
        #[arg(long)]
        workspace_id: String,
    },
    ExportWorkspaceKey {
        #[arg(long)]
        workspace_id: String,
    },
    ImportWorkspaceKey {
        #[arg(long)]
        key_file: PathBuf,
    },
    ExportChannelKey {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        channel_id: String,
    },
    ImportChannelKey {
        #[arg(long)]
        key_file: PathBuf,
    },
    ExportRecoveryBundle {
        #[arg(long)]
        workspace_id: String,
        #[arg(
            long,
            hide = true,
            conflicts_with_all = ["passphrase_stdin", "passphrase_file"]
        )]
        passphrase: Option<Secret>,
        #[arg(long, conflicts_with = "passphrase_file")]
        passphrase_stdin: bool,
        #[arg(long)]
        passphrase_file: Option<PathBuf>,
    },
    ImportRecoveryBundle {
        #[arg(long)]
        bundle_file: PathBuf,
        #[arg(
            long,
            hide = true,
            conflicts_with_all = ["passphrase_stdin", "passphrase_file"]
        )]
        passphrase: Option<Secret>,
        #[arg(long, conflicts_with = "passphrase_file")]
        passphrase_stdin: bool,
        #[arg(long)]
        passphrase_file: Option<PathBuf>,
    },
    ExportTrustSnapshot {
        #[arg(long)]
        workspace_id: String,
    },
    SampleEvent,
    PublishSample {
        #[arg(long)]
        peer: String,
    },
    Inventory {
        #[arg(long)]
        peer: String,
    },
    /// Query a peer's protocol version and capabilities
    PeerHello {
        #[arg(long)]
        peer: String,
    },
    /// Generate keys, delegate, sign, and verify signed v2 update feeds
    UpdateFeed {
        #[command(subcommand)]
        action: UpdateFeedCommand,
    },
    /// Print binary and storage format versions as JSON
    Version,
}

#[derive(Debug, Subcommand)]
pub(crate) enum UpdateFeedCommand {
    /// Generate a new Ed25519 update signing key file and print its public RootTrustAnchor JSON
    InitKey {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        label: String,
    },
    /// Sign a RootDelegationV2 authorizing feed signing key(s)
    Delegate {
        #[arg(long = "root-key", required = true)]
        root_keys: Vec<PathBuf>,
        #[arg(long)]
        delegation_version: u64,
        #[arg(long)]
        min_feed_sequence: u64,
        #[arg(long = "signer-pub", required = true)]
        signer_pubs: Vec<String>,
        #[arg(long)]
        channels: String,
        #[arg(long)]
        valid_days: u32,
        #[arg(long = "revoked-key-id")]
        revoked_key_ids: Vec<String>,
        #[arg(long)]
        not_before_unix_secs: Option<i64>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Sign an UpdateFeedV2 JSON file using a delegated feed signing key
    Sign {
        #[arg(long)]
        signer_key: PathBuf,
        #[arg(long)]
        delegation: PathBuf,
        #[arg(long)]
        feed: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Verify a signed v2 update feed envelope against a root trust store
    Verify {
        #[arg(long)]
        trust_store: PathBuf,
        #[arg(long)]
        channel: String,
        #[arg(long)]
        feed: PathBuf,
        #[arg(long, default_value_t = 0)]
        min_delegation_version: u64,
        #[arg(long, default_value_t = 0)]
        min_sequence: u64,
        #[arg(long)]
        now_unix_secs: Option<i64>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliWorkspaceRole {
    Owner,
    Admin,
    Member,
    Guest,
}

impl From<CliWorkspaceRole> for WorkspaceRole {
    fn from(role: CliWorkspaceRole) -> Self {
        match role {
            CliWorkspaceRole::Owner => Self::Owner,
            CliWorkspaceRole::Admin => Self::Admin,
            CliWorkspaceRole::Member => Self::Member,
            CliWorkspaceRole::Guest => Self::Guest,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliWorkspaceAccessPolicy {
    InviteOnly,
    RequestAccess,
    Discoverable,
}

impl From<CliWorkspaceAccessPolicy> for WorkspaceAccessPolicy {
    fn from(policy: CliWorkspaceAccessPolicy) -> Self {
        match policy {
            CliWorkspaceAccessPolicy::InviteOnly => Self::InviteOnly,
            CliWorkspaceAccessPolicy::RequestAccess => Self::RequestAccess,
            CliWorkspaceAccessPolicy::Discoverable => Self::Discoverable,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliJoinRequestResolution {
    Approved,
    Declined,
    Revoked,
}

impl From<CliJoinRequestResolution> for WorkspaceJoinRequestResolution {
    fn from(resolution: CliJoinRequestResolution) -> Self {
        match resolution {
            CliJoinRequestResolution::Approved => Self::Approved,
            CliJoinRequestResolution::Declined => Self::Declined,
            CliJoinRequestResolution::Revoked => Self::Revoked,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliInviteResolution {
    Revoked,
}

impl From<CliInviteResolution> for WorkspaceInviteResolution {
    fn from(resolution: CliInviteResolution) -> Self {
        match resolution {
            CliInviteResolution::Revoked => Self::Revoked,
        }
    }
}

#[cfg(windows)]
pub(crate) const WINDOWS_CLI_STACK_BYTES: usize = 8 * 1024 * 1024;
