#pragma once

#include "ffi/FfiTypes.h"

#include <QDateTime>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVariant>
#include <QVariantMap>

#include <cstddef>

namespace chaft::desktop {

enum class PeerEndpointRoute {
  Unsupported,
  DirectTcp,
  NativeIrohDirect,
  NativeIrohRelay,
  NativeIrohDiscovery
};

struct RetryPeerCandidate {
  QString endpoint;
  bool cooling = false;
  bool partial = false;
  int suspectScore = 0;
  int failureCount = 0;
  int missingBlobCount = 0;
  QDateTime nextAttemptAt;
  QDateTime lastSuccessAt;
  QDateTime lastFailureAt;
  qsizetype originalIndex = 0;
};

constexpr qsizetype kMaxSavedBackupPeerEndpoints = 32;
constexpr qsizetype kMaxMessageMarkdownBytes = 64 * 1024;
constexpr qint64 kMaxAttachmentFileBytes = 128LL * 1024 * 1024;
constexpr qint64 kMaxDeviceKeyPackageFileBytes = 64LL * 1024;
constexpr qsizetype kMaxFfiPathBytes = kMaxDesktopPathBytes;
constexpr qsizetype kMaxPassphraseBytes = kMaxDesktopPassphraseBytes;
constexpr qsizetype kMaxKeyTransferJsonBytes = 256 * 1024;
constexpr qsizetype kMaxRecoveryBundleJsonBytes = 4 * 1024 * 1024;
constexpr qsizetype kMaxSearchQueryBytes = 512;
constexpr qsizetype kMaxWorkspaceNameBytes = 128;
constexpr qsizetype kMaxChannelNameBytes = 128;
constexpr qsizetype kMaxChannelTopicBytes = 512;
constexpr qsizetype kMaxChannelIdBytes = 128;
constexpr qsizetype kMaxMessageIdBytes = 128;
constexpr qsizetype kMaxDeviceKeyPackageIdBytes = 128;
constexpr qsizetype kMaxEventIdBytes = 68;
constexpr qsizetype kMaxWorkspaceRoleBytes = 16;
constexpr qsizetype kMaxInviteIdBytes = 128;
constexpr qsizetype kMaxInviteApprovalPolicyBytes = 32;
constexpr qsizetype kMaxWorkspaceAccessPolicyBytes = 32;
constexpr qsizetype kEventIdHashHexBytes = 64;
constexpr qsizetype kMaxDeviceDisplayNameBytes = 128;
constexpr qsizetype kMaxAvatarIdBytes = 64;
constexpr qsizetype kMaxInviteLabelBytes = 128;
constexpr qsizetype kMaxJoinRequestIdBytes = 128;
constexpr qsizetype kMaxJoinRequestNoteBytes = 512;
constexpr qsizetype kMaxDeviceIdReferenceBytes = 512;
constexpr qsizetype kMaxDeviceKeyPackageProtocolBytes = 128;
constexpr qsizetype kMaxAttachmentSelectorBytes = 256;
constexpr qsizetype kMaxAttachmentMediaTypeBytes = 128;
constexpr qsizetype kMaxPeerEndpointIdBytes = 2304;
constexpr qsizetype kMaxPeerEndpointBytes = 2048;
constexpr qsizetype kMaxBackupPeerEndpointListTextBytes =
    kMaxSavedBackupPeerEndpoints * (kMaxPeerEndpointBytes + 1);
constexpr qsizetype kMaxDirectPeerEndpointListSize =
    kMaxSavedBackupPeerEndpoints + 1;
constexpr qsizetype kMaxPeerEndpointTransportBytes = 64;
constexpr qsizetype kMaxBackupPeerStatusMessageBytes = 512;
constexpr qsizetype kMaxBackupPeerStatusTimestampBytes = 64;
constexpr int kMaxBackupPeerStatusFailureCount = 32;
constexpr int kMaxBackupPeerStatusCount = 1000000;
constexpr int kMaxBackupPeerStatusSuspectScore = 8;
constexpr qsizetype kMaxReactionTextBytes = 64;
constexpr std::size_t kDefaultTimelineLimit = 500;
constexpr std::size_t kMaxTimelineLimit = 500;
constexpr qsizetype kMaxTimelineLimitTextBytes = 16;

extern bool desktopPublicIrohRelayPolicyExplicitlyConfigured;
extern bool desktopPublicIrohDiscoveryPolicyExplicitlyConfigured;

QStringList normalizedPeerEndpoints(QStringList endpoints);
bool validateAttachmentFileForSend(const QString &filePath, QString *error);
bool validateDeviceKeyPackageFileForPublish(const QString &filePath, QString *error);
bool validateJsonTextForImport(const QString &json, qsizetype maxBytes, const QString &label, const QString &maxLabel, QString *error);
bool validateMetadataTextForWrite(const QString &value, qsizetype maxBytes, const QString &label, const QString &maxLabel, QString *error);
bool isValidAvatarId(const QString &avatarId);
bool isCanonicalEventId(const QString &value);
bool validateCanonicalEventIdForWrite(const QString &value, const QString &label, QString *error);
bool validateOpenMlsValueForWrite(const QString &value, bool allowEmptyValue, QString *error);
bool containsAsciiWhitespace(const QString &value);
bool isValidTcpPort(const QString &port, bool allowZeroPort);
bool isValidDirectTcpHost(const QString &host);
bool splitHostPort(const QString &address, QString *host, QString *port, bool *bracketedIpv6);
bool directTcpAddressIsValid(const QString &address, bool allowZeroPort);
bool directTcpPeerEndpointAddressIsValid(const QString &address);
bool directTcpPeerListenAddressIsValid(const QString &address);
bool nativeIrohDirectAddrIsValid(const QString &address);
bool nativeIrohEndpointIdSyntaxIsValid(const QString &endpointId);
bool nativeIrohRelayUrlIsValid(const QString &value);
PeerEndpointRoute supportedPeerEndpointRoute(const QString &endpoint);
bool directPeerEndpointUsesLoopback(const QString &endpoint);
bool peerEndpointRouteAllowsTransport(PeerEndpointRoute route, const QString &transport);
bool peerEndpointIsSupportedForUse(const QString &endpoint);
bool validatePeerEndpointForPublish(const QString &endpointId, const QString &endpoint, const QString &transport, QString *error);
bool validatePeerEndpointForUse(const QString &endpoint, QString *error);
bool validateDirectListenEndpointForUse(const QString &endpoint, QString *error);
bool validatePeerEndpointListForUse(const QStringList &endpoints, QString *error);
QStringList boundedPeerEndpoints(QStringList endpoints);
QStringList normalizedBackupPeerEndpoints(QStringList endpoints);
QStringList splitPeerEndpointList(QString endpoints);
QString joinedPeerEndpoints(QStringList endpoints);
QString boundedBackupPeerStatusString(const QVariant &value, qsizetype maxBytes);
QString normalizedBackupPeerStatusTimestamp(const QVariant &value);
int boundedBackupPeerStatusInt(const QVariant &value, int maxValue);
bool variantBoolValue(const QVariant &value, bool defaultValue = false);
QString variantStringValue(const QVariant &value, const QString &defaultValue = QString());
QVariantMap sanitizeBackupPeerStatus(const QVariantMap &status);
QString transportLabelForPeerEndpoint(const QString &endpoint);
QVariantMap pruneBackupPeerStatuses(const QVariantMap &statuses, const QStringList &backupPeerEndpoints);
QString currentUtcTimestamp();
QString generatedInviteId();
std::size_t configuredTimelineLimit();
std::size_t configuredChannelPageLimit();
std::size_t configuredMemberPageLimit();
bool queryHasSearchTerms(const QString &query);
qint64 hostedPeerEndpointExpiresAtMs();
QDateTime parseUtcTimestamp(const QString &timestamp);
QString normalizedInviteApprovalPolicy(const QString &approvalPolicy);
QString normalizedWorkspaceAccessPolicy(const QString &accessPolicy);
QString inviteSyncExpectation(const QString &peerEndpoint, const QString &approvalPolicy);
QString normalizedInviteExpiresAt(const QString &expiresAt, QString *errorMessage);
int backupPeerCooldownSeconds(int failureCount);
bool backupPeerStatusInCooldown(const QVariantMap &status, const QDateTime &now);
int backupPeerSuspectScore(const QVariantMap &status);
QStringList orderedBlobRetryPeerEndpoints( const QString &explicitPeerEndpoint, const QStringList &backupPeerEndpoints, const QVariantMap &backupPeerStatuses, const QDateTime &now);
bool shouldFallbackFromOpenMlsRemovalError(const QString &error);
bool isRuntimeUnlockError(const QString &error);
bool parseEnabledFlag(const QString &value);
bool backgroundReachabilityEnabled();
bool developmentLoopbackFallbackEnabled();
void applyDesktopReachabilityDefaults();

} // namespace chaft::desktop
