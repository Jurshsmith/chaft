#pragma once

#include "async/RuntimeExecutor.h"
#include "ffi/FfiTypes.h"
#include "models/TimelineListModel.h"

#include <QByteArray>
#include <QCache>
#include <QDateTime>
#include <QFileSystemWatcher>
#include <QJsonArray>
#include <QJsonObject>
#include <QLibrary>
#include <QMutex>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QSystemTrayIcon>
#include <QTimer>
#include <QUrl>
#include <QVariant>
#include <QVariantList>
#include <QVariantMap>

#include <cstddef>
#include <cstdint>
#include <memory>
#include <optional>

namespace chaft::desktop {

#ifdef Q_OS_MACOS
class MacNotifications;
#endif

class ChaftController : public QObject {
  Q_OBJECT
  Q_PROPERTY(QVariantMap workspaceSnapshot READ workspaceSnapshot NOTIFY
                 workspaceSnapshotChanged)
  Q_PROPERTY(QVariantList workspaceSummaries READ workspaceSummaries NOTIFY
                 workspaceSummariesChanged)
  Q_PROPERTY(QString selectedWorkspaceId READ selectedWorkspaceId NOTIFY
                 selectedWorkspaceChanged)
  Q_PROPERTY(QString syncStatus READ syncStatus NOTIFY syncStatusChanged)
  Q_PROPERTY(QString peerUpdateState READ peerUpdateState NOTIFY peerUpdateStateChanged)
  Q_PROPERTY(QString peerUpdateDetail READ peerUpdateDetail NOTIFY peerUpdateStateChanged)
  Q_PROPERTY(qint64 peerUpdateFinishedAtMs READ peerUpdateFinishedAtMs NOTIFY
                 peerUpdateStateChanged)
  Q_PROPERTY(QVariantMap lastPeerContact READ lastPeerContact NOTIFY lastPeerContactChanged)
  Q_PROPERTY(bool hostedStoreRefreshPending READ hostedStoreRefreshPending NOTIFY
                 hostedStoreRefreshPendingChanged)
  Q_PROPERTY(int lastRecoveryImportedChannelCount READ
                 lastRecoveryImportedChannelCount NOTIFY
                     lastRecoveryImportedChannelCountChanged)
  Q_PROPERTY(QString defaultPeerEndpoint READ defaultPeerEndpoint NOTIFY
                 defaultPeerEndpointChanged)
  Q_PROPERTY(QStringList backupPeerEndpoints READ backupPeerEndpoints NOTIFY
                 backupPeerEndpointsChanged)
  Q_PROPERTY(QVariantMap backupPeerStatuses READ backupPeerStatuses NOTIFY
                 backupPeerStatusesChanged)
  Q_PROPERTY(QVariantMap backupOperation READ backupOperation NOTIFY backupOperationChanged)
  Q_PROPERTY( QVariantMap publishQueue READ publishQueue NOTIFY publishQueueChanged)
  Q_PROPERTY(QVariantMap workspaceStorageHealth READ workspaceStorageHealth
                 NOTIFY workspaceStorageHealthChanged)
  Q_PROPERTY(bool autoBackupEnabled READ autoBackupEnabled WRITE
                 setAutoBackupEnabled NOTIFY autoBackupEnabledChanged)
  Q_PROPERTY( QString themeId READ themeId WRITE setThemeId NOTIFY themeIdChanged)
  Q_PROPERTY(QString themeMode READ themeMode WRITE setThemeMode NOTIFY themeModeChanged)
  Q_PROPERTY(QString darkThemeId READ darkThemeId WRITE setDarkThemeId NOTIFY
                 darkThemeIdChanged)
  Q_PROPERTY(QString lightThemeId READ lightThemeId WRITE setLightThemeId
                 NOTIFY lightThemeIdChanged)
  Q_PROPERTY(QString smokeUiState READ smokeUiState CONSTANT)
  Q_PROPERTY(QString instanceLabel READ instanceLabel CONSTANT)
  Q_PROPERTY(bool inspectorPinned READ inspectorPinned WRITE setInspectorPinned
                 NOTIFY inspectorPinnedChanged)
  Q_PROPERTY(bool reducedMotionEnabled READ reducedMotionEnabled NOTIFY
                 reducedMotionEnabledChanged)
  Q_PROPERTY(int textSizePercent READ textSizePercent NOTIFY textSizePercentChanged)
  Q_PROPERTY(bool notificationsEnabled READ notificationsEnabled NOTIFY
                 notificationSettingsChanged)
  Q_PROPERTY(bool notificationSoundEnabled READ notificationSoundEnabled NOTIFY
                 notificationSettingsChanged)
  Q_PROPERTY(bool notificationPreviewEnabled READ notificationPreviewEnabled NOTIFY
                 notificationSettingsChanged)
  Q_PROPERTY(QString notificationAuthorization READ notificationAuthorization NOTIFY
                 notificationSettingsChanged)
  Q_PROPERTY(QString openAtLoginStatus READ openAtLoginStatus NOTIFY openAtLoginStatusChanged)
  Q_PROPERTY(bool externalLinkConfirmationEnabled READ externalLinkConfirmationEnabled NOTIFY
                 externalLinkSettingsChanged)
  Q_PROPERTY(QVariantMap mutedChannels READ mutedChannels NOTIFY mutedChannelsChanged)
  Q_PROPERTY(QVariantMap composerDrafts READ composerDrafts NOTIFY composerDraftsChanged)
  Q_PROPERTY(bool composerDraftStoreChecked READ composerDraftStoreChecked
                 NOTIFY composerDraftsChanged)
  Q_PROPERTY(bool composerDraftStoreAvailable READ composerDraftStoreAvailable
                 NOTIFY composerDraftsChanged)
  Q_PROPERTY(QVariantMap keyKitReminders READ keyKitReminders WRITE
                 setKeyKitReminders NOTIFY keyKitRemindersChanged)
  Q_PROPERTY(QVariantMap pendingJoinRequests READ pendingJoinRequests WRITE
                 setPendingJoinRequests NOTIFY pendingJoinRequestsChanged)
  Q_PROPERTY(QVariantMap pendingFirstHistory READ pendingFirstHistory NOTIFY
                 pendingFirstHistoryChanged)
  Q_PROPERTY(QVariantMap privateRoomHistoryRecovery READ privateRoomHistoryRecovery NOTIFY
                 privateRoomHistoryRecoveryChanged)
  Q_PROPERTY(QVariantMap roomActivityPreferences READ roomActivityPreferences NOTIFY
                 roomActivityPreferencesChanged)
  Q_PROPERTY(QStringList hiddenWorkspaceIds READ hiddenWorkspaceIds NOTIFY
                 hiddenWorkspaceIdsChanged)
  Q_PROPERTY(QVariantMap recentMessageSharing READ recentMessageSharing NOTIFY
                 recentMessageSharingChanged)
  Q_PROPERTY(bool automaticSyncEnabled READ automaticSyncEnabled NOTIFY
                 automaticSyncEnabledChanged)
  Q_PROPERTY(bool incomingPeerConnectionsAllowed READ incomingPeerConnectionsAllowed NOTIFY
                 incomingPeerConnectionsAllowedChanged)
  Q_PROPERTY(QVariantMap windowGeometry READ windowGeometry WRITE
                 setWindowGeometry NOTIFY windowGeometryChanged)
  Q_PROPERTY(QString lastCreatedChannelId READ lastCreatedChannelId NOTIFY
                 lastCreatedChannelChanged)
  Q_PROPERTY(bool hasRuntimeWorkspace READ hasRuntimeWorkspace NOTIFY runtimeWorkspaceChanged)
  Q_PROPERTY(bool rawEventStoreMode READ rawEventStoreMode CONSTANT)
  Q_PROPERTY(QString deviceId READ deviceId NOTIFY deviceIdChanged)
  Q_PROPERTY(QVariantList messageSearchHits READ messageSearchHits NOTIFY
                 messageSearchChanged)
  Q_PROPERTY(QString messageSearchQuery READ messageSearchQuery NOTIFY messageSearchChanged)
  Q_PROPERTY(int messageSearchHitCount READ messageSearchHitCount NOTIFY messageSearchChanged)
  Q_PROPERTY(bool messageSearchHasMoreHits READ messageSearchHasMoreHits NOTIFY
                 messageSearchChanged)
  Q_PROPERTY(QVariantList channelSearchResults READ channelSearchResults NOTIFY
                 channelSearchChanged)
  Q_PROPERTY(QString channelSearchQuery READ channelSearchQuery NOTIFY channelSearchChanged)
  Q_PROPERTY(QString hostedPeerEndpoint READ hostedPeerEndpoint NOTIFY hostedPeerChanged)
  Q_PROPERTY(bool hostedPeerLoopbackOnly READ hostedPeerLoopbackOnly NOTIFY hostedPeerChanged)
  Q_PROPERTY(QString shareableHostedPeerEndpoint READ shareableHostedPeerEndpoint
                 NOTIFY hostedPeerChanged)
  Q_PROPERTY(bool peerHosting READ peerHosting NOTIFY hostedPeerChanged)
  Q_PROPERTY(bool peerHostingInFlight READ peerHostingInFlight NOTIFY
                 peerHostingInFlightChanged)
  Q_PROPERTY(bool syncInFlight READ syncInFlight NOTIFY syncInFlightChanged)
  Q_PROPERTY(bool timelineLoadInFlight READ timelineLoadInFlight NOTIFY
                 timelineLoadInFlightChanged)
  Q_PROPERTY(bool workspaceOperationInFlight READ workspaceOperationInFlight
                 NOTIFY workspaceOperationInFlightChanged)
  Q_PROPERTY(bool workspaceExportAvailable READ workspaceExportAvailable NOTIFY
                 workspaceExportAvailableChanged)
  Q_PROPERTY(QVariantMap workspaceExportJob READ workspaceExportJob NOTIFY
                 workspaceExportJobChanged)
  Q_PROPERTY(bool runtimeUnlockRequired READ runtimeUnlockRequired NOTIFY
                 runtimeUnlockChanged)
  Q_PROPERTY( bool runtimeUnlocked READ runtimeUnlocked NOTIFY runtimeUnlockChanged)
  Q_PROPERTY(bool runtimeLocked READ runtimeLocked NOTIFY runtimeUnlockChanged)
  Q_PROPERTY(bool runtimeUnlockClearable READ runtimeUnlockClearable NOTIFY
                 runtimeUnlockChanged)
  Q_PROPERTY(QString pendingSecurityTransferStatus READ pendingSecurityTransferStatus
             NOTIFY keyTransferJsonChanged)
  Q_PROPERTY(QString keyTransferJson READ keyTransferJson NOTIFY keyTransferJsonChanged)
  Q_PROPERTY(bool keyTransferFromJoinResponseInbox READ
                 keyTransferFromJoinResponseInbox NOTIFY keyTransferJsonChanged)
  Q_PROPERTY(bool keyTransferInFlight READ keyTransferInFlight NOTIFY
                 keyTransferInFlightChanged)
  Q_PROPERTY(bool searchReindexInFlight READ searchReindexInFlight NOTIFY
                 searchReindexInFlightChanged)
  Q_PROPERTY(bool joinRequestSubmitInFlight READ joinRequestSubmitInFlight
                 NOTIFY joinRequestSubmitInFlightChanged)
  Q_PROPERTY(bool joinRequestInboxInFlight READ joinRequestInboxInFlight
                 NOTIFY joinRequestInboxInFlightChanged)
  Q_PROPERTY(bool accessEnvelopePullInFlight READ accessEnvelopePullInFlight
                 NOTIFY accessEnvelopePullInFlightChanged)

  Q_PROPERTY(QObject *timelineModel READ timelineModel CONSTANT)
  Q_PROPERTY(QVariantMap storageFormatStatus READ storageFormatStatus NOTIFY
                 storageFormatStatusChanged)
  Q_PROPERTY(bool encryptedBackupSourceAvailable READ encryptedBackupSourceAvailable
                 NOTIFY deviceIdChanged)
  Q_PROPERTY(bool encryptedBackupInFlight READ encryptedBackupInFlight NOTIFY
                 encryptedBackupInFlightChanged)
  Q_PROPERTY(QString currentRuntimeProfileDir READ currentRuntimeProfileDir CONSTANT)
  Q_PROPERTY(QString previousRuntimeProfileDir READ previousRuntimeProfileDir CONSTANT)
  Q_PROPERTY(QString defaultRuntimeProfileDir READ defaultRuntimeProfileDir CONSTANT)
  Q_PROPERTY(QString latestRestoredRuntimeProfileDir READ latestRestoredRuntimeProfileDir
             NOTIFY latestRestoredRuntimeProfileDirChanged)

public:
  explicit ChaftController(QVariantMap fallbackSnapshot,
                           QObject *parent = nullptr);
  ~ChaftController() override;
  void shutdown();
  QVariantMap workspaceSnapshot() const;
  QVariantList workspaceSummaries() const;
  QString selectedWorkspaceId() const;
  QString syncStatus() const;
  QString peerUpdateState() const;
  QString peerUpdateDetail() const;
  qint64 peerUpdateFinishedAtMs() const;
  QVariantMap lastPeerContact() const;
  bool hostedStoreRefreshPending() const;
  int lastRecoveryImportedChannelCount() const;
  QString defaultPeerEndpoint() const;
  QStringList backupPeerEndpoints() const;
  QVariantMap backupPeerStatuses() const;
  QVariantMap backupOperation() const { return m_backupOperation; }
  QVariantMap publishQueue() const;
  QVariantMap workspaceStorageHealth() const;
  bool autoBackupEnabled() const;
  bool inspectorPinned() const;
  bool reducedMotionEnabled() const;
  int textSizePercent() const { return m_textSizePercent; }
  bool notificationsEnabled() const;
  bool notificationSoundEnabled() const;
  bool notificationPreviewEnabled() const;
  QString notificationAuthorization() const;
  bool externalLinkConfirmationEnabled() const;
  QVariantMap mutedChannels() const;
  QVariantMap composerDrafts() const;
  bool composerDraftStoreChecked() const { return m_composerDraftStoreChecked; }
  bool composerDraftStoreAvailable() const { return m_composerDraftsLoaded; }
  QVariantMap keyKitReminders() const;
  QVariantMap pendingJoinRequests() const;
  QVariantMap pendingFirstHistory() const { return m_pendingFirstHistory; }
  QVariantMap privateRoomHistoryRecovery() const { return m_privateRoomHistoryRecovery; }
  QVariantMap roomActivityPreferences() const { return m_roomActivityPreferences; }
  QStringList hiddenWorkspaceIds() const { return m_hiddenWorkspaceIds; }
  QVariantMap recentMessageSharing() const { return m_recentMessageSharing; }
  bool automaticSyncEnabled() const { return m_automaticSyncEnabled; }
  bool incomingPeerConnectionsAllowed() const { return m_incomingPeerConnectionsAllowed; }
  QVariantMap windowGeometry() const;
  QString lastCreatedChannelId() const;
  QString themeId() const;
  QString themeMode() const;
  QString darkThemeId() const;
  QString lightThemeId() const;
  QString smokeUiState() const;
  QString instanceLabel() const;
  QString deviceId() const;
  QVariantList messageSearchHits() const;
  QString messageSearchQuery() const;
  int messageSearchHitCount() const;
  bool messageSearchHasMoreHits() const;
  QVariantList channelSearchResults() const;
  QString channelSearchQuery() const;
  QString hostedPeerEndpoint() const;
  bool hostedPeerLoopbackOnly() const;
  QString shareableHostedPeerEndpoint() const;
  bool peerHosting() const;
  bool peerHostingInFlight() const;
  bool syncInFlight() const;
  bool timelineLoadInFlight() const;
  bool workspaceOperationInFlight() const;
  bool workspaceExportAvailable() const;
  QVariantMap workspaceExportJob() const { return m_workspaceExportJob; }
  bool runtimeUnlockRequired() const;
  bool runtimeUnlocked() const;
  bool runtimeLocked() const;
  bool runtimeUnlockClearable() const;
  QString keyTransferJson() const;
  bool keyTransferFromJoinResponseInbox() const;
  bool keyTransferInFlight() const;
  bool searchReindexInFlight() const;
  bool joinRequestSubmitInFlight() const;
  bool joinRequestInboxInFlight() const;
  bool accessEnvelopePullInFlight() const;
  bool hasRuntimeWorkspace() const;
  bool rawEventStoreMode() const;
  Q_INVOKABLE bool searchQueryHasTerms(const QString &query) const;
  Q_INVOKABLE bool searchQueryWithinLimit(const QString &query) const;
  Q_INVOKABLE bool copyText(const QString &text,
                            const QString &label = QString());
  Q_INVOKABLE bool showDesktopNotification(const QString &title, const QString &message,
                                           bool playSound, const QString &workspaceId,
                                           const QString &channelId, const QString &messageId,
                                           const QString &eventId);
  Q_INVOKABLE void requestDesktopNotificationAuthorization();
  Q_INVOKABLE bool openDesktopNotificationSettings() const;
  Q_INVOKABLE void setDesktopUnreadBadge(int unread) const;
  Q_INVOKABLE QVariantMap externalMessageLinkDetails(const QString &link) const;
  Q_INVOKABLE bool openExternalMessageLink(const QString &link) const;
  Q_INVOKABLE QString readCredentialFile(const QString &filePath);
  Q_INVOKABLE bool saveKeyTransferJson(const QString &outputPath);
  Q_INVOKABLE bool saveTextFile(const QString &outputPath, const QString &text,
                                const QString &label = QString());
  Q_INVOKABLE bool exportWorkspaceArchive(const QString &outputPath,
                                          bool includeDirectMessages = true,
                                          bool includeAttachments = true);
  Q_INVOKABLE bool openContainingFolder(const QString &filePath);
  Q_INVOKABLE bool revealSavedAttachment(const QString &filePath);
  Q_INVOKABLE bool previewAttachment(const QString &messageId,
                                     const QString &attachmentSelector,
                                     int requestId);
  QString currentRuntimeProfileDir() const;
  QString previousRuntimeProfileDir() const;
  QString defaultRuntimeProfileDir() const;
  QString latestRestoredRuntimeProfileDir() const;
  Q_INVOKABLE bool restartWithRestoredRuntimeProfile(const QString &targetDir);
  Q_INVOKABLE bool switchRuntimeDirAndRestart(const QString &targetDir);
  Q_INVOKABLE bool restartWithPreviousRuntimeProfile();
  Q_INVOKABLE bool restartWithDefaultRuntimeProfile();
  Q_INVOKABLE bool updateWorkspaceInvitePeerEndpoint(
      const QString &peerEndpoint);
  QString pendingSecurityTransferStatus() const;
  Q_INVOKABLE void clearKeyTransferJson();
  Q_INVOKABLE bool hasWorkspaceInviteArtifact(const QString &inviteId) const;
  Q_INVOKABLE bool finishWorkspaceInviteHandoff(const QString &inviteId);
  Q_INVOKABLE QVariantMap
  workspaceInviteArtifactSummary(const QString &inviteId) const;
  Q_INVOKABLE bool stageWorkspaceInviteArtifact(const QString &inviteId);
  Q_INVOKABLE bool acknowledgeCurrentJoinResponseInboxEntry();
  Q_INVOKABLE bool stageWorkspaceJoinRequest(const QString &displayName,
                                             const QString &note,
                                             const QString &workspaceId,
                                             const QString &workspaceName,
                                             const QString &deliveryDeviceId,
                                             const QString &deliveryDisplayName,
                                             const QString &deliveryPeerEndpoint,
                                             const QString &sourceType,
                                             const QString &sourceInviteId,
                                             const QString &sourceDisplayName,
                                             const QString &sourceApprovalPolicy);
  Q_INVOKABLE QStringList accessHandoffPeerEndpoints(const QVariantMap &artifact,
                                                    const QString &legacyEndpoint) const;
  Q_INVOKABLE bool submitWorkspaceJoinRequestDirect(
      const QString &peerEndpoint, const QString &workspaceId,
      const QString &requestJson);
  Q_INVOKABLE bool queueWorkspaceJoinRequestOutbox(
      const QString &peerEndpoint, const QString &workspaceId,
      const QString &requestJson, bool quiet = false);
  Q_INVOKABLE bool pullAccessResponsesFromPeer(const QString &peerEndpoint,
                                               const QString &workspaceId,
                                               const QString &requestId,
                                               bool userInitiated = true);
  Q_INVOKABLE bool stageWorkspaceAccessCard();
  Q_INVOKABLE bool runWorkspaceOwnership(const QString &workspaceId,
                                         const QString &requestId,
                                         const QVariantMap &command);
  Q_INVOKABLE bool stageWorkspaceInvitePackage(const QString &deviceId,
                                               const QString &role,
                                               const QString &peerEndpoint,
                                               const QString &inviteeDisplayName,
                                               const QString &expiresAt,
                                               const QString &approvalPolicy);
  Q_INVOKABLE bool prepareWorkspaceInvitePackage(const QString &deviceId,
                                                 const QString &role,
                                                 const QString &peerEndpoint,
                                                 const QString &inviteeDisplayName,
                                                 const QString &expiresAt,
                                                 const QString &approvalPolicy,
                                                 const QString &requestId,
                                                 const QString &responseDeliveryPeerEndpoint =
                                                     QString());
  Q_INVOKABLE bool prepareClaimableWorkspaceInvite(
      const QString &inviteLabel, const QString &role,
      const QString &peerEndpoint, const QString &expiresAt);
  Q_INVOKABLE bool prepareClaimableWorkspaceInviteWithMaxClaims(
      const QString &inviteLabel, const QString &role,
      const QString &peerEndpoint, const QString &expiresAt, int maxClaims,
      bool peerShareable = false);
  Q_INVOKABLE bool prepareWorkspaceInviteClaim(
      const QString &artifactJson, const QString &displayName,
      const QString &note, const QString &avatarId = {});
  Q_INVOKABLE bool acceptWorkspaceInviteClaim(const QString &claimJson);
  Q_INVOKABLE bool importWorkspaceInviteResponse(const QString &responseJson);
  Q_INVOKABLE bool prepareApprovalInvitePackage(const QString &deviceId,
                                                const QString &role,
                                                const QString &peerEndpoint,
                                                const QString &inviteeDisplayName,
                                                const QString &expiresAt);
  Q_PROPERTY(QString runtimeUnlockError READ runtimeUnlockError NOTIFY runtimeUnlockChanged)
  Q_PROPERTY(bool runtimeUnlockInFlight READ runtimeUnlockInFlight NOTIFY runtimeUnlockChanged)
  QString runtimeUnlockError() const { return m_runtimeUnlockError; }
  bool runtimeUnlockInFlight() const { return m_runtimeUnlockInFlight; }
  Q_INVOKABLE bool unlockRuntime(const QString &passphrase);
  Q_INVOKABLE void requestRuntimeUnlock();
  Q_INVOKABLE void clearRuntimeUnlock();
  Q_INVOKABLE bool saveDefaultPeerEndpoint(const QString &peerEndpoint);
  void setAutoBackupEnabled(bool autoBackupEnabled);
  void setThemeId(const QString &themeId);
  void setInspectorPinned(bool inspectorPinned);
  Q_INVOKABLE bool setReducedMotionEnabled(bool reducedMotionEnabled);
  Q_INVOKABLE bool setTextSizePercent(int textSizePercent);
  Q_INVOKABLE bool setRoomActivityPreference(const QString &channelId, const QString &preference,
                                             bool enabled);
  Q_INVOKABLE bool setNotificationsEnabled(bool notificationsEnabled);
  Q_INVOKABLE bool setNotificationSoundEnabled(bool notificationSoundEnabled);
  Q_INVOKABLE bool setNotificationPreviewEnabled(bool notificationPreviewEnabled);
  Q_INVOKABLE bool openStartupSettings();
  QString openAtLoginStatus() const { return m_openAtLoginStatus; }
  Q_INVOKABLE void refreshOpenAtLoginStatus();
  Q_INVOKABLE bool setOpenAtLoginEnabled(bool enabled);
  Q_INVOKABLE bool setExternalLinkConfirmationEnabled(bool externalLinkConfirmationEnabled);
  Q_INVOKABLE bool setChannelMuted(const QString &workspaceId,
                                   const QString &channelId, bool muted);
  Q_INVOKABLE bool saveComposerDrafts(const QVariantMap &composerDrafts);
  Q_INVOKABLE bool queueComposerDraftSave(const QVariantMap &composerDrafts,
                                          int revision);
  void setKeyKitReminders(const QVariantMap &keyKitReminders);
  Q_INVOKABLE bool
  storeKeyKitReminders(const QVariantMap &keyKitReminders);
  void setPendingJoinRequests(const QVariantMap &pendingJoinRequests);
  Q_INVOKABLE bool
  storePendingJoinRequests(const QVariantMap &pendingJoinRequests);
  Q_INVOKABLE bool rememberFirstHistory(const QString &workspaceId,
                                        const QString &source,
                                        int privateRoomCount,
                                        const QVariantList &bootstrapRoutes = {},
                                        const QString &primaryEndpoint = {});
  Q_INVOKABLE bool dismissFirstHistory(const QString &workspaceId);
  Q_INVOKABLE bool setAutomaticSyncEnabled(bool enabled);
  Q_INVOKABLE bool setIncomingPeerConnectionsAllowed(bool allowed);
  bool rememberWorkspaceInviteArtifact(const QString &artifactText);
  void pruneWorkspaceInviteArtifacts(const QVariantMap &snapshot);
  bool applyPendingJoinRequestResponse(const QString &requestId,
                                       const QString &workspaceId,
                                       const QString &status,
                                       const QString &message,
                                       const QString &resolvedAt);
  void setWindowGeometry(const QVariantMap &windowGeometry);
  void setThemeMode(const QString &themeMode);
  void setDarkThemeId(const QString &darkThemeId);
  void setLightThemeId(const QString &lightThemeId);
  Q_INVOKABLE bool addBackupPeerEndpoint(const QString &peerEndpoint);
  Q_INVOKABLE bool removeBackupPeerEndpoint(const QString &peerEndpoint);
  Q_INVOKABLE bool selectWorkspace(const QString &workspaceId);
  Q_INVOKABLE bool deleteWorkspace(const QString &workspaceId, const QStringList &closureRoutes = {});
  Q_INVOKABLE bool workspaceDeletionAvailable() const;
  Q_INVOKABLE bool retryWorkspaceClosureDelivery(const QString &workspaceId,
                                                 const QStringList &closureRoutes);
  Q_INVOKABLE bool setWorkspaceHidden(const QString &workspaceId, bool hidden);
  Q_INVOKABLE bool createWorkspace(const QString &name,
                                   const QString &defaultChannelName,
                                   const QString &accessPolicy);
  Q_INVOKABLE bool createChannel(const QString &name, bool isPrivate,
                                 const QStringList &initialMembers = {});
  Q_INVOKABLE bool updateChannelDetails(const QString &channelId,
                                        const QString &name,
                                        const QString &topic);
  Q_INVOKABLE bool updateChannelArchive(const QString &channelId,
                                        bool archived);
  Q_INVOKABLE bool createDirectMessage(const QString &deviceId,
                                       const QString &displayName);
  Q_INVOKABLE bool loadMoreChannels();
  Q_INVOKABLE bool loadChannelPageContaining(const QString &channelId);
  Q_INVOKABLE bool updateDeviceProfile(const QString &displayName);
  Q_INVOKABLE bool updateDeviceProfileWithAvatar(const QString &displayName,
                                                 const QString &avatarId);
  Q_INVOKABLE QString
  deviceDisplayNameValidationError(const QString &displayName) const;
  Q_INVOKABLE QString avatarIdValidationError(const QString &avatarId) const;
  Q_INVOKABLE bool sendMessage(const QString &channelId, const QString &text);
  Q_INVOKABLE bool sendMessageReply(const QString &channelId,
                                    const QString &replyToMessageId,
                                    const QString &text);
  Q_INVOKABLE QVariantMap inspectAttachmentDraftFile(const QUrl &url) const;
  Q_INVOKABLE bool sendAttachments(const QString &workspaceId,
                                   const QString &channelId,
                                   const QString &replyToMessageId,
                                   const QString &text,
                                   const QStringList &filePaths);
  Q_INVOKABLE bool publishDeviceKeyPackage(const QString &protocol,
                                           const QString &filePath);
  Q_INVOKABLE bool publishPeerEndpoint(const QString &endpointId,
                                       const QString &endpoint,
                                       const QString &transport,
                                       bool isBackupPeer);
  Q_INVOKABLE bool publishOpenMlsDeviceKeyPackage();
  Q_INVOKABLE bool createOpenMlsWorkspaceGroup();
  Q_INVOKABLE bool addOpenMlsWorkspaceGroupMember(const QString &keyPackageId);
  Q_INVOKABLE bool
  joinOpenMlsWorkspaceGroup(const QString &sourceEventId = QString());
  Q_INVOKABLE bool updateOpenMlsWorkspaceGroup();
  Q_INVOKABLE bool updateWorkspaceOpenMlsGroups();
  Q_INVOKABLE bool
  applyOpenMlsWorkspaceGroupCommits(const QString &sourceEventId = QString());
  Q_INVOKABLE bool createOpenMlsChannelGroup(const QString &channelId);
  Q_INVOKABLE bool addOpenMlsChannelGroupMember(const QString &channelId,
                                                const QString &keyPackageId);
  Q_INVOKABLE bool
  joinOpenMlsChannelGroup(const QString &channelId,
                          const QString &sourceEventId = QString());
  Q_INVOKABLE bool updateOpenMlsChannelGroup(const QString &channelId);
  Q_INVOKABLE bool
  applyOpenMlsChannelGroupCommits(const QString &channelId,
                                  const QString &sourceEventId = QString());
  Q_INVOKABLE bool saveAttachment(const QString &messageId,
                                  const QString &attachmentSelector,
                                  const QString &outputPath);
  Q_INVOKABLE bool pruneBlobs();
  Q_INVOKABLE bool editMessage(const QString &messageId, const QString &text);
  Q_INVOKABLE bool deleteMessage(const QString &workspaceId, const QString &messageId);
  Q_INVOKABLE bool addReaction(const QString &messageId,
                               const QString &reaction);
  Q_INVOKABLE bool removeReaction(const QString &messageId,
                                  const QString &reaction);
  Q_INVOKABLE bool loadMessageReactions(const QString &workspaceId,
                                        const QString &channelId,
                                        const QString &messageId, int offset,
                                        int requestId);
  Q_INVOKABLE bool markChannelRead(const QString &channelId);
  Q_INVOKABLE bool inviteMember(const QString &deviceId, const QString &role);
  Q_INVOKABLE bool recordWorkspaceJoinRequest(const QString &requestId,
                                              const QString &deviceId,
                                              const QString &displayName,
                                              const QString &note,
                                              const QString &sourceType,
                                              const QString &sourceInviteId,
                                              const QString &sourceDisplayName,
                                              const QString &sourceApprovalPolicy,
                                              const QString &responsePeerEndpoint = QString());
  Q_INVOKABLE bool resolveWorkspaceJoinRequest(
      const QString &requestId, const QString &resolution,
      const QString &responseDeliveryPeerEndpoint = QString());
  Q_INVOKABLE bool refreshJoinRequestInbox();
  Q_INVOKABLE bool resolveWorkspaceInvite(const QString &inviteId,
                                          const QString &resolution);
  Q_INVOKABLE bool updateMemberRole(const QString &deviceId,
                                    const QString &role);
  Q_INVOKABLE bool updateWorkspaceAccessPolicy(const QString &accessPolicy);
  Q_INVOKABLE bool removeMember(const QString &deviceId);
  Q_INVOKABLE bool loadMoreMembers();
  Q_INVOKABLE bool addChannelMember(const QString &channelId,
                                    const QString &deviceId);
  Q_INVOKABLE bool removeChannelMember(const QString &channelId,
                                       const QString &deviceId);
  Q_INVOKABLE bool exportWorkspaceKey();
  Q_INVOKABLE bool exportTrustSnapshot();
  Q_INVOKABLE bool rotateWorkspaceManualKeys();
  Q_INVOKABLE bool detectCompromise();
  Q_INVOKABLE bool importWorkspaceKey(const QString &keyJson);
  Q_INVOKABLE bool exportChannelKey(const QString &channelId);
  Q_INVOKABLE bool rotateChannelKey(const QString &channelId);
  Q_INVOKABLE bool importChannelKey(const QString &keyJson);
  Q_INVOKABLE bool exportRecoveryBundle(const QString &passphrase);
  Q_INVOKABLE bool importRecoveryBundle(const QString &bundleJson,
                                        const QString &passphrase);
  Q_INVOKABLE bool reindexWorkspaceSearch();
  Q_INVOKABLE bool searchWorkspaceMessages(const QString &query);
  Q_INVOKABLE bool searchWorkspaceChannels(const QString &query);
  Q_INVOKABLE bool searchWorkspaceMembers(const QString &query, const QString &requestToken);
  void startBackgroundReachability();
  void scheduleBackgroundReachabilityRetry(const QString &error);
  Q_INVOKABLE bool startLocalPeer(const QString &listenEndpoint);
  Q_INVOKABLE bool startLocalIrohPeer();
  Q_INVOKABLE bool stopLocalPeer();
  Q_INVOKABLE bool refreshHostedPeerEndpointHint();
  Q_INVOKABLE bool publishWorkspace(const QString &peerEndpoint);
  Q_INVOKABLE bool backupWorkspace(const QString &peerEndpoint);
  Q_INVOKABLE bool backupWorkspaceIfIdle(const QString &peerEndpoint);
  Q_INVOKABLE bool backupConfiguredPeersIfIdle();
  Q_INVOKABLE bool publishEventWithTrustSnapshot(const QString &eventId,
                                                 const QString &peerEndpoint);
  Q_INVOKABLE bool peerAddressAvailableForSync(const QString &peerEndpoint,
                                             bool discovered) const;
  Q_INVOKABLE bool pullWorkspace(const QString &peerEndpoint);
  Q_INVOKABLE bool pullPrivateRoomHistory(const QString &workspaceId, const QString &channelId,
                                          const QString &peerEndpoint);
  Q_INVOKABLE bool savePrivateRoomHistoryRecovery(const QString &workspaceId,
                                                  const QString &channelId,
                                                  const QString &phase);
  Q_INVOKABLE bool syncWorkspace(const QString &peerEndpoint);
  Q_INVOKABLE bool syncWorkspaceIfIdle(const QString &peerEndpoint);
  Q_INVOKABLE bool reconcileRuntimeSnapshotIfIdle();
  Q_INVOKABLE bool repairWorkspaceStorageMetadata();
  Q_INVOKABLE bool loadOlderTimeline();
  Q_INVOKABLE bool loadChannelTimelineLatest(const QString &channelId);
  Q_INVOKABLE bool loadOlderChannelTimeline(const QString &channelId);
  Q_INVOKABLE bool loadNewerChannelTimeline(const QString &channelId);
  Q_INVOKABLE bool loadThreadReplyPage(const QString &channelId,
                                       const QString &parentMessageId,
                                       const QString &beforeMessageId,
                                       int requestId);
  Q_INVOKABLE bool loadRoomFiles(const QString &channelId, const QString &query,
                                 const QVariantMap &cursor, int requestId);
  Q_INVOKABLE bool loadTimelineMessageContext(const QString &channelId,
                                              const QString &messageId,
                                              int requestId);
  Q_INVOKABLE bool applyTimelineMessageContext(int requestId);
  Q_INVOKABLE bool retryBlobTransfers(const QString &peerEndpoint);
  QObject *timelineModel();
  QVariantMap storageFormatStatus() const { return m_storageFormatStatus; }
  bool encryptedBackupSourceAvailable() const;
  bool encryptedBackupInFlight() const { return m_encryptedBackupInFlight; }
  Q_INVOKABLE bool refreshStorageFormatStatus();
  Q_INVOKABLE bool prepareForUpgradeShutdown();
  Q_INVOKABLE bool exportEncryptedBackup(const QString &destinationPath,
                                         const QString &passphrase,
                                         bool includeBlobs = true);
  Q_INVOKABLE bool restoreEncryptedBackup(const QString &backupPath,
                                          const QString &targetDataDir,
                                          const QString &passphrase);
  QString verifyUpdateFeedV2Json(const QString &requestJson) const;
  void setUpdateSyncBlocked(bool blocked);
  bool updateSyncBlocked() const { return m_updateSyncBlocked; }

signals:
  void workspaceClosureDeliveryStarted(const QString &workspaceId);
  void workspaceClosureDeliveryFinished(const QString &workspaceId, int attempted, int contacted);
  void workspaceAccessCheckFinished(const QString &workspaceId, bool success,
                                    int signalCount, const QString &status);
  void workspaceSnapshotChanged();
  void workspaceSummariesChanged();
  void selectedWorkspaceChanged();
  void syncStatusChanged();
  void peerUpdateStateChanged();
  void workspaceSyncRouteFinished(const QString &workspaceId,
                                  const QString &peerEndpoint, bool reachedPeer);
  void relayHostingFinished(bool success, const QString &detail);
  void lastPeerContactChanged();
  void hostedStoreRefreshPendingChanged();
  void localWorkspaceMutationCommitted();
  void lastRecoveryImportedChannelCountChanged();
  void defaultPeerEndpointChanged();
  void backupPeerEndpointsChanged();
  void backupPeerStatusesChanged();
  void backupOperationChanged();
  void publishQueueChanged();
  void workspaceStorageHealthChanged();
  void autoBackupEnabledChanged();
  void themeIdChanged();
  void inspectorPinnedChanged();
  void reducedMotionEnabledChanged();
  void textSizePercentChanged();
  void notificationSettingsChanged();
  void openAtLoginStatusChanged();
  void desktopNotificationActivated(const QString &workspaceId, const QString &channelId,
                                    const QString &messageId);
  void externalLinkSettingsChanged();
  void mutedChannelsChanged();
  void composerDraftsChanged();
  void composerDraftSaveFinished(int revision, bool success);
  void keyKitRemindersChanged();
  void pendingJoinRequestsChanged();
  void pendingFirstHistoryChanged();
  void privateRoomHistoryRecoveryChanged();
  void roomActivityPreferencesChanged();
  void hiddenWorkspaceIdsChanged();
  void privateRoomHistoryCheckFinished(const QString &workspaceId, const QString &channelId,
                                       const QString &outcome, const QStringList &receivedEventIds);
  void recentMessageSharingChanged();
  void automaticSyncEnabledChanged();
  void incomingPeerConnectionsAllowedChanged();
  void workspaceHistoryCheckFinished(const QString &workspaceId, const QString &outcome,
                                     const QStringList &receivedBlobHashes);
  void windowGeometryChanged();
  void lastCreatedChannelChanged();
  void themeModeChanged();
  void darkThemeIdChanged();
  void lightThemeIdChanged();
  void runtimeWorkspaceChanged();
  void deviceIdChanged();
  void messageSearchChanged();
  void channelSearchChanged();
  void workspaceSearchFailed(const QString &workspaceId, const QString &query, bool channelSearch, const QString &error);
  void hostedPeerChanged();
  void peerHostingInFlightChanged();
  void syncInFlightChanged();
  void timelineLoadInFlightChanged();
  void directMessageOpenFinished(const QString &workspaceId, const QString &deviceId, const QString &channelId, const QString &outcome);
  void roomMembershipChangeFinished(const QString &workspaceId, const QString &channelId, const QString &deviceId, bool adding, const QString &outcome);
  void latestRoomHistoryFailed(const QString &workspaceId, const QString &channelId);
  void workspaceOperationInFlightChanged();
  void workspaceDeletionFinished(const QString &workspaceId, bool success, const QString &error);
  void workspaceOwnershipFinished(const QString &workspaceId,
                                  const QString &requestId,
                                  const QVariantMap &result,
                                  const QString &error);
  void workspaceExportAvailableChanged();
  void workspaceExportJobChanged();
  void workspaceExportFinished(bool success, const QString &outputPath,
                               const QString &message);
  void runtimeUnlockChanged();
  void keyTransferJsonChanged();
  void keyTransferInFlightChanged();
  void searchReindexInFlightChanged();
  void joinRequestSubmitInFlightChanged();
  void joinRequestInboxInFlightChanged();
  void accessEnvelopePullInFlightChanged();
  void joinRequestDirectSubmitFinished(bool success, const QString &message);
  void joinRequestDirectSubmitCompleted(const QString &requestId, bool success,
                                        const QString &message);
  void joinRequestOutboxDelivered(const QString &workspaceId, const QString &requestId);
  void workspaceCredentialImportFinished(const QString &source,
                                         const QString &workspaceId,
                                         bool success,
                                         const QString &message,
                                         const QVariantList &bootstrapRoutes = {},
                                         const QString &errorCode = {},
                                         const QVariantMap &profileReceipt = {});
  void workspaceCreateFinished(const QString &workspaceId, bool success,
                               bool selected, const QString &message);
  void threadReplyPageFinished(const QString &workspaceId, const QString &channelId,
                               const QString &parentMessageId, int requestId,
                               const QVariantMap &page);
  void timelineMessageContextFinished(int requestId, bool found);
  void workspaceMemberSearchFinished(const QString &workspaceId, const QString &requestToken,
                                     const QVariantMap &page);
  void roomFilesFinished(int requestId, const QVariantMap &page,
                         const QString &error);
  void messageReactionPageFinished(int requestId, const QVariantMap &page);
  void messageReactionChangeFinished(const QString &workspaceId,
                                     const QString &messageId,
                                     const QString &reaction, bool added, bool success);
  void messageSendFinished(const QString &workspaceId,
                           const QString &channelId,
                           const QString &replyToMessageId, bool success,
                           const QString &message);
  void messageEditFinished(const QString &workspaceId,
                           const QString &messageId, bool success,
                           const QString &message);
  void attachmentSendFinished(const QString &workspaceId,
                              const QString &channelId,
                              const QString &replyToMessageId,
                              const QStringList &sentPaths,
                              const QString &message);
  void attachmentSaveFinished(const QString &outputPath, bool success,
                              const QString &message);
  void attachmentPreviewFinished(const QString &workspaceId, int requestId,
                                 const QVariantMap &preview, const QString &error);
  void channelWriteFinished(const QString &operation, const QString &workspaceId,
                            const QString &channelId, bool success,
                            const QString &message);
  void messageDeleteFinished(const QString &workspaceId, const QString &messageId,
                             bool success, const QString &message);
  void deviceProfileUpdateFinished(const QString &workspaceId,
                                   const QString &displayName, bool success,
                                   const QString &message);
  void workspaceInviteClaimFinished(bool success, const QString &message);
  void joinResponseInboxEntryAcknowledged(bool success,
                                          const QString &message);
  void storageFormatStatusChanged();
  void encryptedBackupInFlightChanged();
  void latestRestoredRuntimeProfileDirChanged();
  void encryptedBackupFinished(bool success, const QString &message,
                               const QVariantMap &summary);
  void encryptedBackupRestored(bool success, const QString &message,
                               const QVariantMap &summary);

private:
  static const char *nullableUtf8(const QByteArray &value);
  void setWorkspaceExportJob(QVariantMap job);
  QString runtimeEventStorePath() const;
  QString runtimeStoreFingerprint() const;
  void refreshRuntimeStoreWatcherPaths();
  void setHostedStoreRefreshPending(bool pending);
  void startRuntimeStoreWatcher();
  void stopRuntimeStoreWatcher();
  void scheduleHostedStoreRefresh(int delayMs);
  void handleRuntimeStorePathChanged(bool directFileSignal);
  void acknowledgeRuntimeStoreSnapshot();
  void tryHostedStoreRefresh();
  void finishHostedStoreRefreshAttempt(quint64 operationId, bool success);
  void beginLocalMutation();
  void finishLocalMutation();
  void setPeerUpdateState(const QString &state, const QString &detail,
                          bool finished);
  void resetOpenMlsAccessReconcileBackoff();
  bool shouldAttemptOpenMlsAccessReconcile(const QString &workspaceId);
  qint64 recordOpenMlsAccessReconcileFailure();
  void noteLocalWorkspaceMutationCommitted();
  bool ensureNotificationTrayIcon();
  bool storeRuntimeUnlockPassphrase(const QString &passphrase);
  void clearStoredRuntimeUnlockPassphrase();
  void handleRuntimeUnlockFailure(const QString &error);
  void setRuntimeUnlockError(const QString &error);
  bool persistBooleanPreference(bool &current, bool requested);
  QString m_runtimeUnlockError;
  bool m_runtimeUnlockInFlight = false;
  void clearRuntimeSensitiveViewState();
  void loadPrivateComposerDrafts();
  void startQueuedComposerDraftSave();
  void invalidateComposerDraftSaves();
  void rememberComposerDraftWrite(const QVariantMap &drafts, bool saved);
  void loadFfi();
  bool ensureFfiReady();
  bool validateFfiPathForDispatch(const QString &path, const QString &label,
                                  bool allowEmpty);
  bool validateRuntimeDataDirForDispatch();
  bool validateRuntimePathsForDispatch();
  bool validateRawEventStorePathForDispatch();
  bool ensureRuntimeAccessReady();
  bool selectedWorkspaceIdForDispatch(QString *workspaceId, bool allowEmpty,
                                      const QString &emptyStatus);
  bool ensureRuntimeWorkspace();
  bool workspaceIsDeleted(const QString &workspaceId) const;
  void queueWorkspaceClosureDelivery(const QString &workspaceId, const QStringList &closureRoutes);
  QSet<QString> m_workspaceClosureDeliveriesInFlight;
  bool
  callWorkspaceOpenMlsAction(RuntimeOpenMlsWorkspaceActionResultJsonFn function,
                             const QString &unavailableStatus,
                             const QString &successStatus);
  bool callWorkspaceOpenMlsValueAction(
      RuntimeOpenMlsWorkspaceValueResultJsonFn function, const QString &value,
      bool allowEmptyValue, const QString &missingValueStatus,
      const QString &unavailableStatus, const QString &successStatus);
  bool
  callChannelOpenMlsAction(RuntimeOpenMlsChannelActionResultJsonFn function,
                           const QString &channelId,
                           const QString &unavailableStatus,
                           const QString &successStatus);
  bool callChannelOpenMlsValueAction(
      RuntimeOpenMlsChannelValueResultJsonFn function, const QString &channelId,
      const QString &value, bool allowEmptyValue,
      const QString &missingValueStatus, const QString &unavailableStatus,
      const QString &successStatus);
  void applyRuntimeSnapshot(const QJsonObject &value, bool updateStatus);
  void finishRuntimeWriteSnapshot(
      const QJsonObject &value, const QJsonObject &snapshotValue,
      const QString &error, const QString &snapshotError,
      const QString &workspaceId, quint64 generation,
      const QString &successStatus, const QString &workspaceSwitchStatus);
  QVariantMap
  snapshotWithPreservedResolvedChannels(const QJsonObject &value) const;
  bool runtimeSnapshotMatchesCurrentView(const QJsonObject &value) const;
  QString workspaceNameForId(const QString &workspaceId) const;
  QVariantMap loadingWorkspaceSnapshot(const QString &workspaceId) const;
  void applyWorkspaceLoadingSnapshot(const QString &workspaceId);
  bool mergeTimelineWindow(const QVariantMap &pageSnapshot, bool append = false);
  QVariantMap timelineItemForEvent(const QString &eventId) const;
  bool mergeResolvedChannelsFromSearchHits(const QJsonArray &hits);
  void applyWorkspaceSearchResults(const QString &query,
                                   const QJsonObject &value);
  void refreshActiveSearch();
  void applyWorkspaceChannelSearchResults(const QString &query,
                                          const QJsonObject &value);
  qsizetype mergeResolvedChannelRows(const QJsonArray &pageRows);
  void queueRuntimeSnapshotRefresh(bool updateStatus = false);
  void queueRuntimeSnapshotRefreshIfCurrent(bool shouldRefresh,
                                            const QString &workspaceId);
  void queueWorkspaceSummariesRefresh();
  void queuePublishQueueRefresh();
  void queueWorkspaceStorageHealthRefresh();
  void startRuntimeBackgroundServices();
  bool queueRuntimeHydration(bool unlockAttempt = false);
  bool queueAccessEnvelopePullFromPeer(const QString &peerEndpoint,
                                       const QString &workspaceId,
                                       bool pullRequests, bool pullResponses,
                                       bool userInitiated,
                                       const QStringList &responseRequestIds = {});
  void runAccessEnvelopePullFromPeer(const QString &peerEndpoint,
                                     const QString &workspaceId,
                                     bool pullRequests, bool pullResponses,
                                     bool userInitiated,
                                     const QStringList &responseRequestIds);
  bool queueJoinRequestInboxRefresh(bool userInitiated, bool rotateHostedWorkspaces = false);
  void scheduleJoinRequestInboxPoll();
  bool queueJoinRequestOutboxDrain();
  void scheduleJoinRequestOutboxPoll();
  bool queueJoinResponseInboxRefresh(bool userInitiated);
  void scheduleJoinResponseInboxPoll();
  bool queueJoinResponseOutboxDrain();
  void scheduleJoinResponseOutboxPoll();
  void queueStoreSnapshotHydration();
  bool persistDesktopConfig();
  bool restartWithRuntimeProfile(const QString &targetDir,
                                 const QString &identityFile);
  bool restartWithSavedRuntimeProfile(const QString &targetDir,
                                      const QString &identityFile,
                                      bool requiresEventStore);
  void rememberSavedMessageEvents(const QString &workspaceId,
                                  const QString &channelId,
                                  const QString &authorDeviceId,
                                  const QList<QJsonObject> &savedMessages,
                                  bool isEdit = false);
  void rememberSharedMessageEvents(const QString &workspaceId,
                                   const QJsonObject &published);
  bool storeIncomingPeerConnectionsAllowed(bool allowed);
  bool backupPeerInCooldown(const QString &peerEndpoint,
                            const QDateTime &now) const;
  void recordBackupAttempt(const QString &peerEndpoint);
  void recordBackupResult(const QString &peerEndpoint, bool success,
                          const QString &message, int missingBlobCount = 0,
                          int skippedGapCount = 0, bool suspectPeer = false,
                          const QString &workspaceId = {});
  void recordBackupPeerErrorsFromRetry(const QJsonObject &value);
  void setBackupPeerStatus(const QString &peerEndpoint,
                           const QVariantMap &status);
  bool startBackupWorkspace(const QString &peerEndpoint);
  bool runDirectSync(RuntimeDirectSyncResultJsonFn syncFn,
                     const QString &peerEndpoint, DirectSyncMode mode,
                     const QString &recoveryChannelId = {});
  void runBlobTransferRetry(const QStringList &peerEndpoints);
  void runBlobPrune();
  void runWorkspaceSummariesRefresh(quint64 generation);
  void runWorkspaceChannelPageLoad(std::size_t startIndex, std::size_t limit,
                                   const QString &workspaceId,
                                   quint64 generation);
  void runWorkspaceChannelPageContainingLoad(const QString &channelId,
                                             std::size_t limit,
                                             const QString &workspaceId,
                                             quint64 generation);
  void runWorkspaceMemberPageLoad(std::size_t startIndex, std::size_t limit,
                                  const QString &workspaceId,
                                  quint64 generation);
  bool runRuntimeHydration(quint64 generation, quint64 summariesGeneration,
                           const QString &requestedWorkspaceId, bool unlockAttempt);
  void runPublishQueueRefresh(quint64 generation, const QString &workspaceId);
  void runWorkspaceStorageHealthRefresh(quint64 generation,
                                        const QString &workspaceId);
  void runWorkspaceStorageMetadataRepair();
  void runStoreSnapshotHydration(quint64 generation,
                                 const QString &workspaceId);
  void runStoreTimelinePageLoad(qulonglong timelineStart,
                                qulonglong timelineCount, quint64 generation);
  void runRuntimeSnapshotRefresh(quint64 generation, bool updateStatus);
  void runRuntimeSnapshotReconcile(quint64 runtimeWriteGeneration,
                                   quint64 workspaceSnapshotRevision,
                                   quint64 operationId);
  void runDeviceKeyPackagePublish(const QString &protocol,
                                  const QString &filePath, quint64 generation);
  void runPeerEndpointPublish(const QString &endpointId,
                              const QString &endpoint, const QString &transport,
                              bool isBackupPeer, bool hasExpiresAtMs,
                              qint64 expiresAtMs, const QString &successStatus,
                              quint64 generation,
                              const QString &replicaStorageClass = QString(),
                              const QString &replicaRetentionHint = QString());
  void runWorkspaceCreate(const QString &workspaceName,
                          const QString &channelName,
                          const QString &accessPolicy,
                          const QString &previousWorkspaceId,
                          bool hadRuntimeWorkspace, quint64 generation);
  void applyWorkspaceSummariesResult(const QVariantList &summaries,
                                     const QString &error);
  static QJsonObject resultValueFromWorkerJson(const QByteArray &json,
                                               QString *error);
  static QByteArray takeWorkerFfiString(char *raw, FreeStringFn freeString,
                                        QString *error = nullptr);
  static void stopWorkerPeer(RuntimeStopDirectPeerResultJsonFn stopFn,
                             FreeStringFn freeString, const QString &peerId);
  bool registerPendingStartedPeer(const QString &peerId,
                                  const RuntimeExecutor::AliveToken &alive);
  bool takePendingStartedPeer(const QString &peerId);
  QStringList takeAllPendingStartedPeers();
  void expireHostedPeerEndpointBlocking();
  void stopLocalPeerBlocking();
  void publishHostedPeerEndpoint(const QString &endpointId,
                                 const QString &endpoint,
                                 const QString &transport,
                                 const QString &successStatus);
  void expireHostedPeerEndpoint(const QString &endpointId,
                                const QString &endpoint,
                                const QString &transport);
  void runDirectPeerStart(const QString &listenEndpoint);
  void runIrohPeerStart(bool allowPublicRelays = false,
                        bool allowPublicDiscovery = false,
                        bool requireExplicitPolicy = false);
  void runPeerStop(const QString &peerId, const QString &endpoint,
                   const QString &endpointId, const QString &transport);
  void runWorkspaceJsonExport(RuntimeExportWorkspaceKeyResultJsonFn exportFn,
                              const QString &successStatus);
  void runChannelKeyExport(const QString &channelId,
                           const QString &successStatus);
  void runChannelKeyRotation(const QString &channelId, quint64 generation);
  void runRecoveryBundleExport(const QString &passphrase,
                               const QString &successStatus);
  void runWorkspaceCompromiseRotation(quint64 generation);
  bool runWorkspaceCompromiseDetection();
  void runWorkspaceKeyImport(RuntimeImportWorkspaceKeyResultJsonFn importFn,
                             const QString &keyJson,
                             const QString &previousWorkspaceId,
                             bool hadRuntimeWorkspace, quint64 generation,
                             const QString &successStatus);
  void runChannelKeyImport(const QString &keyJson,
                           const QString &previousWorkspaceId,
                           bool hadRuntimeWorkspace, quint64 generation);
  void runRecoveryBundleImport(const QString &bundleJson,
                               const QString &passphrase,
                               const QString &previousWorkspaceId,
                               bool hadRuntimeWorkspace, quint64 generation);
  void runWorkspaceSearchReindex();
  void
  runWorkspaceOpenMlsAction(RuntimeOpenMlsWorkspaceActionResultJsonFn actionFn,
                            const QString &successStatus, quint64 generation);
  void runWorkspaceOpenMlsValueAction(
      RuntimeOpenMlsWorkspaceValueResultJsonFn actionFn, const QString &value,
      bool allowEmptyValue, const QString &successStatus, quint64 generation);
  void runChannelOpenMlsAction(RuntimeOpenMlsChannelActionResultJsonFn actionFn,
                               const QString &channelId,
                               const QString &successStatus,
                               quint64 generation);
  void runChannelOpenMlsValueAction(
      RuntimeOpenMlsChannelValueResultJsonFn actionFn, const QString &channelId,
      const QString &value, bool allowEmptyValue, const QString &successStatus,
      quint64 generation);
  void runChannelReadMark(const QString &channelId, quint64 readGeneration,
                          quint64 writeGeneration);
  void runDirectEventPublishWithTrustSnapshot(const QString &eventId,
                                              const QString &peerEndpoint);
  bool runChannelCreate(const QString &channelName, bool isPrivate,
                        const QStringList &initialMembers, quint64 generation);
  void runChannelDetailsUpdate(const QString &channelId,
                               const QString &channelName,
                               const QString &channelTopic,
                               quint64 generation);
  void runChannelArchiveUpdate(const QString &channelId, bool archived,
                               quint64 generation);
  void runDirectMessageCreate(const QString &channelName,
                              const QString &memberDeviceId,
                              quint64 generation);
  void runDeviceProfileUpdate(const QString &displayName,
                              const QString &avatarId, quint64 generation,
                              quint64 operationId);
  void runMemberInvite(const QString &deviceId, const QString &role,
                       quint64 generation);
  void runWorkspaceJoinRequestRecord(const QString &requestId,
                                     const QString &deviceId,
                                     const QString &displayName,
                                     const QString &note,
                                     const QString &sourceType,
                                     const QString &sourceInviteId,
                                     const QString &sourceDisplayName,
                                     const QString &sourceApprovalPolicy,
                                     const QString &responsePeerEndpoint,
                                     quint64 generation);
  void runJoinRequestInboxRefresh(const QString &workspaceId,
                                  quint64 generation, bool userInitiated);
  void runWorkspaceJoinRequestDirectSubmit(const QStringList &peerEndpoints,
                                           const QString &workspaceId,
                                           const QString &requestJson,
                                           const QString &requestId);
  void runJoinRequestOutboxDrain();
  QStringList pendingJoinResponseRequestIds(
      const QString &workspaceId = {}, const QString &peerEndpoint = {}) const;
  static QByteArray joinResponseRequestIdsJson(const QStringList &requestIds);
  void runJoinResponseInboxRefresh(bool userInitiated);
  void runJoinResponseOutboxDrain();
  void runWorkspaceJoinRequestResolve(const QString &requestId,
                                      const QString &resolution,
                                      const QString &responseDeliveryPeerEndpoint,
                                      quint64 generation);
  void runWorkspaceInviteResolve(const QString &inviteId, const QString &resolution,
                                 quint64 generation);
  void runMemberRoleUpdate(const QString &deviceId, const QString &role, quint64 generation);
  void runWorkspaceInvitePackage(const QString &deviceId, const QString &role,
                                 const QString &peerEndpoint, const QString &inviteeDisplayName,
                                 const QString &expiresAt, const QString &approvalPolicy,
                                 const QString &requestId, const QString &responseDeliveryPeerEndpoint,
                                 quint64 generation);
  void runClaimableWorkspaceInvite(const QString &inviteLabel, const QString &role,
                                   const QString &peerEndpoint, const QString &expiresAt,
                                   std::uint32_t maxClaims, bool peerShareable, quint64 generation);
  void runWorkspaceInviteClaim(const QString &claimJson, quint64 generation);
  void runWorkspaceApprovalInvitePackage(const QString &deviceId,
                                         const QString &role,
                                         const QString &peerEndpoint,
                                         const QString &inviteeDisplayName,
                                         const QString &expiresAt,
                                         quint64 generation);
  void runWorkspaceAccessPolicyUpdate(const QString &accessPolicy,
                                      quint64 generation);
  void runMemberRemove(const QString &deviceId, quint64 generation);
  void runChannelMemberAdd(const QString &channelId, const QString &deviceId,
                           quint64 generation);
  void runChannelMemberRemove(const QString &channelId, const QString &deviceId,
                              quint64 generation);
  void runMessageSend(const QString &channelId, const QString &replyToMessageId,
                      const QString &text, quint64 generation);
  bool runMessageEdit(const QString &messageId, const QString &text,
                      quint64 generation);
  void runMessageDelete(const QString &workspaceId, const QString &messageId,
                        quint64 generation);
  bool runReactionAdd(const QString &messageId, const QString &reaction,
                      quint64 generation);
  bool runReactionRemove(const QString &messageId, const QString &reaction,
                         quint64 generation);
  void runAttachmentSend(const QString &channelId,
                         const QString &replyToMessageId, const QString &text,
                         const QStringList &filePaths,
                         quint64 generation);
  void runAttachmentSave(const QString &messageId,
                         const QString &attachmentSelector,
                         const QString &outputPath);
  bool runWorkspaceArchiveExport(const QString &outputPath,
                                 const QString &workspaceName,
                                 bool includeDirectMessages,
                                 bool includeAttachments);
  void runTimelinePageLoad(qulonglong timelineStart, qulonglong timelineCount,
                           quint64 generation);
  void runChannelTimelineLatestLoad(const QString &channelId,
                                    std::size_t timelineLimit,
                                    quint64 generation);
  void runChannelTimelinePageLoad(const QString &channelId,
                                  qulonglong timelineStart,
                                  qulonglong timelineCount,
                                  quint64 generation, bool newer = false);
  void runWorkspaceSearch(const QString &query, quint64 generation);
  void runWorkspaceChannelSearch(const QString &query, quint64 generation);
  void setSyncInFlight(bool syncInFlight);
  quint64 beginSyncOperation();
  void finishSyncOperation(quint64 operationId);
  quint64 beginDeviceProfileUpdate();
  void finishDeviceProfileUpdate(quint64 operationId);
  quint64 beginTimelineLoad();
  void finishTimelineLoad(quint64 operationId);
  quint64 beginRuntimeSnapshotReconcile();
  void finishRuntimeSnapshotReconcile(quint64 operationId);
  void setChannelPageInFlight(bool channelPageInFlight);
  void setMemberPageInFlight(bool memberPageInFlight);
  void setPeerHostingInFlight(bool peerHostingInFlight);
  void setKeyTransferInFlight(bool keyTransferInFlight);
  void setSearchReindexInFlight(bool searchReindexInFlight);
  void setJoinRequestSubmitInFlight(bool joinRequestSubmitInFlight);
  void setJoinRequestOutboxInFlight(bool joinRequestOutboxInFlight);
  void setJoinRequestInboxInFlight(bool joinRequestInboxInFlight);
  void setJoinResponseOutboxInFlight(bool joinResponseOutboxInFlight);
  void setJoinResponseInboxInFlight(bool joinResponseInboxInFlight);
  void setAccessEnvelopePullInFlight(bool accessEnvelopePullInFlight);
  bool acknowledgeJoinResponseInboxEntry(const QString &entryId,
                                         bool clearCurrentHandoffSource);
  void setKeyTransferJsonFromJoinResponseInbox(const QString &keyTransferJson,
                                               const QString &entryId);
  void setKeyTransferJson(const QString &keyTransferJson);
  void setRuntimeUnlockRequired(bool runtimeUnlockRequired);
  void setSyncStatus(const QString &syncStatus);
  void syncDefaultPeerEndpointForWorkspace(const QString &workspaceId);
  void setLastRecoveryImportedChannelCount(int count);
  void setPublishQueue(const QVariantMap &publishQueue);
  void setWorkspaceStorageHealth(const QVariantMap &workspaceStorageHealth);
  void setLastCreatedChannelId(const QString &channelId);
  void clearPublishQueue();
  void clearWorkspaceStorageHealth();

  QLibrary m_library;
  RuntimeSnapshotResultJsonFn m_runtimeSnapshotJson = nullptr;
  RuntimeSnapshotLatestResultJsonFn m_runtimeSnapshotLatestJson = nullptr;
  RuntimeSnapshotWindowResultJsonFn m_runtimeSnapshotWindowJson = nullptr;
  RuntimeChannelSnapshotLatestResultJsonFn m_runtimeChannelSnapshotLatestJson =
      nullptr;
  RuntimeChannelSnapshotWindowResultJsonFn m_runtimeChannelSnapshotWindowJson =
      nullptr;
  RuntimeWorkspaceThreadPageResultJsonFn m_runtimeWorkspaceThreadPageJson = nullptr;
  RuntimeWorkspaceMessageContextResultJsonFn m_runtimeWorkspaceMessageContextJson = nullptr;
  RuntimeWorkspaceMemberSearchResultJsonFn m_runtimeWorkspaceMemberSearchJson = nullptr;
  int m_timelineMessageContextRequestId = 0;
  quint64 m_timelineMessageContextWriteGeneration = 0;
  QJsonObject m_timelineMessageContext;
  StoreSnapshotResultJsonFn m_storeSnapshotJson = nullptr;
  StoreSnapshotLatestResultJsonFn m_storeSnapshotLatestJson = nullptr;
  StoreSnapshotWindowResultJsonFn m_storeSnapshotWindowJson = nullptr;
  RuntimeDeviceIdResultJsonFn m_deviceIdJson = nullptr;
  RuntimeListWorkspacesResultJsonFn m_listWorkspacesJson = nullptr;
  RuntimeListWorkspacePageResultJsonFn m_listWorkspacePageJson = nullptr;
  RuntimeListWorkspaceChannelPageResultJsonFn m_listWorkspaceChannelPageJson =
      nullptr;
  RuntimeListWorkspaceChannelPageContainingResultJsonFn
      m_listWorkspaceChannelPageContainingJson = nullptr;
  RuntimeListWorkspaceMemberPageResultJsonFn m_listWorkspaceMemberPageJson =
      nullptr;
  RuntimeCreateWorkspaceResultJsonFn m_createWorkspaceJson = nullptr;
  RuntimeCreateWorkspaceWithAccessPolicyResultJsonFn
      m_createWorkspaceWithAccessPolicyJson = nullptr;
  RuntimeCreateChannelResultJsonFn m_createChannelJson = nullptr;
  RuntimeCreateDirectMessageChannelResultJsonFn
      m_createDirectMessageChannelJson = nullptr;
  RuntimeUpdateChannelDetailsResultJsonFn m_updateChannelDetailsJson = nullptr;
  RuntimeUpdateChannelArchiveResultJsonFn m_updateChannelArchiveJson = nullptr;
  RuntimeUpdateDeviceProfileResultJsonFn m_updateDeviceProfileJson = nullptr;
  RuntimeUpdateLocalPersonProfileResultJsonFn m_updateLocalPersonProfileJson =
      nullptr;
  RuntimeUpdateDeviceProfileWithAvatarResultJsonFn
      m_updateDeviceProfileWithAvatarJson = nullptr;
  RuntimeUpdateLocalPersonProfileWithAvatarResultJsonFn
      m_updateLocalPersonProfileWithAvatarJson = nullptr;
  RuntimePublishDeviceKeyPackageResultJsonFn m_publishDeviceKeyPackageJson =
      nullptr;
  RuntimePublishPeerEndpointResultJsonFn m_publishPeerEndpointJson = nullptr;
  RuntimePublishPeerEndpointWithReplicaCapabilityResultJsonFn
      m_publishPeerEndpointWithReplicaCapabilityJson = nullptr;
  RuntimeOpenMlsWorkspaceActionResultJsonFn
      m_publishOpenMlsDeviceKeyPackageJson = nullptr;
  RuntimeOpenMlsWorkspaceActionResultJsonFn m_createOpenMlsWorkspaceGroupJson =
      nullptr;
  RuntimeOpenMlsWorkspaceValueResultJsonFn
      m_addOpenMlsWorkspaceGroupMemberJson = nullptr;
  RuntimeOpenMlsWorkspaceValueResultJsonFn m_joinOpenMlsWorkspaceGroupJson =
      nullptr;
  RuntimeOpenMlsWorkspaceActionResultJsonFn m_updateOpenMlsWorkspaceGroupJson =
      nullptr;
  RuntimeOpenMlsWorkspaceActionResultJsonFn m_updateWorkspaceOpenMlsGroupsJson =
      nullptr;
  RuntimeReconcileOpenMlsAccessResultJsonFn m_reconcileOpenMlsAccessJson =
      nullptr;
  RuntimeOpenMlsWorkspaceValueResultJsonFn
      m_applyOpenMlsWorkspaceGroupCommitsJson = nullptr;
  RuntimeOpenMlsChannelActionResultJsonFn m_createOpenMlsChannelGroupJson =
      nullptr;
  RuntimeOpenMlsChannelValueResultJsonFn m_addOpenMlsChannelGroupMemberJson =
      nullptr;
  RuntimeOpenMlsChannelValueResultJsonFn m_joinOpenMlsChannelGroupJson =
      nullptr;
  RuntimeOpenMlsChannelActionResultJsonFn m_updateOpenMlsChannelGroupJson =
      nullptr;
  RuntimeOpenMlsChannelValueResultJsonFn m_applyOpenMlsChannelGroupCommitsJson =
      nullptr;
  RuntimeSendMessageResultJsonFn m_sendMessageJson = nullptr;
  RuntimeSendMessageReplyResultJsonFn m_sendMessageReplyJson = nullptr;
  RuntimeSendAttachmentResultJsonFn m_sendAttachmentJson = nullptr;
  RuntimeSendAttachmentReplyResultJsonFn m_sendAttachmentReplyJson = nullptr;
  RuntimeSaveAttachmentResultJsonFn m_saveAttachmentJson = nullptr;
  RuntimeAttachmentPreviewResultJsonFn m_attachmentPreviewJson = nullptr;
  ExportScopedWorkspaceArchiveResultJsonFn
      m_exportScopedWorkspaceArchiveJson = nullptr;
  RuntimePruneBlobsResultJsonFn m_pruneBlobsJson = nullptr;
  RuntimeRoomFilesResultJsonFn m_roomFilesJson = nullptr;
  RuntimeEditMessageResultJsonFn m_editMessageJson = nullptr;
  RuntimeDeleteMessageResultJsonFn m_deleteMessageJson = nullptr;
  RuntimeAddReactionResultJsonFn m_addReactionJson = nullptr;
  RuntimeRemoveReactionResultJsonFn m_removeReactionJson = nullptr;
  RuntimeWorkspaceMessageReactionsResultJsonFn m_workspaceMessageReactionsJson = nullptr;
  RuntimeMarkChannelReadResultJsonFn m_markChannelReadJson = nullptr;
  RuntimeInviteMemberResultJsonFn m_inviteMemberJson = nullptr;
  RuntimeCreateWorkspaceInviteResultJsonFn m_createWorkspaceInviteJson = nullptr;
  RuntimeCreateWorkspaceInviteWithMaxClaimsResultJsonFn
      m_createWorkspaceInviteWithMaxClaimsJson = nullptr;
  RuntimePrepareWorkspaceInviteClaimResultJsonFn
      m_prepareWorkspaceInviteClaimJson = nullptr;
  RuntimePrepareWorkspaceInviteClaimWithAvatarResultJsonFn
      m_prepareWorkspaceInviteClaimWithAvatarJson = nullptr;
  RuntimeWorkspaceInviteEnvelopeResultJsonFn m_claimWorkspaceInviteJson = nullptr;
  RuntimeWorkspaceInviteEnvelopeResultJsonFn
      m_importWorkspaceInviteResponseJson = nullptr;
  RuntimeRecordWorkspaceInviteResultJsonFn
      m_recordWorkspaceInviteJson = nullptr;
  RuntimeResolveWorkspaceInviteResultJsonFn
      m_resolveWorkspaceInviteJson = nullptr;
  RuntimeRecordWorkspaceJoinRequestResultJsonFn
      m_recordWorkspaceJoinRequestJson = nullptr;
  RuntimeRecordWorkspaceJoinRequestWithResponseRouteResultJsonFn
      m_recordWorkspaceJoinRequestWithResponseRouteJson = nullptr;
  RuntimeResolveWorkspaceJoinRequestResultJsonFn
      m_resolveWorkspaceJoinRequestJson = nullptr;
  RuntimeUpdateMemberRoleResultJsonFn m_updateMemberRoleJson = nullptr;
  RuntimeWorkspaceOwnershipResultJsonFn m_workspaceOwnershipJson = nullptr;
  RuntimeDeleteWorkspaceResultJsonFn m_deleteWorkspaceJson = nullptr;
  RuntimeUpdateWorkspaceAccessPolicyResultJsonFn
      m_updateWorkspaceAccessPolicyJson = nullptr;
  RuntimeRemoveMemberResultJsonFn m_removeMemberWithOpenMlsJson = nullptr;
  RuntimeRemoveMemberResultJsonFn m_removeMemberWithKeyRotationJson = nullptr;
  RuntimeAddChannelMemberResultJsonFn m_addChannelMemberJson = nullptr;
  RuntimeRemoveChannelMemberResultJsonFn m_removeChannelMemberWithOpenMlsJson =
      nullptr;
  RuntimeRemoveChannelMemberResultJsonFn
      m_removeChannelMemberWithKeyRotationJson = nullptr;
  RuntimeExportWorkspaceKeyResultJsonFn m_exportWorkspaceKeyJson = nullptr;
  RuntimeExportTrustSnapshotResultJsonFn m_exportTrustSnapshotJson = nullptr;
  RuntimeRotateWorkspaceManualKeysResultJsonFn m_rotateWorkspaceManualKeysJson =
      nullptr;
  RuntimeRotateWorkspaceForSuspectedCompromiseResultJsonFn
      m_rotateWorkspaceForSuspectedCompromiseJson = nullptr;
  RuntimeDetectCompromiseResultJsonFn m_detectCompromiseJson = nullptr;
  RuntimeOpenMlsWorkspaceActionResultJsonFn m_respondCompromiseJson = nullptr;
  RuntimeImportWorkspaceKeyResultJsonFn m_importWorkspaceKeyJson = nullptr;
  RuntimeExportChannelKeyResultJsonFn m_exportChannelKeyJson = nullptr;
  RuntimeRotateChannelKeyResultJsonFn m_rotateChannelKeyJson = nullptr;
  RuntimeImportChannelKeyResultJsonFn m_importChannelKeyJson = nullptr;
  RuntimeExportRecoveryBundleResultJsonFn m_exportRecoveryBundleJson = nullptr;
  RuntimeImportRecoveryBundleResultJsonFn m_importRecoveryBundleJson = nullptr;
  RuntimeReindexWorkspaceSearchResultJsonFn m_reindexWorkspaceSearchJson =
      nullptr;
  RuntimeSearchWorkspaceResultJsonFn m_searchWorkspaceJson = nullptr;
  RuntimeSearchWorkspaceChannelsResultJsonFn m_searchWorkspaceChannelsJson =
      nullptr;
  RuntimeDirectSyncResultJsonFn m_publishWorkspaceJson = nullptr;
  RuntimeDirectSyncResultJsonFn m_backupWorkspaceJson = nullptr;
  RuntimeDirectEventPublishResultJsonFn m_publishEventWithTrustSnapshotJson =
      nullptr;
  RuntimeDirectSyncResultJsonFn m_pullWorkspaceJson = nullptr;
  RuntimeDirectSyncResultJsonFn m_syncWorkspaceJson = nullptr;
  RuntimeDirectRetryResultJsonFn m_retryBlobTransfersJson = nullptr;
  RuntimeSubmitJoinRequestDirectResultJsonFn
      m_submitJoinRequestDirectJson = nullptr;
  RuntimePullJoinAccessDirectResultJsonFn m_pullJoinRequestsDirectJson =
      nullptr;
  RuntimePullJoinAccessDirectResultJsonFn m_pullJoinResponsesDirectJson =
      nullptr;
  RuntimePullJoinResponsesForRequestsDirectResultJsonFn
      m_pullJoinResponsesForRequestsDirectJson = nullptr;
  RuntimeWorkspacePublishQueueResultJsonFn m_workspacePublishQueueJson =
      nullptr;
  RuntimeWorkspaceStorageHealthResultJsonFn m_workspaceStorageHealthJson =
      nullptr;
  RuntimeRepairWorkspaceStorageMetadataResultJsonFn
      m_repairWorkspaceStorageMetadataJson = nullptr;
  RuntimeStartDirectPeerResultJsonFn m_startDirectPeerJson = nullptr;
  RuntimeStartIrohPeerResultJsonFn m_startIrohPeerJson = nullptr;
  RuntimeStartIrohPeerWithPolicyResultJsonFn m_startIrohPeerWithPolicyJson =
      nullptr;
  RuntimeListJoinRequestInboxResultJsonFn m_listJoinRequestInboxJson = nullptr;
  RuntimeListJoinRequestInboxForWorkspaceResultJsonFn
      m_listJoinRequestInboxForWorkspaceJson = nullptr;
  RuntimeAckJoinRequestInboxEntryResultJsonFn
      m_ackJoinRequestInboxEntryJson = nullptr;
  RuntimeQueueJoinRequestOutboxResultJsonFn m_queueJoinRequestOutboxJson =
      nullptr;
  RuntimeListJoinRequestOutboxResultJsonFn m_listJoinRequestOutboxJson =
      nullptr;
  RuntimeListJoinRequestOutboxResultJsonFn m_listDueJoinRequestOutboxJson =
      nullptr;
  RuntimeSubmitJoinRequestOutboxEntryDirectResultJsonFn
      m_submitJoinRequestOutboxEntryDirectJson = nullptr;
  RuntimeAckJoinRequestOutboxEntryResultJsonFn
      m_ackJoinRequestOutboxEntryJson = nullptr;
  RuntimeListJoinResponseInboxResultJsonFn m_listJoinResponseInboxJson =
      nullptr;
  RuntimeListJoinResponseInboxScopedResultJsonFn
      m_listJoinResponseInboxScopedJson = nullptr;
  RuntimeAckJoinResponseInboxEntryResultJsonFn
      m_ackJoinResponseInboxEntryJson = nullptr;
  RuntimeStageJoinResponseInboxResultJsonFn m_stageJoinResponseInboxJson = nullptr;
  RuntimeQueueJoinResponseOutboxResultJsonFn m_queueJoinResponseOutboxJson =
      nullptr;
  RuntimeListJoinResponseOutboxResultJsonFn m_listJoinResponseOutboxJson =
      nullptr;
  RuntimeListJoinResponseOutboxResultJsonFn m_listDueJoinResponseOutboxJson =
      nullptr;
  RuntimeSubmitJoinResponseOutboxEntryDirectResultJsonFn
      m_submitJoinResponseOutboxEntryDirectJson = nullptr;
  RuntimeAckJoinResponseOutboxEntryResultJsonFn
      m_ackJoinResponseOutboxEntryJson = nullptr;
  RuntimeStopDirectPeerResultJsonFn m_stopDirectPeerJson = nullptr;
  RuntimeSetIdentityPassphraseFn m_setIdentityPassphrase = nullptr;
  RuntimeClearIdentityPassphraseFn m_clearIdentityPassphrase = nullptr;
  RuntimeLoadDesktopDraftsResultJsonFn m_loadDesktopDrafts = nullptr;
  RuntimeSaveDesktopDraftsResultJsonFn m_saveDesktopDrafts = nullptr;
  FreeStringFn m_freeString = nullptr;
  std::unique_ptr<QSystemTrayIcon> m_notificationTrayIcon;
#ifdef Q_OS_MACOS
  std::unique_ptr<MacNotifications> m_macNotifications;
#endif
  QFileSystemWatcher *m_runtimeStoreWatcher = nullptr;
  QTimer *m_hostedStoreRefreshTimer = nullptr;
  bool m_ffiReady = false;
  bool m_syncInFlight = false;
  bool m_timelineLoadInFlight = false;
  bool m_deviceProfileUpdateInFlight = false;
  bool m_channelPageInFlight = false;
  bool m_memberPageInFlight = false;
  bool m_peerHostingInFlight = false;
  bool m_backgroundReachabilityFallbackPending = false;
  bool m_backgroundReachabilityRetryScheduled = false;
  bool m_incomingPeerConnectionsAllowed = true;
  bool m_automaticSyncEnabled = true;
  bool m_runtimeBackgroundServicesStarted = false;
  int m_backgroundReachabilityRetryAttempt = 0;
  bool m_joinRequestInboxInFlight = false;
  QString m_lastHostedJoinRequestWorkspace;
  bool m_joinRequestOutboxInFlight = false;
  bool m_joinRequestSubmitInFlight = false;
  bool m_joinResponseInboxInFlight = false;
  bool m_joinResponseOutboxInFlight = false;
  bool m_accessEnvelopePullInFlight = false;
  bool m_keyTransferInFlight = false;
  bool m_searchReindexInFlight = false;
  int m_attachmentSaveInFlightCount = 0;
  int m_lastRecoveryImportedChannelCount = 0;
  bool m_autoBackupEnabled = false;
  bool m_inspectorPinned = false;
  bool m_reducedMotionEnabled = false;
  int m_textSizePercent = 100;
  bool m_notificationsEnabled = true;
  QString m_openAtLoginStatus = QStringLiteral("system_settings");
  bool m_notificationSoundEnabled = true;
  bool m_notificationPreviewEnabled = false;
  bool m_externalLinkConfirmationEnabled = true;
  QVariantMap m_mutedChannels;
  struct DraftSaveGate {
    QMutex mutex;
    quint64 latestTicket = 0;
  };
  struct DraftSaveRequest {
    QVariantMap drafts;
    int revision;
  };
  static bool writeComposerDraftSnapshot(
      const std::shared_ptr<DraftSaveGate> &gate, quint64 ticket,
      const QVariantMap &drafts, const QByteArray &runtimeDir,
      const QByteArray &identityFile, RuntimeSaveDesktopDraftsResultJsonFn save,
      FreeStringFn freeString);
  QVariantMap m_composerDrafts;
  bool m_composerDraftStoreChecked = false;
  bool m_composerDraftsLoaded = false;
  bool m_draftSaveNeedsRetry = false;
  bool m_removeLegacyComposerDrafts = false;
  bool m_legacyDraftsAwaitingMigration = false;
  quint64 m_nextDraftSaveTicket = 0;
  quint64 m_runningDraftSaveTicket = 0;
  std::optional<DraftSaveRequest> m_queuedComposerDraftSave;
  std::shared_ptr<DraftSaveGate> m_draftSaveGate = std::make_shared<DraftSaveGate>();
  QVariantMap m_keyKitReminders;
  QVariantMap m_pendingJoinRequests;
  QVariantMap m_pendingFirstHistory;
  QVariantMap m_privateRoomHistoryRecovery;
  QVariantMap m_roomActivityPreferences;
  QStringList m_hiddenWorkspaceIds;
  QVariantMap m_recentMessageSharing;
  QCache<QString, QString> m_sharingAcknowledgementsBeforeSave{256};
  QVariantMap m_workspaceInviteArtifacts;
  bool m_workspaceInviteArtifactStoreCanBeRewritten = true;
  bool m_workspaceInviteArtifactStoreDirty = false;
  QVariantMap m_windowGeometry;
  QString m_themeId;
  QString m_themeMode = QStringLiteral("manual");
  QString m_darkThemeId;
  QString m_lightThemeId;
  bool m_rawEventStoreMode = false;
  bool m_runtimeUnlockRequired = false;
  QString m_runtimeDir;
  QString m_identityFile;
  QString m_identityPassphrase;
  bool m_identityPassphraseFromEnvironment = false;
  bool m_runtimeAccessSuspendedUntilUnlock = false;
  QString m_eventStorePath;
  QString m_workspaceId;
  QString m_defaultPeerEndpoint;
  QVariantMap m_defaultPeerEndpointsByWorkspace;
  QStringList m_backupPeerEndpoints;
  QVariantMap m_backupPeerStatuses;
  QVariantMap m_backupOperation;
  QString m_deviceId;
  QString m_hostedPeerId;
  QString m_hostedPeerEndpoint;
  QString m_hostedPeerEndpointId;
  QString m_hostedPeerTransport;
  QMutex m_pendingHostedPeersMutex;
  QStringList m_pendingStartedPeerIds;
  QVariantMap m_workspaceSnapshot;
  QVariantMap m_publishQueue;
  QVariantMap m_workspaceStorageHealth;
  QVariantMap m_workspaceExportJob{
      {QStringLiteral("state"), QStringLiteral("idle")}};
  QVariantList m_workspaceSummaries;
  QString m_lastCreatedChannelId;
  QVariantList m_messageSearchHits;
  QString m_messageSearchQuery;
  int m_messageSearchHitCount = 0;
  bool m_messageSearchHasMoreHits = false;
  QVariantList m_channelSearchResults;
  QString m_channelSearchQuery;
  quint64 m_runtimeWriteGeneration = 0;
  quint64 m_lastAppliedRuntimeWriteGeneration = 0;
  quint64 m_workspaceSummariesGeneration = 0;
  quint64 m_publishQueueGeneration = 0;
  quint64 m_workspaceStorageHealthGeneration = 0;
  quint64 m_messageSearchGeneration = 0;
  quint64 m_channelSearchGeneration = 0;
  quint64 m_channelPageGeneration = 0;
  quint64 m_memberPageGeneration = 0;
  quint64 m_timelinePageGeneration = 0;
  quint64 m_syncOperationGeneration = 0;
  quint64 m_timelineLoadOperationGeneration = 0;
  quint64 m_deviceProfileUpdateOperationGeneration = 0;
  quint64 m_runtimeSnapshotReconcileOperationGeneration = 0;
  QSet<quint64> m_activeSyncOperations;
  QSet<quint64> m_activeTimelineLoadOperations;
  QSet<quint64> m_activeDeviceProfileUpdateOperations;
  QSet<quint64> m_activeRuntimeSnapshotReconcileOperations;
  quint64 m_workspaceSnapshotRevision = 0;
  bool m_runtimeSnapshotReconcileInFlight = false;
  bool m_hostedStoreRefreshPending = false;
  int m_localMutationInFlightCount = 0;
  quint64 m_hostedStoreChangeSerial = 0;
  quint64 m_hostedStoreRefreshStartedSerial = 0;
  quint64 m_hostedStoreRefreshOperationId = 0;
  QString m_lastObservedRuntimeStoreFingerprint;
  qint64 m_lastRuntimeStoreSnapshotAckMs = 0;
  QString m_openMlsAccessReconcileWorkspaceId;
  int m_openMlsAccessReconcileFailureCount = 0;
  qint64 m_openMlsAccessReconcileRetryNotBeforeMs = 0;
  qint64 m_lastOpenMlsAccessReconcileAttemptFinishedAtMs = 0;
  quint64 m_readMarkerGeneration = 0;
  quint64 m_joinRequestInboxGeneration = 0;
  QString m_syncStatus;
  QString m_peerUpdateWorkspaceId;
  QString m_peerUpdateState = QStringLiteral("idle");
  QString m_peerUpdateDetail;
  qint64 m_peerUpdateFinishedAtMs = 0;
  qint64 m_peerUpdateLastNotifiedFinishedAtMs = 0;
  QVariantMap m_lastPeerContactsByWorkspace;
  QString m_keyTransferJson;
  QString m_keyTransferJoinResponseInboxEntryId;
  qsizetype m_nextBackupPeerIndex = 0;
  RuntimeExecutor m_executor;
  TimelineListModel m_timelineModel;
  FfiAbiVersionFn m_ffiAbiVersion = nullptr;
  RuntimeStorageFormatStatusResultJsonFn m_storageFormatStatusJson = nullptr;
  RuntimePrepareForUpgradeShutdownResultJsonFn m_prepareForUpgradeShutdownJson =
      nullptr;
  RuntimeExportEncryptedBackupResultJsonFn m_exportEncryptedBackupJson = nullptr;
  RuntimeRestoreEncryptedBackupResultJsonFn m_restoreEncryptedBackupJson =
      nullptr;
  VerifyUpdateFeedV2ResultJsonFn m_verifyUpdateFeedV2Json = nullptr;
  QVariantMap m_storageFormatStatus;
  bool m_encryptedBackupInFlight = false;
  bool m_updateSyncBlocked = false;
  bool m_profileRestartPending = false;
  QString m_latestRestoredRuntimeProfileDir;
  bool rememberRestoredRuntimeProfile(const QString &targetDir);
  bool m_shutDown = false;
};

} // namespace chaft::desktop
