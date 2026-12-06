#include "access/AccessPayloadHelpers.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "validation/PeerEndpointValidation.h"

#include <QColor>
#include <QDateTime>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QPixmap>
#include <QUuid>

namespace chaft::desktop {

QString directMessageSlug(QString displayName, const QString &deviceId) {
  auto source = displayName.trimmed().toLower();
  if (source.isEmpty()) {
    source = deviceId.trimmed().left(12).toLower();
  }

  QString slug;
  auto lastDash = false;
  for (const auto &ch : source) {
    if (ch.isLetterOrNumber()) {
      slug.append(ch);
      lastDash = false;
    } else if (!lastDash && !slug.isEmpty()) {
      slug.append(QLatin1Char('-'));
      lastDash = true;
    }
  }
  while (slug.endsWith(QLatin1Char('-'))) {
    slug.chop(1);
  }
  if (slug.isEmpty()) {
    slug = QStringLiteral("person");
  }
  return slug;
}

QString boundedChannelName(QString name) {
  auto bounded = name.trimmed();
  while (bounded.toUtf8().size() > kMaxChannelNameBytes &&
         !bounded.isEmpty()) {
    bounded.chop(1);
  }
  while (bounded.endsWith(QLatin1Char('-'))) {
    bounded.chop(1);
  }
  return bounded.isEmpty() ? QStringLiteral("dm-person") : bounded;
}

QString directMessageChannelName(const QString &displayName,
                                 const QString &deviceId) {
  Q_UNUSED(deviceId);
  auto source = displayName.trimmed();
  if (source.isEmpty()) {
    source = QStringLiteral("Direct message");
  }
  return boundedChannelName(source);
}

QString profileDisplayNameForDevice(const QVariantMap &snapshot,
                                    const QString &deviceId) {
  const auto normalizedDeviceId = deviceId.trimmed();
  if (normalizedDeviceId.isEmpty()) {
    return {};
  }
  const auto profiles = snapshot.value(QStringLiteral("profiles")).toList();
  for (const auto &profileValue : profiles) {
    const auto profile = profileValue.toMap();
    if (profile.value(QStringLiteral("deviceId")).toString() ==
        normalizedDeviceId) {
      return profile.value(QStringLiteral("displayName")).toString().trimmed();
    }
  }
  return {};
}

bool exportedWorkspaceKeyLooksValid(const QJsonObject &workspaceKey) {
  return workspaceKey.contains(QStringLiteral("aes256GcmSivKey")) ||
         workspaceKey.contains(QStringLiteral("aes_256_gcm_siv_key"));
}

QByteArray workspaceInvitePackageJson(const QString &workspaceId,
                                      const QString &workspaceName,
                                      const QString &inviteId,
                                      const QString &requestId,
                                      const QString &deviceId,
                                      const QString &inviteeDisplayName,
                                      const QString &role,
                                      const QString &peerEndpoint,
                                      const QString &inviterDeviceId,
                                      const QString &inviterDisplayName,
                                      const QString &expiresAt,
                                      const QString &approvalPolicy,
                                      const QJsonObject &workspaceKey) {
  QJsonObject package;
  package.insert(QStringLiteral("kind"),
                 QStringLiteral("chaft.workspace-invite.v1"));
  package.insert(QStringLiteral("schemaVersion"), 1);
  package.insert(QStringLiteral("workspaceId"), workspaceId);
  package.insert(QStringLiteral("workspaceName"), workspaceName);
  package.insert(QStringLiteral("inviteId"), inviteId);
  if (!requestId.isEmpty()) {
    package.insert(QStringLiteral("requestId"), requestId);
  }
  package.insert(QStringLiteral("inviteeDeviceId"), deviceId);
  if (!inviteeDisplayName.isEmpty()) {
    package.insert(QStringLiteral("inviteeDisplayName"), inviteeDisplayName);
  }
  package.insert(QStringLiteral("role"), role);
  package.insert(QStringLiteral("approvalPolicy"),
                 approvalPolicy.isEmpty() ? QStringLiteral("preapproved")
                                          : approvalPolicy);
  package.insert(QStringLiteral("syncExpectation"),
                 inviteSyncExpectation(peerEndpoint, approvalPolicy));
  package.insert(QStringLiteral("createdAt"), currentUtcTimestamp());
  if (!expiresAt.isEmpty()) {
    package.insert(QStringLiteral("expiresAt"), expiresAt);
  }
  if (!inviterDeviceId.isEmpty()) {
    package.insert(QStringLiteral("inviterDeviceId"), inviterDeviceId);
  }
  if (!inviterDisplayName.isEmpty()) {
    package.insert(QStringLiteral("inviterDisplayName"), inviterDisplayName);
  }
  if (!peerEndpoint.isEmpty()) {
    package.insert(QStringLiteral("peerEndpoint"), peerEndpoint);
  }
  if (!workspaceKey.isEmpty() &&
      normalizedInviteApprovalPolicy(approvalPolicy) !=
          QStringLiteral("admin_required")) {
    package.insert(QStringLiteral("workspaceKey"), workspaceKey);
  }
  return QJsonDocument(package).toJson(QJsonDocument::Indented);
}

QByteArray workspaceJoinRequestJson(const QString &deviceId,
                                    const QString &displayName,
                                    const QString &note,
                                    const QString &workspaceId,
                                    const QString &workspaceName,
                                    const QString &deliveryDeviceId,
                                    const QString &deliveryDisplayName,
                                    const QString &deliveryPeerEndpoint,
                                    const QString &sourceType,
                                    const QString &sourceInviteId,
                                    const QString &sourceDisplayName,
                                    const QString &sourceApprovalPolicy,
                                    const QString &responsePeerEndpoint) {
  QJsonObject request;
  request.insert(QStringLiteral("kind"),
                 QStringLiteral("chaft.workspace-join-request.v1"));
  request.insert(QStringLiteral("schemaVersion"), 1);
  request.insert(QStringLiteral("requestId"),
                 QStringLiteral("req_") +
                     QUuid::createUuid().toString(QUuid::WithoutBraces));
  request.insert(QStringLiteral("deviceId"), deviceId);
  if (!displayName.isEmpty()) {
    request.insert(QStringLiteral("displayName"), displayName);
  }
  if (!note.isEmpty()) {
    request.insert(QStringLiteral("note"), note);
  }
  if (!workspaceId.isEmpty()) {
    request.insert(QStringLiteral("workspaceId"), workspaceId);
  }
  if (!workspaceName.isEmpty()) {
    request.insert(QStringLiteral("workspaceName"), workspaceName);
  }
  if (!deliveryDeviceId.isEmpty()) {
    request.insert(QStringLiteral("deliveryDeviceId"), deliveryDeviceId);
  }
  if (!deliveryDisplayName.isEmpty()) {
    request.insert(QStringLiteral("deliveryDisplayName"), deliveryDisplayName);
  }
  if (!deliveryPeerEndpoint.isEmpty()) {
    request.insert(QStringLiteral("deliveryPeerEndpoint"), deliveryPeerEndpoint);
  }
  if (!sourceType.isEmpty()) {
    request.insert(QStringLiteral("sourceType"), sourceType);
  }
  if (!sourceInviteId.isEmpty()) {
    request.insert(QStringLiteral("sourceInviteId"), sourceInviteId);
  }
  if (!sourceDisplayName.isEmpty()) {
    request.insert(QStringLiteral("sourceDisplayName"), sourceDisplayName);
  }
  if (!sourceApprovalPolicy.isEmpty()) {
    request.insert(QStringLiteral("sourceApprovalPolicy"), sourceApprovalPolicy);
  }
  if (!responsePeerEndpoint.isEmpty()) {
    request.insert(QStringLiteral("responsePeerEndpoint"), responsePeerEndpoint);
  }
  request.insert(QStringLiteral("createdAt"),
                 QDateTime::currentDateTimeUtc().toString(Qt::ISODateWithMs));
  return QJsonDocument(request).toJson(QJsonDocument::Indented);
}

QByteArray workspaceJoinResponseJson(const QString &workspaceId,
                                     const QString &requestId,
                                     const QString &resolution,
                                     const QString &responderDeviceId,
                                     const QString &responderDisplayName) {
  QJsonObject response;
  response.insert(QStringLiteral("kind"),
                  QStringLiteral("chaft.workspace-join-response.v1"));
  response.insert(QStringLiteral("schemaVersion"), 1);
  response.insert(QStringLiteral("workspaceId"), workspaceId);
  response.insert(QStringLiteral("requestId"), requestId);
  response.insert(QStringLiteral("resolution"), resolution);
  response.insert(QStringLiteral("createdAt"), currentUtcTimestamp());
  if (!responderDeviceId.isEmpty()) {
    response.insert(QStringLiteral("responderDeviceId"), responderDeviceId);
  }
  if (!responderDisplayName.isEmpty()) {
    response.insert(QStringLiteral("responderDisplayName"),
                    responderDisplayName);
  }
  return QJsonDocument(response).toJson(QJsonDocument::Indented);
}

QByteArray workspaceAccessCardJson(const QString &workspaceId,
                                   const QString &workspaceName,
                                   const QString &accessPolicy,
                                   const QString &peerEndpoint,
                                   const QString &adminDeviceId,
                                   const QString &adminDisplayName) {
  QJsonObject card;
  card.insert(QStringLiteral("kind"), QStringLiteral("chaft.workspace-card.v1"));
  card.insert(QStringLiteral("schemaVersion"), 1);
  card.insert(QStringLiteral("workspaceId"), workspaceId);
  card.insert(QStringLiteral("workspaceName"), workspaceName);
  card.insert(QStringLiteral("accessPolicy"),
              normalizedWorkspaceAccessPolicy(accessPolicy));
  card.insert(QStringLiteral("createdAt"),
              QDateTime::currentDateTimeUtc().toString(Qt::ISODateWithMs));
  if (!peerEndpoint.isEmpty()) {
    card.insert(QStringLiteral("peerEndpoint"), peerEndpoint);
  }
  if (!adminDeviceId.isEmpty()) {
    card.insert(QStringLiteral("adminDeviceId"), adminDeviceId);
  }
  if (!adminDisplayName.isEmpty()) {
    card.insert(QStringLiteral("adminDisplayName"), adminDisplayName);
  }
  return QJsonDocument(card).toJson(QJsonDocument::Indented);
}

QString keyTransferStatusLabel(const QByteArray &bytes) {
  QJsonParseError parseError;
  const auto document = QJsonDocument::fromJson(bytes, &parseError);
  if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
    return QStringLiteral("credentials");
  }
  const auto object = document.object();
  const auto kind = object.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("chaft.workspace-invite.v1") ||
      kind == QStringLiteral("chaft.workspace-invite.v2")) {
    return QStringLiteral("invite");
  }
  if (kind == QStringLiteral("chaft.workspace-invite-claim.v1")) {
    return QStringLiteral("invite join request");
  }
  if (kind == QStringLiteral("chaft.workspace-invite-response.v1")) {
    return QStringLiteral("secure access");
  }
  if (kind == QStringLiteral("chaft.workspace-invite-denial.v1")) {
    return QStringLiteral("invite response");
  }
  if (object.value(QStringLiteral("kind")).toString() ==
      QStringLiteral("chaft.workspace-card.v1")) {
    return QStringLiteral("request card");
  }
  if (object.value(QStringLiteral("kind")).toString() ==
      QStringLiteral("chaft.workspace-join-request.v1")) {
    return QStringLiteral("access request");
  }
  if (object.contains(QStringLiteral("schemaVersion")) &&
      object.contains(QStringLiteral("workspaceId")) &&
      object.contains(QStringLiteral("exporterDeviceId")) &&
      object.contains(QStringLiteral("kdf")) &&
      object.contains(QStringLiteral("sealedPayload"))) {
    return QStringLiteral("decryption key kit");
  }
  return QStringLiteral("credentials");
}

bool isWorkspaceInviteResponseText(const QString &text) {
  QJsonParseError parseError;
  const auto document = QJsonDocument::fromJson(text.trimmed().toUtf8(),
                                                &parseError);
  if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
    return false;
  }
  const auto kind = document.object().value(QStringLiteral("kind")).toString();
  return kind == QStringLiteral("chaft.workspace-invite-response.v1") ||
         kind == QStringLiteral("chaft.workspace-invite-denial.v1");
}

bool accessApprovalMatchesCurrentHandoff(const QString &currentText,
                                         const QString &approvalText) {
  const auto currentTrimmed = currentText.trimmed();
  const auto approvalTrimmed = approvalText.trimmed();
  if (currentTrimmed.isEmpty() || approvalTrimmed.isEmpty()) {
    return false;
  }
  if (currentTrimmed == approvalTrimmed) {
    return true;
  }

  QJsonParseError currentError;
  QJsonParseError approvalError;
  const auto currentDocument =
      QJsonDocument::fromJson(currentTrimmed.toUtf8(), &currentError);
  const auto approvalDocument =
      QJsonDocument::fromJson(approvalTrimmed.toUtf8(), &approvalError);
  if (currentError.error != QJsonParseError::NoError ||
      approvalError.error != QJsonParseError::NoError ||
      !currentDocument.isObject() || !approvalDocument.isObject()) {
    return false;
  }

  auto current = currentDocument.object();
  auto approval = approvalDocument.object();
  if (current.value(QStringLiteral("kind")).toString() ==
          QStringLiteral("chaft.join-request-file.v1") &&
      current.value(QStringLiteral("request")).isObject()) {
    current = current.value(QStringLiteral("request")).toObject();
  }
  if (approval.value(QStringLiteral("kind")).toString() ==
          QStringLiteral("chaft.invite-file.v1") &&
      approval.value(QStringLiteral("invite")).isObject()) {
    approval = approval.value(QStringLiteral("invite")).toObject();
  }
  const auto currentKind =
      current.value(QStringLiteral("kind")).toString().trimmed();
  const auto approvalKind =
      approval.value(QStringLiteral("kind")).toString().trimmed();
  if (currentKind != QStringLiteral("chaft.workspace-join-request.v1") &&
      currentKind != QStringLiteral("chaft.workspace-invite-claim.v1")) {
    return false;
  }
  const auto secureClaim =
      currentKind == QStringLiteral("chaft.workspace-invite-claim.v1");
  const auto expectedApprovalKind =
      secureClaim ? QStringLiteral("chaft.workspace-invite-response.v1")
                  : QStringLiteral("chaft.workspace-invite.v1");
  if (approvalKind != expectedApprovalKind) {
    return false;
  }

  const auto currentRequestId =
      current.value(QStringLiteral("requestId")).toString().trimmed();
  const auto approvalRequestId =
      approval.value(QStringLiteral("requestId")).toString().trimmed();
  if (currentRequestId.isEmpty() || currentRequestId != approvalRequestId) {
    return false;
  }

  const auto currentWorkspaceId =
      current.value(QStringLiteral("workspaceId")).toString().trimmed();
  const auto approvalWorkspaceId =
      approval.value(QStringLiteral("workspaceId")).toString().trimmed();
  if (currentWorkspaceId.isEmpty() || approvalWorkspaceId.isEmpty() ||
      currentWorkspaceId != approvalWorkspaceId) {
    return false;
  }

  const auto currentDeviceId =
      current.value(QStringLiteral("deviceId")).toString().trimmed();
  const auto approvalDeviceId =
      approval.value(QStringLiteral("inviteeDeviceId")).toString().trimmed();
  if (currentDeviceId.isEmpty() || approvalDeviceId.isEmpty() ||
      currentDeviceId != approvalDeviceId) {
    return false;
  }

  if (secureClaim) {
    const auto currentInviteId =
        current.value(QStringLiteral("inviteId")).toString().trimmed();
    const auto approvalInviteId =
        approval.value(QStringLiteral("inviteId")).toString().trimmed();
    return !currentInviteId.isEmpty() && currentInviteId == approvalInviteId;
  }
  return true;
}

bool workspaceInviteClaimRunsOnMember(const QJsonObject &request) {
  const auto coordination = request.value(QStringLiteral("coordination")).toObject();
  return request.value(QStringLiteral("kind")).toString() ==
             QStringLiteral("chaft.workspace-invite-claim.v1") &&
         coordination.value(QStringLiteral("registration")).isObject() &&
         coordination.value(QStringLiteral("claim")).isObject();
}

bool workspaceMemberCanManageAccess(const QVariantMap &snapshot,
                                    const QString &workspaceId,
                                    const QString &localDeviceId) {
  if (snapshot.value(QStringLiteral("workspaceId")).toString() != workspaceId ||
      localDeviceId.isEmpty()) {
    return false;
  }
  const auto members = snapshot.value(QStringLiteral("members")).toList();
  for (const auto &member : members) {
    const auto fields = member.toMap();
    if (fields.value(QStringLiteral("deviceId")).toString() == localDeviceId) {
      const auto role = fields.value(QStringLiteral("role")).toString().trimmed().toLower();
      return role == QStringLiteral("owner") || role == QStringLiteral("admin");
    }
  }
  return false;
}

QStringList workspaceInviteHandoffEndpoints(const QJsonObject &artifact,
                                            const QString &legacyEndpoint,
                                            qint64 nowMs) {
  const auto coordination = artifact.value(QStringLiteral("coordination"));
  const auto kind = artifact.value(QStringLiteral("kind")).toString();
  const bool isSecureInvite = kind == QStringLiteral("chaft.workspace-invite.v2") ||
                              kind == QStringLiteral("chaft.workspace-invite-claim.v1");
  if (!isSecureInvite || !coordination.isObject()) {
    const auto endpoint = legacyEndpoint.trimmed();
    return endpoint.isEmpty() ? QStringList{} : QStringList{endpoint};
  }

  const auto primary = artifact.value(
      kind == QStringLiteral("chaft.workspace-invite.v2")
          ? QStringLiteral("peerEndpoint") : QStringLiteral("deliveryPeerEndpoint"))
      .toString().trimmed();
  QStringList endpoints;
  QStringList deviceIds;
  bool primaryIsAdvertised = false;
  const auto peers = coordination.toObject().value(QStringLiteral("peers")).toArray();
  QString validationError;
  for (const auto &value : peers) {
    const auto peer = value.toObject();
    const auto endpoint = peer.value(QStringLiteral("endpoint")).toString().trimmed();
    const auto deviceId = peer.value(QStringLiteral("deviceId")).toString().trimmed();
    primaryIsAdvertised = primaryIsAdvertised || endpoint == primary;
    if (endpoints.size() < 4 && peer.value(QStringLiteral("expiresAtMs")).toInteger() > nowMs &&
        !deviceId.isEmpty() && !deviceIds.contains(deviceId) &&
        !endpoints.contains(endpoint) && validatePeerEndpointForUse(endpoint, &validationError)) {
      endpoints.append(endpoint);
      deviceIds.append(deviceId);
    }
  }
  // An unlisted primary is the issuer route. A primary also listed as a
  // teammate keeps that advertisement's expiry.
  if (!primaryIsAdvertised && !primary.isEmpty() &&
      validatePeerEndpointForUse(primary, &validationError)) {
    endpoints.append(primary);
  }
  return endpoints;
}

QString verifiedInviteDenialStatus(const QString &reason) {
  if (reason == QStringLiteral("revoked") || reason == QStringLiteral("expired") ||
      reason == QStringLiteral("exhausted")) {
    return QStringLiteral("invite_denied_") + reason;
  }
  return {};
}

bool isVerifiedInviteDenialStatus(const QString &status) {
  const auto prefix = QStringLiteral("invite_denied_");
  return status.startsWith(prefix) && !verifiedInviteDenialStatus(status.mid(prefix.size())).isEmpty();
}

bool workspaceInviteClaimErrorIsTerminal(const QString &message) {
  const auto normalized = message.trimmed().toLower();
  return normalized.contains(QStringLiteral("workspace invite claim is invalid")) ||
         (normalized.contains(QStringLiteral("workspace invite")) &&
          (normalized.contains(QStringLiteral("was not found")) ||
           normalized.contains(QStringLiteral("is not claimable")) ||
           normalized.contains(QStringLiteral("has expired")) ||
           normalized.contains(QStringLiteral("has already been claimed"))));
}

QIcon desktopNotificationIcon() {
  const auto appIcon = QGuiApplication::windowIcon();
  if (!appIcon.isNull()) {
    return appIcon;
  }

  QPixmap pixmap(32, 32);
  pixmap.fill(QColor(0, 209, 193));
  return QIcon(pixmap);
}

QVariantMap initialWorkspaceSnapshot() {
  return snapshotFromJson(fallbackSnapshotJson());
}

} // namespace chaft::desktop
