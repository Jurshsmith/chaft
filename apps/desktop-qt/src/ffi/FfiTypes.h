#pragma once

#include "chaft_ffi.h"

#include <QString>
#include <QtGlobal>

#include <cstddef>
#include <cstdint>

namespace chaft::desktop {

// Compile-time ABI-checked function pointer typedefs derived directly from
// bindings/ffi/include/chaft_ffi.h.
using CoreVersionFn = decltype(&::chaft_core_version);
using FfiAbiVersionFn = decltype(&::chaft_ffi_abi_version);
using RuntimeSetIdentityPassphraseFn =
    decltype(&::chaft_runtime_set_identity_passphrase);
using RuntimeClearIdentityPassphraseFn =
    decltype(&::chaft_runtime_clear_identity_passphrase);
using RuntimeLoadDesktopDraftsResultJsonFn =
    decltype(&::chaft_runtime_load_desktop_drafts_result_json);
using RuntimeSaveDesktopDraftsResultJsonFn =
    decltype(&::chaft_runtime_save_desktop_drafts_result_json);
using FreeStringFn = decltype(&::chaft_string_free);

using StoreSnapshotResultJsonFn =
    decltype(&::chaft_workspace_snapshot_from_store_result_json);
using StoreSnapshotLatestResultJsonFn =
    decltype(&::chaft_workspace_snapshot_from_store_latest_result_json);
using StoreSnapshotWindowResultJsonFn =
    decltype(&::chaft_workspace_snapshot_from_store_window_result_json);
using RuntimeSnapshotResultJsonFn =
    decltype(&::chaft_decrypted_workspace_snapshot_from_runtime_result_json);
using RuntimeSnapshotLatestResultJsonFn = decltype(
    &::chaft_decrypted_workspace_snapshot_from_runtime_latest_result_json);
using RuntimeSnapshotWindowResultJsonFn = decltype(
    &::chaft_decrypted_workspace_snapshot_from_runtime_window_result_json);
using RuntimeChannelSnapshotLatestResultJsonFn = decltype(
    &::chaft_decrypted_workspace_channel_snapshot_from_runtime_latest_result_json);
using RuntimeChannelSnapshotWindowResultJsonFn = decltype(
    &::chaft_decrypted_workspace_channel_snapshot_from_runtime_window_result_json);
using RuntimeWorkspaceThreadPageResultJsonFn =
    decltype(&::chaft_runtime_workspace_thread_page_result_json);
using RuntimeWorkspaceMessageContextResultJsonFn =
    decltype(&::chaft_runtime_workspace_message_context_result_json);
using RuntimeWorkspaceMemberSearchResultJsonFn =
    decltype(&::chaft_runtime_search_workspace_members_result_json);
using RuntimeDeviceIdResultJsonFn =
    decltype(&::chaft_runtime_device_id_result_json);
using RuntimeListWorkspacesResultJsonFn =
    decltype(&::chaft_runtime_list_workspaces_result_json);
using RuntimeListWorkspacePageResultJsonFn =
    decltype(&::chaft_runtime_list_workspace_page_result_json);
using RuntimeListWorkspaceChannelPageResultJsonFn =
    decltype(&::chaft_runtime_list_workspace_channel_page_result_json);
using RuntimeListWorkspaceChannelPageContainingResultJsonFn = decltype(
    &::chaft_runtime_list_workspace_channel_page_containing_result_json);
using RuntimeListWorkspaceMemberPageResultJsonFn =
    decltype(&::chaft_runtime_list_workspace_member_page_result_json);
using RuntimeCreateWorkspaceResultJsonFn =
    decltype(&::chaft_runtime_create_workspace_result_json);
using RuntimeCreateWorkspaceWithAccessPolicyResultJsonFn = decltype(
    &::chaft_runtime_create_workspace_with_access_policy_result_json);
using RuntimeCreateChannelResultJsonFn =
    decltype(&::chaft_runtime_create_channel_result_json);
using RuntimeCreateDirectMessageChannelResultJsonFn =
    decltype(&::chaft_runtime_create_direct_message_channel_result_json);
using RuntimeUpdateChannelDetailsResultJsonFn =
    decltype(&::chaft_runtime_update_channel_details_result_json);
using RuntimeUpdateChannelArchiveResultJsonFn =
    decltype(&::chaft_runtime_update_channel_archive_result_json);
using RuntimeUpdateDeviceProfileResultJsonFn =
    decltype(&::chaft_runtime_update_device_profile_result_json);
using RuntimeUpdateLocalPersonProfileResultJsonFn =
    decltype(&::chaft_runtime_update_local_person_profile_result_json);
using RuntimeUpdateDeviceProfileWithAvatarResultJsonFn =
    decltype(&::chaft_runtime_update_device_profile_with_avatar_result_json);
using RuntimeUpdateLocalPersonProfileWithAvatarResultJsonFn = decltype(
    &::chaft_runtime_update_local_person_profile_with_avatar_result_json);
using RuntimePublishDeviceKeyPackageResultJsonFn =
    decltype(&::chaft_runtime_publish_device_key_package_result_json);
using RuntimePublishPeerEndpointResultJsonFn =
    decltype(&::chaft_runtime_publish_peer_endpoint_result_json);
using RuntimePublishPeerEndpointWithReplicaCapabilityResultJsonFn = decltype(
    &::chaft_runtime_publish_peer_endpoint_with_replica_capability_result_json);
using RuntimeOpenMlsWorkspaceActionResultJsonFn =
    decltype(&::chaft_runtime_publish_openmls_device_key_package_result_json);
using RuntimeReconcileOpenMlsAccessResultJsonFn =
    decltype(&::chaft_runtime_reconcile_openmls_access_result_json);
using RuntimeOpenMlsWorkspaceValueResultJsonFn =
    decltype(&::chaft_runtime_add_openmls_workspace_group_member_result_json);
using RuntimeOpenMlsChannelActionResultJsonFn =
    decltype(&::chaft_runtime_create_openmls_channel_group_result_json);
using RuntimeOpenMlsChannelValueResultJsonFn =
    decltype(&::chaft_runtime_add_openmls_channel_group_member_result_json);
using RuntimeSendMessageResultJsonFn =
    decltype(&::chaft_runtime_send_message_result_json);
using RuntimeSendMessageReplyResultJsonFn =
    decltype(&::chaft_runtime_send_message_reply_result_json);
using RuntimeSendAttachmentResultJsonFn =
    decltype(&::chaft_runtime_send_attachment_result_json);
using RuntimeSendAttachmentReplyResultJsonFn =
    decltype(&::chaft_runtime_send_attachment_reply_result_json);
using RuntimeSaveAttachmentResultJsonFn =
    decltype(&::chaft_runtime_save_attachment_result_json);
using RuntimeAttachmentPreviewResultJsonFn =
    decltype(&::chaft_runtime_attachment_preview_result_json);
using ExportScopedWorkspaceArchiveResultJsonFn =
    decltype(&::chaft_export_portable_workspace_archive_with_options);
using RuntimePruneBlobsResultJsonFn =
    decltype(&::chaft_runtime_prune_blobs_result_json);
using RuntimeRoomFilesResultJsonFn =
    decltype(&::chaft_runtime_room_files_result_json);
using RuntimeEditMessageResultJsonFn =
    decltype(&::chaft_runtime_edit_message_result_json);
using RuntimeDeleteMessageResultJsonFn =
    decltype(&::chaft_runtime_delete_message_result_json);
using RuntimeAddReactionResultJsonFn =
    decltype(&::chaft_runtime_add_reaction_result_json);
using RuntimeRemoveReactionResultJsonFn =
    decltype(&::chaft_runtime_remove_reaction_result_json);
using RuntimeWorkspaceMessageReactionsResultJsonFn =
    decltype(&::chaft_runtime_workspace_message_reactions_result_json);
using RuntimeMarkChannelReadResultJsonFn =
    decltype(&::chaft_runtime_mark_channel_read_result_json);
using RuntimeInviteMemberResultJsonFn =
    decltype(&::chaft_runtime_invite_member_result_json);
using RuntimeCreateWorkspaceInviteResultJsonFn =
    decltype(&::chaft_runtime_create_workspace_invite_result_json);
using RuntimeCreateWorkspaceInviteWithMaxClaimsResultJsonFn = decltype(
    &::chaft_runtime_create_workspace_invite_with_max_claims_result_json);
using RuntimePrepareWorkspaceInviteClaimResultJsonFn =
    decltype(&::chaft_runtime_prepare_workspace_invite_claim_result_json);
using RuntimePrepareWorkspaceInviteClaimWithAvatarResultJsonFn =
    decltype(&::chaft_runtime_prepare_workspace_invite_claim_with_avatar_result_json);
using RuntimeWorkspaceInviteEnvelopeResultJsonFn =
    decltype(&::chaft_runtime_claim_workspace_invite_result_json);
using RuntimeRecordWorkspaceJoinRequestResultJsonFn =
    decltype(&::chaft_runtime_record_workspace_join_request_result_json);
using RuntimeRecordWorkspaceJoinRequestWithResponseRouteResultJsonFn = decltype(
    &::chaft_runtime_record_workspace_join_request_with_response_route_result_json);
using RuntimeRecordWorkspaceInviteResultJsonFn =
    decltype(&::chaft_runtime_record_workspace_invite_result_json);
using RuntimeResolveWorkspaceInviteResultJsonFn =
    decltype(&::chaft_runtime_resolve_workspace_invite_result_json);
using RuntimeResolveWorkspaceJoinRequestResultJsonFn =
    decltype(&::chaft_runtime_resolve_workspace_join_request_result_json);
using RuntimeUpdateMemberRoleResultJsonFn =
    decltype(&::chaft_runtime_update_member_role_result_json);
using RuntimeDeleteWorkspaceResultJsonFn =
    decltype(&::chaft_runtime_delete_workspace_result_json);
using RuntimeWorkspaceOwnershipResultJsonFn =
    decltype(&::chaft_runtime_workspace_ownership_result_json);
using RuntimeUpdateWorkspaceAccessPolicyResultJsonFn =
    decltype(&::chaft_runtime_update_workspace_access_policy_result_json);
using RuntimeRemoveMemberResultJsonFn =
    decltype(&::chaft_runtime_remove_member_result_json);
using RuntimeAddChannelMemberResultJsonFn =
    decltype(&::chaft_runtime_add_channel_member_result_json);
using RuntimeRemoveChannelMemberResultJsonFn =
    decltype(&::chaft_runtime_remove_channel_member_result_json);
using RuntimeExportWorkspaceKeyResultJsonFn =
    decltype(&::chaft_runtime_export_workspace_key_result_json);
using RuntimeExportTrustSnapshotResultJsonFn =
    decltype(&::chaft_runtime_export_trust_snapshot_result_json);
using RuntimeRotateWorkspaceManualKeysResultJsonFn =
    decltype(&::chaft_runtime_rotate_workspace_manual_keys_result_json);
using RuntimeRotateWorkspaceForSuspectedCompromiseResultJsonFn = decltype(
    &::chaft_runtime_rotate_workspace_for_suspected_compromise_result_json);
using RuntimeDetectCompromiseResultJsonFn =
    decltype(&::chaft_runtime_detect_compromise_result_json);
using RuntimeImportWorkspaceKeyResultJsonFn =
    decltype(&::chaft_runtime_import_workspace_key_result_json);
using RuntimeExportChannelKeyResultJsonFn =
    decltype(&::chaft_runtime_export_channel_key_result_json);
using RuntimeRotateChannelKeyResultJsonFn =
    decltype(&::chaft_runtime_rotate_channel_key_result_json);
using RuntimeImportChannelKeyResultJsonFn =
    decltype(&::chaft_runtime_import_channel_key_result_json);
using RuntimeExportRecoveryBundleResultJsonFn =
    decltype(&::chaft_runtime_export_recovery_bundle_result_json);
using RuntimeImportRecoveryBundleResultJsonFn =
    decltype(&::chaft_runtime_import_recovery_bundle_result_json);
using RuntimeStorageFormatStatusResultJsonFn =
    decltype(&::chaft_runtime_storage_format_status_result_json);
using RuntimePrepareForUpgradeShutdownResultJsonFn =
    decltype(&::chaft_runtime_prepare_for_upgrade_shutdown_result_json);
using RuntimeExportEncryptedBackupResultJsonFn =
    decltype(&::chaft_runtime_export_encrypted_backup_result_json);
using RuntimeRestoreEncryptedBackupResultJsonFn =
    decltype(&::chaft_runtime_restore_encrypted_backup_result_json);
using VerifyUpdateFeedV2ResultJsonFn =
    decltype(&::chaft_verify_update_feed_v2_result_json);
using RuntimeReindexWorkspaceSearchResultJsonFn =
    decltype(&::chaft_runtime_reindex_workspace_search_result_json);
using RuntimeSearchWorkspaceResultJsonFn =
    decltype(&::chaft_runtime_search_workspace_result_json);
using RuntimeSearchWorkspaceChannelsResultJsonFn =
    decltype(&::chaft_runtime_search_workspace_channels_result_json);
using RuntimeDirectSyncResultJsonFn =
    decltype(&::chaft_runtime_publish_workspace_direct_result_json);
using RuntimeDirectRetryResultJsonFn =
    decltype(&::chaft_runtime_retry_blob_transfers_direct_result_json);
using RuntimeSubmitJoinRequestDirectResultJsonFn =
    decltype(&::chaft_runtime_submit_join_request_direct_result_json);
using RuntimePullJoinAccessDirectResultJsonFn =
    decltype(&::chaft_runtime_pull_join_requests_direct_result_json);
using RuntimePullJoinResponsesForRequestsDirectResultJsonFn = decltype(
    &::chaft_runtime_pull_join_responses_for_requests_direct_result_json);
using RuntimeDirectEventPublishResultJsonFn = decltype(
    &::chaft_runtime_publish_event_with_trust_snapshot_direct_result_json);
using RuntimeWorkspacePublishQueueResultJsonFn =
    decltype(&::chaft_runtime_workspace_publish_queue_result_json);
using RuntimeWorkspaceStorageHealthResultJsonFn =
    decltype(&::chaft_runtime_workspace_storage_health_result_json);
using RuntimeRepairWorkspaceStorageMetadataResultJsonFn =
    decltype(&::chaft_runtime_repair_workspace_storage_metadata_result_json);
using RuntimeStartDirectPeerResultJsonFn =
    decltype(&::chaft_runtime_start_direct_peer_result_json);
using RuntimeStartIrohPeerResultJsonFn =
    decltype(&::chaft_runtime_start_iroh_peer_result_json);
using RuntimeStartIrohPeerWithPolicyResultJsonFn =
    decltype(&::chaft_runtime_start_iroh_peer_with_policy_result_json);
using RuntimeListJoinRequestInboxResultJsonFn =
    decltype(&::chaft_runtime_list_join_request_inbox_result_json);
using RuntimeListJoinRequestInboxForWorkspaceResultJsonFn =
    decltype(&::chaft_runtime_list_join_request_inbox_for_workspace_result_json);
using RuntimeAckJoinRequestInboxEntryResultJsonFn =
    decltype(&::chaft_runtime_ack_join_request_inbox_entry_result_json);
using RuntimeQueueJoinRequestOutboxResultJsonFn =
    decltype(&::chaft_runtime_queue_join_request_outbox_result_json);
using RuntimeListJoinRequestOutboxResultJsonFn =
    decltype(&::chaft_runtime_list_join_request_outbox_result_json);
using RuntimeSubmitJoinRequestOutboxEntryDirectResultJsonFn = decltype(
    &::chaft_runtime_submit_join_request_outbox_entry_direct_result_json);
using RuntimeAckJoinRequestOutboxEntryResultJsonFn =
    decltype(&::chaft_runtime_ack_join_request_outbox_entry_result_json);
using RuntimeListJoinResponseInboxResultJsonFn =
    decltype(&::chaft_runtime_list_join_response_inbox_result_json);
using RuntimeListJoinResponseInboxScopedResultJsonFn =
    decltype(&::chaft_runtime_list_join_response_inbox_scoped_result_json);
using RuntimeAckJoinResponseInboxEntryResultJsonFn =
    decltype(&::chaft_runtime_ack_join_response_inbox_entry_result_json);
using RuntimeStageJoinResponseInboxResultJsonFn =
    decltype(&::chaft_runtime_stage_join_response_inbox_result_json);
using RuntimeQueueJoinResponseOutboxResultJsonFn =
    decltype(&::chaft_runtime_queue_join_response_outbox_result_json);
using RuntimeListJoinResponseOutboxResultJsonFn =
    decltype(&::chaft_runtime_list_join_response_outbox_result_json);
using RuntimeSubmitJoinResponseOutboxEntryDirectResultJsonFn = decltype(
    &::chaft_runtime_submit_join_response_outbox_entry_direct_result_json);
using RuntimeAckJoinResponseOutboxEntryResultJsonFn =
    decltype(&::chaft_runtime_ack_join_response_outbox_entry_result_json);
using RuntimeStopDirectPeerResultJsonFn =
    decltype(&::chaft_runtime_stop_direct_peer_result_json);

enum class DirectSyncMode { Publish, Backup, Pull, Sync };

constexpr qsizetype kMaxDesktopFfiJsonBytes = 16 * 1024 * 1024;
constexpr qsizetype kMaxDesktopPathBytes = 64 * 1024;
constexpr qsizetype kMaxDesktopPassphraseBytes = 16 * 1024;
constexpr int kDesktopConfigSchemaVersion = 1;
constexpr qint64 kMaxDesktopConfigBytes = 256LL * 1024;
constexpr qsizetype kMaxWorkspaceIdBytes = 128;
constexpr qsizetype kMaxThemeIdBytes = 64;
constexpr qsizetype kMaxKeyKitReminders = 128;
constexpr qsizetype kMinDecryptionKeyKitPassphraseCharacters = 12;
constexpr qsizetype kMaxPendingJoinRequests = 5;
constexpr qsizetype kMaxPendingJoinRequestKeyBytes = 160;
constexpr qsizetype kMaxPendingJoinRequestArtifactBytes = 16 * 1024;
constexpr qsizetype kMaxWorkspaceInviteArtifactKeyBytes = 128;
constexpr qsizetype kMaxWorkspaceInviteArtifactBytes = 16 * 1024;
constexpr int kMaxWorkspaceInviteClaims = 100;
constexpr qint64 kMaxWorkspaceInviteArtifactStoreBytes = 512LL * 1024;
constexpr int kWorkspaceInviteArtifactStoreSchemaVersion = 1;
constexpr std::size_t kMaxJoinRequestInboxEntries = 100;
constexpr std::size_t kMaxJoinRequestOutboxEntries = 20;
constexpr qsizetype kMaxJoinRequestOutboxDrainBatch = 3;
constexpr std::size_t kMaxJoinResponseInboxEntries = 100;
constexpr std::size_t kMaxJoinResponseOutboxEntries = 20;
constexpr qsizetype kMaxJoinResponseOutboxDrainBatch = 3;
constexpr std::size_t kMaxAccessEnvelopePullEntries = 100;
constexpr int kMaxAccessResponseRequestIdsPerPull = 20;
constexpr int kJoinRequestInboxPollMs = 5000;
constexpr int kJoinRequestOutboxPollMs = 15000;
constexpr int kJoinResponseInboxPollMs = 5000;
constexpr int kJoinResponseOutboxPollMs = 15000;
constexpr qint64 kOpenMlsAccessRetryInitialMs = 30 * 1000;
constexpr qint64 kOpenMlsAccessRetryMaximumMs = 5 * 60 * 1000;
constexpr qint64 kOpenMlsAccessOwnWriteQuietPeriodMs = 1000;
constexpr qint64 kPeerUpdateFinishedNotifyIntervalMs = 30 * 1000;
constexpr qsizetype kMaxMutedChannels = 128;
constexpr qsizetype kMaxMutedChannelKeyBytes = 320;
constexpr int kMinDesktopWindowWidth = 860;
constexpr int kMinDesktopWindowHeight = 560;
constexpr int kMaxDesktopWindowWidth = 7680;
constexpr int kMaxDesktopWindowHeight = 4320;

} // namespace chaft::desktop
