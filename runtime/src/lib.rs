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
    AuthorizationError, MaterializationReport, MessageView, WorkspaceState,
    authorize_event_with_history,
};
use chaft_identity::{DeviceIdentity, verify_self_contained_event};
use chaft_mls::OPENMLS_KEY_PACKAGE_PROTOCOL;
use chaft_store::EventStore;
use chaft_types::{
    AttachmentRef, ChannelId, ContentKeyScope, DeviceId, EventBody, EventId, MessageId,
    SignableEvent, SignedEvent, WorkspaceId, WorkspaceRole,
};
pub use chaft_types::{
    PEER_ENDPOINT_ID_MAX_BYTES, PEER_ENDPOINT_LIST_MAX_ITEMS, PEER_ENDPOINT_MAX_BYTES,
};
use zeroize::Zeroizing;

mod attachment_catalog;
mod attachment_runtime;
mod blob_transfer;
mod blob_transfer_planning;
mod blob_transfer_runtime;
mod compromise;
mod compromise_runtime;
mod content_keys;
mod desktop_drafts;
mod error;
#[cfg(feature = "formal-trace")]
pub mod formal_trace;
mod full_backup;
mod local_file_io;
mod local_secret;
mod local_secret_store;
mod materialization_health;
mod message_reactions;
mod openmls_actions;
mod openmls_helpers;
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
mod threshold_governance;
mod trust_snapshot;
mod update_policy;
mod workspace_actions;
mod workspace_invites;
mod workspace_listing;
mod workspace_ownership;

pub use attachment_catalog::{RoomFileCursor, RoomFileEntry, RoomFilePage};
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
pub use desktop_drafts::DESKTOP_DRAFTS_MAX_BYTES;
pub use error::RuntimeError;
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
pub use message_reactions::{MessageReactionGroup, MessageReactionPage};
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
    PortableWorkspaceExportOptions,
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
pub use snapshot_runtime::{WorkspaceThreadPage, WorkspaceThreadReply};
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
pub use threshold_governance::{
    ConfiguredThresholdGovernancePolicy, CreatedThresholdGovernanceProposal,
    FinalizedThresholdGovernanceProposal, SubmittedThresholdGovernanceShare,
    ThresholdGovernanceStateSummary,
};
pub use update_policy::{
    DelegatedFeedKey, ROOT_DELEGATION_DOMAIN, RootDelegationV2, RootKeySignature, RootTrustAnchor,
    RootTrustStore, SIGNED_UPDATE_FEED_ENVELOPE_VERSION, SIGNED_UPDATE_FEED_KIND,
    SignedRootDelegation, SignedUpdateFeedEnvelopeV2, UPDATE_FEED_DOMAIN, UPDATE_FEED_MAX_BYTES,
    UPDATE_FEED_V2_TYPE, UpdateDeprecationRule, UpdateFeedTargetV2, UpdateFeedV2,
    UpdateLifecyclePolicy, UpdatePolicyDecision, UpdatePolicyEvaluationInput, UpdatePolicySeverity,
    UpdatePolicyState, UpdateRevocationRule, UpdateRolloutPolicy, UpdateSigningKeyFile,
    VerifiedUpdateFeed, VerifiedUpdatePolicyResult, ed25519_key_id, evaluate_update_policy,
    format_update_timestamp_utc, generate_update_signing_key_file, sign_root_delegation,
    sign_update_feed, verify_signed_update_feed,
};
pub use workspace_actions::{
    AddedChannelMember, AddedReaction, CreatedChannel, CreatedMessage, CreatedWorkspace,
    DeletedMessage, DeletedWorkspace, EditedMessage, InvitedMember, MarkedChannelRead,
    PrunedBlobCache, PublishPeerEndpointRequest, PublishedDeviceKeyPackage, PublishedPeerEndpoint,
    RecordedWorkspaceInvite, RecordedWorkspaceJoinRequest, RemovedChannelMember,
    RemovedChannelMemberWithKeyRotation, RemovedChannelMemberWithOpenMls, RemovedMember,
    RemovedMemberWithKeyRotation, RemovedMemberWithOpenMls, RemovedReaction,
    ResolvedWorkspaceInvite, ResolvedWorkspaceJoinRequest, SavedAttachment, UpdatedChannelDetails,
    UpdatedDeviceProfile, UpdatedMemberRole, UpdatedPersonProfile, UpdatedWorkspaceAccessPolicy,
};
pub use workspace_invites::{
    ClaimedWorkspaceInvite, CreatedWorkspaceInvite, ImportedWorkspaceInviteResponse,
    WorkspaceInviteArtifact, WorkspaceInviteBootstrapRoute, WorkspaceInviteClaim,
    WorkspaceInviteResponse,
};
#[cfg(test)]
pub(crate) use workspace_listing::MAX_WORKSPACE_SUMMARY_PAGE_ROWS;
pub use workspace_listing::{
    LocalWorkspaceSummary, LocalWorkspaceSummaryPage, LocalWorkspaceUnreadChannelSummary,
};
pub use workspace_ownership::{
    WorkspaceOwnerGrant, WorkspaceOwnershipCommand, WorkspaceOwnershipResult,
    WorkspaceRootTransfer, WorkspaceRootTransferStatus,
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
/// Zeroizes and clears all process-cached Argon2id KDF outputs for identity and local secret files.
pub fn clear_kdf_caches() {
    chaft_identity::clear_identity_kdf_cache();
    local_secret::clear_local_secret_kdf_cache();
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

    pub fn prepare_for_upgrade_shutdown(&self) -> Result<bool, RuntimeError> {
        Ok(self.store.checkpoint_truncate()?)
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

    pub fn search_workspace_members(
        &self,
        workspace_id: WorkspaceId,
        query: &str,
        limit: usize,
    ) -> Result<WorkspaceMemberPage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id);
        state.apply_batch(&events)?;
        if state
            .access_index()
            .role_for(self.identity.device_id())
            .is_none()
        {
            return Err(AuthorizationError::NotAMember {
                device_id: self.identity.device_id().clone(),
            }
            .into());
        }
        Ok(WorkspaceMemberPage::search(
            &state,
            query,
            limit.min(MAX_WORKSPACE_MEMBER_PAGE_ROWS),
        ))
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
        let context = self.workspace_context(workspace_id)?;
        if context.state.deleted {
            return Err(AuthorizationError::WorkspaceDeleted.into());
        }
        Ok(context)
    }

    fn workspace_context(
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
        let context =
            Self::workspace_write_context_from_materialized_events(workspace_id, verified_events)?;
        if context.state.deleted {
            return Err(AuthorizationError::WorkspaceDeleted.into());
        }
        Ok(context)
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
        self.sign_authorize_save_key_with_event_id_and_append_with_history(
            event,
            history,
            target_key_path,
            |runtime, _| save_key(runtime),
        )
    }

    fn sign_authorize_save_key_with_event_id_and_append_with_history<F>(
        &self,
        event: SignableEvent,
        history: &[SignedEvent],
        target_key_path: &Path,
        save_key: F,
    ) -> Result<SignedEvent, RuntimeError>
    where
        F: FnOnce(&Self, &EventId) -> Result<(), RuntimeError>,
    {
        self.sign_authorize_save_key_with_optional_lock(
            None,
            event,
            history,
            target_key_path,
            save_key,
        )
    }

    fn sign_authorize_save_key_locked_and_append_with_history<F>(
        &self,
        commit_lock: &pending_commit::WorkspaceCommitLock,
        event: SignableEvent,
        history: &[SignedEvent],
        target_key_path: &Path,
        save_key: F,
    ) -> Result<SignedEvent, RuntimeError>
    where
        F: FnOnce(&Self) -> Result<(), RuntimeError>,
    {
        self.sign_authorize_save_key_with_optional_lock(
            Some(commit_lock),
            event,
            history,
            target_key_path,
            |runtime, _| save_key(runtime),
        )
    }

    fn sign_authorize_save_key_with_optional_lock<F>(
        &self,
        commit_lock: Option<&pending_commit::WorkspaceCommitLock>,
        event: SignableEvent,
        history: &[SignedEvent],
        target_key_path: &Path,
        save_key: F,
    ) -> Result<SignedEvent, RuntimeError>
    where
        F: FnOnce(&Self, &EventId) -> Result<(), RuntimeError>,
    {
        let signed = self.identity.sign_event(event);
        authorize_event_with_history(history, &signed)?;
        enum Guard<'a> {
            Owned(pending_commit::PendingKeyCommitGuard),
            Locked(pending_commit::LockedPendingKeyCommitGuard<'a>),
        }
        impl Guard<'_> {
            fn rollback(self) {
                match self {
                    Self::Owned(g) => g.rollback(),
                    Self::Locked(g) => g.rollback(),
                }
            }
            fn rollback_if_uncommitted(self, store: &chaft_store::EventStore) {
                match self {
                    Self::Owned(g) => g.rollback_if_uncommitted(store),
                    Self::Locked(g) => g.rollback_if_uncommitted(store),
                }
            }
            fn commit(self) {
                match self {
                    Self::Owned(g) => g.commit(),
                    Self::Locked(g) => g.commit(),
                }
            }
            #[cfg(feature = "formal-trace")]
            fn trace_context(&self) -> (&str, u64) {
                match self {
                    Self::Owned(g) => g.trace_context(),
                    Self::Locked(g) => g.trace_context(),
                }
            }
        }
        let guard = match commit_lock {
            Some(lock) => Guard::Locked(lock.begin_key_commit(
                &self.paths,
                &signed.event_id,
                target_key_path,
            )?),
            None => Guard::Owned(pending_commit::PendingKeyCommitGuard::begin(
                &self.paths,
                &signed.event_id,
                target_key_path,
            )?),
        };
        if let Err(error) = save_key(self, &signed.event_id) {
            guard.rollback();
            return Err(error);
        }
        #[cfg(feature = "formal-trace")]
        let trace_epoch = {
            let (writer, op_id) = guard.trace_context();
            let raw_epoch = match &signed.event.body {
                EventBody::ContentKeyEpochPublished { epoch, .. } => *epoch,
                _ => 1,
            };
            let norm_epoch =
                crate::formal_trace::normalize_epoch_for_target(target_key_path, raw_epoch);
            crate::formal_trace::emit(&serde_json::json!({
                "action": "WriteKeyFile",
                "writer": writer,
                "op": op_id,
                "epoch": norm_epoch,
                "rawEpoch": raw_epoch,
            }));
            norm_epoch
        };
        if let Err(error) = self.store.append_event(&signed) {
            #[cfg(feature = "formal-trace")]
            {
                let (writer, op_id) = guard.trace_context();
                crate::formal_trace::emit(&serde_json::json!({
                    "action": "AppendEventFail",
                    "writer": writer,
                    "op": op_id,
                }));
            }
            guard.rollback_if_uncommitted(&self.store);
            return Err(error.into());
        }
        #[cfg(feature = "formal-trace")]
        {
            let (writer, op_id) = guard.trace_context();
            crate::formal_trace::emit(&serde_json::json!({
                "action": "AppendEventSuccess",
                "writer": writer,
                "op": op_id,
                "epoch": trace_epoch,
            }));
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
