#include "config/DesktopConfigStore.h"
#include "access/AccessPayloadHelpers.h"
#include "ffi/FfiJsonHelpers.h"
#include "validation/PeerEndpointValidation.h"

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileDevice>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QSaveFile>

#include <algorithm>

namespace chaft::desktop {

QString desktopConfigPath(const QString &runtimeDir) {
  if (!desktopPathWithinLimit(runtimeDir)) {
    return {};
  }
  const auto configPath =
      QDir(runtimeDir).filePath(QStringLiteral("desktop.json"));
  return desktopPathWithinLimit(configPath) ? configPath : QString();
}

QString workspaceInviteArtifactStorePath(const QString &runtimeDir) {
  if (!desktopPathWithinLimit(runtimeDir)) {
    return {};
  }
  const auto storePath =
      QDir(runtimeDir)
          .filePath(QStringLiteral("workspace-invite-artifacts.json"));
  return desktopPathWithinLimit(storePath) ? storePath : QString();
}

QJsonObject loadDesktopConfig(const QString &runtimeDir) {
  const auto configPath = desktopConfigPath(runtimeDir);
  if (configPath.isEmpty()) {
    return {};
  }
  QFile file(configPath);
  if (!file.open(QIODevice::ReadOnly)) {
    return {};
  }
  if (file.size() > kMaxDesktopConfigBytes) {
    return {};
  }

  const auto bytes = file.read(kMaxDesktopConfigBytes + 1);
  if (bytes.size() > kMaxDesktopConfigBytes) {
    return {};
  }
  const auto document = QJsonDocument::fromJson(bytes);
  if (!document.isObject()) {
    return {};
  }

  return document.object();
}

QString normalizedSelectedWorkspaceId(QString workspaceId) {
  const auto normalized = workspaceId.trimmed();
  if (normalized.isEmpty() ||
      normalized.toUtf8().size() > kMaxWorkspaceIdBytes) {
    return {};
  }
  return normalized;
}

QStringList sanitizedHiddenWorkspaceIds(const QStringList &workspaceIds) {
  constexpr qsizetype maxHiddenWorkspaces = 256;
  QStringList sanitized;
  for (const auto &rawId : workspaceIds) {
    const auto workspaceId = normalizedSelectedWorkspaceId(rawId);
    if (!workspaceId.isEmpty() && !sanitized.contains(workspaceId)) {
      sanitized.append(workspaceId);
      if (sanitized.size() == maxHiddenWorkspaces) {
        break;
      }
    }
  }
  return sanitized;
}

QString loadSelectedWorkspaceId(const QString &runtimeDir) {
  return normalizedSelectedWorkspaceId(loadDesktopConfig(runtimeDir)
                                           .value(QStringLiteral("workspaceId"))
                                           .toString());
}

QString loadDefaultPeerEndpoint(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("defaultPeerEndpoint"))
      .toString();
}

QString normalizedThemeId(QString themeId) {
  const auto normalized = themeId.trimmed();
  if (normalized.isEmpty() || normalized.toUtf8().size() > kMaxThemeIdBytes) {
    return {};
  }
  return normalized;
}

QString loadThemeId(const QString &runtimeDir) {
  return normalizedThemeId(loadDesktopConfig(runtimeDir)
                               .value(QStringLiteral("themeId"))
                               .toString());
}

QString normalizedThemeMode(QString themeMode) {
  const auto normalized = themeMode.trimmed().toLower();
  return normalized == QStringLiteral("system") ? normalized
                                                : QStringLiteral("manual");
}

QString loadThemeMode(const QString &runtimeDir) {
  return normalizedThemeMode(loadDesktopConfig(runtimeDir)
                                 .value(QStringLiteral("themeMode"))
                                 .toString());
}

QString loadDarkThemeId(const QString &runtimeDir) {
  return normalizedThemeId(loadDesktopConfig(runtimeDir)
                               .value(QStringLiteral("darkThemeId"))
                               .toString());
}

QString loadLightThemeId(const QString &runtimeDir) {
  return normalizedThemeId(loadDesktopConfig(runtimeDir)
                               .value(QStringLiteral("lightThemeId"))
                               .toString());
}

QStringList loadBackupPeerEndpoints(const QString &runtimeDir) {
  const auto values = loadDesktopConfig(runtimeDir)
                          .value(QStringLiteral("backupPeerEndpoints"))
                          .toArray();
  QStringList endpoints;
  for (const auto &value : values) {
    endpoints.append(value.toString());
  }
  return normalizedBackupPeerEndpoints(endpoints);
}

QVariantMap loadBackupPeerStatuses(const QString &runtimeDir,
                                   const QStringList &backupPeerEndpoints) {
  const auto statusObject = loadDesktopConfig(runtimeDir)
                                .value(QStringLiteral("backupPeerStatuses"))
                                .toObject();
  QVariantMap statuses;
  for (const auto &endpoint :
       normalizedBackupPeerEndpoints(backupPeerEndpoints)) {
    const auto status = sanitizeBackupPeerStatus(
        statusObject.value(endpoint).toObject().toVariantMap());
    if (!status.isEmpty()) {
      statuses.insert(endpoint, status);
    }
  }
  return statuses;
}

bool loadAutoBackupEnabled(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("autoBackupEnabled"))
      .toBool(false);
}

bool loadInspectorPinned(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("inspectorPinned"))
      .toBool(false);
}

bool loadReducedMotionEnabled(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("reducedMotionEnabled"))
      .toBool(false);
}

bool loadNotificationsEnabled(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("notificationsEnabled"))
      .toBool(true);
}

bool loadNotificationSoundEnabled(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("notificationSoundEnabled"))
      .toBool(true);
}

bool loadNotificationPreviewEnabled(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("notificationPreviewEnabled"))
      .toBool(false);
}

bool loadExternalLinkConfirmationEnabled(const QString &runtimeDir) {
  return loadDesktopConfig(runtimeDir)
      .value(QStringLiteral("externalLinkConfirmationEnabled"))
      .toBool(true);
}

QVariantMap sanitizedMutedChannels(const QVariantMap &mutedChannels) {
  QVariantMap sanitized;
  for (auto it = mutedChannels.constBegin(); it != mutedChannels.constEnd();
       ++it) {
    if (sanitized.size() >= kMaxMutedChannels) {
      break;
    }
    const auto key = it.key().trimmed();
    if (key.isEmpty() || key.toUtf8().size() > kMaxMutedChannelKeyBytes) {
      continue;
    }
    if (!it.value().toBool()) {
      continue;
    }
    sanitized.insert(key, true);
  }
  return sanitized;
}

QVariantMap loadMutedChannels(const QString &runtimeDir) {
  return sanitizedMutedChannels(loadDesktopConfig(runtimeDir)
                                    .value(QStringLiteral("mutedChannels"))
                                    .toObject()
                                    .toVariantMap());
}

QVariantMap loadLegacyComposerDrafts(const QString &runtimeDir) {
  const auto drafts = loadDesktopConfig(runtimeDir)
                          .value(QStringLiteral("composerDrafts"))
                          .toObject()
                          .toVariantMap();
  QVariantMap sanitized;
  for (auto it = drafts.constBegin(); it != drafts.constEnd(); ++it) {
    const auto key = it.key().trimmed();
    if (key.indexOf(QStringLiteral("::")) <= 0) {
      continue;
    }
    const auto draft = it.value().toString();
    if (draft.trimmed().isEmpty()) {
      continue;
    }
    sanitized.insert(key, draft);
  }
  return sanitized;
}

QVariantMap sanitizedKeyKitReminders(const QVariantMap &reminders) {
  QVariantMap sanitized;
  for (auto it = reminders.constBegin(); it != reminders.constEnd(); ++it) {
    if (sanitized.size() >= kMaxKeyKitReminders) {
      break;
    }
    const auto workspaceId = it.key().trimmed();
    if (workspaceId.isEmpty() ||
        workspaceId.toUtf8().size() > kMaxWorkspaceIdBytes ||
        !it.value().toBool()) {
      continue;
    }
    sanitized.insert(workspaceId, true);
  }
  return sanitized;
}

QVariantMap loadKeyKitReminders(const QString &runtimeDir) {
  return sanitizedKeyKitReminders(
      loadDesktopConfig(runtimeDir)
          .value(QStringLiteral("keyKitReminders"))
          .toObject()
          .toVariantMap());
}

QString sanitizedPendingJoinRequestText(const QVariantMap &request,
                                        const QString &field,
                                        qsizetype maxBytes) {
  const auto value = request.value(field).toString().trimmed();
  if (value.isEmpty() || value.toUtf8().size() > maxBytes) {
    return {};
  }
  return value;
}

QVariantMap sanitizedPendingJoinRequests(const QVariantMap &requests) {
  QVariantMap sanitized;
  for (auto it = requests.constBegin(); it != requests.constEnd(); ++it) {
    if (sanitized.size() >= kMaxPendingJoinRequests) {
      break;
    }
    const auto key = it.key().trimmed();
    if (key.isEmpty() ||
        key.toUtf8().size() > kMaxPendingJoinRequestKeyBytes) {
      continue;
    }
    const auto request = it.value().toMap();
    const auto requestId = sanitizedPendingJoinRequestText(
        request, QStringLiteral("requestId"), kMaxJoinRequestIdBytes);
    const auto workspaceId =
        sanitizedPendingJoinRequestText(request, QStringLiteral("workspaceId"),
                                        kMaxWorkspaceIdBytes);
    const auto workspaceName = sanitizedPendingJoinRequestText(
        request, QStringLiteral("workspaceName"), kMaxWorkspaceNameBytes);
    const auto displayName = sanitizedPendingJoinRequestText(
        request, QStringLiteral("displayName"), kMaxDeviceDisplayNameBytes);
    auto avatarId = sanitizedPendingJoinRequestText(
        request, QStringLiteral("avatarId"), kMaxAvatarIdBytes);
    if (!avatarId.isEmpty() && !isValidAvatarId(avatarId)) {
      avatarId.clear();
    }
    const auto deliveryDisplayName = sanitizedPendingJoinRequestText(
        request, QStringLiteral("deliveryDisplayName"),
        kMaxDeviceDisplayNameBytes);
    const auto deliveryDeviceId = sanitizedPendingJoinRequestText(
        request, QStringLiteral("deliveryDeviceId"), kMaxDeviceIdReferenceBytes);
    const auto deliveryPeerEndpoint = sanitizedPendingJoinRequestText(
        request, QStringLiteral("deliveryPeerEndpoint"), kMaxPeerEndpointBytes);
    const auto sourceType = sanitizedPendingJoinRequestText(
        request, QStringLiteral("sourceType"), kMaxWorkspaceAccessPolicyBytes);
    const auto sourceInviteId = sanitizedPendingJoinRequestText(
        request, QStringLiteral("sourceInviteId"), kMaxInviteIdBytes);
    const auto sourceDisplayName = sanitizedPendingJoinRequestText(
        request, QStringLiteral("sourceDisplayName"),
        kMaxDeviceDisplayNameBytes);
    const auto sourceApprovalPolicy = sanitizedPendingJoinRequestText(
        request, QStringLiteral("sourceApprovalPolicy"),
        kMaxInviteApprovalPolicyBytes);
    const auto status = sanitizedPendingJoinRequestText(
        request, QStringLiteral("status"), kMaxWorkspaceAccessPolicyBytes);
    const auto createdAt = sanitizedPendingJoinRequestText(
        request, QStringLiteral("createdAt"), kMaxBackupPeerStatusTimestampBytes);
    const auto sentAt = sanitizedPendingJoinRequestText(
        request, QStringLiteral("sentAt"), kMaxBackupPeerStatusTimestampBytes);
    const auto lastAttemptAt = sanitizedPendingJoinRequestText(
        request, QStringLiteral("lastAttemptAt"),
        kMaxBackupPeerStatusTimestampBytes);
    const auto resolvedAt = sanitizedPendingJoinRequestText(
        request, QStringLiteral("resolvedAt"),
        kMaxBackupPeerStatusTimestampBytes);
    const auto error = sanitizedPendingJoinRequestText(
        request, QStringLiteral("error"), kMaxBackupPeerStatusMessageBytes);
    const auto artifact = request.value(QStringLiteral("artifact")).toString();
    if ((workspaceId.isEmpty() && requestId.isEmpty()) ||
        artifact.trimmed().isEmpty() ||
        artifact.toUtf8().size() > kMaxPendingJoinRequestArtifactBytes) {
      continue;
    }

    QVariantMap row;
    if (!requestId.isEmpty()) {
      row.insert(QStringLiteral("requestId"), requestId);
    }
    if (!workspaceId.isEmpty()) {
      row.insert(QStringLiteral("workspaceId"), workspaceId);
    }
    if (!workspaceName.isEmpty()) {
      row.insert(QStringLiteral("workspaceName"), workspaceName);
    }
    if (!displayName.isEmpty()) {
      row.insert(QStringLiteral("displayName"), displayName);
    }
    if (!avatarId.isEmpty()) {
      row.insert(QStringLiteral("avatarId"), avatarId);
    }
    if (!deliveryDisplayName.isEmpty()) {
      row.insert(QStringLiteral("deliveryDisplayName"), deliveryDisplayName);
    }
    if (!deliveryDeviceId.isEmpty()) {
      row.insert(QStringLiteral("deliveryDeviceId"), deliveryDeviceId);
    }
    if (!deliveryPeerEndpoint.isEmpty()) {
      row.insert(QStringLiteral("deliveryPeerEndpoint"), deliveryPeerEndpoint);
    }
    if (!sourceType.isEmpty()) {
      row.insert(QStringLiteral("sourceType"), sourceType);
    }
    if (!sourceInviteId.isEmpty()) {
      row.insert(QStringLiteral("sourceInviteId"), sourceInviteId);
    }
    const auto autoJoin = request.value(QStringLiteral("autoJoin"));
    if (sourceType == QStringLiteral("invite_claim") &&
        autoJoin.metaType().id() == QMetaType::Bool && autoJoin.toBool()) {
      row.insert(QStringLiteral("autoJoin"), true);
    }
    if (!sourceDisplayName.isEmpty()) {
      row.insert(QStringLiteral("sourceDisplayName"), sourceDisplayName);
    }
    if (!sourceApprovalPolicy.isEmpty()) {
      row.insert(QStringLiteral("sourceApprovalPolicy"), sourceApprovalPolicy);
    }
    const bool invalidDenial =
        isVerifiedInviteDenialStatus(status) && (sourceType != QStringLiteral("invite_claim") ||
            sourceInviteId.isEmpty() || workspaceId.isEmpty() || requestId.isEmpty());
    const auto normalizedStatus =
        invalidDenial || status == QStringLiteral("approved") ||
                status == QStringLiteral("declined") ||
                status == QStringLiteral("closed")
            ? QStringLiteral("unverified_response")
            : (status.isEmpty() ? QStringLiteral("waiting_for_admin") : status);
    row.insert(QStringLiteral("status"), normalizedStatus);
    if (request.value(QStringLiteral("reminderHidden")).toBool()) {
      row.insert(QStringLiteral("reminderHidden"), true);
    }
    if (!createdAt.isEmpty()) {
      row.insert(QStringLiteral("createdAt"), createdAt);
    }
    if (!sentAt.isEmpty()) {
      row.insert(QStringLiteral("sentAt"), sentAt);
    }
    if (!lastAttemptAt.isEmpty()) {
      row.insert(QStringLiteral("lastAttemptAt"), lastAttemptAt);
    }
    if (!resolvedAt.isEmpty()) {
      row.insert(QStringLiteral("resolvedAt"), resolvedAt);
    }
    if (!error.isEmpty()) {
      row.insert(QStringLiteral("error"), error);
    } else if (normalizedStatus == QStringLiteral("unverified_response")) {
      row.insert(QStringLiteral("error"),
                 QStringLiteral("An unsigned response was received. Confirm "
                                "it with a workspace admin before resending "
                                "this request."));
    }
    row.insert(QStringLiteral("artifact"), artifact.trimmed());
    sanitized.insert(key, row);
  }
  return sanitized;
}

QVariantMap loadPendingJoinRequests(const QString &runtimeDir) {
  return sanitizedPendingJoinRequests(
      loadDesktopConfig(runtimeDir)
          .value(QStringLiteral("pendingJoinRequests"))
          .toObject()
          .toVariantMap());
}

QVariantMap sanitizedWorkspaceInviteArtifacts(const QVariantMap &artifacts) {
  QVariantMap sanitized;
  const auto now = QDateTime::currentDateTimeUtc();
  for (auto it = artifacts.constBegin(); it != artifacts.constEnd(); ++it) {
    const auto inviteId = it.key().trimmed();
    const auto artifactText = it.value().toString().trimmed();
    if (inviteId.isEmpty() ||
        inviteId.toUtf8().size() > kMaxWorkspaceInviteArtifactKeyBytes ||
        artifactText.isEmpty() ||
        artifactText.toUtf8().size() > kMaxWorkspaceInviteArtifactBytes) {
      continue;
    }
    QJsonParseError parseError;
    const auto document =
        QJsonDocument::fromJson(artifactText.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
      continue;
    }
    const auto artifact = document.object();
    const auto expiresAtText =
        artifact.value(QStringLiteral("expiresAt")).toString().trimmed();
    const auto expiresAt =
        expiresAtText.isEmpty()
            ? QDateTime()
            : QDateTime::fromString(expiresAtText, Qt::ISODate);
    if (artifact.value(QStringLiteral("kind")).toString() !=
            QStringLiteral("chaft.workspace-invite.v2") ||
        artifact.value(QStringLiteral("schemaVersion")).toInt() != 2 ||
        artifact.value(QStringLiteral("inviteId")).toString().trimmed() !=
            inviteId ||
        artifact.value(QStringLiteral("workspaceId"))
            .toString()
            .trimmed()
            .isEmpty() ||
        artifact.value(QStringLiteral("capabilitySecret"))
            .toString()
            .trimmed()
            .isEmpty() ||
        (!expiresAtText.isEmpty() &&
         (!expiresAt.isValid() || expiresAt.toUTC() <= now))) {
      continue;
    }
    sanitized.insert(inviteId, artifactText);
  }
  return sanitized;
}

DedicatedWorkspaceInviteArtifactStoreLoad
loadDedicatedWorkspaceInviteArtifactStore(const QString &runtimeDir) {
  DedicatedWorkspaceInviteArtifactStoreLoad result;
  const auto storePath = workspaceInviteArtifactStorePath(runtimeDir);
  if (storePath.isEmpty()) {
    result.storeCanBeRewritten = false;
    return result;
  }

  const QFileInfo storeInfo(storePath);
  if (!storeInfo.exists()) {
    return result;
  }
  result.storePresent = true;
  if (!storeInfo.isFile() || storeInfo.isSymLink()) {
    result.storeCanBeRewritten = false;
    return result;
  }

  const auto ownerOnlyPermissions = QFileDevice::Permissions(
      QFileDevice::ReadOwner | QFileDevice::WriteOwner);
  if (!QFile::setPermissions(storePath, ownerOnlyPermissions)) {
    result.storeCanBeRewritten = false;
    return result;
  }

  QFile file(storePath);
  if (!file.open(QIODevice::ReadOnly) ||
      file.size() > kMaxWorkspaceInviteArtifactStoreBytes) {
    result.storeCanBeRewritten = false;
    return result;
  }
  const auto bytes = file.read(kMaxWorkspaceInviteArtifactStoreBytes + 1);
  if (bytes.size() > kMaxWorkspaceInviteArtifactStoreBytes) {
    result.storeCanBeRewritten = false;
    return result;
  }

  QJsonParseError parseError;
  const auto document = QJsonDocument::fromJson(bytes, &parseError);
  if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
    result.storeCanBeRewritten = false;
    return result;
  }
  const auto root = document.object();
  if (root.value(QStringLiteral("schemaVersion")).toInt() !=
          kWorkspaceInviteArtifactStoreSchemaVersion ||
      !root.value(QStringLiteral("artifacts")).isObject()) {
    result.storeCanBeRewritten = false;
    return result;
  }

  QVariantMap candidates;
  const auto storedArtifacts =
      root.value(QStringLiteral("artifacts")).toObject();
  for (auto it = storedArtifacts.constBegin(); it != storedArtifacts.constEnd();
       ++it) {
    if (it.value().isObject()) {
      candidates.insert(it.key(),
                        QString::fromUtf8(QJsonDocument(it.value().toObject())
                                              .toJson(QJsonDocument::Compact)));
    } else if (it.value().isString()) {
      candidates.insert(it.key(), it.value().toString());
    }
  }
  result.artifacts = sanitizedWorkspaceInviteArtifacts(candidates);
  return result;
}

QByteArray workspaceInviteArtifactStoreBytes(const QVariantMap &artifacts) {
  QJsonObject storedArtifacts;
  for (auto it = artifacts.constBegin(); it != artifacts.constEnd(); ++it) {
    QJsonParseError parseError;
    const auto document =
        QJsonDocument::fromJson(it.value().toString().toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
      return {};
    }
    storedArtifacts.insert(it.key(), document.object());
  }

  QJsonObject root;
  root.insert(QStringLiteral("schemaVersion"),
              kWorkspaceInviteArtifactStoreSchemaVersion);
  root.insert(QStringLiteral("artifacts"), storedArtifacts);
  return QJsonDocument(root).toJson(QJsonDocument::Compact);
}

bool saveWorkspaceInviteArtifacts(const QString &runtimeDir,
                                  const QVariantMap &artifacts) {
  const auto storePath = workspaceInviteArtifactStorePath(runtimeDir);
  if (storePath.isEmpty() || !QDir().mkpath(runtimeDir)) {
    return false;
  }
  const QFileInfo existingStore(storePath);
  if (existingStore.exists() &&
      (!existingStore.isFile() || existingStore.isSymLink())) {
    return false;
  }

  const auto sanitized = sanitizedWorkspaceInviteArtifacts(artifacts);
  if (sanitized != artifacts) {
    return false;
  }
  const auto bytes = workspaceInviteArtifactStoreBytes(sanitized);
  if (bytes.isEmpty() || bytes.size() > kMaxWorkspaceInviteArtifactStoreBytes) {
    return false;
  }

  const auto ownerOnlyPermissions = QFileDevice::Permissions(
      QFileDevice::ReadOwner | QFileDevice::WriteOwner);
  QSaveFile file(storePath);
  if (!file.open(QIODevice::WriteOnly) ||
      !file.setPermissions(ownerOnlyPermissions)) {
    file.cancelWriting();
    return false;
  }
  if (file.write(bytes) != static_cast<qint64>(bytes.size())) {
    file.cancelWriting();
    return false;
  }
  if (!file.commit()) {
    return false;
  }
  return QFile::setPermissions(storePath, ownerOnlyPermissions);
}

WorkspaceInviteArtifactLoadResult
loadWorkspaceInviteArtifacts(const QString &runtimeDir) {
  WorkspaceInviteArtifactLoadResult result;
  const auto desktopConfig = loadDesktopConfig(runtimeDir);
  result.legacyArtifactsPresent =
      desktopConfig.contains(QStringLiteral("workspaceInviteArtifacts"));
  auto merged = sanitizedWorkspaceInviteArtifacts(
      desktopConfig.value(QStringLiteral("workspaceInviteArtifacts"))
          .toObject()
          .toVariantMap());

  const auto dedicated = loadDedicatedWorkspaceInviteArtifactStore(runtimeDir);
  result.dedicatedStorePresent = dedicated.storePresent;
  result.dedicatedStoreCanBeRewritten = dedicated.storeCanBeRewritten;
  for (auto it = dedicated.artifacts.constBegin();
       it != dedicated.artifacts.constEnd(); ++it) {
    merged.insert(it.key(), it.value());
  }
  result.artifacts = sanitizedWorkspaceInviteArtifacts(merged);
  return result;
}

QVariantMap sanitizedWindowGeometry(const QVariantMap &geometry) {
  QVariantMap sanitized;
  const auto width = geometry.value(QStringLiteral("width")).toInt(0);
  const auto height = geometry.value(QStringLiteral("height")).toInt(0);
  if (width >= kMinDesktopWindowWidth && width <= kMaxDesktopWindowWidth) {
    sanitized.insert(QStringLiteral("width"), width);
  }
  if (height >= kMinDesktopWindowHeight && height <= kMaxDesktopWindowHeight) {
    sanitized.insert(QStringLiteral("height"), height);
  }
  if (geometry.contains(QStringLiteral("x")) &&
      geometry.contains(QStringLiteral("y"))) {
    bool xOk = false;
    bool yOk = false;
    const auto x = geometry.value(QStringLiteral("x")).toInt(&xOk);
    const auto y = geometry.value(QStringLiteral("y")).toInt(&yOk);
    if (xOk && yOk && x >= -16384 && x <= 16384 && y >= -16384 && y <= 16384) {
      sanitized.insert(QStringLiteral("x"), x);
      sanitized.insert(QStringLiteral("y"), y);
    }
  }
  return sanitized;
}

QVariantMap loadWindowGeometry(const QString &runtimeDir) {
  return sanitizedWindowGeometry(loadDesktopConfig(runtimeDir)
                                     .value(QStringLiteral("windowGeometry"))
                                     .toObject()
                                     .toVariantMap());
}

QVariantMap sanitizedDefaultPeerEndpointsByWorkspace(const QVariantMap &endpoints) {
  QVariantMap sanitized;
  for (auto it = endpoints.constBegin(); it != endpoints.constEnd(); ++it) {
    const auto workspaceId = normalizedSelectedWorkspaceId(it.key());
    const auto endpoint = it.value().toString().trimmed();
    if (workspaceId.isEmpty() || endpoint.isEmpty() ||
        endpoint.toUtf8().size() > kMaxPeerEndpointBytes) {
      continue;
    }
    sanitized.insert(workspaceId, endpoint);
  }
  return sanitized;
}

QVariantMap sanitizedPendingFirstHistory(const QVariantMap &reminders) {
  QVariantMap sanitized;
  for (auto it = reminders.constBegin(); it != reminders.constEnd(); ++it) {
    const auto workspaceId = normalizedSelectedWorkspaceId(it.key());
    const auto row = it.value().toMap();
    const auto source = row.value(QStringLiteral("source")).toString();
    if (workspaceId.isEmpty() ||
        (source != QStringLiteral("access") &&
         source != QStringLiteral("recovery"))) {
      continue;
    }
    QVariantMap entry{{QStringLiteral("source"), source}};
    if (source == QStringLiteral("recovery")) {
      bool valid = false;
      const auto count =
          row.value(QStringLiteral("privateRoomCount")).toInt(&valid);
      if (valid && count >= 0) {
        entry.insert(QStringLiteral("privateRoomCount"), count);
      }
    } else {
      const auto now = QDateTime::currentMSecsSinceEpoch();
      const auto rawRoutes = row.value(QStringLiteral("bootstrapRoutes")).toList();
      QVariantList routes;
      QStringList seen;
      QString validationError;
      for (const auto &rawRoute : rawRoutes) {
        if (routes.size() == 4) {
          break;
        }
        const auto route = rawRoute.toMap();
        const auto endpoint = route.value(QStringLiteral("endpoint")).toString().trimmed();
        const auto expires = route.value(QStringLiteral("expiresAtMs")).toLongLong();
        if (expires <= now || seen.contains(endpoint) ||
            !validatePeerEndpointForUse(endpoint, &validationError)) {
          continue;
        }
        routes.append(QVariantMap{{QStringLiteral("endpoint"), endpoint},
                                  {QStringLiteral("expiresAtMs"), expires}});
        seen.append(endpoint);
      }
      if (!routes.isEmpty()) {
        entry.insert(QStringLiteral("bootstrapRoutes"), routes);
      }
      const auto primary = row.value(QStringLiteral("primaryEndpoint")).toString().trimmed();
      if (validatePeerEndpointForUse(primary, &validationError)) {
        entry.insert(QStringLiteral("primaryEndpoint"), primary);
      }
    }
    sanitized.insert(workspaceId, entry);
  }
  return sanitized;
}

QVariantMap sanitizedPrivateRoomHistoryRecovery(const QVariantMap &recoveries) {
  constexpr qsizetype maxRecoveries = 128;
  QVariantMap sanitized;
  for (auto it = recoveries.cbegin(); it != recoveries.cend() && sanitized.size() < maxRecoveries;
       ++it) {
    const auto ids = it.key().split(QStringLiteral("::"));
    const auto phase = it.value().toString();
    if (ids.size() == 2 && !normalizedSelectedWorkspaceId(ids[0]).isEmpty() &&
        !ids[1].isEmpty() && ids[1].toUtf8().size() <= kMaxChannelIdBytes &&
        (phase == QStringLiteral("address_requested") || phase == QStringLiteral("retry"))) {
      sanitized.insert(it.key(), phase);
    }
  }
  return sanitized;
}

QVariantMap sanitizedRecentMessageSharing(const QVariantMap &messages) {
  constexpr qsizetype maxRecentMessages = 96;
  QList<QPair<QString, QVariantMap>> rows;
  for (auto it = messages.constBegin(); it != messages.constEnd(); ++it) {
    if (!isCanonicalEventId(it.key())) {
      continue;
    }
    const auto row = it.value().toMap();
    const auto workspaceId = normalizedSelectedWorkspaceId(
        row.value(QStringLiteral("workspaceId")).toString());
    const auto savedAt = row.value(QStringLiteral("savedAtMs")).toLongLong();
    if (workspaceId.isEmpty() || savedAt <= 0) {
      continue;
    }
    QVariantMap receipt{{QStringLiteral("workspaceId"), workspaceId},
                        {QStringLiteral("savedAtMs"), savedAt},
                        {QStringLiteral("sharedWithPeer"),
                         row.value(QStringLiteral("sharedWithPeer")).toBool()}};
    const auto channelId = row.value(QStringLiteral("channelId")).toString();
    const auto messageId = row.value(QStringLiteral("messageId")).toString();
    const auto authorDeviceId = row.value(QStringLiteral("authorDeviceId")).toString();
    if (!authorDeviceId.isEmpty() && authorDeviceId.toUtf8().size() <= kMaxDeviceIdReferenceBytes
        && !authorDeviceId.contains(QChar::Null)) {
      receipt.insert(QStringLiteral("authorDeviceId"), authorDeviceId);
    }
    if (!channelId.isEmpty() && !messageId.isEmpty()
        && channelId.toUtf8().size() <= kMaxChannelIdBytes && !channelId.contains(QChar::Null)
        && messageId.toUtf8().size() <= kMaxMessageIdBytes && !messageId.contains(QChar::Null)) {
      receipt.insert(QStringLiteral("channelId"), channelId);
      receipt.insert(QStringLiteral("messageId"), messageId);
      if (row.value(QStringLiteral("isEdit")).toBool()) {
        receipt.insert(QStringLiteral("isEdit"), true);
      }
    }
    rows.append({it.key(), receipt});
  }
  std::stable_sort(rows.begin(), rows.end(), [](const auto &left, const auto &right) {
    return left.second.value(QStringLiteral("savedAtMs")).toLongLong()
         > right.second.value(QStringLiteral("savedAtMs")).toLongLong();
  });
  QVariantMap sanitized;
  for (qsizetype index = 0; index < std::min(rows.size(), maxRecentMessages); ++index) {
    const auto &row = rows.at(index);
    sanitized.insert(row.first, row.second);
  }
  return sanitized;
}

QVariantMap sanitizedRoomActivityPreferences(const QVariantMap &preferences) {
  QVariantMap sanitized;
  constexpr qsizetype maxSavedRooms = 128;
  for (auto it = preferences.cbegin();
       it != preferences.cend() && sanitized.size() < maxSavedRooms; ++it) {
    const auto ids = it.key().split(QStringLiteral("::"));
    if (ids.size() != 2 || normalizedSelectedWorkspaceId(ids[0]).isEmpty()
        || ids[1].isEmpty() || ids[1].toUtf8().size() > kMaxChannelIdBytes) {
      continue;
    }
    const auto flags = it.value().toMap();
    QVariantMap room;
    for (const auto &key : {QStringLiteral("favorite"), QStringLiteral("markedUnread")}) {
      if (flags.value(key).toBool()) {
        room.insert(key, true);
      }
    }
    if (!room.isEmpty()) {
      sanitized.insert(it.key(), room);
    }
  }
  return sanitized;
}

int normalizedDesktopTextSizePercent(int value) {
  return value == 112 || value == 125 ? value : 100;
}

bool saveDesktopConfig(const QString &runtimeDir, const QString &workspaceId,
                       const QString &defaultPeerEndpoint,
                       const QVariantMap &defaultPeerEndpointsByWorkspace,
                       const QStringList &backupPeerEndpoints,
                       const QVariantMap &backupPeerStatuses,
                       bool autoBackupEnabled, const QString &themeId,
                       const QString &themeMode, const QString &darkThemeId,
                       const QString &lightThemeId, bool inspectorPinned,
                       bool reducedMotionEnabled,
                       bool notificationsEnabled,
                       bool notificationSoundEnabled,
                       bool notificationPreviewEnabled,
                       bool externalLinkConfirmationEnabled,
                       const QVariantMap &mutedChannels,
                       bool removeLegacyComposerDrafts,
                       const QVariantMap &keyKitReminders,
                       const QVariantMap &pendingJoinRequests,
                       const QVariantMap &windowGeometry,
                       const QVariantMap &pendingFirstHistory,
                       bool automaticSyncEnabled,
                       bool incomingPeerConnectionsAllowed,
                       const QVariantMap &recentMessageSharing, int textSizePercent,
                       const QVariantMap &privateRoomHistoryRecovery,
                       const QVariantMap &roomActivityPreferences,
                       const QStringList &hiddenWorkspaceIds) {
  const auto configPath = desktopConfigPath(runtimeDir);
  if (configPath.isEmpty()) {
    return false;
  }
  if (!QDir().mkpath(runtimeDir)) {
    return false;
  }

  // Preserve unknown forward-compatible keys written by newer releases while
  // rewriting all known settings deterministically.
  QJsonObject config = loadDesktopConfig(runtimeDir);
  static const QStringList kKnownDesktopConfigKeys = {
      QStringLiteral("schemaVersion"),
      QStringLiteral("workspaceId"),
      QStringLiteral("defaultPeerEndpoint"),
      QStringLiteral("defaultPeerEndpoints"),
      QStringLiteral("backupPeerEndpoints"),
      QStringLiteral("backupPeerStatuses"),
      QStringLiteral("autoBackupEnabled"),
      QStringLiteral("automaticSyncEnabled"),
      QStringLiteral("incomingPeerConnectionsAllowed"),
      QStringLiteral("themeId"),
      QStringLiteral("themeMode"),
      QStringLiteral("darkThemeId"),
      QStringLiteral("lightThemeId"),
      QStringLiteral("inspectorPinned"),
      QStringLiteral("reducedMotionEnabled"),
      QStringLiteral("textSizePercent"),
      QStringLiteral("notificationsEnabled"),
      QStringLiteral("notificationSoundEnabled"),
      QStringLiteral("notificationPreviewEnabled"),
      QStringLiteral("externalLinkConfirmationEnabled"),
      QStringLiteral("mutedChannels"),
      QStringLiteral("keyKitReminders"),
      QStringLiteral("pendingJoinRequests"),
      QStringLiteral("pendingFirstHistory"),
      QStringLiteral("privateRoomHistoryRecovery"),
      QStringLiteral("roomActivityPreferences"),
      QStringLiteral("hiddenWorkspaceIds"),
      QStringLiteral("recentMessageSharing"),
      QStringLiteral("workspaceInviteArtifacts"),
      QStringLiteral("windowGeometry"),
  };
  for (const auto &knownKey : kKnownDesktopConfigKeys) {
    config.remove(knownKey);
  }
  config.insert(QStringLiteral("schemaVersion"), kDesktopConfigSchemaVersion);
  if (!workspaceId.isEmpty()) {
    config.insert(QStringLiteral("workspaceId"), workspaceId);
  }
  if (!defaultPeerEndpoint.isEmpty()) {
    config.insert(QStringLiteral("defaultPeerEndpoint"), defaultPeerEndpoint);
  }
  if (!automaticSyncEnabled) {
    config.insert(QStringLiteral("automaticSyncEnabled"), false);
  }
  if (!incomingPeerConnectionsAllowed) {
    config.insert(QStringLiteral("incomingPeerConnectionsAllowed"), false);
  }
  const auto sanitizedWorkspaceEndpoints =
      sanitizedDefaultPeerEndpointsByWorkspace(defaultPeerEndpointsByWorkspace);
  if (!sanitizedWorkspaceEndpoints.isEmpty()) {
    config.insert(QStringLiteral("defaultPeerEndpoints"),
                  QJsonObject::fromVariantMap(sanitizedWorkspaceEndpoints));
  }
  const auto normalizedBackupPeers =
      normalizedBackupPeerEndpoints(backupPeerEndpoints);
  if (!normalizedBackupPeers.isEmpty()) {
    QJsonArray backupPeers;
    for (const auto &endpoint : normalizedBackupPeers) {
      backupPeers.append(endpoint);
    }
    config.insert(QStringLiteral("backupPeerEndpoints"), backupPeers);
  }
  const auto prunedBackupPeerStatuses =
      pruneBackupPeerStatuses(backupPeerStatuses, normalizedBackupPeers);
  if (!prunedBackupPeerStatuses.isEmpty()) {
    config.insert(QStringLiteral("backupPeerStatuses"),
                  QJsonObject::fromVariantMap(prunedBackupPeerStatuses));
  }
  if (autoBackupEnabled) {
    config.insert(QStringLiteral("autoBackupEnabled"), autoBackupEnabled);
  }
  const auto normalizedTheme = normalizedThemeId(themeId);
  if (!normalizedTheme.isEmpty()) {
    config.insert(QStringLiteral("themeId"), normalizedTheme);
  }
  if (normalizedThemeMode(themeMode) == QStringLiteral("system")) {
    config.insert(QStringLiteral("themeMode"), QStringLiteral("system"));
  }
  const auto normalizedDarkTheme = normalizedThemeId(darkThemeId);
  if (!normalizedDarkTheme.isEmpty()) {
    config.insert(QStringLiteral("darkThemeId"), normalizedDarkTheme);
  }
  const auto normalizedLightTheme = normalizedThemeId(lightThemeId);
  if (!normalizedLightTheme.isEmpty()) {
    config.insert(QStringLiteral("lightThemeId"), normalizedLightTheme);
  }
  if (inspectorPinned) {
    config.insert(QStringLiteral("inspectorPinned"), inspectorPinned);
  }
  if (reducedMotionEnabled) {
    config.insert(QStringLiteral("reducedMotionEnabled"), reducedMotionEnabled);
  }
  if (!notificationsEnabled) {
    config.insert(QStringLiteral("notificationsEnabled"), notificationsEnabled);
  }
  if (!notificationSoundEnabled) {
    config.insert(QStringLiteral("notificationSoundEnabled"),
                  notificationSoundEnabled);
  }
  if (notificationPreviewEnabled) {
    config.insert(QStringLiteral("notificationPreviewEnabled"),
                  notificationPreviewEnabled);
  }
  if (!externalLinkConfirmationEnabled) {
    config.insert(QStringLiteral("externalLinkConfirmationEnabled"),
                  externalLinkConfirmationEnabled);
  }
  const auto sanitizedMuted = sanitizedMutedChannels(mutedChannels);
  if (!sanitizedMuted.isEmpty()) {
    config.insert(QStringLiteral("mutedChannels"),
                  QJsonObject::fromVariantMap(sanitizedMuted));
  }
  if (removeLegacyComposerDrafts) {
    config.remove(QStringLiteral("composerDrafts"));
  }
  const auto sanitizedReminders =
      sanitizedKeyKitReminders(keyKitReminders);
  if (!sanitizedReminders.isEmpty()) {
    config.insert(QStringLiteral("keyKitReminders"),
                  QJsonObject::fromVariantMap(sanitizedReminders));
  }
  const auto sanitizedRequests =
      sanitizedPendingJoinRequests(pendingJoinRequests);
  if (!sanitizedRequests.isEmpty()) {
    config.insert(QStringLiteral("pendingJoinRequests"),
                  QJsonObject::fromVariantMap(sanitizedRequests));
  }
  const auto sanitizedHistory = sanitizedPendingFirstHistory(pendingFirstHistory);
  if (!sanitizedHistory.isEmpty()) {
    config.insert(QStringLiteral("pendingFirstHistory"),
                  QJsonObject::fromVariantMap(sanitizedHistory));
  }
  if (const auto size = normalizedDesktopTextSizePercent(textSizePercent); size != 100) {
    config.insert(QStringLiteral("textSizePercent"), size);
  }
  const auto sanitizedRoomRecovery = sanitizedPrivateRoomHistoryRecovery(privateRoomHistoryRecovery);
  if (!sanitizedRoomRecovery.isEmpty()) {
    config.insert(QStringLiteral("privateRoomHistoryRecovery"),
                  QJsonObject::fromVariantMap(sanitizedRoomRecovery));
  }
  const auto sanitizedActivity = sanitizedRoomActivityPreferences(roomActivityPreferences);
  if (!sanitizedActivity.isEmpty()) {
    config.insert(QStringLiteral("roomActivityPreferences"),
                  QJsonObject::fromVariantMap(sanitizedActivity));
  }
  const auto sanitizedHidden = sanitizedHiddenWorkspaceIds(hiddenWorkspaceIds);
  if (!sanitizedHidden.isEmpty()) {
    config.insert(QStringLiteral("hiddenWorkspaceIds"),
                  QJsonArray::fromStringList(sanitizedHidden));
  }
  const auto sanitizedSharing = sanitizedRecentMessageSharing(recentMessageSharing);
  if (!sanitizedSharing.isEmpty()) {
    config.insert(QStringLiteral("recentMessageSharing"),
                  QJsonObject::fromVariantMap(sanitizedSharing));
  }
  const auto sanitizedGeometry = sanitizedWindowGeometry(windowGeometry);
  if (!sanitizedGeometry.isEmpty()) {
    config.insert(QStringLiteral("windowGeometry"),
                  QJsonObject::fromVariantMap(sanitizedGeometry));
  }

  const auto bytes = QJsonDocument(config).toJson(QJsonDocument::Indented);
  if (bytes.size() > kMaxDesktopConfigBytes) {
    return false;
  }

  QSaveFile file(configPath);
  if (!file.open(QIODevice::WriteOnly)) {
    return false;
  }
  if (!file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner)) {
    file.cancelWriting();
    return false;
  }
  if (file.write(bytes) != static_cast<qint64>(bytes.size())) {
    file.cancelWriting();
    return false;
  }
  if (!file.commit()) {
    return false;
  }
  return QFile::setPermissions(configPath,
                               QFileDevice::ReadOwner |
                                   QFileDevice::WriteOwner);
}

DesktopConfigSnapshot loadDesktopConfigSnapshot(const QString &runtimeDir) {
  DesktopConfigSnapshot snapshot;
  const auto config = loadDesktopConfig(runtimeDir);
  snapshot.schemaVersion = config.value(QStringLiteral("schemaVersion"))
                               .toInt(kDesktopConfigSchemaVersion);
  snapshot.workspaceId = normalizedSelectedWorkspaceId(
      config.value(QStringLiteral("workspaceId")).toString());
  snapshot.defaultPeerEndpoint =
      config.value(QStringLiteral("defaultPeerEndpoint")).toString();
  snapshot.defaultPeerEndpointsByWorkspace =
      sanitizedDefaultPeerEndpointsByWorkspace(
          config.value(QStringLiteral("defaultPeerEndpoints"))
              .toObject()
              .toVariantMap());

  QStringList rawBackupPeers;
  const auto backupValues =
      config.value(QStringLiteral("backupPeerEndpoints")).toArray();
  for (const auto &value : backupValues) {
    rawBackupPeers.append(value.toString());
  }
  snapshot.backupPeerEndpoints = normalizedBackupPeerEndpoints(rawBackupPeers);

  const auto statusObject =
      config.value(QStringLiteral("backupPeerStatuses")).toObject();
  for (const auto &endpoint : snapshot.backupPeerEndpoints) {
    const auto status = sanitizeBackupPeerStatus(
        statusObject.value(endpoint).toObject().toVariantMap());
    if (!status.isEmpty()) {
      snapshot.backupPeerStatuses.insert(endpoint, status);
    }
  }

  snapshot.autoBackupEnabled =
      config.value(QStringLiteral("autoBackupEnabled")).toBool(false);
  snapshot.automaticSyncEnabled =
      config.value(QStringLiteral("automaticSyncEnabled")).toBool(true);
  snapshot.incomingPeerConnectionsAllowed =
      config.value(QStringLiteral("incomingPeerConnectionsAllowed")).toBool(true);
  snapshot.themeId =
      normalizedThemeId(config.value(QStringLiteral("themeId")).toString());
  snapshot.themeMode =
      normalizedThemeMode(config.value(QStringLiteral("themeMode")).toString());
  snapshot.darkThemeId =
      normalizedThemeId(config.value(QStringLiteral("darkThemeId")).toString());
  snapshot.lightThemeId = normalizedThemeId(
      config.value(QStringLiteral("lightThemeId")).toString());
  snapshot.inspectorPinned =
      config.value(QStringLiteral("inspectorPinned")).toBool(false);
  snapshot.reducedMotionEnabled =
      config.value(QStringLiteral("reducedMotionEnabled")).toBool(false);
  snapshot.notificationsEnabled =
      config.value(QStringLiteral("notificationsEnabled")).toBool(true);
  snapshot.notificationSoundEnabled =
      config.value(QStringLiteral("notificationSoundEnabled")).toBool(true);
  snapshot.notificationPreviewEnabled =
      config.value(QStringLiteral("notificationPreviewEnabled")).toBool(false);
  snapshot.externalLinkConfirmationEnabled =
      config.value(QStringLiteral("externalLinkConfirmationEnabled"))
          .toBool(true);
  snapshot.mutedChannels = sanitizedMutedChannels(
      config.value(QStringLiteral("mutedChannels")).toObject().toVariantMap());
  snapshot.keyKitReminders = sanitizedKeyKitReminders(
      config.value(QStringLiteral("keyKitReminders")).toObject().toVariantMap());
  snapshot.pendingJoinRequests = sanitizedPendingJoinRequests(
      config.value(QStringLiteral("pendingJoinRequests"))
          .toObject()
          .toVariantMap());
  snapshot.pendingFirstHistory = sanitizedPendingFirstHistory(
      config.value(QStringLiteral("pendingFirstHistory")).toObject().toVariantMap());
  snapshot.privateRoomHistoryRecovery = sanitizedPrivateRoomHistoryRecovery(
      config.value(QStringLiteral("privateRoomHistoryRecovery")).toObject().toVariantMap());
  snapshot.roomActivityPreferences = sanitizedRoomActivityPreferences(
      config.value(QStringLiteral("roomActivityPreferences")).toObject().toVariantMap());
  QStringList hiddenWorkspaceIds;
  for (const auto &workspaceId : config.value(QStringLiteral("hiddenWorkspaceIds")).toArray()) {
    if (workspaceId.isString()) {
      hiddenWorkspaceIds.append(workspaceId.toString());
    }
  }
  snapshot.hiddenWorkspaceIds = sanitizedHiddenWorkspaceIds(hiddenWorkspaceIds);
  snapshot.recentMessageSharing = sanitizedRecentMessageSharing(
      config.value(QStringLiteral("recentMessageSharing")).toObject().toVariantMap());
  snapshot.textSizePercent = normalizedDesktopTextSizePercent(
      config.value(QStringLiteral("textSizePercent")).toInt(100));
  snapshot.windowGeometry = sanitizedWindowGeometry(
      config.value(QStringLiteral("windowGeometry")).toObject().toVariantMap());
  return snapshot;
}

} // namespace chaft::desktop
