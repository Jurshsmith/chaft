#pragma once

#include "ffi/FfiTypes.h"

#include <QByteArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVariantMap>

namespace chaft::desktop {

struct DedicatedWorkspaceInviteArtifactStoreLoad {
  QVariantMap artifacts;
  bool storePresent = false;
  bool storeCanBeRewritten = true;
};

struct WorkspaceInviteArtifactLoadResult {
  QVariantMap artifacts;
  bool legacyArtifactsPresent = false;
  bool dedicatedStorePresent = false;
  bool dedicatedStoreCanBeRewritten = true;
};

struct DesktopConfigSnapshot {
  int schemaVersion = kDesktopConfigSchemaVersion;
  QString workspaceId;
  QString defaultPeerEndpoint;
  QVariantMap defaultPeerEndpointsByWorkspace;
  QStringList backupPeerEndpoints;
  QVariantMap backupPeerStatuses;
  bool autoBackupEnabled = false;
  bool automaticSyncEnabled = true;
  bool incomingPeerConnectionsAllowed = true;
  QString themeId;
  QString themeMode = QStringLiteral("manual");
  QString darkThemeId;
  QString lightThemeId;
  bool inspectorPinned = false;
  bool reducedMotionEnabled = false;
  int textSizePercent = 100;
  bool notificationsEnabled = true;
  bool notificationSoundEnabled = true;
  bool notificationPreviewEnabled = false;
  bool externalLinkConfirmationEnabled = true;
  QVariantMap mutedChannels;
  QVariantMap keyKitReminders;
  QVariantMap pendingJoinRequests;
  QVariantMap pendingFirstHistory;
  QVariantMap privateRoomHistoryRecovery;
  QVariantMap roomActivityPreferences;
  QStringList hiddenWorkspaceIds;
  QVariantMap recentMessageSharing;
  QVariantMap windowGeometry;
};

DesktopConfigSnapshot loadDesktopConfigSnapshot(const QString &runtimeDir);

QString desktopConfigPath(const QString &runtimeDir);
QString workspaceInviteArtifactStorePath(const QString &runtimeDir);
QJsonObject loadDesktopConfig(const QString &runtimeDir);
QString normalizedSelectedWorkspaceId(QString workspaceId);
QStringList sanitizedHiddenWorkspaceIds(const QStringList &workspaceIds);
QString loadSelectedWorkspaceId(const QString &runtimeDir);
QString loadDefaultPeerEndpoint(const QString &runtimeDir);
QString normalizedThemeId(QString themeId);
QString loadThemeId(const QString &runtimeDir);
QString normalizedThemeMode(QString themeMode);
QString loadThemeMode(const QString &runtimeDir);
QString loadDarkThemeId(const QString &runtimeDir);
QString loadLightThemeId(const QString &runtimeDir);
QStringList loadBackupPeerEndpoints(const QString &runtimeDir);
QVariantMap loadBackupPeerStatuses(const QString &runtimeDir, const QStringList &backupPeerEndpoints);
bool loadAutoBackupEnabled(const QString &runtimeDir);
bool loadInspectorPinned(const QString &runtimeDir);
bool loadReducedMotionEnabled(const QString &runtimeDir);
bool loadNotificationsEnabled(const QString &runtimeDir);
bool loadNotificationSoundEnabled(const QString &runtimeDir);
bool loadNotificationPreviewEnabled(const QString &runtimeDir);
bool loadExternalLinkConfirmationEnabled(const QString &runtimeDir);
QVariantMap sanitizedMutedChannels(const QVariantMap &mutedChannels);
QVariantMap loadMutedChannels(const QString &runtimeDir);
QVariantMap loadLegacyComposerDrafts(const QString &runtimeDir);
QVariantMap sanitizedKeyKitReminders(const QVariantMap &reminders);
QVariantMap loadKeyKitReminders(const QString &runtimeDir);
QString sanitizedPendingJoinRequestText(const QVariantMap &request, const QString &field, qsizetype maxBytes);
QVariantMap sanitizedPendingJoinRequests(const QVariantMap &requests);
QVariantMap loadPendingJoinRequests(const QString &runtimeDir);
QVariantMap sanitizedPrivateRoomHistoryRecovery(const QVariantMap &recoveries);
QVariantMap sanitizedPendingFirstHistory(const QVariantMap &reminders);
QVariantMap sanitizedRecentMessageSharing(const QVariantMap &messages);
QVariantMap sanitizedWorkspaceInviteArtifacts(const QVariantMap &artifacts);
DedicatedWorkspaceInviteArtifactStoreLoad loadDedicatedWorkspaceInviteArtifactStore(const QString &runtimeDir);
QByteArray workspaceInviteArtifactStoreBytes(const QVariantMap &artifacts);
bool saveWorkspaceInviteArtifacts(const QString &runtimeDir, const QVariantMap &artifacts);
WorkspaceInviteArtifactLoadResult loadWorkspaceInviteArtifacts(const QString &runtimeDir);
QVariantMap sanitizedWindowGeometry(const QVariantMap &geometry);
QVariantMap loadWindowGeometry(const QString &runtimeDir);
bool saveDesktopConfig(const QString &runtimeDir, const QString &workspaceId, const QString &defaultPeerEndpoint, const QVariantMap &defaultPeerEndpointsByWorkspace, const QStringList &backupPeerEndpoints, const QVariantMap &backupPeerStatuses, bool autoBackupEnabled, const QString &themeId, const QString &themeMode, const QString &darkThemeId, const QString &lightThemeId, bool inspectorPinned, bool reducedMotionEnabled, bool notificationsEnabled, bool notificationSoundEnabled, bool notificationPreviewEnabled, bool externalLinkConfirmationEnabled, const QVariantMap &mutedChannels, bool removeLegacyComposerDrafts, const QVariantMap &keyKitReminders, const QVariantMap &pendingJoinRequests, const QVariantMap &windowGeometry, const QVariantMap &pendingFirstHistory = {}, bool automaticSyncEnabled = true, bool incomingPeerConnectionsAllowed = true, const QVariantMap &recentMessageSharing = {}, int textSizePercent = 100, const QVariantMap &privateRoomHistoryRecovery = {}, const QVariantMap &roomActivityPreferences = {}, const QStringList &hiddenWorkspaceIds = {});
QVariantMap sanitizedRoomActivityPreferences(const QVariantMap &preferences);
int normalizedDesktopTextSizePercent(int value);

} // namespace chaft::desktop
