#include "controller/ChaftController.h"

#include "access/AccessPayloadHelpers.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "validation/PeerEndpointValidation.h"

#ifdef Q_OS_MACOS
#include "platform/MacLoginItems.h"
#endif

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
#include <QTimer>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <utility>

namespace chaft::desktop {

bool ChaftController::queueWorkspaceJoinRequestOutbox(
      const QString &peerEndpoint, const QString &workspaceId,
      const QString &requestJson, bool quiet) {
    const auto reportFailure = [this, quiet](const QString &message) {
      if (!quiet) {
        setSyncStatus(message);
      }
    };
    if (!ensureFfiReady()) {
      return false;
    }
    if (m_queueJoinRequestOutboxJson == nullptr) {
      reportFailure(QStringLiteral("access request queue unavailable"));
      return false;
    }

    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    const auto normalizedWorkspaceId = workspaceId.trimmed();
    const auto normalizedRequestJson = requestJson.trimmed();
    QString metadataError;
    if ((!normalizedPeerEndpoint.isEmpty() &&
         !validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError)) ||
        (!normalizedWorkspaceId.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedWorkspaceId, kMaxWorkspaceIdBytes,
             QStringLiteral("workspace ID"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        !validateMetadataTextForWrite(
            normalizedRequestJson, kMaxPendingJoinRequestArtifactBytes,
            QStringLiteral("access request"), QStringLiteral("16 KB"),
            &metadataError)) {
      reportFailure(metadataError);
      return false;
    }
    if (normalizedRequestJson.isEmpty()) {
      reportFailure(QStringLiteral("access request required"));
      return false;
    }

    const auto runtimeDirBytes = m_runtimeDir.toUtf8();
    const auto peerEndpointBytes = normalizedPeerEndpoint.toUtf8();
    const auto workspaceIdBytes = normalizedWorkspaceId.toUtf8();
    const auto requestJsonBytes = normalizedRequestJson.toUtf8();
    QString error;
    const auto json = takeFfiString(
        m_queueJoinRequestOutboxJson(
            runtimeDirBytes.constData(),
            peerEndpointBytes.isEmpty() ? nullptr : peerEndpointBytes.constData(),
            workspaceIdBytes.isEmpty() ? nullptr : workspaceIdBytes.constData(),
            requestJsonBytes.constData()),
        m_freeString, &error);
    const auto value =
        error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
    if (value.isEmpty()) {
      reportFailure(error);
      return false;
    }
    queueJoinRequestOutboxDrain();
    return true;
  }

bool ChaftController::pullAccessResponsesFromPeer(const QString &peerEndpoint,
                                               const QString &workspaceId,
                                               const QString &requestId,
                                               bool userInitiated) {
    const auto normalizedRequestId = requestId.trimmed();
    if (normalizedRequestId.isEmpty()) {
      setSyncStatus(QStringLiteral("access request ID required"));
      return false;
    }
    return queueAccessEnvelopePullFromPeer(peerEndpoint, workspaceId, false, true,
                                           userInitiated, {normalizedRequestId});
  }

bool ChaftController::stageWorkspaceAccessCard() {
    if (isWorkspaceInviteResponseText(m_keyTransferJson)) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto workspaceId = m_workspaceId.trimmed();
    const auto workspaceName =
        m_workspaceSnapshot.value(QStringLiteral("name")).toString().trimmed();
    auto accessPolicy =
        m_workspaceSnapshot.value(QStringLiteral("accessPolicy")).toString();
    if (accessPolicy.trimmed().isEmpty()) {
      accessPolicy = QStringLiteral("invite_only");
    }
    // A request card names this device as the admin contact, so only advertise
    // an endpoint hosted by this device. A generic sync peer may be stale or
    // belong to a teammate who is not authorized to receive access requests.
    const auto peerEndpoint = shareableHostedPeerEndpoint();
    const auto adminDeviceId = m_deviceId.trimmed();
    const auto adminDisplayName =
        profileDisplayNameForDevice(m_workspaceSnapshot, adminDeviceId);

    QString metadataError;
    if (!validateMetadataTextForWrite(workspaceId, kMaxWorkspaceIdBytes,
                                      QStringLiteral("workspace ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(workspaceName, kMaxWorkspaceNameBytes,
                                      QStringLiteral("workspace name"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(accessPolicy,
                                      kMaxWorkspaceAccessPolicyBytes,
                                      QStringLiteral("workspace access policy"),
                                      QStringLiteral("32 bytes"),
                                      &metadataError) ||
        (!peerEndpoint.isEmpty() &&
         !validatePeerEndpointForUse(peerEndpoint, &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }

    const auto bytes = workspaceAccessCardJson(
        workspaceId, workspaceName, accessPolicy, peerEndpoint, adminDeviceId,
        adminDisplayName);
    if (bytes.size() > kMaxKeyTransferJsonBytes) {
      setSyncStatus(QStringLiteral("request card is too large"));
      return false;
    }

    setKeyTransferJson(QString::fromUtf8(bytes));
    setSyncStatus(peerEndpoint.isEmpty()
                      ? QStringLiteral(
                            "manual request card ready; no hosted address is active")
                      : QStringLiteral("request card ready"));
    return true;
  }

bool ChaftController::stageWorkspaceInvitePackage(const QString &deviceId,
                                               const QString &role,
                                               const QString &peerEndpoint,
                                               const QString &inviteeDisplayName,
                                               const QString &expiresAt,
                                               const QString &approvalPolicy) {
    if (isWorkspaceInviteResponseText(m_keyTransferJson)) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    const auto normalizedDeviceId = deviceId.trimmed();
    const auto normalizedRole =
        role.trimmed().isEmpty() ? QStringLiteral("member") : role.trimmed();
    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    const auto normalizedInviteeDisplayName = inviteeDisplayName.trimmed();
    const auto normalizedApprovalPolicy =
        normalizedInviteApprovalPolicy(approvalPolicy);
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code required"));
      return false;
    }
    if (normalizedApprovalPolicy == QStringLiteral("admin_required")) {
      setSyncStatus(
          QStringLiteral("approval invites cannot include workspace access"));
      return false;
    }
    QString metadataError;
    const auto normalizedExpiresAt =
        normalizedInviteExpiresAt(expiresAt, &metadataError);
    if (!metadataError.isEmpty()) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("support code"), QStringLiteral("512 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedRole, kMaxWorkspaceRoleBytes,
            QStringLiteral("workspace role"), QStringLiteral("16 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedApprovalPolicy, kMaxInviteApprovalPolicyBytes,
            QStringLiteral("invite policy"), QStringLiteral("32 bytes"),
            &metadataError) ||
        (!normalizedInviteeDisplayName.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedInviteeDisplayName, kMaxDeviceDisplayNameBytes,
             QStringLiteral("display name"), QStringLiteral("128 bytes"),
             &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!normalizedPeerEndpoint.isEmpty() &&
        !validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    QJsonParseError parseError;
    const auto credentialsDocument =
        QJsonDocument::fromJson(m_keyTransferJson.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError ||
        !credentialsDocument.isObject()) {
      setSyncStatus(QStringLiteral("create workspace access first"));
      return false;
    }
    const auto workspaceKey = credentialsDocument.object();
    if (workspaceKey.value(QStringLiteral("workspaceId")).toString() !=
        m_workspaceId) {
      setSyncStatus(QStringLiteral("workspace access does not match selection"));
      return false;
    }
    if (!exportedWorkspaceKeyLooksValid(workspaceKey)) {
      setSyncStatus(QStringLiteral("workspace access export required"));
      return false;
    }

    const auto inviteId = generatedInviteId();
    const auto bytes = workspaceInvitePackageJson(
        m_workspaceId, m_workspaceSnapshot.value(QStringLiteral("name")).toString(),
        inviteId, QString(), normalizedDeviceId, normalizedInviteeDisplayName, normalizedRole,
        normalizedPeerEndpoint, m_deviceId.trimmed(),
        profileDisplayNameForDevice(m_workspaceSnapshot, m_deviceId),
        normalizedExpiresAt, normalizedApprovalPolicy,
        workspaceKey);
    if (bytes.size() > kMaxKeyTransferJsonBytes) {
      setSyncStatus(QStringLiteral("invite package is too large"));
      return false;
    }
    setKeyTransferJson(QString::fromUtf8(bytes));
    setSyncStatus(QStringLiteral("workspace invite package staged"));
    return true;
  }

bool ChaftController::prepareWorkspaceInvitePackage(const QString &deviceId,
                                                 const QString &role,
                                                 const QString &peerEndpoint,
                                                 const QString &inviteeDisplayName,
                                                 const QString &expiresAt,
                                                 const QString &approvalPolicy,
                                                 const QString &requestId,
                                                 const QString &responseDeliveryPeerEndpoint) {
    if (isWorkspaceInviteResponseText(m_keyTransferJson)) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }

    const auto normalizedDeviceId = deviceId.trimmed();
    const auto normalizedRole =
        role.trimmed().isEmpty() ? QStringLiteral("member") : role.trimmed();
    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    const auto normalizedInviteeDisplayName = inviteeDisplayName.trimmed();
    const auto normalizedApprovalPolicy =
        normalizedInviteApprovalPolicy(approvalPolicy);
    const auto normalizedRequestId = requestId.trimmed();
    const auto normalizedResponseDeliveryPeerEndpoint =
        responseDeliveryPeerEndpoint.trimmed();
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code required"));
      return false;
    }
    if (normalizedApprovalPolicy == QStringLiteral("admin_required")) {
      setSyncStatus(
          QStringLiteral("approval invites cannot include workspace access"));
      return false;
    }
    QString metadataError;
    const auto normalizedExpiresAt =
        normalizedInviteExpiresAt(expiresAt, &metadataError);
    if (!metadataError.isEmpty()) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("support code"), QStringLiteral("512 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedRole, kMaxWorkspaceRoleBytes,
            QStringLiteral("workspace role"), QStringLiteral("16 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedApprovalPolicy, kMaxInviteApprovalPolicyBytes,
            QStringLiteral("invite policy"), QStringLiteral("32 bytes"),
            &metadataError) ||
        (!normalizedRequestId.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedRequestId, kMaxJoinRequestIdBytes,
             QStringLiteral("access request ID"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        (!normalizedInviteeDisplayName.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedInviteeDisplayName, kMaxDeviceDisplayNameBytes,
             QStringLiteral("display name"), QStringLiteral("128 bytes"),
             &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!normalizedPeerEndpoint.isEmpty() &&
        !validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!normalizedResponseDeliveryPeerEndpoint.isEmpty() &&
        !validatePeerEndpointForUse(normalizedResponseDeliveryPeerEndpoint,
                                    &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_inviteMemberJson == nullptr || m_exportWorkspaceKeyJson == nullptr ||
        m_recordWorkspaceInviteJson == nullptr) {
      setSyncStatus(QStringLiteral("invite package unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    setSyncStatus(QStringLiteral("creating invite..."));
    runWorkspaceInvitePackage(normalizedDeviceId, normalizedRole,
                              normalizedPeerEndpoint,
                              normalizedInviteeDisplayName,
                              normalizedExpiresAt, normalizedApprovalPolicy,
                              normalizedRequestId,
                              normalizedResponseDeliveryPeerEndpoint,
                              generation);
    return true;
  }

bool ChaftController::prepareClaimableWorkspaceInvite(
      const QString &inviteLabel, const QString &role,
      const QString &peerEndpoint, const QString &expiresAt) {
    return prepareClaimableWorkspaceInviteWithMaxClaims(
        inviteLabel, role, peerEndpoint, expiresAt, 1);
  }

bool ChaftController::prepareClaimableWorkspaceInviteWithMaxClaims(
      const QString &inviteLabel, const QString &role,
      const QString &peerEndpoint, const QString &expiresAt, int maxClaims,
      bool peerShareable) {
    if (isWorkspaceInviteResponseText(m_keyTransferJson)) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    if (m_createWorkspaceInviteWithMaxClaimsJson == nullptr) {
      setSyncStatus(QStringLiteral("secure invites unavailable"));
      return false;
    }
    if (maxClaims < 1 || maxClaims > kMaxWorkspaceInviteClaims) {
      setSyncStatus(
          QStringLiteral("an invite can allow between 1 and 100 joins"));
      return false;
    }

    const auto normalizedInviteLabel = inviteLabel.trimmed();
    const auto normalizedRole =
        role.trimmed().isEmpty() ? QStringLiteral("member") : role.trimmed();
    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    QString metadataError;
    const auto normalizedExpiresAt =
        normalizedInviteExpiresAt(expiresAt, &metadataError);
    if (!metadataError.isEmpty()) {
      setSyncStatus(metadataError);
      return false;
    }
    if (peerShareable &&
        (normalizedRole != QStringLiteral("member") || normalizedExpiresAt.isEmpty())) {
      setSyncStatus(QStringLiteral("Peer-shareable invites require the Member role and an expiry."));
      return false;
    }
    if ((!normalizedInviteLabel.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedInviteLabel, kMaxInviteLabelBytes,
             QStringLiteral("invite label"), QStringLiteral("128 bytes"),
             &metadataError)) ||
        !validateMetadataTextForWrite(
            normalizedRole, kMaxWorkspaceRoleBytes,
            QStringLiteral("workspace role"), QStringLiteral("16 bytes"),
            &metadataError) ||
        (!normalizedPeerEndpoint.isEmpty() &&
         !validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    setSyncStatus(QStringLiteral("creating secure invite..."));
    runClaimableWorkspaceInvite(normalizedInviteLabel, normalizedRole,
                                normalizedPeerEndpoint, normalizedExpiresAt,
                                static_cast<std::uint32_t>(maxClaims),
                                peerShareable, generation);
    return true;
  }

bool ChaftController::prepareWorkspaceInviteClaim(
      const QString &artifactJson, const QString &displayName,
      const QString &note, const QString &avatarId) {
    // Received approvals remain in the durable inbox when a new request is staged.
    if (isWorkspaceInviteResponseText(m_keyTransferJson) &&
        !keyTransferFromJoinResponseInbox()) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    if (!ensureFfiReady() || m_prepareWorkspaceInviteClaimJson == nullptr) {
      setSyncStatus(QStringLiteral("secure invite join requests unavailable"));
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedArtifactJson = artifactJson.trimmed();
    if (normalizedArtifactJson.isEmpty()) {
      setSyncStatus(QStringLiteral("invite required"));
      return false;
    }
    const auto normalizedDisplayName = displayName.trimmed();
    if (normalizedDisplayName.isEmpty()) {
      setSyncStatus(QStringLiteral("name required"));
      return false;
    }
    const auto normalizedNote = note.trimmed();
    QString metadataError;
    if (!validateMetadataTextForWrite(
            normalizedDisplayName, kMaxDeviceDisplayNameBytes,
            QStringLiteral("display name"), QStringLiteral("128 bytes"),
            &metadataError) ||
        (!normalizedNote.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedNote, kMaxJoinRequestNoteBytes,
             QStringLiteral("join request note"), QStringLiteral("512 bytes"),
             &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }
    const auto runtimeDirBytes = m_runtimeDir.toUtf8();
    const auto identityFileBytes = m_identityFile.toUtf8();
    const auto artifactBytes = normalizedArtifactJson.toUtf8();
    const auto displayNameBytes = normalizedDisplayName.toUtf8();
    const auto noteBytes = normalizedNote.toUtf8();
    const auto responsePeerEndpointBytes = shareableHostedPeerEndpoint().toUtf8();
    const auto avatarIdBytes = avatarId.trimmed().toUtf8();
    const auto artifact = QJsonDocument::fromJson(artifactBytes).object();
    const bool peerShareable = artifact.value(QStringLiteral("peerSharing")).isObject();
    if (peerShareable && m_prepareWorkspaceInviteClaimWithAvatarJson == nullptr) {
      setSyncStatus(QStringLiteral("Update Chaft to join with this peer-shareable invite."));
      return false;
    }
    const auto identityPath =
        identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData();
    // Let the local claim receipt carry the chosen avatar for every modern invite.
    auto *raw = m_prepareWorkspaceInviteClaimWithAvatarJson != nullptr
        ? m_prepareWorkspaceInviteClaimWithAvatarJson(
              runtimeDirBytes.constData(), identityPath, artifactBytes.constData(),
              displayNameBytes.constData(), noteBytes.constData(),
              responsePeerEndpointBytes.constData(), avatarIdBytes.constData())
        : m_prepareWorkspaceInviteClaimJson(
              runtimeDirBytes.constData(), identityPath, artifactBytes.constData(),
              displayNameBytes.constData(), noteBytes.constData(),
              responsePeerEndpointBytes.constData());
    QString error;
    const auto resultJson = takeFfiString(raw, m_freeString, &error);
    const auto value =
        error.isEmpty() ? resultValueFromJson(resultJson, &error) : QJsonObject();
    if (value.isEmpty()) {
      setSyncStatus(error);
      return false;
    }
    const auto bytes = QJsonDocument(value).toJson(QJsonDocument::Compact);
    if (bytes.size() > kMaxPendingJoinRequestArtifactBytes) {
      setSyncStatus(QStringLiteral("invite join request is too large"));
      return false;
    }
    setKeyTransferJson(QString::fromUtf8(bytes));
    setSyncStatus(QStringLiteral("invite join request ready"));
    return true;
  }

bool ChaftController::acceptWorkspaceInviteClaim(const QString &claimJson) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    if (m_claimWorkspaceInviteJson == nullptr) {
      setSyncStatus(QStringLiteral("secure invite join requests unavailable"));
      return false;
    }
    if (!m_keyTransferJson.trimmed().isEmpty()) {
      setSyncStatus(isWorkspaceInviteResponseText(m_keyTransferJson)
                        ? pendingWorkspaceAccessResponseStatus()
                        : QStringLiteral(
                              "finish the current access handoff before approving this join request"));
      return false;
    }

    const auto normalizedClaimJson = claimJson.trimmed();
    QString validationError;
    if (normalizedClaimJson.isEmpty() ||
        !validateJsonTextForImport(
            normalizedClaimJson, kMaxPendingJoinRequestArtifactBytes,
            QStringLiteral("invite join request"), QStringLiteral("16 KB"),
            &validationError)) {
      setSyncStatus(validationError.isEmpty()
                        ? QStringLiteral("invite join request required")
                        : validationError);
      return false;
    }
    QJsonParseError parseError;
    const auto document =
        QJsonDocument::fromJson(normalizedClaimJson.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
      setSyncStatus(QStringLiteral("invite join request is not valid JSON"));
      return false;
    }
    const auto claim = document.object();
    if (claim.value(QStringLiteral("kind")).toString().trimmed() !=
        QStringLiteral("chaft.workspace-invite-claim.v1")) {
      setSyncStatus(QStringLiteral("selected file is not an invite join request"));
      return false;
    }
    if (claim.value(QStringLiteral("workspaceId")).toString().trimmed() !=
        m_workspaceId.trimmed()) {
      setSyncStatus(QStringLiteral("switch to the invite workspace first"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    setSyncStatus(QStringLiteral("approving invite join request..."));
    runWorkspaceInviteClaim(normalizedClaimJson, generation);
    return true;
  }

bool ChaftController::importWorkspaceInviteResponse(const QString &responseJson) {
    if (!ensureFfiReady() || m_importWorkspaceInviteResponseJson == nullptr) {
      setSyncStatus(QStringLiteral("secure invite response unavailable"));
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto normalizedResponseJson = responseJson.trimmed();
    if (normalizedResponseJson.isEmpty()) {
      setSyncStatus(QStringLiteral("invite response required"));
      return false;
    }
    const auto previousWorkspaceId = m_workspaceId;
    const auto hadRuntimeWorkspace = hasRuntimeWorkspace();
    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("importing secure workspace access..."));
    runWorkspaceKeyImport(m_importWorkspaceInviteResponseJson,
                          normalizedResponseJson, previousWorkspaceId,
                          hadRuntimeWorkspace, generation,
                          QStringLiteral("workspace access imported"));
    return true;
  }

bool ChaftController::prepareApprovalInvitePackage(const QString &deviceId,
                                                const QString &role,
                                                const QString &peerEndpoint,
                                                const QString &inviteeDisplayName,
                                                const QString &expiresAt) {
    if (isWorkspaceInviteResponseText(m_keyTransferJson)) {
      setSyncStatus(pendingWorkspaceAccessResponseStatus());
      return false;
    }
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }

    const auto normalizedDeviceId = deviceId.trimmed();
    const auto normalizedRole =
        role.trimmed().isEmpty() ? QStringLiteral("member") : role.trimmed();
    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    const auto normalizedInviteeDisplayName = inviteeDisplayName.trimmed();
    if (normalizedDeviceId.isEmpty()) {
      setSyncStatus(QStringLiteral("support code required"));
      return false;
    }
    QString metadataError;
    const auto normalizedExpiresAt =
        normalizedInviteExpiresAt(expiresAt, &metadataError);
    if (!metadataError.isEmpty()) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!validateMetadataTextForWrite(
            normalizedDeviceId, kMaxDeviceIdReferenceBytes,
            QStringLiteral("support code"), QStringLiteral("512 bytes"),
            &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedRole, kMaxWorkspaceRoleBytes,
            QStringLiteral("workspace role"), QStringLiteral("16 bytes"),
            &metadataError) ||
        (!normalizedInviteeDisplayName.isEmpty() &&
         !validateMetadataTextForWrite(
             normalizedInviteeDisplayName, kMaxDeviceDisplayNameBytes,
             QStringLiteral("display name"), QStringLiteral("128 bytes"),
             &metadataError))) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!normalizedPeerEndpoint.isEmpty() &&
        !validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_recordWorkspaceInviteJson == nullptr) {
      setSyncStatus(QStringLiteral("approval invite unavailable"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    setSyncStatus(QStringLiteral("creating approval invite..."));
    runWorkspaceApprovalInvitePackage(normalizedDeviceId, normalizedRole,
                                      normalizedPeerEndpoint,
                                      normalizedInviteeDisplayName,
                                      normalizedExpiresAt, generation);
    return true;
  }

bool ChaftController::unlockRuntime(const QString &passphrase) {
    if (m_runtimeUnlockInFlight) {
      return false;
    }
    setRuntimeUnlockError({});
    if (!validateRuntimePathsForDispatch()) {
      setRuntimeUnlockError(QStringLiteral(
          "Chaft couldn’t open this local profile. Check that its folder is available, then try again."));
      setRuntimeUnlockRequired(true);
      return false;
    }
    if (passphrase.trimmed().isEmpty()) {
      setRuntimeUnlockRequired(true);
      setSyncStatus(QStringLiteral("passphrase required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(
            passphrase, kMaxPassphraseBytes, QStringLiteral("passphrase"),
            QStringLiteral("16 KB"), &metadataError)) {
      setRuntimeUnlockError(metadataError);
      setRuntimeUnlockRequired(true);
      setSyncStatus(metadataError);
      return false;
    }

    if (!storeRuntimeUnlockPassphrase(passphrase)) {
      return false;
    }
    m_identityPassphrase = passphrase;
    m_identityPassphraseFromEnvironment = false;
    m_runtimeUnlockInFlight = true;
    setRuntimeUnlockRequired(true);
    emit runtimeUnlockChanged();
    setSyncStatus(QStringLiteral("unlocking workspace..."));
    if (queueRuntimeHydration(true)) {
      return true;
    }
    m_runtimeUnlockInFlight = false;
    clearStoredRuntimeUnlockPassphrase();
    secureWipeString(m_identityPassphrase);
    setRuntimeUnlockError(QStringLiteral(
        "Chaft couldn’t start opening this local profile. Try again."));
    return false;
  }

void ChaftController::requestRuntimeUnlock() {
    if (!hasRuntimeWorkspace()) {
      return;
    }
    if (m_identityPassphraseFromEnvironment) {
      setSyncStatus(
          QStringLiteral("workspace unlock is provided by environment"));
      return;
    }
    if (!m_identityPassphrase.isEmpty()) {
      return;
    }
    setRuntimeUnlockRequired(true);
    setSyncStatus(QStringLiteral("passphrase required"));
  }

void ChaftController::clearRuntimeUnlock() {
    if (m_identityPassphraseFromEnvironment) {
      setSyncStatus(
          QStringLiteral("workspace unlock is provided by environment"));
      return;
    }
    if (m_identityPassphrase.isEmpty() && !m_runtimeUnlockRequired) {
      return;
    }
    clearStoredRuntimeUnlockPassphrase();
    secureWipeString(m_identityPassphrase);
    m_identityPassphraseFromEnvironment = false;
    m_runtimeAccessSuspendedUntilUnlock = true;
    clearRuntimeSensitiveViewState();
    setRuntimeUnlockRequired(false);
    emit runtimeUnlockChanged();
    setSyncStatus(QStringLiteral("workspace locked"));
  }

void ChaftController::syncDefaultPeerEndpointForWorkspace(
    const QString &workspaceId) {
  const auto normalizedWorkspaceId = workspaceId.trimmed();
  QString nextEndpoint = qEnvironmentVariable("CHAFT_PEER_ENDPOINT").trimmed();
  if (nextEndpoint.isEmpty() && !normalizedWorkspaceId.isEmpty()) {
    nextEndpoint =
        m_defaultPeerEndpointsByWorkspace.value(normalizedWorkspaceId)
            .toString()
            .trimmed();
  }
  QString peerEndpointError;
  if (!nextEndpoint.isEmpty() &&
      !validatePeerEndpointForUse(nextEndpoint, &peerEndpointError)) {
    const auto route = supportedPeerEndpointRoute(nextEndpoint);
    if (route == PeerEndpointRoute::NativeIrohRelay ||
        route == PeerEndpointRoute::NativeIrohDiscovery) {
      setSyncStatus(peerEndpointError);
    }
    nextEndpoint.clear();
  }
  if (m_defaultPeerEndpoint == nextEndpoint) {
    return;
  }
  m_defaultPeerEndpoint = nextEndpoint;
  emit defaultPeerEndpointChanged();
}

bool ChaftController::saveDefaultPeerEndpoint(const QString &peerEndpoint) {
  const auto workspaceId = m_workspaceId.trimmed();
  if (workspaceId.isEmpty() || m_rawEventStoreMode) {
    setSyncStatus(QStringLiteral("open a workspace to save an address"));
    return false;
  }

  const auto normalized = peerEndpoint.trimmed();
  QString metadataError;
  if (normalized.isEmpty()) {
    setSyncStatus(QStringLiteral("teammate address required"));
    return false;
  }
  if (!validatePeerEndpointForUse(normalized, &metadataError)) {
    setSyncStatus(metadataError);
    return false;
  }

  const auto previousEndpoint = m_defaultPeerEndpoint;
  const auto previousSavedEndpoints = m_defaultPeerEndpointsByWorkspace;
  if (normalized == previousEndpoint &&
      previousSavedEndpoints.value(workspaceId).toString() == normalized) {
    return true;
  }

  m_defaultPeerEndpoint = normalized;
  m_defaultPeerEndpointsByWorkspace.insert(workspaceId, normalized);
  if (!persistDesktopConfig()) {
    m_defaultPeerEndpoint = previousEndpoint;
    m_defaultPeerEndpointsByWorkspace = previousSavedEndpoints;
    setSyncStatus(QStringLiteral("Could not save the teammate address."));
    return false;
  }
  if (previousEndpoint != normalized) {
    setPeerUpdateState(QStringLiteral("idle"), {}, false);
    emit defaultPeerEndpointChanged();
  }
  return true;
}

void ChaftController::setAutoBackupEnabled(bool autoBackupEnabled) {
    if (m_autoBackupEnabled == autoBackupEnabled) {
      return;
    }
    m_autoBackupEnabled = autoBackupEnabled;
    persistDesktopConfig();
    emit autoBackupEnabledChanged();
  }

void ChaftController::setThemeId(const QString &themeId) {
    const auto normalized = normalizedThemeId(themeId);
    if (normalized.isEmpty() || m_themeId == normalized) {
      return;
    }
    m_themeId = normalized;
    persistDesktopConfig();
    emit themeIdChanged();
  }

void ChaftController::setInspectorPinned(bool inspectorPinned) {
    if (m_inspectorPinned == inspectorPinned) {
      return;
    }
    m_inspectorPinned = inspectorPinned;
    persistDesktopConfig();
    emit inspectorPinnedChanged();
  }

bool ChaftController::persistBooleanPreference(bool &current, bool requested) {
    if (current == requested) {
      return true;
    }
    const bool previous = current;
    current = requested;
    if (persistDesktopConfig()) {
      return true;
    }
    current = previous;
    return false;
  }

bool ChaftController::setReducedMotionEnabled(bool reducedMotionEnabled) {
    if (!persistBooleanPreference(m_reducedMotionEnabled, reducedMotionEnabled)) {
      return false;
    }
    emit reducedMotionEnabledChanged();
    return true;
  }

bool ChaftController::setTextSizePercent(int textSizePercent) {
    if (normalizedDesktopTextSizePercent(textSizePercent) != textSizePercent) {
      return false;
    }
    if (m_textSizePercent == textSizePercent) {
      return true;
    }
    const auto previous = m_textSizePercent;
    m_textSizePercent = textSizePercent;
    if (!persistDesktopConfig()) {
      m_textSizePercent = previous;
      return false;
    }
    emit textSizePercentChanged();
    return true;
}

bool ChaftController::setNotificationsEnabled(bool notificationsEnabled) {
    if (!persistBooleanPreference(m_notificationsEnabled, notificationsEnabled)) {
      return false;
    }
    emit notificationSettingsChanged();
    return true;
  }

bool ChaftController::setNotificationSoundEnabled(bool notificationSoundEnabled) {
    if (!persistBooleanPreference(m_notificationSoundEnabled, notificationSoundEnabled)) {
      return false;
    }
    emit notificationSettingsChanged();
    return true;
  }

bool ChaftController::setNotificationPreviewEnabled(bool notificationPreviewEnabled) {
    if (!persistBooleanPreference(m_notificationPreviewEnabled, notificationPreviewEnabled)) {
      return false;
    }
    emit notificationSettingsChanged();
    return true;
  }

void ChaftController::refreshOpenAtLoginStatus() {
#if defined(Q_OS_MACOS)
    const auto status = macOpenAtLoginStatus();
    if (status != m_openAtLoginStatus) {
      m_openAtLoginStatus = status;
      emit openAtLoginStatusChanged();
    }
#endif
  }

bool ChaftController::setOpenAtLoginEnabled(bool enabled) {
#if defined(Q_OS_MACOS)
    const bool accepted = macSetOpenAtLoginEnabled(enabled);
    refreshOpenAtLoginStatus();
    if (accepted) {
      QTimer::singleShot(300, this, &ChaftController::refreshOpenAtLoginStatus);
    }
    const bool reached = enabled
        ? m_openAtLoginStatus == QStringLiteral("on") ||
              m_openAtLoginStatus == QStringLiteral("approval_required")
        : m_openAtLoginStatus == QStringLiteral("off");
    return accepted || reached;
#else
    Q_UNUSED(enabled)
    return false;
#endif
  }

bool ChaftController::openStartupSettings() {
#if defined(Q_OS_MACOS)
    return macOpenLoginItemsSettings();
#elif defined(Q_OS_WIN)
    return QDesktopServices::openUrl(QUrl(QStringLiteral("ms-settings:startupapps")));
#else
    return false;
#endif
  }

bool ChaftController::setExternalLinkConfirmationEnabled(bool externalLinkConfirmationEnabled) {
    if (!persistBooleanPreference(m_externalLinkConfirmationEnabled, externalLinkConfirmationEnabled)) {
      return false;
    }
    emit externalLinkSettingsChanged();
    return true;
  }

bool ChaftController::setRoomActivityPreference(const QString &channelId,
                                                const QString &preference,
                                                bool enabled) {
    if (!ensureRuntimeWorkspace() || channelId.isEmpty()
        || (preference != QStringLiteral("favorite")
            && preference != QStringLiteral("markedUnread"))) {
      return false;
    }
    const auto key = m_workspaceId + QStringLiteral("::") + channelId;
    auto next = m_roomActivityPreferences;
    auto room = next.value(key).toMap();
    if (room.value(preference).toBool() == enabled) {
      return true;
    }
    if (enabled) {
      room.insert(preference, true);
    } else {
      room.remove(preference);
    }
    if (room.isEmpty()) {
      next.remove(key);
    } else {
      next.insert(key, room);
    }
    if (sanitizedRoomActivityPreferences(next) != next) {
      return false;
    }
    m_roomActivityPreferences.swap(next);
    if (!persistDesktopConfig()) {
      m_roomActivityPreferences.swap(next);
      return false;
    }
    emit roomActivityPreferencesChanged();
    return true;
}

bool ChaftController::setChannelMuted(const QString &workspaceId,
                                   const QString &channelId, bool muted) {
    const auto normalizedWorkspaceId = workspaceId.trimmed();
    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedWorkspaceId.isEmpty() || normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }

    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedWorkspaceId,
                                      kMaxWorkspaceIdBytes,
                                      QStringLiteral("workspace ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError) ||
        !validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    const auto mutedKey = normalizedWorkspaceId + QStringLiteral("::") +
                          normalizedChannelId;
    if (!validateMetadataTextForWrite(mutedKey, kMaxMutedChannelKeyBytes,
                                      QStringLiteral("room preference"),
                                      QStringLiteral("320 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    auto nextMutedChannels = m_mutedChannels;
    const auto alreadyMuted = nextMutedChannels.value(mutedKey).toBool();
    if (muted == alreadyMuted) {
      return true;
    }
    if (muted && !alreadyMuted &&
        nextMutedChannels.size() >= kMaxMutedChannels) {
      setSyncStatus(QStringLiteral("too many muted rooms"));
      return false;
    }
    if (muted) {
      nextMutedChannels.insert(mutedKey, true);
    } else {
      nextMutedChannels.remove(mutedKey);
    }

    m_mutedChannels = sanitizedMutedChannels(nextMutedChannels);
    persistDesktopConfig();
    emit mutedChannelsChanged();
    setSyncStatus(muted ? QStringLiteral("room muted")
                        : QStringLiteral("room unmuted"));
    return true;
  }

void ChaftController::setKeyKitReminders(const QVariantMap &keyKitReminders) {
    (void)storeKeyKitReminders(keyKitReminders);
  }

bool ChaftController::storeKeyKitReminders(const QVariantMap &keyKitReminders) {
    const auto sanitized = sanitizedKeyKitReminders(keyKitReminders);
    if (m_keyKitReminders == sanitized) {
      if (persistDesktopConfig()) {
        return true;
      }
      setSyncStatus(QStringLiteral("could not save the key kit reminder"));
      return false;
    }
    const auto previous = m_keyKitReminders;
    m_keyKitReminders = sanitized;
    if (!persistDesktopConfig()) {
      m_keyKitReminders = previous;
      setSyncStatus(QStringLiteral("could not save the key kit reminder"));
      return false;
    }
    emit keyKitRemindersChanged();
    return true;
  }

void ChaftController::setPendingJoinRequests(const QVariantMap &pendingJoinRequests) {
    (void)storePendingJoinRequests(pendingJoinRequests);
  }

bool ChaftController::storePendingJoinRequests(const QVariantMap &pendingJoinRequests) {
    const auto sanitized = sanitizedPendingJoinRequests(pendingJoinRequests);
    if (m_pendingJoinRequests == sanitized) {
      if (persistDesktopConfig()) {
        return true;
      }
      setSyncStatus(QStringLiteral("could not save the access handoff"));
      return false;
    }
    const auto previous = m_pendingJoinRequests;
    m_pendingJoinRequests = sanitized;
    if (!persistDesktopConfig()) {
      m_pendingJoinRequests = previous;
      setSyncStatus(QStringLiteral("could not save the access handoff"));
      return false;
    }
    emit pendingJoinRequestsChanged();
    return true;
  }

bool ChaftController::rememberWorkspaceInviteArtifact(const QString &artifactText) {
    const auto normalizedArtifactText = artifactText.trimmed();
    if (normalizedArtifactText.isEmpty() ||
        normalizedArtifactText.toUtf8().size() >
            kMaxWorkspaceInviteArtifactBytes) {
      return false;
    }
    QJsonParseError parseError;
    const auto document =
        QJsonDocument::fromJson(normalizedArtifactText.toUtf8(), &parseError);
    if (parseError.error != QJsonParseError::NoError || !document.isObject()) {
      return false;
    }
    const auto artifact = document.object();
    const auto inviteId =
        artifact.value(QStringLiteral("inviteId")).toString().trimmed();
    if (artifact.value(QStringLiteral("kind")).toString() !=
            QStringLiteral("chaft.workspace-invite.v2") ||
        inviteId.isEmpty()) {
      return false;
    }

    auto next = m_workspaceInviteArtifacts;
    next.insert(inviteId, normalizedArtifactText);
    next = sanitizedWorkspaceInviteArtifacts(next);
    if (!next.contains(inviteId)) {
      return false;
    }
    m_workspaceInviteArtifacts = next;
    if (!m_workspaceInviteArtifactStoreCanBeRewritten ||
        !saveWorkspaceInviteArtifacts(m_runtimeDir, next)) {
      m_workspaceInviteArtifactStoreDirty = true;
      return false;
    }
    m_workspaceInviteArtifactStoreDirty = false;
    return true;
  }

void ChaftController::pruneWorkspaceInviteArtifacts(const QVariantMap &snapshot) {
    auto next = sanitizedWorkspaceInviteArtifacts(m_workspaceInviteArtifacts);
    const auto now = QDateTime::currentDateTimeUtc();
    const auto snapshotWorkspaceId =
        snapshot.value(QStringLiteral("workspaceId")).toString().trimmed();
    for (const auto &inviteValue :
         snapshot.value(QStringLiteral("invites")).toList()) {
      const auto invite = inviteValue.toMap();
      const auto inviteId =
          invite.value(QStringLiteral("inviteId")).toString().trimmed();
      if (inviteId.isEmpty() || !next.contains(inviteId)) {
        continue;
      }
      QJsonParseError artifactError;
      const auto artifact = QJsonDocument::fromJson(
          next.value(inviteId).toString().toUtf8(), &artifactError);
      if (artifactError.error != QJsonParseError::NoError ||
          !artifact.isObject() ||
          artifact.object()
                  .value(QStringLiteral("workspaceId"))
                  .toString()
                  .trimmed() != snapshotWorkspaceId) {
        continue;
      }
      const auto status =
          invite.value(QStringLiteral("status")).toString().trimmed().toLower();
      const auto expiresAt = QDateTime::fromString(
          invite.value(QStringLiteral("expiresAt")).toString(), Qt::ISODate);
      const auto expired = expiresAt.isValid() && expiresAt.toUTC() <= now;
      if (status == QStringLiteral("accepted") ||
          status == QStringLiteral("revoked") || expired) {
        next.remove(inviteId);
      }
    }
    if (next == m_workspaceInviteArtifacts &&
        !m_workspaceInviteArtifactStoreDirty) {
      return;
    }
    m_workspaceInviteArtifacts = next;
    if (m_workspaceInviteArtifactStoreCanBeRewritten &&
        saveWorkspaceInviteArtifacts(m_runtimeDir,
                                     m_workspaceInviteArtifacts)) {
      m_workspaceInviteArtifactStoreDirty = false;
    } else {
      m_workspaceInviteArtifactStoreDirty = true;
    }
  }

bool ChaftController::applyPendingJoinRequestResponse(const QString &requestId,
                                       const QString &workspaceId,
                                       const QString &status,
                                       const QString &message,
                                       const QString &resolvedAt) {
    const auto normalizedRequestId = requestId.trimmed();
    const auto normalizedWorkspaceId = workspaceId.trimmed();
    const auto normalizedStatus = status.trimmed();
    if (normalizedStatus.isEmpty() ||
        (normalizedRequestId.isEmpty() && normalizedWorkspaceId.isEmpty())) {
      return false;
    }

    QString key;
    if (!normalizedRequestId.isEmpty()) {
      for (auto it = m_pendingJoinRequests.constBegin();
           it != m_pendingJoinRequests.constEnd(); ++it) {
        const auto row = it.value().toMap();
        auto rowRequestId =
            row.value(QStringLiteral("requestId")).toString().trimmed();
        if (rowRequestId.isEmpty() && it.key() == normalizedRequestId) {
          rowRequestId = it.key();
        }
        const auto rowWorkspaceId =
            row.value(QStringLiteral("workspaceId")).toString().trimmed();
        if (rowRequestId == normalizedRequestId &&
            (normalizedWorkspaceId.isEmpty() || rowWorkspaceId.isEmpty() ||
             rowWorkspaceId == normalizedWorkspaceId)) {
          key = it.key();
          break;
        }
      }
    } else {
      for (auto it = m_pendingJoinRequests.constBegin();
           it != m_pendingJoinRequests.constEnd(); ++it) {
        const auto rowWorkspaceId =
            it.value()
                .toMap()
                .value(QStringLiteral("workspaceId"))
                .toString()
                .trimmed();
        if (rowWorkspaceId == normalizedWorkspaceId) {
          if (!key.isEmpty()) {
            return false;
          }
          key = it.key();
        }
      }
    }
    if (key.isEmpty()) {
      return false;
    }

    auto next = m_pendingJoinRequests;
    auto row = next.value(key).toMap();
    const auto normalizedMessage = message.trimmed();
    const auto normalizedResolvedAt =
        resolvedAt.trimmed().isEmpty() ? currentUtcTimestamp()
                                       : resolvedAt.trimmed();
    const auto oldStatus = row.value(QStringLiteral("status")).toString();
    const auto oldMessage = row.value(QStringLiteral("error")).toString();
    const auto oldResolvedAt =
        row.value(QStringLiteral("resolvedAt")).toString();
    if (oldStatus == normalizedStatus && oldMessage == normalizedMessage &&
        oldResolvedAt == normalizedResolvedAt) {
      return persistDesktopConfig();
    }

    row.insert(QStringLiteral("status"), normalizedStatus);
    row.insert(QStringLiteral("resolvedAt"), normalizedResolvedAt);
    if (normalizedMessage.isEmpty()) {
      row.remove(QStringLiteral("error"));
    } else {
      row.insert(QStringLiteral("error"), normalizedMessage);
    }
    next.insert(key, row);
    const auto sanitized = sanitizedPendingJoinRequests(next);
    if (!sanitized.contains(key)) {
      return false;
    }
    const auto previous = m_pendingJoinRequests;
    m_pendingJoinRequests = sanitized;
    if (!persistDesktopConfig()) {
      m_pendingJoinRequests = previous;
      return false;
    }
    emit pendingJoinRequestsChanged();
    return true;
  }

void ChaftController::setWindowGeometry(const QVariantMap &windowGeometry) {
    const auto sanitized = sanitizedWindowGeometry(windowGeometry);
    if (m_windowGeometry == sanitized) {
      return;
    }
    m_windowGeometry = sanitized;
    persistDesktopConfig();
    emit windowGeometryChanged();
  }

void ChaftController::setThemeMode(const QString &themeMode) {
    const auto normalized = normalizedThemeMode(themeMode);
    if (m_themeMode == normalized) {
      return;
    }
    m_themeMode = normalized;
    persistDesktopConfig();
    emit themeModeChanged();
  }

void ChaftController::setDarkThemeId(const QString &darkThemeId) {
    const auto normalized = normalizedThemeId(darkThemeId);
    if (normalized.isEmpty() || m_darkThemeId == normalized) {
      return;
    }
    m_darkThemeId = normalized;
    persistDesktopConfig();
    emit darkThemeIdChanged();
  }

void ChaftController::setLightThemeId(const QString &lightThemeId) {
    const auto normalized = normalizedThemeId(lightThemeId);
    if (normalized.isEmpty() || m_lightThemeId == normalized) {
      return;
    }
    m_lightThemeId = normalized;
    persistDesktopConfig();
    emit lightThemeIdChanged();
  }

bool ChaftController::addBackupPeerEndpoint(const QString &peerEndpoint) {
    const auto normalized = peerEndpoint.trimmed();
    if (normalized.isEmpty()) {
      setSyncStatus(QStringLiteral("backup device required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointForPublish(
            QStringLiteral("backup:") + normalized, normalized,
            transportLabelForPeerEndpoint(normalized), &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (m_backupPeerEndpoints.contains(normalized)) {
      setSyncStatus(QStringLiteral("backup device already saved"));
      return true;
    }
    if (m_backupPeerEndpoints.size() >= kMaxSavedBackupPeerEndpoints) {
      setSyncStatus(
          QStringLiteral("backup device limit reached (%1)")
              .arg(static_cast<qlonglong>(kMaxSavedBackupPeerEndpoints)));
      return false;
    }

    auto previousEndpoints = m_backupPeerEndpoints;
    auto previousStatuses = m_backupPeerStatuses;
    m_backupPeerEndpoints.append(normalized);
    m_backupPeerEndpoints =
        normalizedBackupPeerEndpoints(m_backupPeerEndpoints);
    m_backupPeerStatuses =
        pruneBackupPeerStatuses(m_backupPeerStatuses, m_backupPeerEndpoints);
    if (!persistDesktopConfig()) {
      m_backupPeerEndpoints.swap(previousEndpoints);
      m_backupPeerStatuses.swap(previousStatuses);
      setSyncStatus(QStringLiteral("could not save the backup address on this device"));
      return false;
    }
    emit backupPeerEndpointsChanged();
    emit backupPeerStatusesChanged();
    setSyncStatus(QStringLiteral("backup address saved on this device"));
    return true;
  }

bool ChaftController::removeBackupPeerEndpoint(const QString &peerEndpoint) {
    const auto normalized = peerEndpoint.trimmed();
    auto previousEndpoints = m_backupPeerEndpoints;
    auto previousStatuses = m_backupPeerStatuses;
    const auto removed = m_backupPeerEndpoints.removeAll(normalized);
    if (removed == 0) {
      return false;
    }

    m_backupPeerStatuses.remove(normalized);
    if (!persistDesktopConfig()) {
      m_backupPeerEndpoints.swap(previousEndpoints);
      m_backupPeerStatuses.swap(previousStatuses);
      setSyncStatus(QStringLiteral("could not remove the backup address from this device"));
      return false;
    }
    if (!m_backupPeerEndpoints.isEmpty()) {
      m_nextBackupPeerIndex %= m_backupPeerEndpoints.size();
    } else {
      m_nextBackupPeerIndex = 0;
    }
    emit backupPeerEndpointsChanged();
    emit backupPeerStatusesChanged();
    setSyncStatus(QStringLiteral("backup device removed"));
    return true;
  }

} // namespace chaft::desktop
