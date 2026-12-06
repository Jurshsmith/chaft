#pragma once

#include <QByteArray>
#include <QIcon>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVariantMap>

namespace chaft::desktop {

QString directMessageSlug(QString displayName, const QString &deviceId);
QString boundedChannelName(QString name);
QString directMessageChannelName(const QString &displayName, const QString &deviceId);
QString profileDisplayNameForDevice(const QVariantMap &snapshot, const QString &deviceId);
bool exportedWorkspaceKeyLooksValid(const QJsonObject &workspaceKey);
QByteArray workspaceInvitePackageJson(const QString &workspaceId, const QString &workspaceName, const QString &inviteId, const QString &requestId, const QString &deviceId, const QString &inviteeDisplayName, const QString &role, const QString &peerEndpoint, const QString &inviterDeviceId, const QString &inviterDisplayName, const QString &expiresAt, const QString &approvalPolicy, const QJsonObject &workspaceKey);
QByteArray workspaceJoinRequestJson(const QString &deviceId, const QString &displayName, const QString &note, const QString &workspaceId, const QString &workspaceName, const QString &deliveryDeviceId, const QString &deliveryDisplayName, const QString &deliveryPeerEndpoint, const QString &sourceType, const QString &sourceInviteId, const QString &sourceDisplayName, const QString &sourceApprovalPolicy, const QString &responsePeerEndpoint);
QByteArray workspaceJoinResponseJson(const QString &workspaceId, const QString &requestId, const QString &resolution, const QString &responderDeviceId, const QString &responderDisplayName);
QByteArray workspaceAccessCardJson(const QString &workspaceId, const QString &workspaceName, const QString &accessPolicy, const QString &peerEndpoint, const QString &adminDeviceId, const QString &adminDisplayName);
QString keyTransferStatusLabel(const QByteArray &bytes);
bool isWorkspaceInviteResponseText(const QString &text);
bool accessApprovalMatchesCurrentHandoff(const QString &currentText, const QString &approvalText);
bool workspaceInviteClaimRunsOnMember(const QJsonObject &request);
bool workspaceMemberCanManageAccess(const QVariantMap &snapshot,
                                    const QString &workspaceId,
                                    const QString &localDeviceId);
QStringList workspaceInviteHandoffEndpoints(const QJsonObject &artifact,
                                            const QString &legacyEndpoint,
                                            qint64 nowMs);
QString verifiedInviteDenialStatus(const QString &reason);
bool isVerifiedInviteDenialStatus(const QString &status);
bool workspaceInviteClaimErrorIsTerminal(const QString &message);
QIcon desktopNotificationIcon();
QVariantMap initialWorkspaceSnapshot();

} // namespace chaft::desktop
