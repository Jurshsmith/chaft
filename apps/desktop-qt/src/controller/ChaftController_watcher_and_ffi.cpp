#include "controller/ChaftController.h"

#include "access/AccessPayloadHelpers.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "validation/PeerEndpointValidation.h"

#include <QClipboard>
#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QMetaObject>
#include <QPointer>
#include <QSaveFile>
#include <QScopeGuard>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <memory>
#include <utility>

namespace chaft::desktop {

const char *ChaftController::nullableUtf8(const QByteArray &value) {
    return value.isEmpty() ? nullptr : value.constData();
  }

void ChaftController::setWorkspaceExportJob(QVariantMap job) {
    if (m_workspaceExportJob == job) {
      return;
    }
    m_workspaceExportJob = std::move(job);
    emit workspaceExportJobChanged();
  }

QString ChaftController::runtimeEventStorePath() const {
    return m_runtimeDir.trimmed().isEmpty()
               ? QString()
               : QDir(m_runtimeDir).filePath(QStringLiteral("events.db"));
  }

QString ChaftController::runtimeStoreFingerprint() const {
    const auto storePath = runtimeEventStorePath();
    if (storePath.isEmpty()) {
      return {};
    }
    QStringList parts;
    const QStringList paths = {storePath, storePath + QStringLiteral("-wal"),
                               storePath + QStringLiteral("-shm")};
    for (const auto &path : paths) {
      const QFileInfo info(path);
      parts.append(QStringLiteral("%1:%2:%3:%4")
                       .arg(info.fileName())
                       .arg(info.exists() ? 1 : 0)
                       .arg(info.exists() ? info.size() : 0)
                       .arg(info.exists()
                                ? info.lastModified().toMSecsSinceEpoch()
                                : 0));
    }
    return parts.join(QLatin1Char('|'));
  }

void ChaftController::refreshRuntimeStoreWatcherPaths() {
    if (m_runtimeStoreWatcher == nullptr || m_runtimeDir.trimmed().isEmpty()) {
      return;
    }
    const QFileInfo runtimeInfo(m_runtimeDir);
    if (runtimeInfo.isDir() &&
        !m_runtimeStoreWatcher->directories().contains(
            runtimeInfo.absoluteFilePath())) {
      m_runtimeStoreWatcher->addPath(runtimeInfo.absoluteFilePath());
    }
    const auto storePath = runtimeEventStorePath();
    const QStringList storePaths = {
        storePath, storePath + QStringLiteral("-wal"),
        storePath + QStringLiteral("-shm")};
    for (const auto &path : storePaths) {
      const QFileInfo info(path);
      if (info.isFile() &&
          !m_runtimeStoreWatcher->files().contains(info.absoluteFilePath())) {
        m_runtimeStoreWatcher->addPath(info.absoluteFilePath());
      }
    }
  }

void ChaftController::setHostedStoreRefreshPending(bool pending) {
    if (m_hostedStoreRefreshPending == pending) {
      return;
    }
    m_hostedStoreRefreshPending = pending;
    emit hostedStoreRefreshPendingChanged();
  }

void ChaftController::startRuntimeStoreWatcher() {
    if (m_runtimeStoreWatcher == nullptr || m_rawEventStoreMode) {
      return;
    }
    if (!QDir(m_runtimeDir).exists() && !QDir().mkpath(m_runtimeDir)) {
      return;
    }
    refreshRuntimeStoreWatcherPaths();
    m_lastObservedRuntimeStoreFingerprint = runtimeStoreFingerprint();
    m_lastRuntimeStoreSnapshotAckMs = QDateTime::currentMSecsSinceEpoch();
  }

void ChaftController::stopRuntimeStoreWatcher() {
    if (m_hostedStoreRefreshTimer != nullptr) {
      m_hostedStoreRefreshTimer->stop();
    }
    // Keep watching the shared event store after hosting stops. Local writes
    // still need to wake the outbound sync path immediately; only hosted
    // snapshot reconciliation is disabled here.
    m_hostedStoreRefreshOperationId = 0;
    setHostedStoreRefreshPending(false);
  }

void ChaftController::scheduleHostedStoreRefresh(int delayMs) {
    if (m_hostedStoreRefreshTimer == nullptr || !peerHosting()) {
      return;
    }
    m_hostedStoreRefreshTimer->start(std::max(1, delayMs));
  }

void ChaftController::handleRuntimeStorePathChanged(bool directFileSignal) {
    if (m_rawEventStoreMode) {
      return;
    }
    refreshRuntimeStoreWatcherPaths();
    const auto fingerprint = runtimeStoreFingerprint();
    const auto nowMs = QDateTime::currentMSecsSinceEpoch();
    if (fingerprint == m_lastObservedRuntimeStoreFingerprint &&
        (!directFileSignal ||
         nowMs - m_lastRuntimeStoreSnapshotAckMs < 750)) {
      return;
    }
    m_lastObservedRuntimeStoreFingerprint = fingerprint;
    // A file notification does not identify the writer. In particular, a
    // hosted peer write or a pull lands in this same SQLite store. Treating
    // every notification as a local commit immediately echoes inbound writes
    // back to the selected peer. Confirmed latency-sensitive local actions
    // use noteLocalWorkspaceMutationCommitted(); the periodic inventory sync
    // is the bounded relay and missed-notification fallback for every other
    // write.
    if (!m_runtimeSnapshotReconcileInFlight && !m_syncInFlight &&
        nowMs - m_lastOpenMlsAccessReconcileAttemptFinishedAtMs >=
            kOpenMlsAccessOwnWriteQuietPeriodMs) {
      resetOpenMlsAccessReconcileBackoff();
    }
    if (!peerHosting()) {
      return;
    }
    ++m_hostedStoreChangeSerial;
    setHostedStoreRefreshPending(true);
    scheduleHostedStoreRefresh(120);
  }

void ChaftController::acknowledgeRuntimeStoreSnapshot() {
    m_lastObservedRuntimeStoreFingerprint = runtimeStoreFingerprint();
    m_lastRuntimeStoreSnapshotAckMs = QDateTime::currentMSecsSinceEpoch();
    if (m_hostedStoreRefreshOperationId == 0) {
      setHostedStoreRefreshPending(false);
    }
  }

void ChaftController::tryHostedStoreRefresh() {
    if (!peerHosting() || !hasRuntimeWorkspace()) {
      setHostedStoreRefreshPending(false);
      return;
    }
    refreshRuntimeStoreWatcherPaths();
    if (!m_hostedStoreRefreshPending) {
      return;
    }
    if (workspaceOperationInFlight() || m_peerHostingInFlight) {
      scheduleHostedStoreRefresh(250);
      return;
    }
    const auto changeSerial = m_hostedStoreChangeSerial;
    if (!reconcileRuntimeSnapshotIfIdle()) {
      scheduleHostedStoreRefresh(500);
      return;
    }
    m_hostedStoreRefreshOperationId =
        m_runtimeSnapshotReconcileOperationGeneration;
    m_hostedStoreRefreshStartedSerial = changeSerial;
  }

void ChaftController::finishHostedStoreRefreshAttempt(quint64 operationId, bool success) {
    if (operationId == 0 || operationId != m_hostedStoreRefreshOperationId) {
      return;
    }
    m_hostedStoreRefreshOperationId = 0;
    if (success &&
        m_hostedStoreRefreshStartedSerial == m_hostedStoreChangeSerial) {
      acknowledgeRuntimeStoreSnapshot();
      setHostedStoreRefreshPending(false);
      return;
    }
    setHostedStoreRefreshPending(true);
    scheduleHostedStoreRefresh(success ? 120 : 500);
  }

void ChaftController::beginLocalMutation() {
    const auto wasInFlight = workspaceOperationInFlight();
    ++m_localMutationInFlightCount;
    if (wasInFlight != workspaceOperationInFlight()) {
      emit workspaceOperationInFlightChanged();
    }
  }

void ChaftController::finishLocalMutation() {
    if (m_localMutationInFlightCount <= 0) {
      return;
    }
    const auto wasInFlight = workspaceOperationInFlight();
    --m_localMutationInFlightCount;
    if (wasInFlight != workspaceOperationInFlight()) {
      emit workspaceOperationInFlightChanged();
    }
    if (m_localMutationInFlightCount == 0) {
      m_sharingAcknowledgementsBeforeSave.clear();
      if (m_hostedStoreRefreshPending) {
        scheduleHostedStoreRefresh(120);
      }
    }
  }

void ChaftController::setPeerUpdateState(const QString &state, const QString &detail,
                          bool finished) {
    const auto normalizedState = state.trimmed().toLower();
    const auto normalizedDetail = friendlyRuntimeStatusText(detail);
    const auto nowMs = QDateTime::currentMSecsSinceEpoch();
    const auto workspaceChanged = m_peerUpdateWorkspaceId != m_workspaceId;
    const auto finishedAt = finished ? nowMs
        : (workspaceChanged || normalizedState == QStringLiteral("idle")
               ? 0
               : m_peerUpdateFinishedAtMs);
    const auto stateChanged = workspaceChanged || m_peerUpdateState != normalizedState ||
                              m_peerUpdateDetail != normalizedDetail;
    if (!stateChanged && !finished) {
      return;
    }
    m_peerUpdateWorkspaceId = m_workspaceId;
    m_peerUpdateState = normalizedState;
    m_peerUpdateDetail = normalizedDetail;
    m_peerUpdateFinishedAtMs = finishedAt;
    if (!stateChanged &&
        nowMs - m_peerUpdateLastNotifiedFinishedAtMs <
            kPeerUpdateFinishedNotifyIntervalMs) {
      // Keep the timestamp semantically accurate without waking every QML
      // binding on each no-op recovery sync. At least one freshness update is
      // still published every 30 seconds while the state remains unchanged.
      return;
    }
    if (finished) {
      m_peerUpdateLastNotifiedFinishedAtMs = nowMs;
    }
    emit peerUpdateStateChanged();
  }

void ChaftController::resetOpenMlsAccessReconcileBackoff() {
    m_openMlsAccessReconcileFailureCount = 0;
    m_openMlsAccessReconcileRetryNotBeforeMs = 0;
  }

bool ChaftController::shouldAttemptOpenMlsAccessReconcile(const QString &workspaceId) {
    if (m_openMlsAccessReconcileWorkspaceId != workspaceId) {
      m_openMlsAccessReconcileWorkspaceId = workspaceId;
      resetOpenMlsAccessReconcileBackoff();
    }
    return QDateTime::currentMSecsSinceEpoch() >=
           m_openMlsAccessReconcileRetryNotBeforeMs;
  }

qint64 ChaftController::recordOpenMlsAccessReconcileFailure() {
    m_openMlsAccessReconcileFailureCount =
        std::min(m_openMlsAccessReconcileFailureCount + 1, 16);
    const auto exponent =
        std::min(m_openMlsAccessReconcileFailureCount - 1, 4);
    const auto retryDelayMs =
        std::min(kOpenMlsAccessRetryInitialMs * (1LL << exponent),
                 kOpenMlsAccessRetryMaximumMs);
    m_openMlsAccessReconcileRetryNotBeforeMs =
        QDateTime::currentMSecsSinceEpoch() + retryDelayMs;
    return retryDelayMs;
  }

void ChaftController::noteLocalWorkspaceMutationCommitted() {
    setPeerUpdateState(
        QStringLiteral("queued"),
        QStringLiteral("Saved on this device; waiting to share with a teammate."),
        false);
    emit localWorkspaceMutationCommitted();
  }

bool ChaftController::ensureNotificationTrayIcon() {
    if (!QSystemTrayIcon::isSystemTrayAvailable()) {
      return false;
    }
    if (m_notificationTrayIcon == nullptr) {
      auto trayIcon = std::make_unique<QSystemTrayIcon>(desktopNotificationIcon(),
                                                        this);
      trayIcon->setToolTip(QStringLiteral("Chaft"));
      trayIcon->show();
      m_notificationTrayIcon = std::move(trayIcon);
    }
    return m_notificationTrayIcon != nullptr;
  }

bool ChaftController::storeRuntimeUnlockPassphrase(const QString &passphrase) {
    if (m_setIdentityPassphrase == nullptr) {
      setRuntimeUnlockRequired(true);
      setRuntimeUnlockError(QStringLiteral(
          "Chaft’s local unlock service is unavailable. Restart Chaft and try again."));
      setSyncStatus(QStringLiteral("saved unlock unavailable"));
      return false;
    }
    if (!validateRuntimeDataDirForDispatch()) {
      setRuntimeUnlockRequired(true);
      return false;
    }

    const auto runtimeDirBytes = m_runtimeDir.toUtf8();
    const auto passphraseBytes = passphrase.toUtf8();
    if (!m_setIdentityPassphrase(runtimeDirBytes.constData(),
                                 passphraseBytes.constData())) {
      setRuntimeUnlockRequired(true);
      setRuntimeUnlockError(QStringLiteral(
          "Chaft couldn’t unlock access to the local profile. Check that the profile folder is available and writable, then try again."));
      setSyncStatus(QStringLiteral("local profile unlock failed"));
      return false;
    }
    return true;
  }

void ChaftController::clearStoredRuntimeUnlockPassphrase() {
    if (m_clearIdentityPassphrase != nullptr) {
      if (!validateRuntimeDataDirForDispatch()) {
        return;
      }
      const auto runtimeDirBytes = m_runtimeDir.toUtf8();
      m_clearIdentityPassphrase(runtimeDirBytes.constData());
    }
  }

void ChaftController::setRuntimeUnlockError(const QString &error) {
    if (m_runtimeUnlockError != error) {
      m_runtimeUnlockError = error;
      emit runtimeUnlockChanged();
    }
  }

void ChaftController::handleRuntimeUnlockFailure(const QString &error) {
    if (!isRuntimeUnlockError(error)) {
      return;
    }

    if (error.contains(QStringLiteral("authenticated decryption failed"),
                       Qt::CaseInsensitive)) {
      setRuntimeUnlockError(QStringLiteral(
          "Chaft couldn’t decrypt this local profile. Check its passphrase and try again."));
    }
    clearStoredRuntimeUnlockPassphrase();
    if (!m_identityPassphrase.isEmpty()) {
      secureWipeString(m_identityPassphrase);
      m_identityPassphraseFromEnvironment = false;
      emit runtimeUnlockChanged();
    }
    setRuntimeUnlockRequired(true);
  }

void ChaftController::clearRuntimeSensitiveViewState() {
    invalidateComposerDraftSaves();
    m_composerDraftStoreChecked = false;
    m_composerDraftsLoaded = false;
    m_draftSaveNeedsRetry = false;
    m_composerDrafts.clear();
    emit composerDraftsChanged();
    m_lastAppliedRuntimeWriteGeneration = ++m_runtimeWriteGeneration;
    ++m_messageSearchGeneration;
    ++m_channelSearchGeneration;
    auto *clipboard = QGuiApplication::clipboard();
    if (clipboard != nullptr && clipboard->ownsClipboard()) {
      clipboard->clear(QClipboard::Clipboard);
    }
    if (clipboard != nullptr && clipboard->supportsSelection() &&
        clipboard->ownsSelection()) {
      clipboard->clear(QClipboard::Selection);
    }
    const auto messageSearchStateChanged =
        !m_messageSearchQuery.isEmpty() || !m_messageSearchHits.isEmpty() ||
        m_messageSearchHitCount != 0 || m_messageSearchHasMoreHits;
    const auto channelSearchStateChanged =
        !m_channelSearchQuery.isEmpty() || !m_channelSearchResults.isEmpty();
    m_messageSearchQuery.clear();
    m_messageSearchHits.clear();
    m_messageSearchHitCount = 0;
    m_messageSearchHasMoreHits = false;
    m_channelSearchQuery.clear();
    m_channelSearchResults.clear();
    if (messageSearchStateChanged) {
      emit messageSearchChanged();
    }
    if (channelSearchStateChanged) {
      emit channelSearchChanged();
    }
    setKeyTransferJson(QString());
    if (!m_workspaceId.isEmpty()) {
      applyWorkspaceLoadingSnapshot(m_workspaceId);
    }
  }

void ChaftController::loadFfi() {
    for (const auto &candidate : ffiLibraryCandidates()) {
      m_library.setFileName(candidate);
      if (!m_library.load()) {
        continue;
      }

      m_ffiAbiVersion = reinterpret_cast<FfiAbiVersionFn>(
          m_library.resolve("chaft_ffi_abi_version"));
      if (m_ffiAbiVersion == nullptr ||
          m_ffiAbiVersion() != CHAFT_FFI_EXPECTED_ABI_VERSION) {
        m_ffiAbiVersion = nullptr;
        m_library.unload();
        continue;
      }
      m_freeString = reinterpret_cast<FreeStringFn>(
          m_library.resolve("chaft_string_free"));
      m_storageFormatStatusJson =
          reinterpret_cast<RuntimeStorageFormatStatusResultJsonFn>(
              m_library.resolve("chaft_runtime_storage_format_status_result_json"));
      m_prepareForUpgradeShutdownJson =
          reinterpret_cast<RuntimePrepareForUpgradeShutdownResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_prepare_for_upgrade_shutdown_result_json"));
      m_exportEncryptedBackupJson =
          reinterpret_cast<RuntimeExportEncryptedBackupResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_export_encrypted_backup_result_json"));
      m_restoreEncryptedBackupJson =
          reinterpret_cast<RuntimeRestoreEncryptedBackupResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_restore_encrypted_backup_result_json"));
      m_verifyUpdateFeedV2Json =
          reinterpret_cast<VerifyUpdateFeedV2ResultJsonFn>(
              m_library.resolve("chaft_verify_update_feed_v2_result_json"));
      m_setIdentityPassphrase =
          reinterpret_cast<RuntimeSetIdentityPassphraseFn>(
              m_library.resolve("chaft_runtime_set_identity_passphrase"));
      m_clearIdentityPassphrase =
          reinterpret_cast<RuntimeClearIdentityPassphraseFn>(
              m_library.resolve("chaft_runtime_clear_identity_passphrase"));
      m_loadDesktopDrafts = reinterpret_cast<RuntimeLoadDesktopDraftsResultJsonFn>(
          m_library.resolve("chaft_runtime_load_desktop_drafts_result_json"));
      m_saveDesktopDrafts = reinterpret_cast<RuntimeSaveDesktopDraftsResultJsonFn>(
          m_library.resolve("chaft_runtime_save_desktop_drafts_result_json"));
      m_runtimeSnapshotJson =
          reinterpret_cast<RuntimeSnapshotResultJsonFn>(m_library.resolve(
              "chaft_decrypted_workspace_snapshot_from_runtime_result_json"));
      m_runtimeSnapshotLatestJson =
          reinterpret_cast<RuntimeSnapshotLatestResultJsonFn>(
              m_library.resolve("chaft_decrypted_workspace_snapshot_from_"
                                "runtime_latest_result_json"));
      m_runtimeSnapshotWindowJson =
          reinterpret_cast<RuntimeSnapshotWindowResultJsonFn>(
              m_library.resolve("chaft_decrypted_workspace_snapshot_from_"
                                "runtime_window_result_json"));
      m_runtimeChannelSnapshotLatestJson =
          reinterpret_cast<RuntimeChannelSnapshotLatestResultJsonFn>(
              m_library.resolve("chaft_decrypted_workspace_channel_snapshot_"
                                "from_runtime_latest_result_json"));
      m_runtimeChannelSnapshotWindowJson =
          reinterpret_cast<RuntimeChannelSnapshotWindowResultJsonFn>(
              m_library.resolve("chaft_decrypted_workspace_channel_snapshot_"
                                "from_runtime_window_result_json"));
      m_runtimeWorkspaceThreadPageJson =
          reinterpret_cast<RuntimeWorkspaceThreadPageResultJsonFn>(
              m_library.resolve("chaft_runtime_workspace_thread_page_result_json"));
      m_runtimeWorkspaceMessageContextJson =
          reinterpret_cast<RuntimeWorkspaceMessageContextResultJsonFn>(
              m_library.resolve("chaft_runtime_workspace_message_context_result_json"));
      m_runtimeWorkspaceMemberSearchJson =
          reinterpret_cast<RuntimeWorkspaceMemberSearchResultJsonFn>(
              m_library.resolve("chaft_runtime_search_workspace_members_result_json"));
      m_storeSnapshotJson = reinterpret_cast<StoreSnapshotResultJsonFn>(
          m_library.resolve("chaft_workspace_snapshot_from_store_result_json"));
      m_storeSnapshotLatestJson =
          reinterpret_cast<StoreSnapshotLatestResultJsonFn>(m_library.resolve(
              "chaft_workspace_snapshot_from_store_latest_result_json"));
      m_storeSnapshotWindowJson =
          reinterpret_cast<StoreSnapshotWindowResultJsonFn>(m_library.resolve(
              "chaft_workspace_snapshot_from_store_window_result_json"));
      m_deviceIdJson = reinterpret_cast<RuntimeDeviceIdResultJsonFn>(
          m_library.resolve("chaft_runtime_device_id_result_json"));
      m_listWorkspacesJson =
          reinterpret_cast<RuntimeListWorkspacesResultJsonFn>(
              m_library.resolve("chaft_runtime_list_workspaces_result_json"));
      m_listWorkspacePageJson =
          reinterpret_cast<RuntimeListWorkspacePageResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_workspace_page_result_json"));
      m_listWorkspaceChannelPageJson =
          reinterpret_cast<RuntimeListWorkspaceChannelPageResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_workspace_channel_page_result_json"));
      m_listWorkspaceChannelPageContainingJson = reinterpret_cast<
          RuntimeListWorkspaceChannelPageContainingResultJsonFn>(
          m_library.resolve(
              "chaft_runtime_list_workspace_channel_page_containing_"
              "result_json"));
      m_listWorkspaceMemberPageJson =
          reinterpret_cast<RuntimeListWorkspaceMemberPageResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_workspace_member_page_result_json"));
      m_createWorkspaceJson =
          reinterpret_cast<RuntimeCreateWorkspaceResultJsonFn>(
              m_library.resolve("chaft_runtime_create_workspace_result_json"));
      m_createChannelJson = reinterpret_cast<RuntimeCreateChannelResultJsonFn>(
          m_library.resolve("chaft_runtime_create_channel_result_json"));
      m_createDirectMessageChannelJson =
          reinterpret_cast<RuntimeCreateDirectMessageChannelResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_create_direct_message_channel_result_json"));
      m_updateChannelDetailsJson =
          reinterpret_cast<RuntimeUpdateChannelDetailsResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_channel_details_result_json"));
      m_updateChannelArchiveJson =
          reinterpret_cast<RuntimeUpdateChannelArchiveResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_channel_archive_result_json"));
      m_updateDeviceProfileJson =
          reinterpret_cast<RuntimeUpdateDeviceProfileResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_device_profile_result_json"));
      m_updateLocalPersonProfileJson =
          reinterpret_cast<RuntimeUpdateLocalPersonProfileResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_local_person_profile_result_json"));
      m_updateDeviceProfileWithAvatarJson =
          reinterpret_cast<RuntimeUpdateDeviceProfileWithAvatarResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_device_profile_with_avatar_result_"
                  "json"));
      m_updateLocalPersonProfileWithAvatarJson = reinterpret_cast<
          RuntimeUpdateLocalPersonProfileWithAvatarResultJsonFn>(
          m_library.resolve(
              "chaft_runtime_update_local_person_profile_with_avatar_result_"
              "json"));
      m_publishDeviceKeyPackageJson =
          reinterpret_cast<RuntimePublishDeviceKeyPackageResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_publish_device_key_package_result_json"));
      m_publishPeerEndpointJson =
          reinterpret_cast<RuntimePublishPeerEndpointResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_publish_peer_endpoint_result_json"));
      m_publishPeerEndpointWithReplicaCapabilityJson = reinterpret_cast<
          RuntimePublishPeerEndpointWithReplicaCapabilityResultJsonFn>(
          m_library.resolve(
              "chaft_runtime_publish_peer_endpoint_with_replica_capability_"
              "result_json"));
      m_publishOpenMlsDeviceKeyPackageJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceActionResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_publish_openmls_device_key_package_result_"
                  "json"));
      m_createOpenMlsWorkspaceGroupJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceActionResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_create_openmls_workspace_group_result_json"));
      m_addOpenMlsWorkspaceGroupMemberJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceValueResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_add_openmls_workspace_group_member_result_"
                  "json"));
      m_joinOpenMlsWorkspaceGroupJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceValueResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_join_openmls_workspace_group_result_json"));
      m_updateOpenMlsWorkspaceGroupJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceActionResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_openmls_workspace_group_result_json"));
      m_updateWorkspaceOpenMlsGroupsJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceActionResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_workspace_openmls_groups_result_json"));
      m_reconcileOpenMlsAccessJson =
          reinterpret_cast<RuntimeReconcileOpenMlsAccessResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_reconcile_openmls_access_result_json"));
      m_applyOpenMlsWorkspaceGroupCommitsJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceValueResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_apply_openmls_workspace_group_commits_result_"
                  "json"));
      m_createOpenMlsChannelGroupJson =
          reinterpret_cast<RuntimeOpenMlsChannelActionResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_create_openmls_channel_group_result_json"));
      m_addOpenMlsChannelGroupMemberJson =
          reinterpret_cast<RuntimeOpenMlsChannelValueResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_add_openmls_channel_group_member_result_"
                  "json"));
      m_joinOpenMlsChannelGroupJson =
          reinterpret_cast<RuntimeOpenMlsChannelValueResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_join_openmls_channel_group_result_json"));
      m_updateOpenMlsChannelGroupJson =
          reinterpret_cast<RuntimeOpenMlsChannelActionResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_openmls_channel_group_result_json"));
      m_applyOpenMlsChannelGroupCommitsJson =
          reinterpret_cast<RuntimeOpenMlsChannelValueResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_apply_openmls_channel_group_commits_result_"
                  "json"));
      m_sendMessageJson = reinterpret_cast<RuntimeSendMessageResultJsonFn>(
          m_library.resolve("chaft_runtime_send_message_result_json"));
      m_sendMessageReplyJson =
          reinterpret_cast<RuntimeSendMessageReplyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_send_message_reply_result_json"));
      m_sendAttachmentJson =
          reinterpret_cast<RuntimeSendAttachmentResultJsonFn>(
              m_library.resolve("chaft_runtime_send_attachment_result_json"));
      m_sendAttachmentReplyJson =
          reinterpret_cast<RuntimeSendAttachmentReplyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_send_attachment_reply_result_json"));
      m_saveAttachmentJson =
          reinterpret_cast<RuntimeSaveAttachmentResultJsonFn>(
              m_library.resolve("chaft_runtime_save_attachment_result_json"));
      m_attachmentPreviewJson =
          reinterpret_cast<RuntimeAttachmentPreviewResultJsonFn>(
              m_library.resolve("chaft_runtime_attachment_preview_result_json"));
      m_exportScopedWorkspaceArchiveJson =
          reinterpret_cast<ExportScopedWorkspaceArchiveResultJsonFn>(
              m_library.resolve(
                  "chaft_export_portable_workspace_archive_with_options"));
      m_pruneBlobsJson = reinterpret_cast<RuntimePruneBlobsResultJsonFn>(
          m_library.resolve("chaft_runtime_prune_blobs_result_json"));
      m_roomFilesJson = reinterpret_cast<RuntimeRoomFilesResultJsonFn>(
          m_library.resolve("chaft_runtime_room_files_result_json"));
      m_editMessageJson = reinterpret_cast<RuntimeEditMessageResultJsonFn>(
          m_library.resolve("chaft_runtime_edit_message_result_json"));
      m_deleteMessageJson = reinterpret_cast<RuntimeDeleteMessageResultJsonFn>(
          m_library.resolve("chaft_runtime_delete_message_result_json"));
      m_addReactionJson = reinterpret_cast<RuntimeAddReactionResultJsonFn>(
          m_library.resolve("chaft_runtime_add_reaction_result_json"));
      m_removeReactionJson =
          reinterpret_cast<RuntimeRemoveReactionResultJsonFn>(
              m_library.resolve("chaft_runtime_remove_reaction_result_json"));
      m_workspaceMessageReactionsJson =
          reinterpret_cast<RuntimeWorkspaceMessageReactionsResultJsonFn>(
              m_library.resolve("chaft_runtime_workspace_message_reactions_result_json"));
      m_markChannelReadJson =
          reinterpret_cast<RuntimeMarkChannelReadResultJsonFn>(
              m_library.resolve("chaft_runtime_mark_channel_read_result_json"));
      m_createWorkspaceWithAccessPolicyJson =
          reinterpret_cast<RuntimeCreateWorkspaceWithAccessPolicyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_create_workspace_with_access_policy_result_json"));
      m_inviteMemberJson = reinterpret_cast<RuntimeInviteMemberResultJsonFn>(
          m_library.resolve("chaft_runtime_invite_member_result_json"));
      m_createWorkspaceInviteJson =
          reinterpret_cast<RuntimeCreateWorkspaceInviteResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_create_workspace_invite_result_json"));
      m_createWorkspaceInviteWithMaxClaimsJson = reinterpret_cast<
          RuntimeCreateWorkspaceInviteWithMaxClaimsResultJsonFn>(
          m_library.resolve(
              "chaft_runtime_create_workspace_invite_with_max_claims_result_"
              "json"));
      m_prepareWorkspaceInviteClaimJson =
          reinterpret_cast<RuntimePrepareWorkspaceInviteClaimResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_prepare_workspace_invite_claim_result_json"));
      m_prepareWorkspaceInviteClaimWithAvatarJson =
          reinterpret_cast<RuntimePrepareWorkspaceInviteClaimWithAvatarResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_prepare_workspace_invite_claim_with_avatar_result_json"));
      m_claimWorkspaceInviteJson =
          reinterpret_cast<RuntimeWorkspaceInviteEnvelopeResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_claim_workspace_invite_result_json"));
      m_importWorkspaceInviteResponseJson =
          reinterpret_cast<RuntimeWorkspaceInviteEnvelopeResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_import_workspace_invite_response_result_json"));
      m_recordWorkspaceInviteJson =
          reinterpret_cast<RuntimeRecordWorkspaceInviteResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_record_workspace_invite_result_json"));
      m_resolveWorkspaceInviteJson =
          reinterpret_cast<RuntimeResolveWorkspaceInviteResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_resolve_workspace_invite_result_json"));
      m_recordWorkspaceJoinRequestJson =
          reinterpret_cast<RuntimeRecordWorkspaceJoinRequestResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_record_workspace_join_request_result_json"));
      m_recordWorkspaceJoinRequestWithResponseRouteJson = reinterpret_cast<
          RuntimeRecordWorkspaceJoinRequestWithResponseRouteResultJsonFn>(
          m_library.resolve(
              "chaft_runtime_record_workspace_join_request_with_response_route_"
              "result_json"));
      m_resolveWorkspaceJoinRequestJson =
          reinterpret_cast<RuntimeResolveWorkspaceJoinRequestResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_resolve_workspace_join_request_result_json"));
      m_updateMemberRoleJson =
          reinterpret_cast<RuntimeUpdateMemberRoleResultJsonFn>(
              m_library.resolve("chaft_runtime_update_member_role_result_json"));
      m_workspaceOwnershipJson =
          reinterpret_cast<RuntimeWorkspaceOwnershipResultJsonFn>(
              m_library.resolve("chaft_runtime_workspace_ownership_result_json"));
      m_deleteWorkspaceJson = reinterpret_cast<RuntimeDeleteWorkspaceResultJsonFn>(
          m_library.resolve("chaft_runtime_delete_workspace_result_json"));
      m_updateWorkspaceAccessPolicyJson =
          reinterpret_cast<RuntimeUpdateWorkspaceAccessPolicyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_update_workspace_access_policy_result_json"));
      m_removeMemberWithOpenMlsJson =
          reinterpret_cast<RuntimeRemoveMemberResultJsonFn>(m_library.resolve(
              "chaft_runtime_remove_member_with_openmls_result_json"));
      m_removeMemberWithKeyRotationJson =
          reinterpret_cast<RuntimeRemoveMemberResultJsonFn>(m_library.resolve(
              "chaft_runtime_remove_member_with_key_rotation_result_json"));
      m_addChannelMemberJson =
          reinterpret_cast<RuntimeAddChannelMemberResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_add_channel_member_result_json"));
      m_removeChannelMemberWithOpenMlsJson =
          reinterpret_cast<RuntimeRemoveChannelMemberResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_remove_channel_member_with_openmls_result_"
                  "json"));
      m_removeChannelMemberWithKeyRotationJson =
          reinterpret_cast<RuntimeRemoveChannelMemberResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_remove_channel_member_with_key_rotation_"
                  "result_json"));
      m_exportWorkspaceKeyJson =
          reinterpret_cast<RuntimeExportWorkspaceKeyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_export_workspace_key_result_json"));
      m_exportTrustSnapshotJson =
          reinterpret_cast<RuntimeExportTrustSnapshotResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_export_trust_snapshot_result_json"));
      m_rotateWorkspaceManualKeysJson =
          reinterpret_cast<RuntimeRotateWorkspaceManualKeysResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_rotate_workspace_manual_keys_result_json"));
      m_rotateWorkspaceForSuspectedCompromiseJson = reinterpret_cast<
          RuntimeRotateWorkspaceForSuspectedCompromiseResultJsonFn>(
          m_library.resolve(
              "chaft_runtime_rotate_workspace_for_suspected_compromise_"
              "result_json"));
      m_detectCompromiseJson =
          reinterpret_cast<RuntimeDetectCompromiseResultJsonFn>(
              m_library.resolve("chaft_runtime_detect_compromise_result_json"));
      m_respondCompromiseJson =
          reinterpret_cast<RuntimeOpenMlsWorkspaceActionResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_respond_compromise_result_json"));
      m_importWorkspaceKeyJson =
          reinterpret_cast<RuntimeImportWorkspaceKeyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_import_workspace_key_result_json"));
      m_exportChannelKeyJson =
          reinterpret_cast<RuntimeExportChannelKeyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_export_channel_key_result_json"));
      m_rotateChannelKeyJson =
          reinterpret_cast<RuntimeRotateChannelKeyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_rotate_channel_key_result_json"));
      m_importChannelKeyJson =
          reinterpret_cast<RuntimeImportChannelKeyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_import_channel_key_result_json"));
      m_exportRecoveryBundleJson =
          reinterpret_cast<RuntimeExportRecoveryBundleResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_export_recovery_bundle_result_json"));
      m_importRecoveryBundleJson =
          reinterpret_cast<RuntimeImportRecoveryBundleResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_import_recovery_bundle_result_json"));
      m_reindexWorkspaceSearchJson =
          reinterpret_cast<RuntimeReindexWorkspaceSearchResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_reindex_workspace_search_result_json"));
      m_searchWorkspaceJson =
          reinterpret_cast<RuntimeSearchWorkspaceResultJsonFn>(
              m_library.resolve("chaft_runtime_search_workspace_result_json"));
      m_searchWorkspaceChannelsJson =
          reinterpret_cast<RuntimeSearchWorkspaceChannelsResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_search_workspace_channels_result_json"));
      m_publishWorkspaceJson =
          reinterpret_cast<RuntimeDirectSyncResultJsonFn>(m_library.resolve(
              "chaft_runtime_publish_workspace_direct_result_json"));
      m_backupWorkspaceJson =
          reinterpret_cast<RuntimeDirectSyncResultJsonFn>(m_library.resolve(
              "chaft_runtime_backup_workspace_direct_result_json"));
      m_publishEventWithTrustSnapshotJson =
          reinterpret_cast<RuntimeDirectEventPublishResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_publish_event_with_trust_snapshot_direct_"
                  "result_json"));
      m_pullWorkspaceJson = reinterpret_cast<RuntimeDirectSyncResultJsonFn>(
          m_library.resolve("chaft_runtime_pull_workspace_direct_result_json"));
      m_syncWorkspaceJson = reinterpret_cast<RuntimeDirectSyncResultJsonFn>(
          m_library.resolve("chaft_runtime_sync_workspace_direct_result_json"));
      m_retryBlobTransfersJson =
          reinterpret_cast<RuntimeDirectRetryResultJsonFn>(m_library.resolve(
              "chaft_runtime_retry_blob_transfers_direct_result_json"));
      m_submitJoinRequestDirectJson =
          reinterpret_cast<RuntimeSubmitJoinRequestDirectResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_submit_join_request_direct_result_json"));
      m_pullJoinRequestsDirectJson =
          reinterpret_cast<RuntimePullJoinAccessDirectResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_pull_join_requests_direct_result_json"));
      m_pullJoinResponsesDirectJson =
          reinterpret_cast<RuntimePullJoinAccessDirectResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_pull_join_responses_direct_result_json"));
      m_pullJoinResponsesForRequestsDirectJson = reinterpret_cast<
          RuntimePullJoinResponsesForRequestsDirectResultJsonFn>(
          m_library.resolve(
              "chaft_runtime_pull_join_responses_for_requests_direct_result_"
              "json"));
      m_workspacePublishQueueJson =
          reinterpret_cast<RuntimeWorkspacePublishQueueResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_workspace_publish_queue_result_json"));
      m_workspaceStorageHealthJson =
          reinterpret_cast<RuntimeWorkspaceStorageHealthResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_workspace_storage_health_result_json"));
      m_repairWorkspaceStorageMetadataJson =
          reinterpret_cast<RuntimeRepairWorkspaceStorageMetadataResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_repair_workspace_storage_metadata_result_"
                  "json"));
      m_startDirectPeerJson =
          reinterpret_cast<RuntimeStartDirectPeerResultJsonFn>(
              m_library.resolve("chaft_runtime_start_direct_peer_result_json"));
      m_startIrohPeerJson = reinterpret_cast<RuntimeStartIrohPeerResultJsonFn>(
          m_library.resolve("chaft_runtime_start_iroh_peer_result_json"));
      m_startIrohPeerWithPolicyJson =
          reinterpret_cast<RuntimeStartIrohPeerWithPolicyResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_start_iroh_peer_with_policy_result_json"));
      m_listJoinRequestInboxJson =
          reinterpret_cast<RuntimeListJoinRequestInboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_join_request_inbox_result_json"));
      m_listJoinRequestInboxForWorkspaceJson =
          reinterpret_cast<
              RuntimeListJoinRequestInboxForWorkspaceResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_join_request_inbox_for_workspace_"
                  "result_json"));
      m_ackJoinRequestInboxEntryJson =
          reinterpret_cast<RuntimeAckJoinRequestInboxEntryResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_ack_join_request_inbox_entry_result_json"));
      m_queueJoinRequestOutboxJson =
          reinterpret_cast<RuntimeQueueJoinRequestOutboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_queue_join_request_outbox_result_json"));
      m_listJoinRequestOutboxJson =
          reinterpret_cast<RuntimeListJoinRequestOutboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_join_request_outbox_result_json"));
      m_listDueJoinRequestOutboxJson =
          reinterpret_cast<RuntimeListJoinRequestOutboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_due_join_request_outbox_result_json"));
      m_submitJoinRequestOutboxEntryDirectJson =
          reinterpret_cast<RuntimeSubmitJoinRequestOutboxEntryDirectResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_submit_join_request_outbox_entry_direct_result_"
                  "json"));
      m_ackJoinRequestOutboxEntryJson =
          reinterpret_cast<RuntimeAckJoinRequestOutboxEntryResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_ack_join_request_outbox_entry_result_json"));
      m_listJoinResponseInboxJson =
          reinterpret_cast<RuntimeListJoinResponseInboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_join_response_inbox_result_json"));
      m_listJoinResponseInboxScopedJson =
          reinterpret_cast<RuntimeListJoinResponseInboxScopedResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_join_response_inbox_scoped_result_"
                  "json"));
      m_ackJoinResponseInboxEntryJson =
          reinterpret_cast<RuntimeAckJoinResponseInboxEntryResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_ack_join_response_inbox_entry_result_json"));
      m_stageJoinResponseInboxJson =
          reinterpret_cast<RuntimeStageJoinResponseInboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_stage_join_response_inbox_result_json"));
      m_queueJoinResponseOutboxJson =
          reinterpret_cast<RuntimeQueueJoinResponseOutboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_queue_join_response_outbox_result_json"));
      m_listJoinResponseOutboxJson =
          reinterpret_cast<RuntimeListJoinResponseOutboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_join_response_outbox_result_json"));
      m_listDueJoinResponseOutboxJson =
          reinterpret_cast<RuntimeListJoinResponseOutboxResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_list_due_join_response_outbox_result_json"));
      m_submitJoinResponseOutboxEntryDirectJson =
          reinterpret_cast<RuntimeSubmitJoinResponseOutboxEntryDirectResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_submit_join_response_outbox_entry_direct_result_"
                  "json"));
      m_ackJoinResponseOutboxEntryJson =
          reinterpret_cast<RuntimeAckJoinResponseOutboxEntryResultJsonFn>(
              m_library.resolve(
                  "chaft_runtime_ack_join_response_outbox_entry_result_json"));
      m_stopDirectPeerJson =
          reinterpret_cast<RuntimeStopDirectPeerResultJsonFn>(
              m_library.resolve("chaft_runtime_stop_direct_peer_result_json"));

      m_ffiReady =
          m_freeString != nullptr &&
          (m_runtimeSnapshotJson != nullptr ||
           m_runtimeSnapshotLatestJson != nullptr) &&
          m_deviceIdJson != nullptr && m_createWorkspaceJson != nullptr &&
          m_createWorkspaceWithAccessPolicyJson != nullptr &&
          (m_listWorkspacesJson != nullptr ||
           m_listWorkspacePageJson != nullptr) &&
          m_createChannelJson != nullptr && m_sendMessageJson != nullptr &&
          m_updateDeviceProfileJson != nullptr &&
          m_updateLocalPersonProfileJson != nullptr &&
          m_publishDeviceKeyPackageJson != nullptr &&
          m_sendAttachmentJson != nullptr && m_saveAttachmentJson != nullptr &&
          m_pruneBlobsJson != nullptr && m_editMessageJson != nullptr &&
          m_deleteMessageJson != nullptr && m_addReactionJson != nullptr &&
          m_removeReactionJson != nullptr && m_markChannelReadJson != nullptr &&
          m_inviteMemberJson != nullptr &&
          m_createWorkspaceInviteJson != nullptr &&
          m_createWorkspaceInviteWithMaxClaimsJson != nullptr &&
          m_prepareWorkspaceInviteClaimJson != nullptr &&
          m_claimWorkspaceInviteJson != nullptr &&
          m_importWorkspaceInviteResponseJson != nullptr &&
          m_recordWorkspaceInviteJson != nullptr &&
          m_resolveWorkspaceInviteJson != nullptr &&
          m_recordWorkspaceJoinRequestJson != nullptr &&
          m_recordWorkspaceJoinRequestWithResponseRouteJson != nullptr &&
          m_resolveWorkspaceJoinRequestJson != nullptr &&
          m_updateMemberRoleJson != nullptr &&
          m_updateWorkspaceAccessPolicyJson != nullptr &&
          m_removeMemberWithOpenMlsJson != nullptr &&
          m_removeMemberWithKeyRotationJson != nullptr &&
          m_publishOpenMlsDeviceKeyPackageJson != nullptr &&
          m_createOpenMlsWorkspaceGroupJson != nullptr &&
          m_addOpenMlsWorkspaceGroupMemberJson != nullptr &&
          m_joinOpenMlsWorkspaceGroupJson != nullptr &&
          m_updateOpenMlsWorkspaceGroupJson != nullptr &&
          m_updateWorkspaceOpenMlsGroupsJson != nullptr &&
          m_applyOpenMlsWorkspaceGroupCommitsJson != nullptr &&
          m_createOpenMlsChannelGroupJson != nullptr &&
          m_addOpenMlsChannelGroupMemberJson != nullptr &&
          m_joinOpenMlsChannelGroupJson != nullptr &&
          m_updateOpenMlsChannelGroupJson != nullptr &&
          m_applyOpenMlsChannelGroupCommitsJson != nullptr &&
          m_addChannelMemberJson != nullptr &&
          m_removeChannelMemberWithOpenMlsJson != nullptr &&
          m_removeChannelMemberWithKeyRotationJson != nullptr &&
          m_exportWorkspaceKeyJson != nullptr &&
          m_exportTrustSnapshotJson != nullptr &&
          m_rotateWorkspaceManualKeysJson != nullptr &&
          m_rotateWorkspaceForSuspectedCompromiseJson != nullptr &&
          m_detectCompromiseJson != nullptr &&
          m_respondCompromiseJson != nullptr &&
          m_importWorkspaceKeyJson != nullptr &&
          m_exportChannelKeyJson != nullptr &&
          m_rotateChannelKeyJson != nullptr &&
          m_importChannelKeyJson != nullptr &&
          m_exportRecoveryBundleJson != nullptr &&
          m_importRecoveryBundleJson != nullptr &&
          m_reindexWorkspaceSearchJson != nullptr &&
          m_searchWorkspaceJson != nullptr &&
          m_publishWorkspaceJson != nullptr &&
          m_backupWorkspaceJson != nullptr &&
          m_publishEventWithTrustSnapshotJson != nullptr &&
          m_pullWorkspaceJson != nullptr && m_syncWorkspaceJson != nullptr &&
          m_retryBlobTransfersJson != nullptr &&
          m_submitJoinRequestDirectJson != nullptr &&
          m_pullJoinResponsesForRequestsDirectJson != nullptr &&
          m_startDirectPeerJson != nullptr &&
          m_listJoinRequestInboxJson != nullptr &&
          m_listJoinRequestInboxForWorkspaceJson != nullptr &&
          m_ackJoinRequestInboxEntryJson != nullptr &&
          m_queueJoinRequestOutboxJson != nullptr &&
          m_listJoinRequestOutboxJson != nullptr &&
          m_listDueJoinRequestOutboxJson != nullptr &&
          m_submitJoinRequestOutboxEntryDirectJson != nullptr &&
          m_ackJoinRequestOutboxEntryJson != nullptr &&
          m_listJoinResponseInboxJson != nullptr &&
          m_listJoinResponseInboxScopedJson != nullptr &&
          m_ackJoinResponseInboxEntryJson != nullptr &&
          m_stageJoinResponseInboxJson != nullptr &&
          m_queueJoinResponseOutboxJson != nullptr &&
          m_listJoinResponseOutboxJson != nullptr &&
          m_listDueJoinResponseOutboxJson != nullptr &&
          m_submitJoinResponseOutboxEntryDirectJson != nullptr &&
          m_ackJoinResponseOutboxEntryJson != nullptr &&
          m_stopDirectPeerJson != nullptr;
      if (m_ffiReady) {
        return;
      }

      m_library.unload();
    }

    setSyncStatus(QStringLiteral("local service unavailable"));
  }

bool ChaftController::ensureFfiReady() {
    if (m_ffiReady) {
      return true;
    }
    setSyncStatus(QStringLiteral("local service unavailable"));
    return false;
  }

bool ChaftController::validateFfiPathForDispatch(const QString &path, const QString &label,
                                  bool allowEmpty) {
    if (path.isEmpty()) {
      if (allowEmpty) {
        return true;
      }
      setSyncStatus(QStringLiteral("%1 required").arg(label));
      return false;
    }

    QString metadataError;
    if (!validateMetadataTextForWrite(path, kMaxFfiPathBytes, label,
                                      QStringLiteral("64 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    return true;
  }

bool ChaftController::validateRuntimeDataDirForDispatch() {
    if (m_runtimeDir.isEmpty()) {
      setSyncStatus(QStringLiteral("workspace data unavailable"));
      return false;
    }
    return validateFfiPathForDispatch(
        m_runtimeDir, QStringLiteral("runtime data directory"), false);
  }

bool ChaftController::validateRuntimePathsForDispatch() {
    return validateRuntimeDataDirForDispatch() &&
           validateFfiPathForDispatch(
               m_identityFile, QStringLiteral("identity file path"), true);
  }

bool ChaftController::validateRawEventStorePathForDispatch() {
    return validateFfiPathForDispatch(
        m_eventStorePath, QStringLiteral("local history path"), false);
  }

bool ChaftController::ensureRuntimeAccessReady() {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_runtimeAccessSuspendedUntilUnlock) {
      setSyncStatus(QStringLiteral("workspace locked"));
      return false;
    }
    if (m_runtimeUnlockRequired) {
      setSyncStatus(QStringLiteral("passphrase required"));
      return false;
    }
    if (m_rawEventStoreMode) {
      setSyncStatus(QStringLiteral("open a workspace to do this"));
      return false;
    }
    return validateRuntimePathsForDispatch();
  }

bool ChaftController::selectedWorkspaceIdForDispatch(QString *workspaceId, bool allowEmpty,
                                      const QString &emptyStatus) {
    const auto normalizedWorkspaceId = m_workspaceId.trimmed();
    if (m_workspaceId != normalizedWorkspaceId) {
      m_workspaceId = normalizedWorkspaceId;
      emit selectedWorkspaceChanged();
    }
    if (m_workspaceId.isEmpty()) {
      workspaceId->clear();
      if (!allowEmpty) {
        setSyncStatus(emptyStatus);
        return false;
      }
      return true;
    }

    QString metadataError;
    if (!validateMetadataTextForWrite(m_workspaceId, kMaxWorkspaceIdBytes,
                                      QStringLiteral("workspace ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    *workspaceId = m_workspaceId;
    return true;
  }

bool ChaftController::ensureRuntimeWorkspace() {
    if (!ensureRuntimeAccessReady()) {
      return false;
    }
    if (m_runtimeDir.isEmpty()) {
      setSyncStatus(QStringLiteral("workspace data unavailable"));
      return false;
    }

    QString workspaceId;
    if (!selectedWorkspaceIdForDispatch(
            &workspaceId, false, QStringLiteral("workspace required"))) {
      return false;
    }
    return true;
  }

} // namespace chaft::desktop
