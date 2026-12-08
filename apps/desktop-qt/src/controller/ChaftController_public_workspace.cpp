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

bool ChaftController::selectWorkspace(const QString &workspaceId) {
    if (!ensureFfiReady()) {
      return false;
    }

    const auto normalizedWorkspaceId = workspaceId.trimmed();
    if (normalizedWorkspaceId.isEmpty()) {
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedWorkspaceId, kMaxWorkspaceIdBytes,
            QStringLiteral("workspace ID"), QStringLiteral("128 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (workspaceIsDeleted(normalizedWorkspaceId)) {
      setSyncStatus(QStringLiteral("this workspace has been deleted"));
      return false;
    }
    if (m_workspaceId == normalizedWorkspaceId) {
      setSyncStatus(QStringLiteral("refreshing workspace..."));
      if (m_rawEventStoreMode) {
        queueStoreSnapshotHydration();
      } else {
        queueRuntimeHydration();
      }
      return true;
    }

    const auto hadRuntimeWorkspace = hasRuntimeWorkspace();
    m_workspaceId = normalizedWorkspaceId;
    m_messageSearchQuery.clear();
    m_messageSearchHits.clear();
    m_messageSearchHitCount = 0;
    m_messageSearchHasMoreHits = false;
    m_channelSearchQuery.clear();
    m_channelSearchResults.clear();
    clearWorkspaceStorageHealth();
    syncDefaultPeerEndpointForWorkspace(normalizedWorkspaceId);
    emit channelSearchChanged();
    if (!m_rawEventStoreMode) {
      persistDesktopConfig();
    }
    applyWorkspaceLoadingSnapshot(normalizedWorkspaceId);
    emit selectedWorkspaceChanged();
    emit messageSearchChanged();
    if (!hadRuntimeWorkspace) {
      emit runtimeWorkspaceChanged();
    }
    setSyncStatus(QStringLiteral("loading workspace..."));
    if (m_rawEventStoreMode) {
      queueStoreSnapshotHydration();
    } else {
      queueRuntimeHydration();
    }
    return true;
  }

bool ChaftController::setWorkspaceHidden(const QString &workspaceId, bool hidden) {
    if (m_rawEventStoreMode || m_runtimeDir.isEmpty() || workspaceId.isEmpty() ||
        workspaceId != normalizedSelectedWorkspaceId(workspaceId)) {
      return false;
    }
    if (hidden && (!ensureRuntimeWorkspace() || workspaceId != m_workspaceId ||
                   m_workspaceSnapshot.value(QStringLiteral("workspaceId")).toString() != workspaceId)) {
      return false;
    }

    auto next = m_hiddenWorkspaceIds;
    if (hidden && !next.contains(workspaceId)) {
      next.append(workspaceId);
      if (sanitizedHiddenWorkspaceIds(next).size() != next.size()) {
        return false;
      }
    } else if (!hidden) {
      next.removeAll(workspaceId);
    }
    if (next == m_hiddenWorkspaceIds) {
      return true;
    }

    m_hiddenWorkspaceIds.swap(next);
    if (!persistDesktopConfig()) {
      m_hiddenWorkspaceIds.swap(next);
      return false;
    }
    emit hiddenWorkspaceIdsChanged();
    return true;
}

bool ChaftController::retryWorkspaceClosureDelivery(const QString &workspaceId,
                                                      const QStringList &closureRoutes) {
    if (!ensureRuntimeAccessReady() || !workspaceIsDeleted(workspaceId) ||
        m_workspaceClosureDeliveriesInFlight.contains(workspaceId)) {
      return false;
    }
    auto routes = workspaceId == m_workspaceId ? closureRoutes : QStringList{};
    const auto savedAddress = m_defaultPeerEndpointsByWorkspace.value(workspaceId).toString();
    if (!savedAddress.isEmpty()) {
      routes.append(savedAddress);
    }
    queueWorkspaceClosureDelivery(workspaceId, routes);
    return true;
  }

bool ChaftController::createWorkspace(const QString &name,
                                   const QString &defaultChannelName,
                                   const QString &accessPolicy) {
    if (!ensureRuntimeAccessReady()) {
      return false;
    }

    const auto workspaceName =
        name.trimmed().isEmpty() ? QStringLiteral("Chaft") : name.trimmed();
    const auto channelName = defaultChannelName.trimmed().isEmpty()
                                 ? QStringLiteral("general")
                                 : defaultChannelName.trimmed();
    const auto normalizedAccessPolicy =
        normalizedWorkspaceAccessPolicy(accessPolicy);
    QString metadataError;
    if (!validateMetadataTextForWrite(workspaceName, kMaxWorkspaceNameBytes,
                                      QStringLiteral("workspace name"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(
            channelName, kMaxChannelNameBytes, QStringLiteral("room name"),
            QStringLiteral("128 bytes"), &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedAccessPolicy, kMaxWorkspaceAccessPolicyBytes,
            QStringLiteral("workspace access policy"), QStringLiteral("32 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_createWorkspaceWithAccessPolicyJson == nullptr) {
      setSyncStatus(QStringLiteral("workspace creation unavailable"));
      return false;
    }

    const auto hadRuntimeWorkspace = hasRuntimeWorkspace();
    const auto previousWorkspaceId = m_workspaceId;
    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("creating workspace..."));
    runWorkspaceCreate(workspaceName, channelName, normalizedAccessPolicy,
                       previousWorkspaceId, hadRuntimeWorkspace, generation);
    return true;
  }

bool ChaftController::createChannel(const QString &name, bool isPrivate,
                                    const QStringList &initialMembers) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight() || m_createChannelJson == nullptr) {
      setSyncStatus(QStringLiteral("Room creation is unavailable right now. Try again shortly."));
      return false;
    }

    const auto channelName = name.trimmed();
    if (channelName.isEmpty()) {
      setSyncStatus(QStringLiteral("room name required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            channelName, kMaxChannelNameBytes, QStringLiteral("room name"),
            QStringLiteral("128 bytes"), &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    QStringList memberDeviceIds;
    if (!initialMembers.isEmpty()) {
      if (!isPrivate || m_addChannelMemberJson == nullptr) {
        setSyncStatus(QStringLiteral("Initial room access is unavailable."));
        return false;
      }
      for (const auto &member : initialMembers) {
        const auto deviceId = member.trimmed();
        if (deviceId.isEmpty() || !validateMetadataTextForWrite(
                deviceId, kMaxDeviceIdReferenceBytes, QStringLiteral("support code"),
                QStringLiteral("512 bytes"), &metadataError)) {
          setSyncStatus(metadataError.isEmpty()
                            ? QStringLiteral("A selected device is no longer available.")
                            : metadataError);
          return false;
        }
        if (deviceId != m_deviceId && !memberDeviceIds.contains(deviceId)) {
          memberDeviceIds.append(deviceId);
        }
      }
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("creating room..."));
    beginLocalMutation();
    if (!runChannelCreate(channelName, isPrivate, memberDeviceIds, generation)) {
      finishLocalMutation();
      setSyncStatus(QStringLiteral("Could not start creating the room. Try again."));
      return false;
    }
    return true;
  }

bool ChaftController::updateChannelDetails(const QString &channelId,
                                        const QString &name,
                                        const QString &topic) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("Wait for the current workspace update and try again."));
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    const auto channelName = name.trimmed();
    const auto channelTopic = topic.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    if (channelName.isEmpty()) {
      setSyncStatus(QStringLiteral("room name required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedChannelId, kMaxChannelIdBytes, QStringLiteral("room ID"),
            QStringLiteral("128 bytes"), &metadataError) ||
        !validateMetadataTextForWrite(
            channelName, kMaxChannelNameBytes, QStringLiteral("room name"),
            QStringLiteral("128 bytes"), &metadataError) ||
        !validateMetadataTextForWrite(
            channelTopic, kMaxChannelTopicBytes, QStringLiteral("room topic"),
            QStringLiteral("512 bytes"), &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_updateChannelDetailsJson == nullptr) {
      setSyncStatus(QStringLiteral("room details unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("saving room details..."));
    beginLocalMutation();
    runChannelDetailsUpdate(normalizedChannelId, channelName, channelTopic,
                            generation);
    return true;
  }

bool ChaftController::updateChannelArchive(const QString &channelId,
                                        bool archived) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("Wait for the current workspace update and try again."));
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedChannelId, kMaxChannelIdBytes, QStringLiteral("room ID"),
            QStringLiteral("128 bytes"), &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_updateChannelArchiveJson == nullptr) {
      setSyncStatus(QStringLiteral("room archive unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(archived ? QStringLiteral("archiving room...")
                           : QStringLiteral("restoring room..."));
    beginLocalMutation();
    runChannelArchiveUpdate(normalizedChannelId, archived, generation);
    return true;
  }

bool ChaftController::createDirectMessage(const QString &deviceId,
                                       const QString &displayName) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("another workspace update is still running"));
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
    if (m_createDirectMessageChannelJson == nullptr) {
      setSyncStatus(QStringLiteral("direct messages unavailable"));
      return false;
    }

    const auto channelName =
        directMessageChannelName(displayName, normalizedDeviceId);
    if (!validateMetadataTextForWrite(
            channelName, kMaxChannelNameBytes, QStringLiteral("room name"),
            QStringLiteral("128 bytes"), &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("starting direct message..."));
    runDirectMessageCreate(channelName, normalizedDeviceId, generation);
    return true;
  }

bool ChaftController::loadMoreChannels() {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_channelPageInFlight) {
      return false;
    }
    if (m_listWorkspaceChannelPageJson == nullptr) {
      setSyncStatus(QStringLiteral("room list paging unavailable"));
      return false;
    }

    const auto channels =
        m_workspaceSnapshot.value(QStringLiteral("channels")).toList();
    const auto channelCount =
        m_workspaceSnapshot.value(QStringLiteral("channelCount")).toULongLong();
    const auto startIndex = static_cast<std::size_t>(channels.size());
    if (channelCount > 0 &&
        static_cast<qulonglong>(startIndex) >= channelCount) {
      setSyncStatus(QStringLiteral("all rooms loaded"));
      return false;
    }

    const auto generation = ++m_channelPageGeneration;
    setChannelPageInFlight(true);
    setSyncStatus(QStringLiteral("loading rooms..."));
    runWorkspaceChannelPageLoad(startIndex, configuredChannelPageLimit(),
                                m_workspaceId, generation);
    return true;
  }

bool ChaftController::loadChannelPageContaining(const QString &channelId) {
    if (!ensureRuntimeWorkspace()) {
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
    if (m_channelPageInFlight) {
      return false;
    }
    if (m_listWorkspaceChannelPageContainingJson == nullptr) {
      setSyncStatus(QStringLiteral("room lookup unavailable"));
      return false;
    }

    const auto generation = ++m_channelPageGeneration;
    setChannelPageInFlight(true);
    setSyncStatus(QStringLiteral("loading room..."));
    runWorkspaceChannelPageContainingLoad(normalizedChannelId,
                                          configuredChannelPageLimit(),
                                          m_workspaceId, generation);
    return true;
  }

bool ChaftController::updateDeviceProfile(const QString &displayName) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("workspace operation already running"));
      return false;
    }

    const auto normalizedDisplayName = displayName.trimmed();
    if (normalizedDisplayName.isEmpty()) {
      setSyncStatus(QStringLiteral("name required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedDisplayName, kMaxDeviceDisplayNameBytes,
            QStringLiteral("name"), QStringLiteral("128 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_updateDeviceProfileJson == nullptr) {
      setSyncStatus(QStringLiteral("profile update unavailable"));
      return false;
    }
    if (m_deviceId.trimmed().isEmpty()) {
      setSyncStatus(QStringLiteral("device identity unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    const auto operationId = beginDeviceProfileUpdate();
    setSyncStatus(QStringLiteral("saving name..."));
    runDeviceProfileUpdate(normalizedDisplayName, QString(), generation,
                           operationId);
    return true;
  }

bool ChaftController::updateDeviceProfileWithAvatar(const QString &displayName,
                                                 const QString &avatarId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("workspace operation already running"));
      return false;
    }

    const auto normalizedDisplayName = displayName.trimmed();
    const auto normalizedAvatarId = avatarId.trimmed();
    QString validationError = deviceDisplayNameValidationError(displayName);
    if (validationError.isEmpty()) {
      validationError = avatarIdValidationError(avatarId);
    }
    if (!validationError.isEmpty()) {
      setSyncStatus(validationError);
      return false;
    }
    if (m_updateDeviceProfileWithAvatarJson == nullptr ||
        m_updateLocalPersonProfileWithAvatarJson == nullptr) {
      setSyncStatus(QStringLiteral(
          "avatar updates require the current local service"));
      return false;
    }
    if (m_deviceId.trimmed().isEmpty()) {
      setSyncStatus(QStringLiteral("device identity unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    const auto operationId = beginDeviceProfileUpdate();
    setSyncStatus(QStringLiteral("saving profile..."));
    runDeviceProfileUpdate(normalizedDisplayName, normalizedAvatarId,
                           generation, operationId);
    return true;
  }

QString ChaftController::deviceDisplayNameValidationError(const QString &displayName) const {
    const auto normalizedDisplayName = displayName.trimmed();
    if (normalizedDisplayName.isEmpty()) {
      return QStringLiteral("Enter the name teammates should see.");
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedDisplayName, kMaxDeviceDisplayNameBytes,
            QStringLiteral("name"), QStringLiteral("128 bytes"),
            &metadataError)) {
      return metadataError;
    }
    return {};
  }

QString ChaftController::avatarIdValidationError(const QString &avatarId) const {
    const auto normalizedAvatarId = avatarId.trimmed();
    if (normalizedAvatarId.isEmpty()) {
      return QStringLiteral("Choose an avatar.");
    }
    if (normalizedAvatarId.toUtf8().size() > kMaxAvatarIdBytes) {
      return QStringLiteral("Avatar selection is too large.");
    }
    if (!isValidAvatarId(normalizedAvatarId)) {
      return QStringLiteral("Choose an avatar from the Relaymark gallery.");
    }
    return {};
  }

bool ChaftController::sendMessage(const QString &channelId, const QString &text) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    const auto normalizedChannelId = channelId.trimmed();
    const auto trimmedText = text.trimmed();
    if (normalizedChannelId.isEmpty() || trimmedText.isEmpty()) {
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
    if (trimmedText.toUtf8().size() > kMaxMessageMarkdownBytes) {
      setSyncStatus(QStringLiteral("message is too large (max 64 KB)"));
      return false;
    }
    if (m_sendMessageJson == nullptr) {
      setSyncStatus(QStringLiteral("message send unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("sending message..."));
    beginLocalMutation();
    runMessageSend(normalizedChannelId, QString(), trimmedText, generation);
    return true;
  }

bool ChaftController::sendMessageReply(const QString &channelId,
                                    const QString &replyToMessageId,
                                    const QString &text) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    const auto normalizedChannelId = channelId.trimmed();
    const auto trimmedText = text.trimmed();
    const auto normalizedReplyTo = replyToMessageId.trimmed();
    if (normalizedChannelId.isEmpty() || normalizedReplyTo.isEmpty() ||
        trimmedText.isEmpty()) {
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(normalizedReplyTo, kMaxMessageIdBytes,
                                      QStringLiteral("message"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (trimmedText.toUtf8().size() > kMaxMessageMarkdownBytes) {
      setSyncStatus(QStringLiteral("message is too large (max 64 KB)"));
      return false;
    }
    if (m_sendMessageReplyJson == nullptr) {
      setSyncStatus(QStringLiteral("message replies unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("sending reply..."));
    beginLocalMutation();
    runMessageSend(normalizedChannelId, normalizedReplyTo, trimmedText,
                   generation);
    return true;
  }

QVariantMap ChaftController::inspectAttachmentDraftFile(const QUrl &url) const {
    const auto fileName = url.fileName();
    const auto displayName = fileName.isEmpty() ? QStringLiteral("File") : fileName;
    const auto filePath = url.toLocalFile();
    if (filePath.isEmpty() || filePath.contains(QChar::Null)
        || !QDir::isAbsolutePath(filePath)) {
      return {{QStringLiteral("name"), displayName},
              {QStringLiteral("error"), QStringLiteral("Choose a local file.")}};
    }
    QString error;
    if (!validateMetadataTextForWrite(filePath, kMaxFfiPathBytes,
                                      QStringLiteral("file path"),
                                      QStringLiteral("64 KB"), &error)
        || !validateAttachmentFileForSend(filePath, &error)) {
      return {{QStringLiteral("name"), displayName},
              {QStringLiteral("error"), friendlyRuntimeStatusText(error)}};
    }
    return {{QStringLiteral("name"), displayName},
            {QStringLiteral("path"), filePath}};
  }

bool ChaftController::sendAttachments(const QString &workspaceId,
                                      const QString &channelId,
                                      const QString &replyToMessageId,
                                      const QString &text,
                                      const QStringList &filePaths) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_workspaceId != workspaceId) {
      setSyncStatus(QStringLiteral("conversation changed before sending"));
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("operation already running"));
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    const auto normalizedReplyTo = replyToMessageId.trimmed();
    const auto trimmedText = text.trimmed();
    if (normalizedChannelId.isEmpty() || filePaths.isEmpty()) {
      return false;
    }
    QString error;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"), &error)
        || !validateMetadataTextForWrite(normalizedReplyTo, kMaxMessageIdBytes,
                                         QStringLiteral("message"),
                                         QStringLiteral("128 bytes"), &error)) {
      setSyncStatus(error);
      return false;
    }
    if (trimmedText.toUtf8().size() > kMaxMessageMarkdownBytes) {
      setSyncStatus(QStringLiteral("message is too large (max 64 KB)"));
      return false;
    }
    if ((normalizedReplyTo.isEmpty() && m_sendAttachmentJson == nullptr)
        || (!normalizedReplyTo.isEmpty() && m_sendAttachmentReplyJson == nullptr)) {
      setSyncStatus(QStringLiteral("attachments unavailable"));
      return false;
    }
    QSet<QString> seen;
    for (const auto &filePath : filePaths) {
      if (seen.contains(filePath)) {
        setSyncStatus(QStringLiteral("duplicate attachment"));
        return false;
      }
      seen.insert(filePath);
      const auto info = inspectAttachmentDraftFile(QUrl::fromLocalFile(filePath));
      if (!info.contains(QStringLiteral("path"))) {
        setSyncStatus(QStringLiteral("%1: %2")
                          .arg(info.value(QStringLiteral("name")).toString(),
                               info.value(QStringLiteral("error")).toString()));
        return false;
      }
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("saving files..."));
    runAttachmentSend(normalizedChannelId, normalizedReplyTo, trimmedText,
                      filePaths, generation);
    return true;
  }

bool ChaftController::publishDeviceKeyPackage(const QString &protocol,
                                           const QString &filePath) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedProtocol = protocol.trimmed();
    const auto normalizedFilePath = filePath.trimmed();
    if (normalizedProtocol.isEmpty()) {
      setSyncStatus(QStringLiteral("access file type required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedProtocol, kMaxDeviceKeyPackageProtocolBytes,
            QStringLiteral("access file type"), QStringLiteral("128 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (normalizedFilePath.isEmpty()) {
      setSyncStatus(QStringLiteral("access file required"));
      return false;
    }
    if (!validateMetadataTextForWrite(normalizedFilePath, kMaxFfiPathBytes,
                                      QStringLiteral("access file path"),
                                      QStringLiteral("64 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    QString fileError;
    if (!validateDeviceKeyPackageFileForPublish(normalizedFilePath,
                                                &fileError)) {
      setSyncStatus(fileError);
      return false;
    }
    if (m_publishDeviceKeyPackageJson == nullptr) {
      setSyncStatus(QStringLiteral("access file sharing unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("sharing access file..."));
    runDeviceKeyPackagePublish(normalizedProtocol, normalizedFilePath,
                               generation);
    return true;
  }

bool ChaftController::publishPeerEndpoint(const QString &endpointId,
                                       const QString &endpoint,
                                       const QString &transport,
                                       bool isBackupPeer) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedEndpointId = endpointId.trimmed();
    const auto normalizedEndpoint = endpoint.trimmed();
    const auto normalizedTransport =
        transport.trimmed().isEmpty() ? transportLabelForPeerEndpoint(endpoint)
                                      : transport.trimmed();
    if (normalizedEndpointId.isEmpty()) {
      setSyncStatus(QStringLiteral("address name required"));
      return false;
    }
    if (normalizedEndpoint.isEmpty()) {
      setSyncStatus(QStringLiteral("sharing address required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointForPublish(normalizedEndpointId,
                                        normalizedEndpoint, normalizedTransport,
                                        &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_publishPeerEndpointJson == nullptr) {
      setSyncStatus(QStringLiteral("address sharing unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("sharing address..."));
    runPeerEndpointPublish(normalizedEndpointId, normalizedEndpoint,
                           normalizedTransport, isBackupPeer, false, 0,
                           QStringLiteral("address shared"), generation,
                           isBackupPeer
                               ? QStringLiteral("full_history_with_blobs")
                               : QString(),
                           isBackupPeer ? QStringLiteral("operator_saved")
                                        : QString());
    return true;
  }

bool ChaftController::publishOpenMlsDeviceKeyPackage() {
    return callWorkspaceOpenMlsAction(
        m_publishOpenMlsDeviceKeyPackageJson,
        QStringLiteral("access details unavailable"),
        QStringLiteral("access details shared"));
  }

bool ChaftController::createOpenMlsWorkspaceGroup() {
    return callWorkspaceOpenMlsAction(
        m_createOpenMlsWorkspaceGroupJson,
        QStringLiteral("workspace access unavailable"),
        QStringLiteral("workspace access ready"));
  }

bool ChaftController::addOpenMlsWorkspaceGroupMember(const QString &keyPackageId) {
    return callWorkspaceOpenMlsValueAction(
        m_addOpenMlsWorkspaceGroupMemberJson, keyPackageId, false,
        QStringLiteral("access details required"),
        QStringLiteral("workspace access unavailable"),
        QStringLiteral("workspace access granted"));
  }

bool ChaftController::joinOpenMlsWorkspaceGroup(const QString &sourceEventId) {
    return callWorkspaceOpenMlsValueAction(
        m_joinOpenMlsWorkspaceGroupJson, sourceEventId, true, QString(),
        QStringLiteral("workspace access unavailable"),
        QStringLiteral("workspace access accepted"));
  }

bool ChaftController::updateOpenMlsWorkspaceGroup() {
    return callWorkspaceOpenMlsAction(
        m_updateOpenMlsWorkspaceGroupJson,
        QStringLiteral("workspace access refresh unavailable"),
        QStringLiteral("workspace access refreshed"));
  }

bool ChaftController::updateWorkspaceOpenMlsGroups() {
    return callWorkspaceOpenMlsAction(
        m_updateWorkspaceOpenMlsGroupsJson,
        QStringLiteral("access refresh unavailable"),
        QStringLiteral("access refreshed"));
  }

bool ChaftController::applyOpenMlsWorkspaceGroupCommits(const QString &sourceEventId) {
    return callWorkspaceOpenMlsValueAction(
        m_applyOpenMlsWorkspaceGroupCommitsJson, sourceEventId, true, QString(),
        QStringLiteral("workspace access changes unavailable"),
        QStringLiteral("workspace access changes applied"));
  }

bool ChaftController::createOpenMlsChannelGroup(const QString &channelId) {
    return callChannelOpenMlsAction(
        m_createOpenMlsChannelGroupJson, channelId,
        QStringLiteral("room access unavailable"),
        QStringLiteral("room access ready"));
  }

bool ChaftController::addOpenMlsChannelGroupMember(const QString &channelId,
                                                const QString &keyPackageId) {
    return callChannelOpenMlsValueAction(
        m_addOpenMlsChannelGroupMemberJson, channelId, keyPackageId, false,
        QStringLiteral("access details required"),
        QStringLiteral("room access unavailable"),
        QStringLiteral("room access granted"));
  }

bool ChaftController::joinOpenMlsChannelGroup(const QString &channelId,
                          const QString &sourceEventId) {
    return callChannelOpenMlsValueAction(
        m_joinOpenMlsChannelGroupJson, channelId, sourceEventId, true,
        QString(), QStringLiteral("room access unavailable"),
        QStringLiteral("room access accepted"));
  }

bool ChaftController::updateOpenMlsChannelGroup(const QString &channelId) {
    return callChannelOpenMlsAction(
        m_updateOpenMlsChannelGroupJson, channelId,
        QStringLiteral("room access refresh unavailable"),
        QStringLiteral("room access refreshed"));
  }

bool ChaftController::applyOpenMlsChannelGroupCommits(const QString &channelId,
                                  const QString &sourceEventId) {
    return callChannelOpenMlsValueAction(
        m_applyOpenMlsChannelGroupCommitsJson, channelId, sourceEventId, true,
        QString(), QStringLiteral("room access changes unavailable"),
        QStringLiteral("room access changes applied"));
  }

bool ChaftController::saveAttachment(const QString &messageId,
                                  const QString &attachmentSelector,
                                  const QString &outputPath) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_attachmentSaveInFlightCount > 0) {
      setSyncStatus(QStringLiteral("file save already in progress"));
      return false;
    }

    const auto normalizedMessageId = messageId.trimmed();
    const auto normalizedAttachmentSelector = attachmentSelector.trimmed();
    const auto normalizedOutputPath = outputPath.trimmed();
    if (normalizedMessageId.isEmpty()) {
      setSyncStatus(QStringLiteral("message required"));
      return false;
    }
    if (normalizedAttachmentSelector.isEmpty()) {
      setSyncStatus(QStringLiteral("attachment required"));
      return false;
    }
    if (normalizedOutputPath.isEmpty()) {
      setSyncStatus(QStringLiteral("save location required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedMessageId, kMaxMessageIdBytes,
                                      QStringLiteral("message"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedAttachmentSelector, kMaxAttachmentSelectorBytes,
            QStringLiteral("attachment"), QStringLiteral("256 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(normalizedOutputPath, kMaxFfiPathBytes,
                                      QStringLiteral("save location"),
                                      QStringLiteral("64 KB"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_saveAttachmentJson == nullptr) {
      setSyncStatus(QStringLiteral("attachment save unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("saving attachment..."));
    runAttachmentSave(normalizedMessageId, normalizedAttachmentSelector,
                      normalizedOutputPath);
    return true;
  }

bool ChaftController::pruneBlobs() {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("operation already running"));
      return false;
    }
    if (m_pruneBlobsJson == nullptr) {
      setSyncStatus(QStringLiteral("file cleanup unavailable"));
      return false;
    }

    setSyncStatus(QStringLiteral("cleaning up files..."));
    runBlobPrune();
    return true;
  }

bool ChaftController::editMessage(const QString &messageId, const QString &text) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedMessageId = messageId.trimmed();
    const auto trimmedText = text.trimmed();
    if (normalizedMessageId.isEmpty()) {
      setSyncStatus(QStringLiteral("message required"));
      return false;
    }
    if (trimmedText.isEmpty()) {
      return false;
    }
    if (trimmedText.toUtf8().size() > kMaxMessageMarkdownBytes) {
      setSyncStatus(QStringLiteral("message is too large (max 64 KB)"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedMessageId, kMaxMessageIdBytes,
                                      QStringLiteral("message"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_editMessageJson == nullptr) {
      setSyncStatus(QStringLiteral("message editing unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("editing message..."));
    beginLocalMutation();
    if (!runMessageEdit(normalizedMessageId, trimmedText, generation)) {
      finishLocalMutation();
      setSyncStatus(QStringLiteral("Could not start saving the edit."));
      return false;
    }
    return true;
  }

bool ChaftController::deleteMessage(const QString &workspaceId, const QString &messageId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedMessageId = messageId.trimmed();
    const auto normalizedWorkspaceId = workspaceId.trimmed();
    if (normalizedMessageId.isEmpty() || normalizedWorkspaceId.isEmpty()) {
      setSyncStatus(QStringLiteral("message required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedWorkspaceId, kMaxWorkspaceIdBytes,
                                      QStringLiteral("workspace ID"),
                                      QStringLiteral("128 bytes"), &metadataError) ||
        !validateMetadataTextForWrite(normalizedMessageId, kMaxMessageIdBytes,
                                      QStringLiteral("message"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_deleteMessageJson == nullptr) {
      setSyncStatus(QStringLiteral("message deletion unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("deleting message..."));
    beginLocalMutation();
    runMessageDelete(normalizedWorkspaceId, normalizedMessageId, generation);
    return true;
  }

bool ChaftController::addReaction(const QString &messageId,
                               const QString &reaction) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedMessageId = messageId.trimmed();
    const auto normalizedReaction = reaction.trimmed();
    if (normalizedMessageId.isEmpty()) {
      setSyncStatus(QStringLiteral("message required"));
      return false;
    }
    if (normalizedReaction.isEmpty()) {
      setSyncStatus(QStringLiteral("reaction required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedMessageId, kMaxMessageIdBytes,
                                      QStringLiteral("message"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(normalizedReaction, kMaxReactionTextBytes,
                                      QStringLiteral("reaction"),
                                      QStringLiteral("64 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_addReactionJson == nullptr) {
      setSyncStatus(QStringLiteral("reactions unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("adding reaction..."));
    beginLocalMutation();
    if (runReactionAdd(normalizedMessageId, normalizedReaction, generation)) {
      return true;
    }
    finishLocalMutation();
    setSyncStatus(QStringLiteral("could not start adding reaction"));
    return false;
  }

bool ChaftController::removeReaction(const QString &messageId,
                                  const QString &reaction) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedMessageId = messageId.trimmed();
    const auto normalizedReaction = reaction.trimmed();
    if (normalizedMessageId.isEmpty()) {
      setSyncStatus(QStringLiteral("message required"));
      return false;
    }
    if (normalizedReaction.isEmpty()) {
      setSyncStatus(QStringLiteral("reaction required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedMessageId, kMaxMessageIdBytes,
                                      QStringLiteral("message"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(normalizedReaction, kMaxReactionTextBytes,
                                      QStringLiteral("reaction"),
                                      QStringLiteral("64 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_removeReactionJson == nullptr) {
      setSyncStatus(QStringLiteral("reaction removal unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("removing reaction..."));
    beginLocalMutation();
    if (runReactionRemove(normalizedMessageId, normalizedReaction, generation)) {
      return true;
    }
    finishLocalMutation();
    setSyncStatus(QStringLiteral("could not start removing reaction"));
    return false;
  }

bool ChaftController::markChannelRead(const QString &channelId) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedChannelId.isEmpty()) {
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
    if (m_markChannelReadJson == nullptr) {
      setSyncStatus(QStringLiteral("read markers unavailable"));
      return false;
    }

    const auto readGeneration = ++m_readMarkerGeneration;
    const auto writeGeneration = ++m_runtimeWriteGeneration;
    runChannelReadMark(normalizedChannelId, readGeneration, writeGeneration);
    return true;
  }

bool ChaftController::inviteMember(const QString &deviceId, const QString &role) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedDeviceId = deviceId.trimmed();
    const auto normalizedRole =
        role.trimmed().isEmpty() ? QStringLiteral("member") : role.trimmed();
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("support code"), QStringLiteral("512 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedRole, kMaxWorkspaceRoleBytes,
            QStringLiteral("workspace role"), QStringLiteral("16 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_inviteMemberJson == nullptr) {
      setSyncStatus(QStringLiteral("invite unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("creating invite..."));
    runMemberInvite(normalizedDeviceId, normalizedRole, generation);
    return true;
  }

bool ChaftController::recordWorkspaceJoinRequest(const QString &requestId,
                                              const QString &deviceId,
                                              const QString &displayName,
                                              const QString &note,
                                              const QString &sourceType,
                                              const QString &sourceInviteId,
                                              const QString &sourceDisplayName,
                                              const QString &sourceApprovalPolicy,
                                              const QString &responsePeerEndpoint) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_recordWorkspaceJoinRequestJson == nullptr) {
      setSyncStatus(QStringLiteral("access request tracking unavailable"));
      return false;
    }

    auto normalizedRequestId = requestId.trimmed();
    if (normalizedRequestId.isEmpty()) {
      normalizedRequestId = QStringLiteral("req_") +
                            QUuid::createUuid().toString(QUuid::WithoutBraces);
    }
    const auto normalizedDeviceId = deviceId.trimmed();
    const auto normalizedDisplayName = displayName.trimmed();
    const auto normalizedNote = note.trimmed();
    const auto normalizedSourceType = sourceType.trimmed();
    const auto normalizedSourceInviteId = sourceInviteId.trimmed();
    const auto normalizedSourceDisplayName = sourceDisplayName.trimmed();
    const auto normalizedSourceApprovalPolicy = sourceApprovalPolicy.trimmed();
    const auto normalizedResponsePeerEndpoint = responsePeerEndpoint.trimmed();
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code required"));
      return false;
    }
    if (normalizedDisplayName.isEmpty()) {
      setSyncStatus(QStringLiteral("name required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedRequestId, kMaxJoinRequestIdBytes,
            QStringLiteral("access request ID"), QStringLiteral("128 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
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

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("recording access request..."));
    runWorkspaceJoinRequestRecord(normalizedRequestId, normalizedDeviceId,
                                  normalizedDisplayName, normalizedNote,
                                  normalizedSourceType, normalizedSourceInviteId,
                                  normalizedSourceDisplayName,
                                  normalizedSourceApprovalPolicy,
                                  normalizedResponsePeerEndpoint,
                                  generation);
    return true;
  }

bool ChaftController::resolveWorkspaceJoinRequest(
      const QString &requestId, const QString &resolution,
      const QString &responseDeliveryPeerEndpoint) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_resolveWorkspaceJoinRequestJson == nullptr) {
      setSyncStatus(QStringLiteral("access request tracking unavailable"));
      return false;
    }

    const auto normalizedRequestId = requestId.trimmed();
    const auto normalizedResolution = resolution.trimmed();
    const auto normalizedResponseDeliveryPeerEndpoint =
        responseDeliveryPeerEndpoint.trimmed();
    if (normalizedRequestId.isEmpty()) {
      setSyncStatus(QStringLiteral("access request missing"));
      return false;
    }
    if (normalizedResolution != QStringLiteral("approved") &&
        normalizedResolution != QStringLiteral("declined") &&
        normalizedResolution != QStringLiteral("revoked")) {
      setSyncStatus(QStringLiteral("access request action unavailable"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedRequestId, kMaxJoinRequestIdBytes,
            QStringLiteral("access request ID"), QStringLiteral("128 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedResolution, kMaxWorkspaceRoleBytes,
            QStringLiteral("access request action"), QStringLiteral("16 bytes"),
            &metadataError) ||
        (!normalizedResponseDeliveryPeerEndpoint.isEmpty() &&
         !validatePeerEndpointForUse(normalizedResponseDeliveryPeerEndpoint,
                                     &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("updating access request..."));
    runWorkspaceJoinRequestResolve(normalizedRequestId, normalizedResolution,
                                   normalizedResponseDeliveryPeerEndpoint,
                                   generation);
    return true;
  }

bool ChaftController::refreshJoinRequestInbox() {
    return queueJoinRequestInboxRefresh(true);
  }

bool ChaftController::resolveWorkspaceInvite(const QString &inviteId,
                                          const QString &resolution) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (m_resolveWorkspaceInviteJson == nullptr) {
      setSyncStatus(QStringLiteral("invite tracking unavailable"));
      return false;
    }

    const auto normalizedInviteId = inviteId.trimmed();
    const auto normalizedResolution = resolution.trimmed();
    if (normalizedInviteId.isEmpty()) {
      setSyncStatus(QStringLiteral("invite missing"));
      return false;
    }
    if (normalizedResolution != QStringLiteral("revoked")) {
      setSyncStatus(QStringLiteral("invite action unavailable"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedInviteId, kMaxInviteIdBytes, QStringLiteral("invite ID"),
            QStringLiteral("128 bytes"), &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedResolution, kMaxWorkspaceRoleBytes,
            QStringLiteral("invite action"), QStringLiteral("16 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("updating invite..."));
    runWorkspaceInviteResolve(normalizedInviteId, normalizedResolution,
                              generation);
    return true;
  }

bool ChaftController::updateMemberRole(const QString &deviceId,
                                    const QString &role) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedDeviceId = deviceId.trimmed();
    const auto normalizedRole =
        role.trimmed().isEmpty() ? QStringLiteral("member") : role.trimmed();
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("person required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("person support code"), QStringLiteral("512 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedRole, kMaxWorkspaceRoleBytes,
            QStringLiteral("workspace role"), QStringLiteral("16 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_updateMemberRoleJson == nullptr) {
      setSyncStatus(QStringLiteral("role changes unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("updating role..."));
    runMemberRoleUpdate(normalizedDeviceId, normalizedRole, generation);
    return true;
  }

bool ChaftController::updateWorkspaceAccessPolicy(const QString &accessPolicy) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedAccessPolicy =
        normalizedWorkspaceAccessPolicy(accessPolicy);
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedAccessPolicy, kMaxWorkspaceAccessPolicyBytes,
            QStringLiteral("workspace access policy"), QStringLiteral("32 bytes"),
            &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_updateWorkspaceAccessPolicyJson == nullptr) {
      setSyncStatus(QStringLiteral("workspace access settings unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("updating workspace access..."));
    runWorkspaceAccessPolicyUpdate(normalizedAccessPolicy, generation);
    return true;
  }

} // namespace chaft::desktop
