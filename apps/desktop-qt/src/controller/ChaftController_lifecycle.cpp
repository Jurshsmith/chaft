#include "controller/ChaftController.h"

#include "access/AccessPayloadHelpers.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "validation/PeerEndpointValidation.h"

#ifdef Q_OS_MACOS
#include "platform/MacNotifications.h"
#include "platform/MacRuntimeMonitor.h"
#endif

#include <QApplication>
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
#include <QLockFile>
#include <QMetaObject>
#include <QMutex>
#include <QPointer>
#include <QProcess>
#include <QProcessEnvironment>
#include <QSaveFile>
#include <QScopeGuard>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <utility>

namespace chaft::desktop {

ChaftController::ChaftController(QVariantMap fallbackSnapshot,
                           QObject *parent)
    : QObject(parent), m_runtimeDir(defaultRuntimeDir()),
        m_identityFile(defaultRuntimeIdentityFile(m_runtimeDir)),
        m_identityPassphrase(normalizedEnvironmentPassphrase(
            qEnvironmentVariable("CHAFT_IDENTITY_PASSPHRASE"))),
        m_eventStorePath(normalizedEnvironmentPath(
            qEnvironmentVariable("CHAFT_EVENT_STORE"))),
        m_workspaceId(normalizedSelectedWorkspaceId(
            qEnvironmentVariable("CHAFT_WORKSPACE_ID"))),
        m_workspaceSnapshot(std::move(fallbackSnapshot)) {
    m_timelineModel.syncFromVariantList(
        m_workspaceSnapshot.value(QStringLiteral("timeline")).toList());
    connect(this, &ChaftController::workspaceSnapshotChanged, this, [this]() {
      ++m_workspaceSnapshotRevision;
      m_timelineModel.syncFromVariantList(
          m_workspaceSnapshot.value(QStringLiteral("timeline")).toList());
    });
    connect(this, &ChaftController::runtimeWorkspaceChanged, this,
            &ChaftController::workspaceExportAvailableChanged);
    connect(this, &ChaftController::runtimeUnlockChanged, this,
            &ChaftController::workspaceExportAvailableChanged);
    connect(this, &ChaftController::selectedWorkspaceChanged, this,
            &ChaftController::peerUpdateStateChanged);
    connect(this, &ChaftController::selectedWorkspaceChanged, this,
            &ChaftController::lastPeerContactChanged);
#ifdef Q_OS_MACOS
    m_macNotifications = std::make_unique<MacNotifications>(this);
    refreshOpenAtLoginStatus();
    connect(m_macNotifications.get(), &MacNotifications::authorizationChanged,
            this, &ChaftController::notificationSettingsChanged);
    connect(m_macNotifications.get(), &MacNotifications::activated,
            this, &ChaftController::desktopNotificationActivated);
    if (auto *gui = qobject_cast<QGuiApplication *>(QCoreApplication::instance())) {
      connect(gui, &QGuiApplication::applicationStateChanged, this,
              [this](Qt::ApplicationState state) {
                if (state == Qt::ApplicationActive) {
                  m_macNotifications->refreshAuthorization();
                  refreshOpenAtLoginStatus();
                }
              });
    }
#endif
    m_runtimeStoreWatcher = new QFileSystemWatcher(this);
    m_hostedStoreRefreshTimer = new QTimer(this);
    m_hostedStoreRefreshTimer->setSingleShot(true);
    connect(m_runtimeStoreWatcher, &QFileSystemWatcher::fileChanged, this,
            [this](const QString &) { handleRuntimeStorePathChanged(true); });
    connect(m_runtimeStoreWatcher, &QFileSystemWatcher::directoryChanged, this,
            [this](const QString &) { handleRuntimeStorePathChanged(false); });
    connect(m_hostedStoreRefreshTimer, &QTimer::timeout, this,
            [this]() { tryHostedStoreRefresh(); });
    m_identityPassphraseFromEnvironment = !m_identityPassphrase.isEmpty();
    m_rawEventStoreMode =
        !m_eventStorePath.isEmpty() &&
        normalizedEnvironmentPath(qEnvironmentVariable("CHAFT_RUNTIME_DIR"))
            .isEmpty();
    const auto loadedConfig = loadDesktopConfigSnapshot(m_runtimeDir);
    if (m_workspaceId.isEmpty() && !m_rawEventStoreMode) {
      m_workspaceId = loadedConfig.workspaceId;
    }
    m_defaultPeerEndpointsByWorkspace =
        loadedConfig.defaultPeerEndpointsByWorkspace;
    m_defaultPeerEndpoint = qEnvironmentVariable("CHAFT_PEER_ENDPOINT").trimmed();
    if (m_defaultPeerEndpoint.isEmpty()) {
      m_defaultPeerEndpoint =
          (!m_workspaceId.isEmpty()
               ? m_defaultPeerEndpointsByWorkspace.value(m_workspaceId)
                     .toString()
                     .trimmed()
               : QString());
    }
    if (m_defaultPeerEndpoint.isEmpty() &&
        (m_workspaceId.isEmpty() ||
         m_workspaceId == loadedConfig.workspaceId)) {
      m_defaultPeerEndpoint = loadedConfig.defaultPeerEndpoint.trimmed();
    }
    QString startupPeerEndpointError;
    if (!m_defaultPeerEndpoint.isEmpty() &&
        !validatePeerEndpointForUse(m_defaultPeerEndpoint,
                                    &startupPeerEndpointError)) {
      const auto route = supportedPeerEndpointRoute(m_defaultPeerEndpoint);
      if (route == PeerEndpointRoute::NativeIrohRelay ||
          route == PeerEndpointRoute::NativeIrohDiscovery) {
        m_syncStatus = friendlyRuntimeStatusText(startupPeerEndpointError);
      }
      m_defaultPeerEndpoint.clear();
    } else if (!m_workspaceId.isEmpty() && !m_defaultPeerEndpoint.isEmpty() &&
               !m_defaultPeerEndpointsByWorkspace.contains(m_workspaceId)) {
      m_defaultPeerEndpointsByWorkspace.insert(m_workspaceId,
                                               m_defaultPeerEndpoint);
    }
    m_backupPeerEndpoints = loadedConfig.backupPeerEndpoints;
    const auto configuredBackupPeers =
        qEnvironmentVariable("CHAFT_BACKUP_PEERS");
    if (!configuredBackupPeers.isEmpty()) {
      m_backupPeerEndpoints = normalizedBackupPeerEndpoints(
          m_backupPeerEndpoints + splitPeerEndpointList(configuredBackupPeers));
      m_backupPeerStatuses =
          pruneBackupPeerStatuses(loadedConfig.backupPeerStatuses,
                                  m_backupPeerEndpoints);
    } else {
      m_backupPeerStatuses = loadedConfig.backupPeerStatuses;
    }
    m_autoBackupEnabled = loadedConfig.autoBackupEnabled;
    m_automaticSyncEnabled = loadedConfig.automaticSyncEnabled;
    m_incomingPeerConnectionsAllowed = loadedConfig.incomingPeerConnectionsAllowed;
    m_inspectorPinned = loadedConfig.inspectorPinned;
    m_reducedMotionEnabled = loadedConfig.reducedMotionEnabled;
    m_textSizePercent = loadedConfig.textSizePercent;
    m_notificationsEnabled = loadedConfig.notificationsEnabled;
    m_notificationSoundEnabled = loadedConfig.notificationSoundEnabled;
    m_notificationPreviewEnabled = loadedConfig.notificationPreviewEnabled;
    m_externalLinkConfirmationEnabled =
        loadedConfig.externalLinkConfirmationEnabled;
    m_mutedChannels = loadedConfig.mutedChannels;
    m_keyKitReminders = loadedConfig.keyKitReminders;
    m_pendingJoinRequests = loadedConfig.pendingJoinRequests;
    m_pendingFirstHistory = loadedConfig.pendingFirstHistory;
    m_privateRoomHistoryRecovery = loadedConfig.privateRoomHistoryRecovery;
    m_roomActivityPreferences = loadedConfig.roomActivityPreferences;
    m_hiddenWorkspaceIds = loadedConfig.hiddenWorkspaceIds;
    m_recentMessageSharing = loadedConfig.recentMessageSharing;
    const auto loadedWorkspaceInviteArtifacts =
        loadWorkspaceInviteArtifacts(m_runtimeDir);
    m_workspaceInviteArtifacts = loadedWorkspaceInviteArtifacts.artifacts;
    m_workspaceInviteArtifactStoreCanBeRewritten =
        loadedWorkspaceInviteArtifacts.dedicatedStoreCanBeRewritten;
    m_windowGeometry = loadedConfig.windowGeometry;
    const auto configuredAutoBackup = qEnvironmentVariable("CHAFT_AUTO_BACKUP");
    if (!configuredAutoBackup.isEmpty()) {
      m_autoBackupEnabled = parseEnabledFlag(configuredAutoBackup);
    }
    m_themeId = loadedConfig.themeId;
    m_themeMode = loadedConfig.themeMode;
    m_darkThemeId = loadedConfig.darkThemeId;
    m_lightThemeId = loadedConfig.lightThemeId;
    const auto configuredTheme = qEnvironmentVariable("CHAFT_THEME");
    if (!configuredTheme.isEmpty() &&
        configuredTheme.toUtf8().size() <= kMaxThemeIdBytes) {
      const auto normalizedConfiguredTheme = normalizedThemeId(configuredTheme);
      if (!normalizedConfiguredTheme.isEmpty()) {
        m_themeId = normalizedConfiguredTheme;
        m_themeMode = QStringLiteral("manual");
      }
    }
    const auto inviteArtifactStoreShouldBeWritten =
        loadedWorkspaceInviteArtifacts.dedicatedStorePresent ||
        loadedWorkspaceInviteArtifacts.legacyArtifactsPresent ||
        !m_workspaceInviteArtifacts.isEmpty();
    const auto inviteArtifactStoreSaved =
        inviteArtifactStoreShouldBeWritten &&
        m_workspaceInviteArtifactStoreCanBeRewritten &&
        saveWorkspaceInviteArtifacts(m_runtimeDir, m_workspaceInviteArtifacts);
    m_workspaceInviteArtifactStoreDirty =
        inviteArtifactStoreShouldBeWritten && !inviteArtifactStoreSaved;
    if (loadedWorkspaceInviteArtifacts.legacyArtifactsPresent &&
        inviteArtifactStoreSaved) {
      // Desktop config is reconstructed from the loaded settings, so this
      // removes the legacy secret-bearing key only after the dedicated store
      // is safely committed.
      persistDesktopConfig();
    }
    loadFfi();
    if (m_ffiReady) {
      startRuntimeStoreWatcher();
      if (!m_workspaceId.isEmpty()) {
        applyWorkspaceLoadingSnapshot(m_workspaceId);
      }
      if (m_rawEventStoreMode) {
        setSyncStatus(QStringLiteral("loading messages..."));
        QMetaObject::invokeMethod(
            this, [this]() { queueStoreSnapshotHydration(); },
            Qt::QueuedConnection);
      } else {
        setSyncStatus(QStringLiteral("opening workspace..."));
        QMetaObject::invokeMethod(
            this, [this]() { queueRuntimeHydration(); }, Qt::QueuedConnection);
      }
    }
    if (m_syncStatus.isEmpty()) {
      setSyncStatus(hasRuntimeWorkspace() ? QStringLiteral("messages ready")
                                          : QStringLiteral("no workspace yet"));
    }
  }

ChaftController::~ChaftController() { shutdown(); }

void ChaftController::shutdown() {
  if (m_shutDown) {
    return;
  }
  m_shutDown = true;

  if (m_hostedStoreRefreshTimer != nullptr) {
    m_hostedStoreRefreshTimer->stop();
  }
  stopRuntimeStoreWatcher();
  if (m_runtimeStoreWatcher != nullptr) {
    const auto watchedFiles = m_runtimeStoreWatcher->files();
    if (!watchedFiles.isEmpty()) {
      m_runtimeStoreWatcher->removePaths(watchedFiles);
    }
    const auto watchedDirs = m_runtimeStoreWatcher->directories();
    if (!watchedDirs.isEmpty()) {
      m_runtimeStoreWatcher->removePaths(watchedDirs);
    }
  }

  m_executor.shutdown();
  const auto pendingStartedPeers = takeAllPendingStartedPeers();
  for (const auto &pendingPeerId : pendingStartedPeers) {
    if (pendingPeerId != m_hostedPeerId) {
      stopWorkerPeer(m_stopDirectPeerJson, m_freeString, pendingPeerId);
    }
  }
  stopLocalPeerBlocking();
  prepareForUpgradeShutdown();
  secureWipeString(m_identityPassphrase);
}

QVariantMap ChaftController::workspaceSnapshot() const { return m_workspaceSnapshot; }

QVariantList ChaftController::workspaceSummaries() const { return m_workspaceSummaries; }

QString ChaftController::selectedWorkspaceId() const { return m_workspaceId; }

QString ChaftController::syncStatus() const { return m_syncStatus; }

QString ChaftController::peerUpdateState() const {
  return m_peerUpdateWorkspaceId == m_workspaceId ? m_peerUpdateState
                                                 : QStringLiteral("idle");
}

QString ChaftController::peerUpdateDetail() const {
  return m_peerUpdateWorkspaceId == m_workspaceId ? m_peerUpdateDetail : QString();
}

qint64 ChaftController::peerUpdateFinishedAtMs() const {
  return m_peerUpdateWorkspaceId == m_workspaceId ? m_peerUpdateFinishedAtMs : 0;
}

QVariantMap ChaftController::lastPeerContact() const {
  return m_lastPeerContactsByWorkspace.value(m_workspaceId).toMap();
}

bool ChaftController::hostedStoreRefreshPending() const {
    return m_hostedStoreRefreshPending;
  }

int ChaftController::lastRecoveryImportedChannelCount() const {
    return m_lastRecoveryImportedChannelCount;
  }

QString ChaftController::defaultPeerEndpoint() const { return m_defaultPeerEndpoint; }

QStringList ChaftController::backupPeerEndpoints() const { return m_backupPeerEndpoints; }

QVariantMap ChaftController::backupPeerStatuses() const { return m_backupPeerStatuses; }

QVariantMap ChaftController::publishQueue() const { return m_publishQueue; }

QVariantMap ChaftController::workspaceStorageHealth() const {
    return m_workspaceStorageHealth;
  }

bool ChaftController::autoBackupEnabled() const { return m_autoBackupEnabled; }

bool ChaftController::inspectorPinned() const { return m_inspectorPinned; }

bool ChaftController::reducedMotionEnabled() const { return m_reducedMotionEnabled; }

bool ChaftController::notificationsEnabled() const { return m_notificationsEnabled; }

bool ChaftController::notificationSoundEnabled() const { return m_notificationSoundEnabled; }

bool ChaftController::notificationPreviewEnabled() const {
    return m_notificationPreviewEnabled;
  }

bool ChaftController::externalLinkConfirmationEnabled() const {
    return m_externalLinkConfirmationEnabled;
  }

QVariantMap ChaftController::mutedChannels() const { return m_mutedChannels; }

QVariantMap ChaftController::composerDrafts() const { return m_composerDrafts; }

QVariantMap ChaftController::keyKitReminders() const { return m_keyKitReminders; }

QVariantMap ChaftController::pendingJoinRequests() const { return m_pendingJoinRequests; }

QVariantMap ChaftController::windowGeometry() const { return m_windowGeometry; }

QString ChaftController::lastCreatedChannelId() const { return m_lastCreatedChannelId; }

QString ChaftController::themeId() const { return m_themeId; }

QString ChaftController::themeMode() const { return m_themeMode; }

QString ChaftController::darkThemeId() const { return m_darkThemeId; }

QString ChaftController::lightThemeId() const { return m_lightThemeId; }

QString ChaftController::smokeUiState() const {
    const auto state = qEnvironmentVariable("CHAFT_SMOKE_UI_STATE");
    if (state.toUtf8().size() > 32) {
      return {};
    }
    return state.trimmed().toLower();
  }

QString ChaftController::instanceLabel() const {
    const auto label =
        qEnvironmentVariable("CHAFT_DESKTOP_INSTANCE_LABEL").trimmed();
    return label.toUtf8().size() <= 64 ? label : QString();
  }

QString ChaftController::deviceId() const { return m_deviceId; }

QVariantList ChaftController::messageSearchHits() const { return m_messageSearchHits; }

QString ChaftController::messageSearchQuery() const { return m_messageSearchQuery; }

int ChaftController::messageSearchHitCount() const { return m_messageSearchHitCount; }

bool ChaftController::messageSearchHasMoreHits() const { return m_messageSearchHasMoreHits; }

QVariantList ChaftController::channelSearchResults() const { return m_channelSearchResults; }

QString ChaftController::channelSearchQuery() const { return m_channelSearchQuery; }

QString ChaftController::hostedPeerEndpoint() const { return m_hostedPeerEndpoint; }

bool ChaftController::hostedPeerLoopbackOnly() const {
  return directPeerEndpointUsesLoopback(m_hostedPeerEndpoint);
}

QString ChaftController::shareableHostedPeerEndpoint() const {
#if defined(Q_OS_MACOS)
  if (MacRuntimeMonitor::directListenerAddressUnavailable(m_hostedPeerEndpoint)) {
    return {};
  }
#endif
  return hostedPeerLoopbackOnly() && !developmentLoopbackFallbackEnabled()
             ? QString{}
             : m_hostedPeerEndpoint.trimmed();
}

bool ChaftController::peerHosting() const { return !m_hostedPeerId.isEmpty(); }

bool ChaftController::peerHostingInFlight() const { return m_peerHostingInFlight; }

bool ChaftController::syncInFlight() const { return m_syncInFlight; }

bool ChaftController::timelineLoadInFlight() const { return m_timelineLoadInFlight; }

bool ChaftController::workspaceOperationInFlight() const {
    return m_syncInFlight || m_timelineLoadInFlight ||
           m_runtimeSnapshotReconcileInFlight ||
           m_deviceProfileUpdateInFlight || m_keyTransferInFlight ||
           m_localMutationInFlightCount > 0;
  }

bool ChaftController::workspaceExportAvailable() const {
    return hasRuntimeWorkspace() && !runtimeLocked() &&
           m_exportScopedWorkspaceArchiveJson != nullptr &&
           m_freeString != nullptr;
  }

bool ChaftController::runtimeUnlockRequired() const { return m_runtimeUnlockRequired; }

bool ChaftController::runtimeUnlocked() const { return !m_identityPassphrase.isEmpty(); }

bool ChaftController::runtimeLocked() const { return m_runtimeAccessSuspendedUntilUnlock; }

bool ChaftController::runtimeUnlockClearable() const {
    return !m_identityPassphrase.isEmpty() &&
           !m_identityPassphraseFromEnvironment;
  }

QString ChaftController::keyTransferJson() const { return m_keyTransferJson; }

bool ChaftController::keyTransferFromJoinResponseInbox() const {
    return !m_keyTransferJoinResponseInboxEntryId.trimmed().isEmpty();
  }

bool ChaftController::keyTransferInFlight() const { return m_keyTransferInFlight; }

bool ChaftController::searchReindexInFlight() const { return m_searchReindexInFlight; }

bool ChaftController::joinRequestSubmitInFlight() const { return m_joinRequestSubmitInFlight; }

bool ChaftController::joinRequestInboxInFlight() const { return m_joinRequestInboxInFlight; }

bool ChaftController::accessEnvelopePullInFlight() const {
    return m_accessEnvelopePullInFlight;
  }

bool ChaftController::hasRuntimeWorkspace() const {
    const auto normalizedWorkspaceId = m_workspaceId.trimmed();
    return m_ffiReady && !m_rawEventStoreMode && !m_runtimeDir.isEmpty() &&
           m_runtimeDir.toUtf8().size() <= kMaxFfiPathBytes &&
           (m_identityFile.isEmpty() ||
            m_identityFile.toUtf8().size() <= kMaxFfiPathBytes) &&
           !normalizedWorkspaceId.isEmpty() &&
           normalizedWorkspaceId.toUtf8().size() <= kMaxWorkspaceIdBytes;
  }

bool ChaftController::rawEventStoreMode() const { return m_rawEventStoreMode; }

bool ChaftController::searchQueryWithinLimit(const QString &query) const {
    return query.trimmed().toUtf8().size() <= kMaxSearchQueryBytes;
  }

bool ChaftController::searchQueryHasTerms(const QString &query) const {
    const auto normalizedQuery = query.trimmed();
    return searchQueryWithinLimit(normalizedQuery) && queryHasSearchTerms(normalizedQuery);
  }

bool ChaftController::copyText(const QString &text,
                            const QString &label) {
    const auto normalizedText = text.trimmed();
    const auto normalizedLabel = label.trimmed();
    const auto itemLabel =
        normalizedLabel.isEmpty() ? QStringLiteral("text") : normalizedLabel;
    if (normalizedText.isEmpty()) {
      setSyncStatus(QStringLiteral("%1 unavailable").arg(itemLabel));
      return false;
    }

    auto *clipboard = QGuiApplication::clipboard();
    if (clipboard == nullptr) {
      setSyncStatus(QStringLiteral("clipboard unavailable"));
      return false;
    }

    clipboard->setText(normalizedText, QClipboard::Clipboard);
    setSyncStatus(QStringLiteral("%1 copied").arg(itemLabel));
    return true;
  }

QVariantMap ChaftController::externalMessageLinkDetails(const QString &link) const {
  const QUrl url(link.trimmed(), QUrl::StrictMode);
  if (!url.isValid()) {
    return {};
  }

  const auto scheme = url.scheme();
  QString destination;
  if (scheme == QStringLiteral("mailto")) {
    destination = url.path(QUrl::FullyEncoded);
  } else if ((scheme == QStringLiteral("https") || scheme == QStringLiteral("http")) &&
             !url.host().isEmpty() && url.userInfo().isEmpty()) {
    destination = url.host(QUrl::FullyEncoded);
    const auto asciiHost = QUrl::toAce(url.host());
    if (!asciiHost.isEmpty()) {
      destination = QString::fromLatin1(asciiHost);
    } else if (destination.contains(QLatin1Char(':'))) {
      destination = QStringLiteral("[%1]").arg(destination);
    }
    if (url.port() >= 0) {
      destination += QStringLiteral(":%1").arg(url.port());
    }
  }
  if (destination.isEmpty()) {
    return {};
  }

  return {{QStringLiteral("url"), url.toString(QUrl::FullyEncoded)},
          {QStringLiteral("destination"), destination},
          {QStringLiteral("mail"), scheme == QStringLiteral("mailto")}};
}

bool ChaftController::openExternalMessageLink(const QString &link) const {
  const auto url = externalMessageLinkDetails(link).value(QStringLiteral("url")).toString();
  return !url.isEmpty() && QDesktopServices::openUrl(QUrl(url, QUrl::StrictMode));
}

QString ChaftController::notificationAuthorization() const {
#ifdef Q_OS_MACOS
    return m_macNotifications->authorization();
#else
    return QSystemTrayIcon::isSystemTrayAvailable() ? QStringLiteral("available")
                                                 : QStringLiteral("unavailable");
#endif
  }

void ChaftController::requestDesktopNotificationAuthorization() {
#ifdef Q_OS_MACOS
    m_macNotifications->requestAuthorization();
#endif
  }

bool ChaftController::openDesktopNotificationSettings() const {
#ifdef Q_OS_MACOS
  return QDesktopServices::openUrl(QUrl(QStringLiteral(
      "x-apple.systempreferences:com.apple.preference.notifications")));
#else
  return false;
#endif
}

void ChaftController::setDesktopUnreadBadge(int unread) const {
#ifdef Q_OS_MACOS
  qGuiApp->setBadgeNumber(m_notificationsEnabled ? qBound(0, unread, 100) : 0);
#else
  Q_UNUSED(unread);
#endif
}

bool ChaftController::showDesktopNotification(const QString &title, const QString &message,
                                             bool playSound, const QString &workspaceId,
                                             const QString &channelId, const QString &messageId,
                                             const QString &eventId) {
    const auto notificationTitle = title.trimmed().left(96);
    const auto notificationMessage = message.trimmed().left(360);
    if (!m_notificationsEnabled || notificationTitle.isEmpty() || notificationMessage.isEmpty()) {
      return false;
    }
#ifdef Q_OS_MACOS
    return m_macNotifications->show(notificationTitle, notificationMessage, playSound,
                                   workspaceId, channelId, messageId, eventId);
#else
    Q_UNUSED(workspaceId);
    Q_UNUSED(channelId);
    Q_UNUSED(messageId);
    Q_UNUSED(eventId);
    if (!ensureNotificationTrayIcon()) {
      return false;
    }
    if (playSound) {
      QApplication::beep();
    }
    m_notificationTrayIcon->showMessage(
        notificationTitle, notificationMessage, QSystemTrayIcon::Information,
        6000);
    return true;
#endif
  }

QString ChaftController::readCredentialFile(const QString &filePath) {
    const auto normalizedFilePath = filePath.trimmed();
    if (normalizedFilePath.isEmpty()) {
      setSyncStatus(QStringLiteral("credentials file required"));
      return {};
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedFilePath, kMaxFfiPathBytes,
                                      QStringLiteral("credentials file path"),
                                      QStringLiteral("64 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return {};
    }

    const QFileInfo fileInfo(normalizedFilePath);
    if (!fileInfo.exists() || !fileInfo.isFile()) {
      setSyncStatus(QStringLiteral("credentials file not found"));
      return {};
    }
    if (fileInfo.size() > kMaxRecoveryBundleJsonBytes) {
      setSyncStatus(QStringLiteral("credentials file is too large"));
      return {};
    }

    QFile file(normalizedFilePath);
    if (!file.open(QIODevice::ReadOnly)) {
      setSyncStatus(QStringLiteral("failed to open credentials file"));
      return {};
    }
    const auto bytes = file.read(kMaxRecoveryBundleJsonBytes + 1);
    if (bytes.size() > kMaxRecoveryBundleJsonBytes) {
      setSyncStatus(QStringLiteral("credentials file is too large"));
      return {};
    }
    const auto text = QString::fromUtf8(bytes).trimmed();
    if (text.isEmpty()) {
      setSyncStatus(QStringLiteral("credentials file is empty"));
      return {};
    }
    setSyncStatus(QStringLiteral("credentials file loaded"));
    return text;
  }

bool ChaftController::saveKeyTransferJson(const QString &outputPath) {
    const auto normalizedOutputPath = outputPath.trimmed();
    if (normalizedOutputPath.isEmpty()) {
      setSyncStatus(QStringLiteral("save location required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedOutputPath, kMaxFfiPathBytes,
                                      QStringLiteral("save location"),
                                      QStringLiteral("64 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    const auto bytes = m_keyTransferJson.toUtf8();
    if (bytes.isEmpty()) {
      setSyncStatus(QStringLiteral("access details unavailable"));
      return false;
    }
    const auto transferLabel = keyTransferStatusLabel(bytes);

    const QFileInfo fileInfo(normalizedOutputPath);
    const auto outputDir = fileInfo.absoluteDir();
    if (!outputDir.exists() && !QDir().mkpath(outputDir.absolutePath())) {
      setSyncStatus(QStringLiteral("failed to create output directory"));
      return false;
    }

    QSaveFile file(normalizedOutputPath);
    if (!file.open(QIODevice::WriteOnly)) {
      setSyncStatus(QStringLiteral("failed to open %1 file").arg(transferLabel));
      return false;
    }
    if (file.write(bytes) != static_cast<qint64>(bytes.size()) ||
        file.write("\n", 1) != 1) {
      file.cancelWriting();
      setSyncStatus(QStringLiteral("failed to write %1 file").arg(transferLabel));
      return false;
    }
    if (!file.commit()) {
      setSyncStatus(QStringLiteral("failed to save %1 file").arg(transferLabel));
      return false;
    }

    setSyncStatus(QStringLiteral("%1 saved").arg(transferLabel));
    return true;
  }

bool ChaftController::saveTextFile(const QString &outputPath, const QString &text,
                                const QString &label) {
    const auto normalizedOutputPath = outputPath.trimmed();
    const auto normalizedText = text.trimmed();
    const auto normalizedLabel = label.trimmed();
    const auto itemLabel =
        normalizedLabel.isEmpty() ? QStringLiteral("file") : normalizedLabel;
    if (normalizedOutputPath.isEmpty()) {
      setSyncStatus(QStringLiteral("save location required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedOutputPath, kMaxFfiPathBytes,
                                      QStringLiteral("save location"),
                                      QStringLiteral("64 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    const auto bytes = normalizedText.toUtf8();
    if (bytes.isEmpty()) {
      setSyncStatus(QStringLiteral("%1 unavailable").arg(itemLabel));
      return false;
    }
    if (bytes.size() > kMaxRecoveryBundleJsonBytes) {
      setSyncStatus(QStringLiteral("%1 is too large").arg(itemLabel));
      return false;
    }

    const QFileInfo fileInfo(normalizedOutputPath);
    const auto outputDir = fileInfo.absoluteDir();
    if (!outputDir.exists() && !QDir().mkpath(outputDir.absolutePath())) {
      setSyncStatus(QStringLiteral("failed to create output directory"));
      return false;
    }

    QSaveFile file(normalizedOutputPath);
    if (!file.open(QIODevice::WriteOnly)) {
      setSyncStatus(QStringLiteral("failed to open %1").arg(itemLabel));
      return false;
    }
    if (file.write(bytes) != static_cast<qint64>(bytes.size()) ||
        file.write("\n", 1) != 1) {
      file.cancelWriting();
      setSyncStatus(QStringLiteral("failed to write %1").arg(itemLabel));
      return false;
    }
    if (!file.commit()) {
      setSyncStatus(QStringLiteral("failed to save %1").arg(itemLabel));
      return false;
    }

    setSyncStatus(QStringLiteral("%1 saved").arg(itemLabel));
    return true;
  }

bool ChaftController::exportWorkspaceArchive(const QString &outputPath,
                                             bool includeDirectMessages,
                                             bool includeAttachments) {
    if (m_workspaceExportJob.value(QStringLiteral("state")).toString() ==
        QStringLiteral("running")) {
      setSyncStatus(QStringLiteral("workspace export is already running"));
      return false;
    }

    const auto requestedOutputPath = outputPath;
    const auto workspaceId = m_workspaceId;
    const auto workspaceName =
        m_workspaceSnapshot.value(QStringLiteral("name")).toString();
    const auto failBeforeDispatch =
        [this, &requestedOutputPath, &workspaceId, &workspaceName,
         includeDirectMessages, includeAttachments](const QString &message) {
          setWorkspaceExportJob(
              QVariantMap{{QStringLiteral("state"), QStringLiteral("failed")},
                          {QStringLiteral("workspaceId"), workspaceId},
                          {QStringLiteral("workspaceName"), workspaceName},
                          {QStringLiteral("outputPath"), requestedOutputPath},
                          {QStringLiteral("includesDirectMessages"),
                           includeDirectMessages},
                          {QStringLiteral("includesAttachments"),
                           includeAttachments},
                          {QStringLiteral("error"), message},
                          {QStringLiteral("finishedAtMs"),
                           QDateTime::currentMSecsSinceEpoch()}});
          setSyncStatus(message);
          emit workspaceExportFinished(false, requestedOutputPath, message);
          return false;
        };

    if (!workspaceExportAvailable()) {
      return failBeforeDispatch(runtimeLocked()
                                    ? QStringLiteral(
                                          "unlock the workspace to create a copy")
                                    : QStringLiteral(
                                          "workspace export is unavailable"));
    }
    if (requestedOutputPath.trimmed().isEmpty()) {
      return failBeforeDispatch(QStringLiteral("save location required"));
    }

    const auto normalizedOutputPath =
        QFileInfo(requestedOutputPath).absoluteFilePath();
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedOutputPath, kMaxFfiPathBytes,
            QStringLiteral("save location"), QStringLiteral("64 KB"),
            &metadataError)) {
      return failBeforeDispatch(metadataError);
    }
    if (QFileInfo(normalizedOutputPath).isDir()) {
      return failBeforeDispatch(
          QStringLiteral("choose a file name for the workspace export"));
    }

    setWorkspaceExportJob(
        QVariantMap{{QStringLiteral("state"), QStringLiteral("running")},
                    {QStringLiteral("workspaceId"), m_workspaceId},
                    {QStringLiteral("workspaceName"), workspaceName},
                    {QStringLiteral("outputPath"), normalizedOutputPath},
                    {QStringLiteral("includesDirectMessages"),
                     includeDirectMessages},
                    {QStringLiteral("includesAttachments"), includeAttachments},
                    {QStringLiteral("startedAtMs"),
                     QDateTime::currentMSecsSinceEpoch()}});
    setSyncStatus(QStringLiteral("exporting workspace..."));
    if (!runWorkspaceArchiveExport(normalizedOutputPath, workspaceName,
                                   includeDirectMessages, includeAttachments)) {
      return failBeforeDispatch(
          QStringLiteral("Could not start the export. Try again."));
    }
    return true;
  }

bool ChaftController::openContainingFolder(const QString &filePath) {
    if (filePath.trimmed().isEmpty()) {
      return false;
    }
    const QFileInfo fileInfo(filePath);
    const auto containingPath =
        fileInfo.isDir() ? fileInfo.absoluteFilePath() : fileInfo.absolutePath();
    if (containingPath.isEmpty() || !QDir(containingPath).exists()) {
      setSyncStatus(QStringLiteral("folder is no longer available"));
      return false;
    }
    if (!QDesktopServices::openUrl(QUrl::fromLocalFile(containingPath))) {
      setSyncStatus(QStringLiteral("folder could not be opened"));
      return false;
    }
    return true;
  }

QString ChaftController::currentRuntimeProfileDir() const {
    return QFileInfo(m_runtimeDir).absoluteFilePath();
}

static QJsonObject selectionForRuntimeProfile(const QString &runtimeDir) {
    const auto selection = readRuntimeProfileSelection();
    const auto activeDir = selection.value(QStringLiteral("runtimeDir")).toString();
    const auto current = QFileInfo(runtimeDir).canonicalFilePath();
    if (current.isEmpty() || QFileInfo(activeDir).canonicalFilePath() != current) {
      return {};
    }
    return selection;
}

struct RuntimeProfileLocation {
  QString directory;
  QString identityFile;
  bool requiresEventStore = false;
};

static bool sameRuntimeProfile(const QString &left, const QString &right) {
    const auto canonicalLeft = QFileInfo(left).canonicalFilePath();
    return !canonicalLeft.isEmpty() && canonicalLeft == QFileInfo(right).canonicalFilePath();
}

static RuntimeProfileLocation savedRuntimeProfile(
    const QJsonObject &selection, QStringView directoryKey,
    QStringView identityKey, QStringView requiresStoreKey) {
    auto directory = normalizedDesktopPath(selection.value(directoryKey).toString());
    if (!QFileInfo(directory).isAbsolute()) {
      return {};
    }
    const auto historyMarker = selection.value(requiresStoreKey);
    const bool requiresStore = !loadSelectedWorkspaceId(directory).isEmpty() ||
        (historyMarker.isBool() ? historyMarker.toBool()
                               : QFileInfo(QDir(directory).filePath(QStringLiteral("events.db"))).isFile());
    return {std::move(directory), selection.value(identityKey).toString(),
            requiresStore};
}

static RuntimeProfileLocation originalRuntimeProfile(const QJsonObject &selection) {
    auto profile = savedRuntimeProfile(selection, u"defaultRuntimeDir",
                                       u"defaultIdentityFile",
                                       u"defaultRequiresEventStore");
    if (!profile.directory.isEmpty()) {
      return profile;
    }
    // Selections written before the default profile was retained can only
    // recover the installation default independently of the previous profile.
    const auto installationDefault = installedDefaultRuntimeDir();
    const auto previous = savedRuntimeProfile(selection, u"previousRuntimeDir",
                                              u"previousIdentityFile",
                                              u"previousRequiresEventStore");
    if (sameRuntimeProfile(previous.directory, installationDefault)) {
      return previous;
    }
    if (sameRuntimeProfile(selection.value(QStringLiteral("runtimeDir")).toString(),
                           installationDefault)) {
      profile.identityFile = selection.value(QStringLiteral("identityFile")).toString();
    }
    profile.directory = installationDefault;
    profile.requiresEventStore = !loadSelectedWorkspaceId(profile.directory).isEmpty() ||
        QFileInfo(QDir(profile.directory).filePath(QStringLiteral("events.db"))).isFile();
    return profile;
}

QString ChaftController::previousRuntimeProfileDir() const {
    const auto selection = selectionForRuntimeProfile(m_runtimeDir);
    return savedRuntimeProfile(selection, u"previousRuntimeDir",
                               u"previousIdentityFile", u"previousRequiresEventStore").directory;
}

QString ChaftController::defaultRuntimeProfileDir() const {
    const auto selection = selectionForRuntimeProfile(m_runtimeDir);
    if (selection.isEmpty()) {
      return {};
    }
    const auto profile = originalRuntimeProfile(selection);
    return sameRuntimeProfile(profile.directory, m_runtimeDir) ? QString() : profile.directory;
}

QString ChaftController::latestRestoredRuntimeProfileDir() const {
    const auto saved = m_latestRestoredRuntimeProfileDir.isEmpty()
        ? normalizedDesktopPath(readRuntimeProfileSelection()
              .value(QStringLiteral("latestRestoredRuntimeDir")).toString())
        : m_latestRestoredRuntimeProfileDir;
    return QFileInfo(saved).isAbsolute() ? saved : QString();
}

static bool writeRuntimeProfileSelection(const QString &path,
                                         const QJsonObject &selection) {
    QSaveFile file(path);
    const auto bytes = QJsonDocument(selection).toJson(QJsonDocument::Compact) + '\n';
    return file.open(QIODevice::WriteOnly) &&
           file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner) &&
           file.write(bytes) == static_cast<qint64>(bytes.size()) && file.commit();
}

bool ChaftController::rememberRestoredRuntimeProfile(const QString &targetDir) {
    const auto canonical = QFileInfo(targetDir).canonicalFilePath();
    if (canonical.isEmpty()) {
      return false;
    }
    m_latestRestoredRuntimeProfileDir = canonical;
    emit latestRestoredRuntimeProfileDirChanged();

    const auto path = activeRuntimeDirPointerPath();
    if (path.isEmpty() || !QDir().mkpath(QFileInfo(path).absolutePath())) {
      return false;
    }
    QLockFile lock(path + QStringLiteral(".lock"));
    if (!lock.tryLock()) {
      return false;
    }
    auto selection = readRuntimeProfileSelection();
    selection.insert(QStringLiteral("latestRestoredRuntimeDir"), canonical);
    return writeRuntimeProfileSelection(path, selection);
}

bool ChaftController::restartWithRestoredRuntimeProfile(const QString &targetDir) {
    const auto normalized = normalizedDesktopPath(targetDir);
    const auto identity = QDir(normalized).absoluteFilePath(QStringLiteral("device.json"));
    if (!QFileInfo(normalized).isAbsolute() || !QFileInfo(identity).isFile()) {
      setSyncStatus(QStringLiteral("Choose a Chaft profile folder containing a device identity."));
      return false;
    }
    return restartWithSavedRuntimeProfile(normalized, identity,
        !loadSelectedWorkspaceId(normalized).isEmpty());
}

bool ChaftController::restartWithPreviousRuntimeProfile() {
    const auto profile = savedRuntimeProfile(selectionForRuntimeProfile(m_runtimeDir),
        u"previousRuntimeDir", u"previousIdentityFile", u"previousRequiresEventStore");
    return restartWithSavedRuntimeProfile(
        profile.directory, profile.identityFile, profile.requiresEventStore);
}

bool ChaftController::restartWithDefaultRuntimeProfile() {
    const auto selection = selectionForRuntimeProfile(m_runtimeDir);
    const auto profile = selection.isEmpty() ? RuntimeProfileLocation()
                                              : originalRuntimeProfile(selection);
    return restartWithSavedRuntimeProfile(
        profile.directory, profile.identityFile, profile.requiresEventStore);
}

bool ChaftController::restartWithSavedRuntimeProfile(const QString &targetDir,
                                                     const QString &identityFile,
                                                     bool requiresEventStore) {
    const QFileInfo folder(targetDir);
    if (!folder.isAbsolute() || !folder.isDir()) {
      setSyncStatus(QStringLiteral("This profile folder is no longer available."));
      return false;
    }
    const QDir directory(targetDir);
    const QFileInfo events(directory.filePath(QStringLiteral("events.db")));
    const QFileInfo identity(identityFile.isEmpty()
        ? directory.filePath(QStringLiteral("device.json")) : identityFile);
    if ((requiresEventStore || events.exists() || events.isSymLink()) && !events.isFile()) {
      setSyncStatus(QStringLiteral("The saved workspace history is missing from this profile."));
      return false;
    }
    if ((!identityFile.isEmpty() || requiresEventStore || identity.exists() || identity.isSymLink())
        && !identity.isFile()) {
      setSyncStatus(QStringLiteral("The device identity file for this profile is unavailable."));
      return false;
    }
    return restartWithRuntimeProfile(targetDir, identityFile);
}

bool ChaftController::switchRuntimeDirAndRestart(const QString &targetDir) {
    return restartWithRuntimeProfile(targetDir, {});
}

bool ChaftController::restartWithRuntimeProfile(const QString &targetDir,
                                                const QString &identityFile) {
    if (m_profileRestartPending || workspaceOperationInFlight() ||
        m_encryptedBackupInFlight || m_attachmentSaveInFlightCount > 0 ||
        m_workspaceExportJob.value(QStringLiteral("state")).toString() ==
            QStringLiteral("running")) {
      setSyncStatus(QStringLiteral("Wait for the current operation to finish before restarting."));
      return false;
    }
    const auto normalizedDir = normalizedDesktopPath(targetDir);
    const QFileInfo targetInfo(normalizedDir);
    const auto canonicalTarget = targetInfo.canonicalFilePath();
    if (!targetInfo.isAbsolute() || canonicalTarget.isEmpty() ||
        !QFileInfo(canonicalTarget).isDir()) {
      setSyncStatus(QStringLiteral("This profile folder is no longer available."));
      return false;
    }
    const auto canonicalCurrent = QFileInfo(m_runtimeDir).canonicalFilePath();
    if (!canonicalCurrent.isEmpty() && canonicalTarget == canonicalCurrent) {
      setSyncStatus(QStringLiteral("Chaft is already using this profile."));
      return false;
    }
    if (!identityFile.isEmpty() &&
        (!desktopPathWithinLimit(identityFile) || !QFileInfo(identityFile).isAbsolute() ||
         !QFileInfo(identityFile).isFile())) {
      setSyncStatus(QStringLiteral("The device identity file for this profile is unavailable."));
      return false;
    }
    const auto pointerPath = activeRuntimeDirPointerPath();
    if (pointerPath.isEmpty()) {
      setSyncStatus(QStringLiteral("Could not determine settings location to switch workspace folders."));
      return false;
    }
    const QFileInfo pointerInfo(pointerPath);
    if (!QDir().mkpath(pointerInfo.absolutePath())) {
      setSyncStatus(QStringLiteral("Could not create application settings folder."));
      return false;
    }
    QLockFile switchLock(pointerPath + QStringLiteral(".lock"));
    if (!switchLock.tryLock()) {
      setSyncStatus(QStringLiteral("Another Chaft window is changing profiles. Try again."));
      return false;
    }
    const auto originalSelection = readRuntimeProfileSelection();
    QJsonObject selection = originalSelection;
    for (const auto &key : {"identityFile", "previousRuntimeDir", "previousIdentityFile",
                           "previousRequiresEventStore", "defaultIdentityFile"}) {
      selection.remove(QString::fromLatin1(key));
    }
    selection.insert(QStringLiteral("runtimeDir"), canonicalTarget);
    if (!identityFile.isEmpty()) {
      selection.insert(QStringLiteral("identityFile"), identityFile);
    }
    const auto currentIdentity = m_identityFile.isEmpty()
        ? QString() : QFileInfo(m_identityFile).absoluteFilePath();
    const auto currentRequiresStore = !m_workspaceId.isEmpty() || !m_workspaceSummaries.isEmpty();
    const RuntimeProfileLocation currentProfile{
        m_rawEventStoreMode ? QString() : canonicalCurrent, currentIdentity, currentRequiresStore};
    const auto hadSelectedProfile = QFileInfo(
        originalSelection.value(QStringLiteral("runtimeDir")).toString()).isAbsolute();
    auto defaultProfile = !hadSelectedProfile && !currentProfile.directory.isEmpty()
        ? currentProfile : originalRuntimeProfile(originalSelection);
    if (sameRuntimeProfile(currentProfile.directory, defaultProfile.directory)) {
      defaultProfile = currentProfile;
    }
    selection.insert(QStringLiteral("defaultRuntimeDir"), defaultProfile.directory);
    selection.insert(QStringLiteral("defaultRequiresEventStore"), defaultProfile.requiresEventStore);
    if (!defaultProfile.identityFile.isEmpty()) {
      selection.insert(QStringLiteral("defaultIdentityFile"), defaultProfile.identityFile);
    }
    if (!m_rawEventStoreMode && !canonicalCurrent.isEmpty()) {
      selection.insert(QStringLiteral("previousRuntimeDir"), canonicalCurrent);
      selection.insert(QStringLiteral("previousRequiresEventStore"), currentRequiresStore);
      if (!currentIdentity.isEmpty()) {
        selection.insert(QStringLiteral("previousIdentityFile"), currentIdentity);
      }
    }
    if (!writeRuntimeProfileSelection(pointerPath, selection)) {
      setSyncStatus(QStringLiteral("Could not save the profile selection."));
      return false;
    }

    QProcess relaunch;
    auto environment = QProcessEnvironment::systemEnvironment();
    for (const auto &name : {"CHAFT_RUNTIME_DIR", "CHAFT_EVENT_STORE",
                             "CHAFT_WORKSPACE_ID", "CHAFT_IDENTITY_FILE",
                             "CHAFT_IDENTITY_PASSPHRASE", "CHAFT_PEER_ENDPOINT"}) {
      environment.remove(QString::fromLatin1(name));
    }
    relaunch.setProcessEnvironment(environment);
    relaunch.setProgram(QCoreApplication::applicationFilePath());
    QStringList arguments{QStringLiteral("--runtime-dir"), canonicalTarget};
    if (!identityFile.isEmpty()) {
      arguments.append({QStringLiteral("--identity-file"), identityFile});
    }
    relaunch.setArguments(arguments);
    if (!relaunch.startDetached()) {
      setSyncStatus(writeRuntimeProfileSelection(pointerPath, originalSelection)
          ? QStringLiteral("Chaft could not restart. Your current profile is still selected.")
          : QStringLiteral("Profile selection saved. Open Chaft again to continue."));
      return false;
    }
    m_profileRestartPending = true;
    QTimer::singleShot(150, QCoreApplication::instance(), &QCoreApplication::quit);
    return true;
  }

bool ChaftController::updateWorkspaceInvitePeerEndpoint(
      const QString &peerEndpoint) {
    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    if (normalizedPeerEndpoint.isEmpty()) {
      setSyncStatus(QStringLiteral("sharing address required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    QJsonParseError parseError;
    const auto document =
        QJsonDocument::fromJson(m_keyTransferJson.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError ||
        !document.isObject()) {
      setSyncStatus(QStringLiteral("invite unavailable"));
      return false;
    }

    auto object = document.object();
    if (object.value(QStringLiteral("kind")).toString() !=
        QStringLiteral("chaft.workspace-invite.v1")) {
      setSyncStatus(QStringLiteral("current credentials are not an invite"));
      return false;
    }

    object.insert(QStringLiteral("peerEndpoint"), normalizedPeerEndpoint);
    object.insert(
        QStringLiteral("syncExpectation"),
        inviteSyncExpectation(normalizedPeerEndpoint,
                              object.value(QStringLiteral("approvalPolicy"))
                                  .toString(QStringLiteral("preapproved"))));
    object.insert(QStringLiteral("syncSourceUpdatedAt"),
                  QDateTime::currentDateTimeUtc().toString(Qt::ISODateWithMs));
    const auto bytes = QJsonDocument(object).toJson(QJsonDocument::Indented);
    if (bytes.size() > kMaxKeyTransferJsonBytes) {
      setSyncStatus(QStringLiteral("invite package is too large"));
      return false;
    }

    setKeyTransferJson(QString::fromUtf8(bytes));
    setSyncStatus(QStringLiteral("invite sync source updated"));
    return true;
  }

void ChaftController::clearKeyTransferJson() { setKeyTransferJson(QString()); }

bool ChaftController::hasWorkspaceInviteArtifact(const QString &inviteId) const {
    const auto normalizedInviteId = inviteId.trimmed();
    return !normalizedInviteId.isEmpty() &&
           m_workspaceInviteArtifacts.contains(normalizedInviteId);
  }

bool ChaftController::finishWorkspaceInviteHandoff(const QString &inviteId) {
    const auto staged = m_keyTransferJson.trimmed();
    const auto document = QJsonDocument::fromJson(staged.toUtf8());
    const auto invite = document.object();
    if (inviteId.isEmpty() || keyTransferFromJoinResponseInbox() ||
        invite.value(QStringLiteral("kind")).toString() !=
            QStringLiteral("chaft.workspace-invite.v2") ||
        invite.value(QStringLiteral("inviteId")).toString() != inviteId) {
      return true;
    }
    const auto saved = m_workspaceInviteArtifacts.value(inviteId).toString();
    if ((saved != staged || m_workspaceInviteArtifactStoreDirty) &&
        !rememberWorkspaceInviteArtifact(staged)) {
      setSyncStatus(QStringLiteral("Could not save the invite to this Mac. Copy or save it before closing."));
      return false;
    }
    clearKeyTransferJson();
    return true;
  }

QVariantMap ChaftController::workspaceInviteArtifactSummary(const QString &inviteId) const {
    const auto normalizedInviteId = inviteId.trimmed();
    const auto artifactText =
        m_workspaceInviteArtifacts.value(normalizedInviteId).toString().trimmed();
    QJsonParseError parseError;
    const auto document =
        QJsonDocument::fromJson(artifactText.toUtf8(), &parseError);
    if (normalizedInviteId.isEmpty() ||
        parseError.error != QJsonParseError::NoError || !document.isObject()) {
      return {};
    }
    const auto artifact = document.object();
    if (artifact.value(QStringLiteral("kind")).toString() !=
            QStringLiteral("chaft.workspace-invite.v2") ||
        artifact.value(QStringLiteral("inviteId")).toString().trimmed() !=
            normalizedInviteId) {
      return {};
    }
    QVariantMap summary;
    summary.insert(QStringLiteral("inviteId"), normalizedInviteId);
    summary.insert(QStringLiteral("workspaceId"),
                   artifact.value(QStringLiteral("workspaceId")).toString());
    summary.insert(QStringLiteral("displayName"),
                   artifact.value(QStringLiteral("displayName")).toString());
    summary.insert(QStringLiteral("role"),
                   artifact.value(QStringLiteral("role")).toString());
    const auto maxClaims = artifact.value(QStringLiteral("maxClaims")).toInt(1);
    summary.insert(QStringLiteral("maxClaims"),
                   std::clamp(maxClaims, 1, kMaxWorkspaceInviteClaims));
    summary.insert(QStringLiteral("expiresAt"),
                   artifact.value(QStringLiteral("expiresAt")).toString());
    summary.insert(QStringLiteral("claimable"), true);
    return summary;
  }

bool ChaftController::stageWorkspaceInviteArtifact(const QString &inviteId) {
    if (isWorkspaceInviteResponseText(m_keyTransferJson)) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    pruneWorkspaceInviteArtifacts(m_workspaceSnapshot);
    const auto normalizedInviteId = inviteId.trimmed();
    const auto artifactText =
        m_workspaceInviteArtifacts.value(normalizedInviteId)
            .toString()
            .trimmed();
    if (normalizedInviteId.isEmpty() || artifactText.isEmpty()) {
      setSyncStatus(
          QStringLiteral("invite is no longer available on this device"));
      return false;
    }
    QJsonParseError parseError;
    const auto document =
        QJsonDocument::fromJson(artifactText.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
      setSyncStatus(
          QStringLiteral("invite is no longer available on this device"));
      return false;
    }
    const auto artifact = document.object();
    if (artifact.value(QStringLiteral("workspaceId")).toString().trimmed() !=
        m_workspaceId.trimmed()) {
      setSyncStatus(QStringLiteral("switch to the invite workspace first"));
      return false;
    }
    const auto expiresAtText =
        artifact.value(QStringLiteral("expiresAt")).toString().trimmed();
    if (!expiresAtText.isEmpty()) {
      const auto expiresAt = QDateTime::fromString(expiresAtText, Qt::ISODate);
      if (!expiresAt.isValid() ||
          expiresAt.toUTC() <= QDateTime::currentDateTimeUtc()) {
        setSyncStatus(QStringLiteral("invite expired; create a new invite"));
        return false;
      }
    }
    const auto artifactPeerEndpoint =
        artifact.value(QStringLiteral("peerEndpoint")).toString().trimmed();
    const auto routeChanged =
        !artifactPeerEndpoint.isEmpty() &&
        artifactPeerEndpoint != shareableHostedPeerEndpoint();
    setKeyTransferJson(artifactText);
    setSyncStatus(
        routeChanged
            ? QStringLiteral("invite ready; its signed delivery address may be "
                             "stale, so keep the manual request and response path")
            : QStringLiteral("invite ready to share"));
    return true;
  }

bool ChaftController::acknowledgeCurrentJoinResponseInboxEntry() {
    const auto entryId = m_keyTransferJoinResponseInboxEntryId.trimmed();
    if (entryId.isEmpty()) {
      return false;
    }
    return acknowledgeJoinResponseInboxEntry(entryId, true);
  }

bool ChaftController::stageWorkspaceJoinRequest(const QString &displayName,
                                             const QString &note,
                                             const QString &workspaceId,
                                             const QString &workspaceName,
                                             const QString &deliveryDeviceId,
                                             const QString &deliveryDisplayName,
                                             const QString &deliveryPeerEndpoint,
                                             const QString &sourceType,
                                             const QString &sourceInviteId,
                                             const QString &sourceDisplayName,
                                             const QString &sourceApprovalPolicy) {
    // Received approvals remain in the durable inbox when a new request is staged.
    if (isWorkspaceInviteResponseText(m_keyTransferJson) &&
        !keyTransferFromJoinResponseInbox()) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedDeviceId = m_deviceId.trimmed();
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code unavailable"));
      return false;
    }
    const auto normalizedDisplayName = displayName.trimmed();
    if (normalizedDisplayName.isEmpty()) {
      setSyncStatus(QStringLiteral("name required"));
      return false;
    }
    const auto normalizedNote = note.trimmed();
    const auto normalizedWorkspaceId = workspaceId.trimmed();
    const auto normalizedWorkspaceName = workspaceName.trimmed();
    const auto normalizedDeliveryDeviceId = deliveryDeviceId.trimmed();
    const auto normalizedDeliveryDisplayName = deliveryDisplayName.trimmed();
    const auto normalizedDeliveryPeerEndpoint = deliveryPeerEndpoint.trimmed();
    const auto normalizedSourceType = sourceType.trimmed();
    const auto normalizedSourceInviteId = sourceInviteId.trimmed();
    const auto normalizedSourceDisplayName = sourceDisplayName.trimmed();
    const auto normalizedSourceApprovalPolicy = sourceApprovalPolicy.trimmed();
    const auto normalizedResponsePeerEndpoint = shareableHostedPeerEndpoint();
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("support code"), QStringLiteral("512 bytes"),
            &metadataError) ||
        (!normalizedDisplayName.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedDisplayName, kMaxDeviceDisplayNameBytes,
             QStringLiteral("display name"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        (!normalizedNote.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedNote, kMaxJoinRequestNoteBytes,
             QStringLiteral("access request note"), QStringLiteral("512 bytes"),
             &metadataError)) ||
        (!normalizedWorkspaceId.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedWorkspaceId, kMaxWorkspaceIdBytes,
             QStringLiteral("workspace ID"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        (!normalizedWorkspaceName.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedWorkspaceName, kMaxWorkspaceNameBytes,
             QStringLiteral("workspace name"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        (!normalizedDeliveryDeviceId.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedDeliveryDeviceId, kMaxDeviceIdReferenceBytes,
             QStringLiteral("admin support code"), QStringLiteral("512 bytes"),
             &metadataError)) ||
        (!normalizedDeliveryDisplayName.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedDeliveryDisplayName, kMaxDeviceDisplayNameBytes,
             QStringLiteral("admin display name"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        (!normalizedDeliveryPeerEndpoint.isEmpty() &&
         !validatePeerEndpointForUse(normalizedDeliveryPeerEndpoint,
                                     &metadataError)) ||
        (!normalizedSourceType.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedSourceType, kMaxWorkspaceAccessPolicyBytes,
             QStringLiteral("request source"), QStringLiteral("32 bytes"),
             &metadataError)) ||
        (!normalizedSourceInviteId.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedSourceInviteId, kMaxInviteIdBytes,
             QStringLiteral("source invite ID"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        (!normalizedSourceDisplayName.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedSourceDisplayName, kMaxDeviceDisplayNameBytes,
             QStringLiteral("source display name"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        (!normalizedSourceApprovalPolicy.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedSourceApprovalPolicy, kMaxInviteApprovalPolicyBytes,
             QStringLiteral("source approval policy"), QStringLiteral("32 bytes"),
             &metadataError)) ||
        (!normalizedResponsePeerEndpoint.isEmpty() &&
         !validatePeerEndpointForUse(normalizedResponsePeerEndpoint,
                                     &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }

    const auto bytes =
        workspaceJoinRequestJson(normalizedDeviceId, normalizedDisplayName,
                                 normalizedNote, normalizedWorkspaceId,
                                 normalizedWorkspaceName,
                                 normalizedDeliveryDeviceId,
                                 normalizedDeliveryDisplayName,
                                 normalizedDeliveryPeerEndpoint,
                                 normalizedSourceType,
                                 normalizedSourceInviteId,
                                 normalizedSourceDisplayName,
                                 normalizedSourceApprovalPolicy,
                                 normalizedResponsePeerEndpoint);
    if (bytes.size() > kMaxKeyTransferJsonBytes) {
      setSyncStatus(QStringLiteral("access request is too large"));
      return false;
    }
    setKeyTransferJson(QString::fromUtf8(bytes));
    setSyncStatus(QStringLiteral("access request ready"));
    return true;
  }

QStringList ChaftController::accessHandoffPeerEndpoints(const QVariantMap &artifact,
                                                        const QString &legacyEndpoint) const {
    const auto object = QJsonObject::fromVariantMap(artifact);
    const auto endpoints = workspaceInviteHandoffEndpoints(
        object, legacyEndpoint, QDateTime::currentMSecsSinceEpoch());
    const bool advertised = object.value(QStringLiteral("peerSharing")).isObject();
    QStringList usable;
    for (const auto &endpoint : endpoints) {
      if (peerAddressAvailableForSync(endpoint, advertised)) {
        usable.append(endpoint);
      }
    }
    return usable;
  }

bool ChaftController::submitWorkspaceJoinRequestDirect(
      const QString &peerEndpoint, const QString &workspaceId,
      const QString &requestJson) {
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_joinRequestSubmitInFlight) {
      setSyncStatus(QStringLiteral("access request already sending"));
      return false;
    }
    if (m_submitJoinRequestDirectJson == nullptr) {
      setSyncStatus(QStringLiteral("direct access request unavailable"));
      return false;
    }

    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    const auto normalizedWorkspaceId = workspaceId.trimmed();
    const auto normalizedRequestJson = requestJson.trimmed();
    QString metadataError;
    if ((!normalizedWorkspaceId.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedWorkspaceId, kMaxWorkspaceIdBytes,
             QStringLiteral("workspace ID"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        !validateMetadataTextForWrite(
            normalizedRequestJson, kMaxPendingJoinRequestArtifactBytes,
            QStringLiteral("access request"), QStringLiteral("16 KB"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (normalizedRequestJson.isEmpty()) {
      setSyncStatus(QStringLiteral("access request required"));
      return false;
    }

    QJsonParseError requestParseError;
    const auto requestDocument = QJsonDocument::fromJson(
        normalizedRequestJson.toUtf8(), &requestParseError);
    if (requestParseError.error != QJsonParseError::NoError ||
        !requestDocument.isObject()) {
      setSyncStatus(QStringLiteral("access request is not valid JSON"));
      return false;
    }
    const auto requestId = requestDocument.object()
                               .value(QStringLiteral("requestId"))
                               .toString()
                               .trimmed();
    if (requestId.isEmpty()) {
      setSyncStatus(QStringLiteral("access request is missing its request ID"));
      return false;
    }

    const auto request = requestDocument.object();
    if (!request.value(QStringLiteral("peerSharing")).isObject() &&
        !normalizedPeerEndpoint.isEmpty() &&
        !validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    const auto endpoints = accessHandoffPeerEndpoints(request.toVariantMap(),
                                                       normalizedPeerEndpoint);
    if (endpoints.isEmpty()) {
      setSyncStatus(normalizedPeerEndpoint.isEmpty()
                        ? QStringLiteral("teammate address required")
                        : QStringLiteral("no eligible teammate addresses are available"));
      return false;
    }

    setSyncStatus(QStringLiteral("sending access request..."));
    runWorkspaceJoinRequestDirectSubmit(endpoints,
                                        normalizedWorkspaceId,
                                        normalizedRequestJson, requestId);
    return true;
  }

} // namespace chaft::desktop
