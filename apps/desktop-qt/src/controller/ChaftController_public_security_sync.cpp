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
#include <utility>

namespace chaft::desktop {

bool ChaftController::removeMember(const QString &deviceId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedDeviceId = deviceId.trimmed();
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("person required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("person support code"), QStringLiteral("512 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_removeMemberWithOpenMlsJson == nullptr &&
        m_removeMemberWithKeyRotationJson == nullptr) {
      setSyncStatus(QStringLiteral("member removal unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("removing workspace member..."));
    runMemberRemove(normalizedDeviceId, generation);
    return true;
  }

bool ChaftController::loadMoreMembers() {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_memberPageInFlight) {
      setSyncStatus(QStringLiteral("member page already loading"));
      return false;
    }
    if (m_listWorkspaceMemberPageJson == nullptr) {
      setSyncStatus(QStringLiteral("member paging unavailable"));
      return false;
    }

    const auto members =
        m_workspaceSnapshot.value(QStringLiteral("members")).toList();
    const auto memberCount =
        m_workspaceSnapshot.value(QStringLiteral("memberCount")).toULongLong();
    const auto startIndex = static_cast<std::size_t>(members.size());
    if (memberCount > 0 && static_cast<qulonglong>(startIndex) >= memberCount) {
      setSyncStatus(QStringLiteral("all members loaded"));
      return false;
    }

    const auto generation = ++m_memberPageGeneration;
    setMemberPageInFlight(true);
    setSyncStatus(QStringLiteral("loading members..."));
    runWorkspaceMemberPageLoad(startIndex, configuredMemberPageLimit(),
                               m_workspaceId, generation);
    return true;
  }

bool ChaftController::addChannelMember(const QString &channelId,
                                    const QString &deviceId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    const auto normalizedDeviceId = deviceId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("support code"), QStringLiteral("512 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_addChannelMemberJson == nullptr) {
      setSyncStatus(QStringLiteral("room access changes unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("granting room access..."));
    runChannelMemberAdd(normalizedChannelId, normalizedDeviceId, generation);
    return true;
  }

bool ChaftController::removeChannelMember(const QString &channelId,
                                       const QString &deviceId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    const auto normalizedDeviceId = deviceId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("support code"), QStringLiteral("512 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_removeChannelMemberWithOpenMlsJson == nullptr &&
        m_removeChannelMemberWithKeyRotationJson == nullptr) {
      setSyncStatus(QStringLiteral("room access removal unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("removing room access..."));
    runChannelMemberRemove(normalizedChannelId, normalizedDeviceId, generation);
    return true;
  }

QString ChaftController::pendingSecurityTransferStatus() const {
    if (m_keyTransferJson.isEmpty() || keyTransferFromJoinResponseInbox()) {
      return {};
    }
    const auto label = keyTransferStatusLabel(m_keyTransferJson.toUtf8());
    if (label == QStringLiteral("secure access")) {
      return pendingWorkspaceAccessResponseStatus();
    }
    if (label == QStringLiteral("decryption key kit")) {
      return QStringLiteral("Save or discard the prepared message key backup first.");
    }
    return {};
  }

bool ChaftController::exportWorkspaceKey() {
    const auto pendingTransfer = pendingSecurityTransferStatus();
    if (!pendingTransfer.isEmpty()) {
      setSyncStatus(pendingTransfer);
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    if (m_exportWorkspaceKeyJson == nullptr) {
      setSyncStatus(QStringLiteral("workspace access export unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("creating workspace access file..."));
    runWorkspaceJsonExport(m_exportWorkspaceKeyJson,
                           QStringLiteral("workspace access file ready"));
    return true;
  }

bool ChaftController::exportTrustSnapshot() {
    const auto pendingTransfer = pendingSecurityTransferStatus();
    if (!pendingTransfer.isEmpty()) {
      setSyncStatus(pendingTransfer);
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    if (m_exportTrustSnapshotJson == nullptr) {
      setSyncStatus(QStringLiteral("access record export unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("exporting access record..."));
    runWorkspaceJsonExport(m_exportTrustSnapshotJson,
                           QStringLiteral("access record exported"));
    return true;
  }

bool ChaftController::rotateWorkspaceManualKeys() {
    const auto pendingTransfer = pendingSecurityTransferStatus();
    if (!pendingTransfer.isEmpty()) {
      setSyncStatus(pendingTransfer);
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    if (m_rotateWorkspaceForSuspectedCompromiseJson == nullptr) {
      setSyncStatus(QStringLiteral("access refresh unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("refreshing workspace access..."));
    runWorkspaceCompromiseRotation(generation);
    return true;
  }

bool ChaftController::detectCompromise() {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight() || keyTransferInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    if (m_detectCompromiseJson == nullptr) {
      setSyncStatus(QStringLiteral("security review unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("reviewing security..."));
    return runWorkspaceCompromiseDetection();
  }

bool ChaftController::importWorkspaceKey(const QString &keyJson) {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_rawEventStoreMode) {
      setSyncStatus(QStringLiteral("open a workspace to import access"));
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedKeyJson = keyJson.trimmed();
    if (normalizedKeyJson.isEmpty()) {
      setSyncStatus(QStringLiteral("workspace access file required"));
      return false;
    }
    QString jsonError;
    if (!validateJsonTextForImport(normalizedKeyJson, kMaxKeyTransferJsonBytes,
                                   QStringLiteral("workspace access file"),
                                   QStringLiteral("256 KB"), &jsonError)) {
      setSyncStatus(jsonError);
      return false;
    }
    if (m_importWorkspaceKeyJson == nullptr) {
      setSyncStatus(QStringLiteral("workspace access import unavailable"));
      return false;
    }

    const auto hadRuntimeWorkspace = hasRuntimeWorkspace();
    const auto previousWorkspaceId = m_workspaceId;
    const auto generation = ++m_runtimeWriteGeneration;
    setLastRecoveryImportedChannelCount(0);
    setSyncStatus(QStringLiteral("importing workspace access..."));
    runWorkspaceKeyImport(m_importWorkspaceKeyJson, normalizedKeyJson,
                          previousWorkspaceId, hadRuntimeWorkspace, generation,
                          QStringLiteral("workspace access imported"));
    return true;
  }

bool ChaftController::exportChannelKey(const QString &channelId) {
    const auto pendingTransfer = pendingSecurityTransferStatus();
    if (!pendingTransfer.isEmpty()) {
      setSyncStatus(pendingTransfer);
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_exportChannelKeyJson == nullptr) {
      setSyncStatus(QStringLiteral("room access export unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("creating room access file..."));
    runChannelKeyExport(normalizedChannelId,
                        QStringLiteral("room access file ready"));
    return true;
  }

bool ChaftController::rotateChannelKey(const QString &channelId) {
    const auto pendingTransfer = pendingSecurityTransferStatus();
    if (!pendingTransfer.isEmpty()) {
      setSyncStatus(pendingTransfer);
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_rotateChannelKeyJson == nullptr) {
      setSyncStatus(QStringLiteral("room access refresh unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("refreshing room access..."));
    runChannelKeyRotation(normalizedChannelId, generation);
    return true;
  }

bool ChaftController::importChannelKey(const QString &keyJson) {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_rawEventStoreMode) {
      setSyncStatus(QStringLiteral("open a workspace to import room access"));
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedKeyJson = keyJson.trimmed();
    if (normalizedKeyJson.isEmpty()) {
      setSyncStatus(QStringLiteral("room access file required"));
      return false;
    }
    QString jsonError;
    if (!validateJsonTextForImport(normalizedKeyJson, kMaxKeyTransferJsonBytes,
                                   QStringLiteral("room access file"),
                                   QStringLiteral("256 KB"), &jsonError)) {
      setSyncStatus(jsonError);
      return false;
    }
    if (m_importChannelKeyJson == nullptr) {
      setSyncStatus(QStringLiteral("room access import unavailable"));
      return false;
    }

    const auto hadRuntimeWorkspace = hasRuntimeWorkspace();
    const auto previousWorkspaceId = m_workspaceId;
    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("importing room access..."));
    runChannelKeyImport(normalizedKeyJson, previousWorkspaceId,
                        hadRuntimeWorkspace, generation);
    return true;
  }

bool ChaftController::exportRecoveryBundle(const QString &passphrase) {
    const auto pendingTransfer = pendingSecurityTransferStatus();
    if (!pendingTransfer.isEmpty()) {
      setSyncStatus(pendingTransfer);
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    if (passphrase.trimmed().isEmpty()) {
      setSyncStatus(QStringLiteral("key kit passphrase required"));
      return false;
    }
    if (passphrase.size() < kMinDecryptionKeyKitPassphraseCharacters) {
      setSyncStatus(
          QStringLiteral("key kit passphrase must use at least 12 characters"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(passphrase, kMaxPassphraseBytes,
                                      QStringLiteral("key kit passphrase"),
                                      QStringLiteral("16 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_exportRecoveryBundleJson == nullptr) {
      setSyncStatus(QStringLiteral("decryption key kit export unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("creating decryption key kit..."));
    runRecoveryBundleExport(passphrase,
                            QStringLiteral("decryption key kit ready"));
    return true;
  }

bool ChaftController::importRecoveryBundle(const QString &bundleJson,
                                        const QString &passphrase) {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_rawEventStoreMode) {
      setSyncStatus(QStringLiteral("open a workspace to import keys"));
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedBundleJson = bundleJson.trimmed();
    if (normalizedBundleJson.isEmpty()) {
      setSyncStatus(QStringLiteral("decryption key kit required"));
      return false;
    }
    QString jsonError;
    if (!validateJsonTextForImport(normalizedBundleJson,
                                   kMaxRecoveryBundleJsonBytes,
                                   QStringLiteral("decryption key kit"),
                                   QStringLiteral("4 MB"), &jsonError)) {
      setSyncStatus(jsonError);
      return false;
    }
    if (passphrase.trimmed().isEmpty()) {
      setSyncStatus(QStringLiteral("key kit passphrase required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(passphrase, kMaxPassphraseBytes,
                                      QStringLiteral("key kit passphrase"),
                                      QStringLiteral("16 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_importRecoveryBundleJson == nullptr) {
      setSyncStatus(QStringLiteral("decryption key kit import unavailable"));
      return false;
    }

    const auto hadRuntimeWorkspace = hasRuntimeWorkspace();
    const auto previousWorkspaceId = m_workspaceId;
    const auto generation = ++m_runtimeWriteGeneration;
    setLastRecoveryImportedChannelCount(0);
    setSyncStatus(QStringLiteral("importing decryption key kit..."));
    runRecoveryBundleImport(normalizedBundleJson, passphrase,
                            previousWorkspaceId, hadRuntimeWorkspace,
                            generation);
    return true;
  }

bool ChaftController::reindexWorkspaceSearch() {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_searchReindexInFlight) {
      setSyncStatus(QStringLiteral("search refresh already running"));
      return false;
    }
    if (m_reindexWorkspaceSearchJson == nullptr) {
      setSyncStatus(QStringLiteral("search refresh unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("refreshing search..."));
    runWorkspaceSearchReindex();
    return true;
  }

bool ChaftController::searchWorkspaceMessages(const QString &query) {
    const auto generation = ++m_messageSearchGeneration;
    const auto normalizedQuery = query.trimmed();
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedQuery, kMaxSearchQueryBytes,
                                      QStringLiteral("search query"),
                                      QStringLiteral("512 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!queryHasSearchTerms(normalizedQuery)) {
      if (!m_messageSearchQuery.isEmpty() || !m_messageSearchHits.isEmpty() ||
          m_messageSearchHitCount != 0 || m_messageSearchHasMoreHits) {
        m_messageSearchQuery.clear();
        m_messageSearchHits.clear();
        m_messageSearchHitCount = 0;
        m_messageSearchHasMoreHits = false;
        emit messageSearchChanged();
      }
      return true;
    }

    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_searchWorkspaceJson == nullptr) {
      setSyncStatus(QStringLiteral("search unavailable"));
      return false;
    }

    runWorkspaceSearch(normalizedQuery, generation);
    return true;
  }

bool ChaftController::searchWorkspaceChannels(const QString &query) {
    const auto generation = ++m_channelSearchGeneration;
    const auto normalizedQuery = query.trimmed();
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedQuery, kMaxSearchQueryBytes,
                                      QStringLiteral("search query"),
                                      QStringLiteral("512 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!queryHasSearchTerms(normalizedQuery)) {
      if (!m_channelSearchQuery.isEmpty() ||
          !m_channelSearchResults.isEmpty()) {
        m_channelSearchQuery.clear();
        m_channelSearchResults.clear();
        emit channelSearchChanged();
      }
      return true;
    }

    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_searchWorkspaceChannelsJson == nullptr) {
      setSyncStatus(QStringLiteral("room search unavailable"));
      return false;
    }

    runWorkspaceChannelSearch(normalizedQuery, generation);
    return true;
  }

bool ChaftController::setAutomaticSyncEnabled(bool enabled) {
    if (m_automaticSyncEnabled == enabled) {
      return true;
    }
    const auto previous = m_automaticSyncEnabled;
    m_automaticSyncEnabled = enabled;
    if (!persistDesktopConfig()) {
      m_automaticSyncEnabled = previous;
      setSyncStatus(QStringLiteral("Could not save the automatic sync setting."));
      return false;
    }
    emit automaticSyncEnabledChanged();
    return true;
  }

bool ChaftController::storeIncomingPeerConnectionsAllowed(bool allowed) {
    if (m_incomingPeerConnectionsAllowed == allowed) {
      return true;
    }
    const auto previous = m_incomingPeerConnectionsAllowed;
    m_incomingPeerConnectionsAllowed = allowed;
    if (!persistDesktopConfig()) {
      m_incomingPeerConnectionsAllowed = previous;
      setSyncStatus(QStringLiteral("Could not save the incoming connections setting."));
      return false;
    }
    emit incomingPeerConnectionsAllowedChanged();
    return true;
  }

bool ChaftController::setIncomingPeerConnectionsAllowed(bool allowed) {
    if (!allowed) {
      return stopLocalPeer();
    }
    if (!storeIncomingPeerConnectionsAllowed(true)) {
      return false;
    }
    startBackgroundReachability();
    return true;
  }

void ChaftController::startBackgroundReachability() {
    if (!m_ffiReady || m_rawEventStoreMode || m_peerHostingInFlight ||
        peerHosting() || !m_incomingPeerConnectionsAllowed ||
        !backgroundReachabilityEnabled()) {
      return;
    }
    m_backgroundReachabilityRetryScheduled = false;
    if (m_startIrohPeerJson != nullptr ||
        m_startIrohPeerWithPolicyJson != nullptr) {
      m_backgroundReachabilityFallbackPending = true;
      setSyncStatus(QStringLiteral("connecting to peers..."));
      runIrohPeerStart(
          parseEnabledFlag(
              qEnvironmentVariable("CHAFT_IROH_ALLOW_PUBLIC_RELAYS")),
          parseEnabledFlag(
              qEnvironmentVariable("CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY")));
      return;
    }
    if (developmentLoopbackFallbackEnabled() &&
        m_startDirectPeerJson != nullptr) {
      m_backgroundReachabilityFallbackPending = true;
      setSyncStatus(QStringLiteral("starting local peer access..."));
      runDirectPeerStart(QStringLiteral("127.0.0.1:0"));
      return;
    }
    m_backgroundReachabilityFallbackPending = false;
    setSyncStatus(QStringLiteral("secure peer transport unavailable"));
  }

void ChaftController::scheduleBackgroundReachabilityRetry(const QString &error) {
    m_backgroundReachabilityFallbackPending = false;
    if (!backgroundReachabilityEnabled() ||
        !m_incomingPeerConnectionsAllowed ||
        m_backgroundReachabilityRetryScheduled || peerHosting()) {
      if (!error.trimmed().isEmpty()) {
        setSyncStatus(error);
      }
      return;
    }

    const auto exponent = std::min(m_backgroundReachabilityRetryAttempt, 6);
    const auto delayMs = std::min(60'000, 1'000 * (1 << exponent));
    ++m_backgroundReachabilityRetryAttempt;
    m_backgroundReachabilityRetryScheduled = true;
    setSyncStatus(QStringLiteral("peer connection unavailable; retrying in %1s")
                      .arg((delayMs + 999) / 1000));
    const QPointer<ChaftController> guard(this);
    QTimer::singleShot(delayMs, this, [guard]() {
      if (guard.isNull()) {
        return;
      }
      guard->m_backgroundReachabilityRetryScheduled = false;
      guard->startBackgroundReachability();
    });
  }

bool ChaftController::startLocalPeer(const QString &listenEndpoint) {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_peerHostingInFlight) {
      setSyncStatus(QStringLiteral("address sharing already updating"));
      return false;
    }
    if (peerHosting()) {
      setSyncStatus(
          QStringLiteral("sharing address %1").arg(m_hostedPeerEndpoint));
      queueJoinRequestInboxRefresh(false);
      return true;
    }
    if (m_startDirectPeerJson == nullptr) {
      setSyncStatus(QStringLiteral("address sharing unavailable"));
      return false;
    }

    const auto listen = listenEndpoint.trimmed().isEmpty()
                            ? QStringLiteral("127.0.0.1:0")
                            : listenEndpoint.trimmed();
    QString metadataError;
    if (!validateDirectListenEndpointForUse(listen, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!storeIncomingPeerConnectionsAllowed(true)) {
      return false;
    }
    m_backgroundReachabilityFallbackPending = false;
    setSyncStatus(QStringLiteral("creating sharing address..."));
    runDirectPeerStart(listen);
    return true;
  }

bool ChaftController::startLocalIrohPeer() {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_peerHostingInFlight) {
      setSyncStatus(QStringLiteral("address sharing already updating"));
      return false;
    }
    if (peerHosting()) {
      setSyncStatus(
          QStringLiteral("sharing address %1").arg(m_hostedPeerEndpoint));
      queueJoinRequestInboxRefresh(false);
      return true;
    }
    if (m_startIrohPeerWithPolicyJson == nullptr) {
      setSyncStatus(QStringLiteral("relay address unavailable"));
      return false;
    }
    const auto allowPublicRelays =
        desktopPublicIrohRelayPolicyExplicitlyConfigured
            ? parseEnabledFlag(
                  qEnvironmentVariable("CHAFT_IROH_ALLOW_PUBLIC_RELAYS"))
            : true;
    const auto allowPublicDiscovery =
        desktopPublicIrohDiscoveryPolicyExplicitlyConfigured
            ? parseEnabledFlag(
                  qEnvironmentVariable("CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY"))
            : true;
    if (!allowPublicRelays) {
      setSyncStatus(
          QStringLiteral("public relay is disabled by desktop policy"));
      return false;
    }

    if (!storeIncomingPeerConnectionsAllowed(true)) {
      return false;
    }
    m_backgroundReachabilityFallbackPending = false;
    setSyncStatus(QStringLiteral("creating relay address..."));
    runIrohPeerStart(allowPublicRelays, allowPublicDiscovery, true);
    return true;
  }

bool ChaftController::stopLocalPeer() {
    if (!m_hostedPeerId.isEmpty() && m_stopDirectPeerJson == nullptr) {
      setSyncStatus(QStringLiteral("address sharing controls unavailable"));
      return false;
    }
    if (!storeIncomingPeerConnectionsAllowed(false)) {
      return false;
    }
    m_backgroundReachabilityFallbackPending = false;
    m_backgroundReachabilityRetryScheduled = false;
    if (m_peerHostingInFlight) {
      return true;
    }
    if (m_hostedPeerId.isEmpty()) {
      setSyncStatus(QStringLiteral("Incoming peer connections are off."));
      return true;
    }

    setSyncStatus(QStringLiteral("stopping address sharing..."));
    runPeerStop(m_hostedPeerId, m_hostedPeerEndpoint, m_hostedPeerEndpointId,
                m_hostedPeerTransport);
    return true;
  }

bool ChaftController::refreshHostedPeerEndpointHint() {
    const auto endpoint = shareableHostedPeerEndpoint();
    if (!peerHosting() || endpoint.isEmpty() ||
        m_hostedPeerEndpointId.isEmpty() || m_hostedPeerTransport.isEmpty()) {
      return false;
    }

    publishHostedPeerEndpoint(m_hostedPeerEndpointId, endpoint,
                              m_hostedPeerTransport,
                              QStringLiteral("sharing address refreshed"));
    return true;
  }

bool ChaftController::publishWorkspace(const QString &peerEndpoint) {
    if (m_updateSyncBlocked) {
      setSyncStatus(
          QStringLiteral("Sync is paused until you install the required update."));
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("workspace operation already running"));
      return false;
    }
    const auto endpoint = peerEndpoint.trimmed();
    if (endpoint.isEmpty()) {
      setSyncStatus(QStringLiteral("teammate address required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointForUse(endpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    setSyncStatus(QStringLiteral("sharing updates..."));
    runDirectSync(m_publishWorkspaceJson, endpoint, DirectSyncMode::Publish);
    return true;
  }

bool ChaftController::backupWorkspace(const QString &peerEndpoint) {
    if (m_updateSyncBlocked) {
      setSyncStatus(
          QStringLiteral("Sync is paused until you install the required update."));
      return false;
    }
    return startBackupWorkspace(peerEndpoint);
  }

bool ChaftController::backupWorkspaceIfIdle(const QString &peerEndpoint) {
    if (m_updateSyncBlocked || workspaceOperationInFlight()) {
      return false;
    }
    return startBackupWorkspace(peerEndpoint);
  }

bool ChaftController::backupConfiguredPeersIfIdle() {
    if (m_updateSyncBlocked || workspaceOperationInFlight()) {
      return false;
    }
    if (m_backupPeerEndpoints.isEmpty()) {
      return false;
    }

    if (m_nextBackupPeerIndex >= m_backupPeerEndpoints.size()) {
      m_nextBackupPeerIndex = 0;
    }

    const auto now = QDateTime::currentDateTimeUtc();
    auto sawCoolingPeer = false;
    for (qsizetype offset = 0; offset < m_backupPeerEndpoints.size();
         ++offset) {
      const auto index =
          (m_nextBackupPeerIndex + offset) % m_backupPeerEndpoints.size();
      const auto endpoint = m_backupPeerEndpoints.at(index);
      if (backupPeerInCooldown(endpoint, now)) {
        sawCoolingPeer = true;
        continue;
      }

      m_nextBackupPeerIndex = (index + 1) % m_backupPeerEndpoints.size();
      return startBackupWorkspace(endpoint);
    }

    if (sawCoolingPeer) {
      setSyncStatus(QStringLiteral("backup devices cooling down"));
    }
    return false;
  }

bool ChaftController::publishEventWithTrustSnapshot(const QString &eventId,
                                                 const QString &peerEndpoint) {
    if (m_updateSyncBlocked) {
      setSyncStatus(
          QStringLiteral("Sync is paused until you install the required update."));
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("workspace operation already running"));
      return false;
    }
    if (m_publishEventWithTrustSnapshotJson == nullptr) {
      setSyncStatus(QStringLiteral("message support sharing unavailable"));
      return false;
    }

    const auto normalizedEventId = eventId.trimmed();
    if (normalizedEventId.isEmpty()) {
      setSyncStatus(QStringLiteral("message record required"));
      return false;
    }
    const auto endpoint = peerEndpoint.trimmed();
    if (endpoint.isEmpty()) {
      setSyncStatus(QStringLiteral("teammate address required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedEventId, kMaxEventIdBytes, QStringLiteral("message record"),
            QStringLiteral("68 bytes"), &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!isCanonicalEventId(normalizedEventId)) {
      setSyncStatus(QStringLiteral("message record is invalid"));
      return false;
    }
    if (!validatePeerEndpointForUse(endpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    setSyncStatus(QStringLiteral("sharing message support info..."));
    runDirectEventPublishWithTrustSnapshot(normalizedEventId, endpoint);
    return true;
  }

bool ChaftController::peerAddressAvailableForSync(const QString &peerEndpoint,
                                                 bool discovered) const {
    QString error;
    return validatePeerEndpointForUse(peerEndpoint, &error) &&
           (!discovered || !directPeerEndpointUsesLoopback(peerEndpoint) ||
            developmentLoopbackFallbackEnabled());
  }

bool ChaftController::pullWorkspace(const QString &peerEndpoint) {
    if (m_updateSyncBlocked) {
      setSyncStatus(
          QStringLiteral("Sync is paused until you install the required update."));
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("sync already running"));
      return false;
    }
    const auto endpoint = peerEndpoint.trimmed();
    if (endpoint.isEmpty()) {
      setSyncStatus(QStringLiteral("teammate address required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointForUse(endpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    setSyncStatus(QStringLiteral("fetching updates..."));
    return runDirectSync(m_pullWorkspaceJson, endpoint, DirectSyncMode::Pull);
  }

bool ChaftController::pullPrivateRoomHistory(const QString &workspaceId,
                                              const QString &channelId,
                                              const QString &peerEndpoint) {
    if (m_updateSyncBlocked) {
      setSyncStatus(
          QStringLiteral("Sync is paused until you install the required update."));
      return false;
    }
    if (!ensureRuntimeWorkspace() || workspaceOperationInFlight() ||
        m_pullWorkspaceJson == nullptr || workspaceId != m_workspaceId ||
        m_workspaceSnapshot.value(QStringLiteral("workspaceId")).toString() != workspaceId) {
      return false;
    }
    const auto rooms = m_workspaceSnapshot.value(QStringLiteral("channels")).toList();
    const auto room = std::find_if(rooms.cbegin(), rooms.cend(), [&channelId](const QVariant &row) {
      const auto channel = row.toMap();
      return channel.value(QStringLiteral("channelId")).toString() == channelId &&
             channel.value(QStringLiteral("isPrivate")).toBool() &&
             !channel.value(QStringLiteral("directMessage")).toBool();
    });
    QString error;
    if (room == rooms.cend() || !validatePeerEndpointForUse(peerEndpoint, &error)) {
      setSyncStatus(error.isEmpty() ? QStringLiteral("Private room unavailable.") : error);
      return false;
    }
    return runDirectSync(m_pullWorkspaceJson, peerEndpoint, DirectSyncMode::Pull, channelId);
  }

bool ChaftController::syncWorkspace(const QString &peerEndpoint) {
    if (m_updateSyncBlocked) {
      setSyncStatus(
          QStringLiteral("Sync is paused until you install the required update."));
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("sync already running"));
      return false;
    }
    const auto endpoint = peerEndpoint.trimmed();
    if (endpoint.isEmpty()) {
      setSyncStatus(QStringLiteral("teammate address required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointForUse(endpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    setSyncStatus(QStringLiteral("sharing and fetching updates..."));
    runDirectSync(m_syncWorkspaceJson, endpoint, DirectSyncMode::Sync);
    return true;
  }

bool ChaftController::syncWorkspaceIfIdle(const QString &peerEndpoint) {
    if (m_updateSyncBlocked || !m_automaticSyncEnabled || workspaceOperationInFlight()) {
      return false;
    }
    return syncWorkspace(peerEndpoint);
  }

bool ChaftController::reconcileRuntimeSnapshotIfIdle() {
    if (!ensureRuntimeWorkspace() || workspaceOperationInFlight()) {
      return false;
    }
    const auto timelineChannelId =
        m_workspaceSnapshot.value(QStringLiteral("timelineChannelId"))
            .toString()
            .trimmed();
    const auto workspaceSnapshotAvailable =
        m_runtimeSnapshotJson != nullptr || m_runtimeSnapshotLatestJson != nullptr;
    const auto channelSnapshotAvailable =
        m_runtimeChannelSnapshotLatestJson != nullptr;
    if (m_freeString == nullptr ||
        (timelineChannelId.isEmpty()
             ? !workspaceSnapshotAvailable
             : !channelSnapshotAvailable && !workspaceSnapshotAvailable)) {
      return false;
    }

    const auto runtimeWriteGeneration = m_runtimeWriteGeneration;
    const auto workspaceSnapshotRevision = m_workspaceSnapshotRevision;
    const auto operationId = beginRuntimeSnapshotReconcile();
    runRuntimeSnapshotReconcile(runtimeWriteGeneration,
                                workspaceSnapshotRevision, operationId);
    return true;
  }

bool ChaftController::repairWorkspaceStorageMetadata() {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("sync already running"));
      return false;
    }
    if (m_repairWorkspaceStorageMetadataJson == nullptr) {
      setSyncStatus(QStringLiteral("history fix unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("fixing history..."));
    runWorkspaceStorageMetadataRepair();
    return true;
  }

bool ChaftController::loadOlderTimeline() {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_timelineLoadInFlight) {
      setSyncStatus(QStringLiteral("history is already loading"));
      return false;
    }
    if (m_rawEventStoreMode) {
      if (!validateRawEventStorePathForDispatch()) {
        return false;
      }
      QString workspaceId;
      if (!selectedWorkspaceIdForDispatch(
              &workspaceId, false, QStringLiteral("workspace required"))) {
        return false;
      }
      if (m_storeSnapshotWindowJson == nullptr) {
        setSyncStatus(QStringLiteral("message history paging unavailable"));
        return false;
      }
    } else {
      if (!ensureRuntimeWorkspace()) {
        return false;
      }
      if (m_runtimeSnapshotWindowJson == nullptr) {
        setSyncStatus(QStringLiteral("message history paging unavailable"));
        return false;
      }
    }
    const auto currentWindow =
        m_workspaceSnapshot.value(QStringLiteral("timelineWindow")).toMap();
    const auto currentStart =
        currentWindow.value(QStringLiteral("startIndex")).toULongLong();
    if (currentStart == 0) {
      setSyncStatus(QStringLiteral("all history loaded"));
      return false;
    }

    const auto pageLimit = static_cast<qulonglong>(configuredTimelineLimit());
    const auto nextStart =
        currentStart > pageLimit ? currentStart - pageLimit : 0ULL;
    const auto nextCount = currentStart - nextStart;
    if (nextCount == 0) {
      setSyncStatus(QStringLiteral("all history loaded"));
      return false;
    }

    setSyncStatus(QStringLiteral("loading older history..."));
    const auto generation = ++m_timelinePageGeneration;
    if (m_rawEventStoreMode) {
      runStoreTimelinePageLoad(nextStart, nextCount, generation);
    } else {
      runTimelinePageLoad(nextStart, nextCount, generation);
    }
    return true;
  }

bool ChaftController::loadChannelTimelineLatest(const QString &channelId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_timelineLoadInFlight) {
      return false;
    }
    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_runtimeChannelSnapshotLatestJson == nullptr) {
      setSyncStatus(QStringLiteral("room history unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("loading room history..."));
    const auto generation = ++m_timelinePageGeneration;
    runChannelTimelineLatestLoad(normalizedChannelId, configuredTimelineLimit(),
                                 generation);
    return true;
  }

bool ChaftController::loadOlderChannelTimeline(const QString &channelId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_timelineLoadInFlight) {
      setSyncStatus(QStringLiteral("history is already loading"));
      return false;
    }
    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_runtimeChannelSnapshotWindowJson == nullptr) {
      setSyncStatus(QStringLiteral("room history paging unavailable"));
      return false;
    }

    const auto currentWindow =
        m_workspaceSnapshot.value(QStringLiteral("timelineWindow")).toMap();
    const auto currentStart =
        currentWindow.value(QStringLiteral("startIndex")).toULongLong();
    if (currentStart == 0) {
      setSyncStatus(QStringLiteral("all history loaded"));
      return false;
    }

    const auto pageLimit = static_cast<qulonglong>(configuredTimelineLimit());
    const auto nextStart =
        currentStart > pageLimit ? currentStart - pageLimit : 0ULL;
    const auto nextCount = currentStart - nextStart;
    if (nextCount == 0) {
      setSyncStatus(QStringLiteral("all history loaded"));
      return false;
    }

    setSyncStatus(QStringLiteral("loading older room history..."));
    const auto generation = ++m_timelinePageGeneration;
    runChannelTimelinePageLoad(normalizedChannelId, nextStart, nextCount,
                               generation);
    return true;
  }

bool ChaftController::loadNewerChannelTimeline(const QString &channelId) {
    if (!ensureRuntimeWorkspace() || m_timelineLoadInFlight
        || m_runtimeChannelSnapshotWindowJson == nullptr
        || channelId.isEmpty()
        || channelId != m_workspaceSnapshot.value(QStringLiteral("timelineChannelId")).toString()) {
      return false;
    }
    const auto window = m_workspaceSnapshot.value(QStringLiteral("timelineWindow")).toMap();
    const auto itemCount = window.value(QStringLiteral("itemCount")).toULongLong();
    if (itemCount == 0 || !window.value(QStringLiteral("hasMoreAfter")).toBool()) {
      return false;
    }
    const auto start = window.value(QStringLiteral("startIndex")).toULongLong() + itemCount - 1;
    const auto limit = std::max<std::size_t>(2, configuredTimelineLimit());
    setSyncStatus(QStringLiteral("loading newer room history..."));
    runChannelTimelinePageLoad(channelId, start, limit, ++m_timelinePageGeneration, true);
    return true;
  }

bool ChaftController::retryBlobTransfers(const QString &peerEndpoint) {
    if (m_updateSyncBlocked) {
      setSyncStatus(
          QStringLiteral("Sync is paused until you install the required update."));
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("workspace operation already running"));
      return false;
    }
    if (m_retryBlobTransfersJson == nullptr) {
      setSyncStatus(QStringLiteral("file retry unavailable"));
      return false;
    }

    const auto endpoint = peerEndpoint.trimmed();
    if (!endpoint.isEmpty()) {
      QString metadataError;
      if (!validatePeerEndpointForUse(endpoint, &metadataError)) {
        setSyncStatus(metadataError);
        return false;
      }
    }
    const auto peerEndpoints = orderedBlobRetryPeerEndpoints(
        endpoint, m_backupPeerEndpoints, m_backupPeerStatuses,
        QDateTime::currentDateTimeUtc());
    if (peerEndpoints.isEmpty()) {
      setSyncStatus(QStringLiteral("teammate address required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointListForUse(peerEndpoints, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    setSyncStatus(QStringLiteral("retrying files..."));
    runBlobTransferRetry(peerEndpoints);
    return true;
  }

} // namespace chaft::desktop
