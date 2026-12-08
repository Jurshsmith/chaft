#include "validation/PeerEndpointValidation.h"
#include "ffi/FfiJsonHelpers.h"

#include <QAbstractSocket>
#include <QDateTime>
#include <QFileInfo>
#include <QHostAddress>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <functional>

namespace chaft::desktop {

QStringList normalizedPeerEndpoints(QStringList endpoints) {
  QStringList normalized;
  for (const auto &endpoint : endpoints) {
    const auto trimmed = endpoint.trimmed();
    if (trimmed.isEmpty() || normalized.contains(trimmed)) {
      continue;
    }
    normalized.append(trimmed);
  }
  return normalized;
}


bool validateAttachmentFileForSend(const QString &filePath, QString *error) {
  const QFileInfo fileInfo(filePath);
  if (!fileInfo.exists()) {
    *error = QStringLiteral("attachment file not found");
    return false;
  }
  if (!fileInfo.isFile()) {
    *error = QStringLiteral("attachment must be a file");
    return false;
  }
  if (fileInfo.size() > kMaxAttachmentFileBytes) {
    *error = QStringLiteral("attachment file is too large (max 128 MB)");
    return false;
  }
  return true;
}

bool validateDeviceKeyPackageFileForPublish(const QString &filePath,
                                            QString *error) {
  const QFileInfo fileInfo(filePath);
  if (!fileInfo.exists()) {
    *error = QStringLiteral("access file not found");
    return false;
  }
  if (!fileInfo.isFile()) {
    *error = QStringLiteral("access file must be a file");
    return false;
  }
  if (fileInfo.size() > kMaxDeviceKeyPackageFileBytes) {
    *error = QStringLiteral("access file is too large (max 64 KB)");
    return false;
  }
  return true;
}

bool validateJsonTextForImport(const QString &json, qsizetype maxBytes,
                               const QString &label, const QString &maxLabel,
                               QString *error) {
  if (json.toUtf8().size() > maxBytes) {
    *error = QStringLiteral("%1 is too large (max %2)").arg(label, maxLabel);
    return false;
  }
  return true;
}

bool validateMetadataTextForWrite(const QString &value, qsizetype maxBytes,
                                  const QString &label, const QString &maxLabel,
                                  QString *error) {
  if (value.toUtf8().size() > maxBytes) {
    *error = QStringLiteral("%1 is too large (max %2)").arg(label, maxLabel);
    return false;
  }
  return true;
}

bool isValidAvatarId(const QString &avatarId) {
  const auto bytes = avatarId.trimmed().toUtf8();
  if (bytes.isEmpty() || bytes.size() > kMaxAvatarIdBytes) {
    return false;
  }
  return std::all_of(bytes.cbegin(), bytes.cend(), [](char value) {
    const auto character = static_cast<unsigned char>(value);
    return (character >= 'a' && character <= 'z') ||
           (character >= '0' && character <= '9') || character == ':' ||
           character == '_' || character == '-';
  });
}

bool isCanonicalEventId(const QString &value) {
  if (!value.startsWith(QStringLiteral("evt_"))) {
    return false;
  }
  const auto hash = value.mid(4);
  if (hash.size() != kEventIdHashHexBytes) {
    return false;
  }
  for (const auto ch : hash) {
    const auto codepoint = ch.unicode();
    if (!((codepoint >= u'0' && codepoint <= u'9') ||
          (codepoint >= u'a' && codepoint <= u'f'))) {
      return false;
    }
  }
  return true;
}

bool validateCanonicalEventIdForWrite(const QString &value,
                                      const QString &label, QString *error) {
  if (!validateMetadataTextForWrite(value, kMaxEventIdBytes, label,
                                    QStringLiteral("68 characters"), error)) {
    return false;
  }
  if (!isCanonicalEventId(value)) {
    *error = QStringLiteral("%1 must be canonical").arg(label);
    return false;
  }
  return true;
}

bool validateOpenMlsValueForWrite(const QString &value, bool allowEmptyValue,
                                  QString *error) {
  if (value.isEmpty()) {
    return allowEmptyValue;
  }

  if (allowEmptyValue) {
    return validateCanonicalEventIdForWrite(
        value, QStringLiteral("source message record"), error);
  }

  return validateMetadataTextForWrite(value, kMaxDeviceKeyPackageIdBytes,
                                      QStringLiteral("access record"),
                                      QStringLiteral("128 characters"), error);
}


bool containsAsciiWhitespace(const QString &value) {
  for (const auto ch : value) {
    if (ch.unicode() <= 0x7f && ch.isSpace()) {
      return true;
    }
  }
  return false;
}

bool isValidTcpPort(const QString &port, bool allowZeroPort) {
  if (port.isEmpty()) {
    return false;
  }
  for (const auto ch : port) {
    if (!ch.isDigit()) {
      return false;
    }
  }
  bool ok = false;
  const auto parsed = port.toUInt(&ok);
  return ok && parsed <= 65535 && (allowZeroPort || parsed > 0);
}

bool isValidDirectTcpHost(const QString &host) {
  if (host.isEmpty()) {
    return false;
  }
  for (const auto ch : host) {
    const auto codepoint = ch.unicode();
    const auto asciiAlpha =
        (codepoint >= u'a' && codepoint <= u'z') ||
        (codepoint >= u'A' && codepoint <= u'Z');
    const auto asciiDigit = codepoint >= u'0' && codepoint <= u'9';
    if (!asciiAlpha && !asciiDigit && codepoint != u'.' && codepoint != u'-' &&
        codepoint != u'_') {
      return false;
    }
  }
  return true;
}

bool splitHostPort(const QString &address, QString *host, QString *port,
                   bool *bracketedIpv6) {
  const auto normalized = address.trimmed();
  if (normalized.isEmpty() || containsAsciiWhitespace(normalized)) {
    return false;
  }

  if (normalized.startsWith(QLatin1Char('['))) {
    const auto separator = normalized.indexOf(QStringLiteral("]:"));
    if (separator <= 1) {
      return false;
    }
    *host = normalized.mid(1, separator - 1);
    *port = normalized.mid(separator + 2);
    *bracketedIpv6 = true;
    return !host->isEmpty() && !port->isEmpty();
  }

  const auto separator = normalized.lastIndexOf(QLatin1Char(':'));
  if (separator <= 0 || separator == normalized.size() - 1) {
    return false;
  }
  *host = normalized.left(separator);
  *port = normalized.mid(separator + 1);
  *bracketedIpv6 = false;
  return !host->contains(QLatin1Char(':'));
}

bool directTcpAddressIsValid(const QString &address, bool allowZeroPort) {
  QString host;
  QString port;
  auto bracketedIpv6 = false;
  if (!splitHostPort(address, &host, &port, &bracketedIpv6)) {
    return false;
  }
  if (!isValidTcpPort(port, allowZeroPort)) {
    return false;
  }

  if (bracketedIpv6) {
    QHostAddress parsed;
    return parsed.setAddress(host) &&
           parsed.protocol() == QAbstractSocket::IPv6Protocol;
  }
  return isValidDirectTcpHost(host);
}

bool directTcpPeerEndpointAddressIsValid(const QString &address) {
  return directTcpAddressIsValid(address, false);
}

bool directTcpPeerListenAddressIsValid(const QString &address) {
  return directTcpAddressIsValid(address, true);
}

bool directPeerEndpointUsesLoopback(const QString &endpoint) {
  if (supportedPeerEndpointRoute(endpoint) != PeerEndpointRoute::DirectTcp) {
    return false;
  }
  auto address = endpoint.trimmed();
  const auto schemeEnd = address.indexOf(QStringLiteral("://"));
  if (schemeEnd >= 0) {
    address = address.mid(schemeEnd + 3);
  }
  QString host;
  QString port;
  bool bracketedIpv6 = false;
  return splitHostPort(address, &host, &port, &bracketedIpv6) &&
         (host.compare(QStringLiteral("localhost"), Qt::CaseInsensitive) == 0 ||
          QHostAddress(host).isLoopback());
}

bool nativeIrohDirectAddrIsValid(const QString &address) {
  QString host;
  QString port;
  auto bracketedIpv6 = false;
  if (!splitHostPort(address, &host, &port, &bracketedIpv6) ||
      !isValidTcpPort(port, false)) {
    return false;
  }

  QHostAddress parsed;
  return parsed.setAddress(host) &&
         parsed.protocol() == (bracketedIpv6 ? QAbstractSocket::IPv6Protocol
                                             : QAbstractSocket::IPv4Protocol);
}

bool nativeIrohEndpointIdSyntaxIsValid(const QString &endpointId) {
  const auto bytes = endpointId.toUtf8();
  if (bytes.size() == 64) {
    return std::all_of(bytes.begin(), bytes.end(), [](const char byte) {
      return (byte >= '0' && byte <= '9') || (byte >= 'a' && byte <= 'f');
    });
  }
  if (bytes.size() != 52) {
    return false;
  }
  return std::all_of(bytes.begin(), bytes.end(), [](const char byte) {
    return (byte >= 'a' && byte <= 'z') || (byte >= 'A' && byte <= 'Z') ||
           (byte >= '2' && byte <= '7');
  });
}

bool nativeIrohRelayUrlIsValid(const QString &value) {
  if (value.isEmpty() || containsAsciiWhitespace(value)) {
    return false;
  }
  const QUrl url(value);
  return url.isValid() && url.scheme() == QStringLiteral("https") &&
         !url.host().isEmpty();
}

static PeerEndpointRoute classifyPeerEndpoint(const QString &endpoint,
                                                bool preferNativeDirect) {
  const auto normalized = endpoint.trimmed();
  if (normalized.isEmpty()) {
    return PeerEndpointRoute::Unsupported;
  }

  if (normalized.startsWith(QStringLiteral("direct+tcp://"))) {
    return directTcpPeerEndpointAddressIsValid(normalized.mid(13))
               ? PeerEndpointRoute::DirectTcp
               : PeerEndpointRoute::Unsupported;
  }
  if (normalized.startsWith(QStringLiteral("tcp://"))) {
    return directTcpPeerEndpointAddressIsValid(normalized.mid(6))
               ? PeerEndpointRoute::DirectTcp
               : PeerEndpointRoute::Unsupported;
  }

  if (normalized.startsWith(QStringLiteral("iroh://"))) {
    const auto rest = normalized.mid(7);
    const auto querySeparator = rest.indexOf(QLatin1Char('?'));
    if (querySeparator == 0) {
      return PeerEndpointRoute::Unsupported;
    }
    const auto endpointId =
        querySeparator < 0 ? rest : rest.left(querySeparator);
    if (!nativeIrohEndpointIdSyntaxIsValid(endpointId)) {
      return PeerEndpointRoute::Unsupported;
    }
    if (querySeparator < 0) {
      return PeerEndpointRoute::NativeIrohDiscovery;
    }
    auto query = rest.mid(querySeparator + 1);
    const auto fragmentSeparator = query.indexOf(QLatin1Char('#'));
    if (fragmentSeparator >= 0) {
      query = query.left(fragmentSeparator);
    }

    auto hasDirectAddr = false;
    auto hasRelay = false;
    for (const auto &parameter :
         query.split(QLatin1Char('&'), Qt::KeepEmptyParts)) {
      const auto equals = parameter.indexOf(QLatin1Char('='));
      const auto key = equals >= 0 ? parameter.left(equals).trimmed()
                                   : parameter.trimmed();
      const auto value =
          equals >= 0 ? parameter.mid(equals + 1).trimmed() : QString();
      if (key == QStringLiteral("relay")) {
        if (!nativeIrohRelayUrlIsValid(value)) {
          return PeerEndpointRoute::Unsupported;
        }
        hasRelay = true;
        continue;
      }
      if (key != QStringLiteral("addr") || !nativeIrohDirectAddrIsValid(value)) {
        return PeerEndpointRoute::Unsupported;
      }
      hasDirectAddr = true;
    }
    if (hasRelay && !(preferNativeDirect && hasDirectAddr)) {
      return PeerEndpointRoute::NativeIrohRelay;
    }
    return hasDirectAddr ? PeerEndpointRoute::NativeIrohDirect
                         : PeerEndpointRoute::Unsupported;
  }

  if (normalized.contains(QStringLiteral("://"))) {
    return PeerEndpointRoute::Unsupported;
  }
  return directTcpPeerEndpointAddressIsValid(normalized)
             ? PeerEndpointRoute::DirectTcp
             : PeerEndpointRoute::Unsupported;
}

PeerEndpointRoute supportedPeerEndpointRoute(const QString &endpoint) {
  return classifyPeerEndpoint(endpoint, false);
}

bool peerEndpointRouteAllowsTransport(PeerEndpointRoute route,
                                      const QString &transport) {
  const auto normalized = transport.trimmed();
  switch (route) {
  case PeerEndpointRoute::DirectTcp:
    return normalized == QStringLiteral("direct-tcp");
  case PeerEndpointRoute::NativeIrohDirect:
    return normalized == QStringLiteral("iroh") ||
           normalized == QStringLiteral("iroh-direct");
  case PeerEndpointRoute::NativeIrohRelay:
    return normalized == QStringLiteral("iroh") ||
           normalized == QStringLiteral("iroh-relay");
  case PeerEndpointRoute::NativeIrohDiscovery:
    return normalized == QStringLiteral("iroh") ||
           normalized == QStringLiteral("iroh-discovery");
  case PeerEndpointRoute::Unsupported:
    return false;
  }
  return false;
}

bool peerEndpointIsSupportedForUse(const QString &endpoint) {
  const bool allowRelays = parseEnabledFlag(
      qEnvironmentVariable("CHAFT_IROH_ALLOW_PUBLIC_RELAYS"));
  const auto route = classifyPeerEndpoint(endpoint, !allowRelays);
  if (route == PeerEndpointRoute::NativeIrohRelay) {
    return allowRelays;
  }
  if (route == PeerEndpointRoute::NativeIrohDiscovery) {
    return parseEnabledFlag(
        qEnvironmentVariable("CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY"));
  }
  return route != PeerEndpointRoute::Unsupported;
}

bool validatePeerEndpointForPublish(const QString &endpointId,
                                    const QString &endpoint,
                                    const QString &transport, QString *error) {
  if (!validateMetadataTextForWrite(endpointId, kMaxPeerEndpointIdBytes,
                                    QStringLiteral("address name"),
                                    QStringLiteral("2,304 characters"), error) ||
      !validateMetadataTextForWrite(endpoint, kMaxPeerEndpointBytes,
                                    QStringLiteral("address"),
                                    QStringLiteral("2 KB"), error) ||
      !validateMetadataTextForWrite(transport, kMaxPeerEndpointTransportBytes,
                                    QStringLiteral("address type"),
                                    QStringLiteral("64 characters"), error)) {
    return false;
  }

  const auto route = supportedPeerEndpointRoute(endpoint);
  if (route == PeerEndpointRoute::Unsupported) {
    *error = QStringLiteral(
        "Address is not recognized; paste an address shared by a teammate.");
    return false;
  }
  if (!peerEndpointIsSupportedForUse(endpoint)) {
    *error = QStringLiteral(
        "Direct relay or discovery links are turned off by network policy.");
    return false;
  }
  if (!peerEndpointRouteAllowsTransport(route, transport)) {
    *error = QStringLiteral("Address method does not match the address.");
    return false;
  }
  return true;
}

bool validatePeerEndpointForUse(const QString &endpoint, QString *error) {
  if (!validateMetadataTextForWrite(endpoint, kMaxPeerEndpointBytes,
                                    QStringLiteral("address"),
                                    QStringLiteral("2 KB"), error)) {
    return false;
  }
  const auto route = supportedPeerEndpointRoute(endpoint);
  if (route == PeerEndpointRoute::Unsupported) {
    *error = QStringLiteral(
        "Address is not supported; paste an address shared by a teammate.");
    return false;
  }
  if (!peerEndpointIsSupportedForUse(endpoint)) {
    *error = QStringLiteral(
        "Relay and discovery addresses are turned off by network policy.");
    return false;
  }
  return true;
}

bool validateDirectListenEndpointForUse(const QString &endpoint,
                                        QString *error) {
  if (!validateMetadataTextForWrite(endpoint, kMaxPeerEndpointBytes,
                                    QStringLiteral("address"),
                                    QStringLiteral("2 KB"), error)) {
    return false;
  }
  if (!directTcpPeerListenAddressIsValid(endpoint)) {
    *error =
        QStringLiteral("custom address must be host:port with numeric port");
    return false;
  }
  return true;
}

bool validatePeerEndpointListForUse(const QStringList &endpoints,
                                    QString *error) {
  if (endpoints.size() > kMaxDirectPeerEndpointListSize) {
    *error = QStringLiteral("address list is too large (max %1)")
                 .arg(static_cast<qlonglong>(kMaxDirectPeerEndpointListSize));
    return false;
  }
  for (const auto &endpoint : endpoints) {
    if (!validatePeerEndpointForUse(endpoint, error)) {
      return false;
    }
  }
  return true;
}

QStringList boundedPeerEndpoints(QStringList endpoints) {
  auto normalized = normalizedPeerEndpoints(std::move(endpoints));
  normalized.erase(std::remove_if(normalized.begin(), normalized.end(),
                                  [](const QString &endpoint) {
                                    return endpoint.toUtf8().size() >
                                               kMaxPeerEndpointBytes ||
                                           !peerEndpointIsSupportedForUse(
                                               endpoint);
                                  }),
                   normalized.end());
  return normalized;
}

QStringList normalizedBackupPeerEndpoints(QStringList endpoints) {
  auto normalized = boundedPeerEndpoints(std::move(endpoints));
  while (normalized.size() > kMaxSavedBackupPeerEndpoints) {
    normalized.removeLast();
  }
  return normalized;
}

QStringList splitPeerEndpointList(QString endpoints) {
  if (endpoints.trimmed().isEmpty() ||
      endpoints.toUtf8().size() > kMaxBackupPeerEndpointListTextBytes) {
    return {};
  }
  endpoints.replace(QLatin1Char(';'), QLatin1Char(','));
  return normalizedPeerEndpoints(
      endpoints.split(QLatin1Char(','), Qt::SkipEmptyParts));
}

QString joinedPeerEndpoints(QStringList endpoints) {
  return boundedPeerEndpoints(std::move(endpoints)).join(QLatin1Char(';'));
}

QString boundedBackupPeerStatusString(const QVariant &value,
                                      qsizetype maxBytes) {
  const auto text = value.toString().trimmed();
  if (text.isEmpty()) {
    return {};
  }
  if (text.toUtf8().size() <= maxBytes) {
    return text;
  }

  auto bounded = text.left(maxBytes);
  while (!bounded.isEmpty() && bounded.toUtf8().size() > maxBytes) {
    bounded.chop(1);
  }
  return bounded.trimmed();
}

QString normalizedBackupPeerStatusTimestamp(const QVariant &value) {
  const auto timestamp = value.toString().trimmed();
  if (timestamp.isEmpty() ||
      timestamp.toUtf8().size() > kMaxBackupPeerStatusTimestampBytes) {
    return {};
  }

  auto parsed = QDateTime::fromString(timestamp, Qt::ISODateWithMs);
  if (!parsed.isValid()) {
    parsed = QDateTime::fromString(timestamp, Qt::ISODate);
  }
  if (!parsed.isValid()) {
    return {};
  }
  return parsed.toUTC().toString(Qt::ISODateWithMs);
}

int boundedBackupPeerStatusInt(const QVariant &value, int maxValue) {
  bool ok = false;
  const auto parsed = value.toInt(&ok);
  if (!ok) {
    return 0;
  }
  return qBound(0, parsed, maxValue);
}

bool variantBoolValue(const QVariant &value, bool defaultValue) {
  if (!value.isValid() || value.isNull()) {
    return defaultValue;
  }
  return value.toBool();
}

QString variantStringValue(const QVariant &value,
                           const QString &defaultValue) {
  if (!value.isValid() || value.isNull()) {
    return defaultValue;
  }
  return value.toString();
}

static QVariantMap sanitizeBackupPeerObservation(const QVariantMap &status) {
  QVariantMap sanitized;

  const auto lastMessage =
      boundedBackupPeerStatusString(status.value(QStringLiteral("lastMessage")),
                                    kMaxBackupPeerStatusMessageBytes);
  if (!lastMessage.isEmpty()) {
    sanitized.insert(QStringLiteral("lastMessage"), lastMessage);
  }

  const auto lastAttemptAt = normalizedBackupPeerStatusTimestamp(
      status.value(QStringLiteral("lastAttemptAt")));
  if (!lastAttemptAt.isEmpty()) {
    sanitized.insert(QStringLiteral("lastAttemptAt"), lastAttemptAt);
  }
  const auto lastSuccessAt = normalizedBackupPeerStatusTimestamp(
      status.value(QStringLiteral("lastSuccessAt")));
  if (!lastSuccessAt.isEmpty()) {
    sanitized.insert(QStringLiteral("lastSuccessAt"), lastSuccessAt);
  }
  const auto lastFailureAt = normalizedBackupPeerStatusTimestamp(
      status.value(QStringLiteral("lastFailureAt")));
  if (!lastFailureAt.isEmpty()) {
    sanitized.insert(QStringLiteral("lastFailureAt"), lastFailureAt);
  }
  const auto lastCheckedAt = normalizedBackupPeerStatusTimestamp(
      status.value(QStringLiteral("lastCheckedAt")));
  if (!lastCheckedAt.isEmpty()) {
    sanitized.insert(QStringLiteral("lastCheckedAt"), lastCheckedAt);
  }
  const auto nextAttemptAfter = normalizedBackupPeerStatusTimestamp(
      status.value(QStringLiteral("nextAttemptAfter")));
  if (!nextAttemptAfter.isEmpty()) {
    sanitized.insert(QStringLiteral("nextAttemptAfter"), nextAttemptAfter);
  }
  const auto lastSuspectAt = normalizedBackupPeerStatusTimestamp(
      status.value(QStringLiteral("lastSuspectAt")));
  if (!lastSuspectAt.isEmpty()) {
    sanitized.insert(QStringLiteral("lastSuspectAt"), lastSuspectAt);
  }
  const auto lastRepairAt = normalizedBackupPeerStatusTimestamp(
      status.value(QStringLiteral("lastRepairAt")));
  if (!lastRepairAt.isEmpty()) {
    sanitized.insert(QStringLiteral("lastRepairAt"), lastRepairAt);
  }

  const auto failureCount =
      boundedBackupPeerStatusInt(status.value(QStringLiteral("failureCount")),
                                 kMaxBackupPeerStatusFailureCount);
  if (failureCount > 0) {
    sanitized.insert(QStringLiteral("failureCount"), failureCount);
  }
  const auto lastMissingBlobCount = boundedBackupPeerStatusInt(
      status.value(QStringLiteral("lastMissingBlobCount")),
      kMaxBackupPeerStatusCount);
  if (lastMissingBlobCount > 0) {
    sanitized.insert(QStringLiteral("lastMissingBlobCount"),
                     lastMissingBlobCount);
  }
  const auto lastSkippedGapCount = boundedBackupPeerStatusInt(
      status.value(QStringLiteral("lastSkippedGapCount")),
      kMaxBackupPeerStatusCount);
  if (lastSkippedGapCount > 0) {
    sanitized.insert(QStringLiteral("lastSkippedGapCount"),
                     lastSkippedGapCount);
  }
  const auto suspectScore =
      boundedBackupPeerStatusInt(status.value(QStringLiteral("suspectScore")),
                                 kMaxBackupPeerStatusSuspectScore);
  if (suspectScore > 0) {
    sanitized.insert(QStringLiteral("suspectScore"), suspectScore);
  }

  if (variantBoolValue(status.value(QStringLiteral("lastPartial")))) {
    sanitized.insert(QStringLiteral("lastPartial"), true);
  }
  if (variantBoolValue(status.value(QStringLiteral("lastSuspectPeer")))) {
    sanitized.insert(QStringLiteral("lastSuspectPeer"), true);
  }

  return sanitized;
}

QVariantMap sanitizeBackupPeerStatus(const QVariantMap &status) {
  auto sanitized = sanitizeBackupPeerObservation(status);
  const auto evidence = status.value(QStringLiteral("workspaceEvidence")).toMap();
  QList<QPair<QString, QString>> latest;
  QVariantMap scoped;
  for (auto it = evidence.cbegin(); it != evidence.cend(); ++it) {
    if (it.key().isEmpty() || it.key().toUtf8().size() > kMaxWorkspaceIdBytes) {
      continue;
    }
    const auto row = sanitizeBackupPeerObservation(it.value().toMap());
    const auto attempt = row.value(QStringLiteral("lastAttemptAt")).toString();
    if (!attempt.isEmpty()) {
      scoped.insert(it.key(), row);
      latest.append({attempt, it.key()});
    }
  }
  constexpr qsizetype maxWorkspaceEvidencePerPeer = 32;
  if (latest.size() > maxWorkspaceEvidencePerPeer) {
    std::sort(latest.begin(), latest.end(), std::greater<>());
    for (qsizetype i = maxWorkspaceEvidencePerPeer; i < latest.size(); ++i) {
      scoped.remove(latest.at(i).second);
    }
  }
  if (!scoped.isEmpty()) {
    sanitized.insert(QStringLiteral("workspaceEvidence"), scoped);
  }
  return sanitized;
}

QString transportLabelForPeerEndpoint(const QString &endpoint) {
  const auto normalized = endpoint.trimmed();
  if (normalized.startsWith(QStringLiteral("iroh://"), Qt::CaseInsensitive)) {
    if (normalized.contains(QStringLiteral("relay="), Qt::CaseInsensitive)) {
      return QStringLiteral("iroh-relay");
    }
    if (!normalized.contains(QStringLiteral("addr="), Qt::CaseInsensitive)) {
      return QStringLiteral("iroh-discovery");
    }
    return QStringLiteral("iroh-direct");
  }
  if (normalized.startsWith(QStringLiteral("iroh+relay://"),
                            Qt::CaseInsensitive) ||
      normalized.startsWith(QStringLiteral("relay://"), Qt::CaseInsensitive)) {
    return QStringLiteral("iroh-relay");
  }
  if (normalized.startsWith(QStringLiteral("iroh+discovery://"),
                            Qt::CaseInsensitive) ||
      normalized.startsWith(QStringLiteral("discovery://"),
                            Qt::CaseInsensitive)) {
    return QStringLiteral("iroh-discovery");
  }
  return QStringLiteral("direct-tcp");
}

QVariantMap pruneBackupPeerStatuses(const QVariantMap &statuses,
                                    const QStringList &backupPeerEndpoints) {
  QVariantMap pruned;
  for (const auto &endpoint :
       normalizedBackupPeerEndpoints(backupPeerEndpoints)) {
    const auto status =
        sanitizeBackupPeerStatus(statuses.value(endpoint).toMap());
    if (!status.isEmpty()) {
      pruned.insert(endpoint, status);
    }
  }
  return pruned;
}

QString currentUtcTimestamp() {
  return QDateTime::currentDateTimeUtc().toString(Qt::ISODateWithMs);
}

QString generatedInviteId() {
  return QStringLiteral("inv_") + QUuid::createUuid().toString(QUuid::Id128);
}


std::size_t configuredTimelineLimit() {
  const auto configuredLimit =
      qEnvironmentVariable("CHAFT_TIMELINE_LIMIT").trimmed();
  if (configuredLimit.isEmpty() ||
      configuredLimit.toUtf8().size() > kMaxTimelineLimitTextBytes) {
    return kDefaultTimelineLimit;
  }
  bool ok = false;
  const auto parsed = configuredLimit.toULongLong(&ok);
  if (!ok) {
    return kDefaultTimelineLimit;
  }
  return std::min<std::size_t>(static_cast<std::size_t>(parsed),
                               kMaxTimelineLimit);
}

std::size_t configuredChannelPageLimit() { return 128; }

std::size_t configuredMemberPageLimit() { return 128; }

bool queryHasSearchTerms(const QString &query) {
  for (const auto &character : query) {
    if (character.isLetterOrNumber()) {
      return true;
    }
  }
  return false;
}

qint64 hostedPeerEndpointExpiresAtMs() {
  constexpr qint64 hostedPeerEndpointTtlMs = 10 * 60 * 1000;
  return QDateTime::currentMSecsSinceEpoch() + hostedPeerEndpointTtlMs;
}

QDateTime parseUtcTimestamp(const QString &timestamp) {
  auto parsed = QDateTime::fromString(timestamp, Qt::ISODateWithMs);
  if (!parsed.isValid()) {
    parsed = QDateTime::fromString(timestamp, Qt::ISODate);
  }
  if (!parsed.isValid()) {
    return {};
  }
  return parsed.toUTC();
}

QString normalizedInviteApprovalPolicy(const QString &approvalPolicy) {
  const auto normalized = approvalPolicy.trimmed().toLower();
  if (normalized == QStringLiteral("admin_required")) {
    return normalized;
  }
  return QStringLiteral("preapproved");
}

QString normalizedWorkspaceAccessPolicy(const QString &accessPolicy) {
  const auto normalized = accessPolicy.trimmed().toLower();
  if (normalized == QStringLiteral("request_access") ||
      normalized == QStringLiteral("discoverable")) {
    return normalized;
  }
  return QStringLiteral("invite_only");
}

QString inviteSyncExpectation(const QString &peerEndpoint,
                              const QString &approvalPolicy) {
  if (normalizedInviteApprovalPolicy(approvalPolicy) ==
      QStringLiteral("admin_required")) {
    return QStringLiteral("waiting_for_admin_approval");
  }
  if (!peerEndpoint.trimmed().isEmpty()) {
    return QStringLiteral("auto_fetch_from_invite_source");
  }
  return QStringLiteral("needs_reachable_teammate");
}

QString normalizedInviteExpiresAt(const QString &expiresAt,
                                  QString *errorMessage) {
  const auto normalized = expiresAt.trimmed();
  if (normalized.isEmpty()) {
    return {};
  }
  QString metadataError;
  if (!validateMetadataTextForWrite(normalized,
                                    kMaxBackupPeerStatusTimestampBytes,
                                    QStringLiteral("invite expiry"),
                                    QStringLiteral("64 characters"),
                                    &metadataError)) {
    if (errorMessage != nullptr) {
      *errorMessage = metadataError;
    }
    return {};
  }
  const auto parsed = parseUtcTimestamp(normalized);
  if (!parsed.isValid()) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("invite expiry must be an ISO timestamp");
    }
    return {};
  }
  if (parsed <= QDateTime::currentDateTimeUtc()) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("invite expiry must be in the future");
    }
    return {};
  }
  return parsed.toString(Qt::ISODateWithMs);
}

int backupPeerCooldownSeconds(int failureCount) {
  if (failureCount <= 0) {
    return 0;
  }

  auto seconds = 15;
  for (auto i = 1; i < failureCount; ++i) {
    seconds = qMin(seconds * 2, 300);
  }
  return seconds;
}

bool backupPeerStatusInCooldown(const QVariantMap &status,
                                const QDateTime &now) {
  const auto nextAttemptAt = parseUtcTimestamp(
      status.value(QStringLiteral("nextAttemptAfter")).toString());
  if (nextAttemptAt.isValid()) {
    return now < nextAttemptAt;
  }

  const auto failureCount =
      boundedBackupPeerStatusInt(status.value(QStringLiteral("failureCount")),
                                 kMaxBackupPeerStatusFailureCount);
  const auto lastFailureAt = parseUtcTimestamp(
      status.value(QStringLiteral("lastFailureAt")).toString());
  return failureCount > 0 && lastFailureAt.isValid() &&
         lastFailureAt.secsTo(now) < backupPeerCooldownSeconds(failureCount);
}

int backupPeerSuspectScore(const QVariantMap &status) {
  const auto explicitScore = status.value(QStringLiteral("suspectScore"));
  if (explicitScore.isValid() && !explicitScore.isNull()) {
    return boundedBackupPeerStatusInt(explicitScore,
                                      kMaxBackupPeerStatusSuspectScore);
  }
  return variantBoolValue(status.value(QStringLiteral("lastSuspectPeer"))) ? 1
                                                                            : 0;
}

QStringList orderedBlobRetryPeerEndpoints(
    const QString &explicitPeerEndpoint, const QStringList &backupPeerEndpoints,
    const QVariantMap &backupPeerStatuses, const QDateTime &now) {
  QStringList ordered;
  const auto explicitPeers =
      normalizedPeerEndpoints(QStringList{explicitPeerEndpoint});
  const auto explicitPeer =
      explicitPeers.isEmpty() ? QString() : explicitPeers.first();
  if (!explicitPeer.isEmpty()) {
    ordered.append(explicitPeer);
  }

  QList<RetryPeerCandidate> candidates;
  const auto normalizedBackupPeers =
      normalizedBackupPeerEndpoints(backupPeerEndpoints);
  for (qsizetype index = 0; index < normalizedBackupPeers.size(); ++index) {
    const auto endpoint = normalizedBackupPeers.at(index);
    if (endpoint == explicitPeer) {
      continue;
    }

    const auto status =
        sanitizeBackupPeerStatus(backupPeerStatuses.value(endpoint).toMap());
    candidates.append(RetryPeerCandidate{
        endpoint,
        backupPeerStatusInCooldown(status, now),
        variantBoolValue(status.value(QStringLiteral("lastPartial"))),
        backupPeerSuspectScore(status),
        status.value(QStringLiteral("failureCount")).toInt(0),
        status.value(QStringLiteral("lastMissingBlobCount")).toInt(0),
        parseUtcTimestamp(
            status.value(QStringLiteral("nextAttemptAfter")).toString()),
        parseUtcTimestamp(
            status.value(QStringLiteral("lastSuccessAt")).toString()),
        parseUtcTimestamp(
            status.value(QStringLiteral("lastFailureAt")).toString()),
        index,
    });
  }

  std::stable_sort(
      candidates.begin(), candidates.end(),
      [](const RetryPeerCandidate &left, const RetryPeerCandidate &right) {
        if (left.cooling != right.cooling) {
          return !left.cooling;
        }
        if (left.cooling && right.cooling && left.nextAttemptAt.isValid() &&
            right.nextAttemptAt.isValid() &&
            left.nextAttemptAt != right.nextAttemptAt) {
          return left.nextAttemptAt < right.nextAttemptAt;
        }
        if ((left.suspectScore > 0) != (right.suspectScore > 0)) {
          return left.suspectScore == 0;
        }
        if (left.suspectScore != right.suspectScore) {
          return left.suspectScore < right.suspectScore;
        }
        if (left.partial != right.partial) {
          return left.partial;
        }
        if (left.partial && right.partial &&
            left.missingBlobCount != right.missingBlobCount) {
          return left.missingBlobCount > right.missingBlobCount;
        }
        if (left.failureCount != right.failureCount) {
          return left.failureCount < right.failureCount;
        }
        if (left.lastSuccessAt.isValid() != right.lastSuccessAt.isValid()) {
          return left.lastSuccessAt.isValid();
        }
        if (left.lastSuccessAt.isValid() &&
            left.lastSuccessAt != right.lastSuccessAt) {
          return left.lastSuccessAt > right.lastSuccessAt;
        }
        if (left.lastFailureAt.isValid() != right.lastFailureAt.isValid()) {
          return !left.lastFailureAt.isValid();
        }
        if (left.lastFailureAt.isValid() &&
            left.lastFailureAt != right.lastFailureAt) {
          return left.lastFailureAt < right.lastFailureAt;
        }
        return left.originalIndex < right.originalIndex;
      });

  for (const auto &candidate : candidates) {
    ordered.append(candidate.endpoint);
  }
  return normalizedPeerEndpoints(ordered);
}

bool shouldFallbackFromOpenMlsRemovalError(const QString &error) {
  const auto lower = error.toLower();
  return lower.contains(QStringLiteral("openmls")) &&
         (lower.contains(QStringLiteral("missing")) ||
          lower.contains(QStringLiteral("not found")));
}

bool isRuntimeUnlockError(const QString &error) {
  const auto lower = error.toLower();
  return lower.contains(
             QStringLiteral("encrypted identity passphrase is required")) ||
         lower.contains(
             QStringLiteral("local secret file passphrase is required")) ||
         lower.contains(QStringLiteral("authenticated decryption failed"));
}

bool parseEnabledFlag(const QString &value) {
  const auto normalized = value.trimmed().toLower();
  return normalized == QStringLiteral("1") ||
         normalized == QStringLiteral("true") ||
         normalized == QStringLiteral("yes") ||
         normalized == QStringLiteral("on");
}

bool backgroundReachabilityEnabled() {
  const auto configured =
      qEnvironmentVariable("CHAFT_DESKTOP_BACKGROUND_REACHABILITY").trimmed();
  if (configured.isEmpty() || configured.toUtf8().size() > 16) {
    return true;
  }
  return parseEnabledFlag(configured);
}

bool developmentLoopbackFallbackEnabled() {
  return parseEnabledFlag(
      qEnvironmentVariable("CHAFT_DESKTOP_ALLOW_LOOPBACK_FALLBACK"));
}

bool desktopPublicIrohRelayPolicyExplicitlyConfigured = false;

void applyDesktopReachabilityDefaults() {
  desktopPublicIrohRelayPolicyExplicitlyConfigured =
      !qEnvironmentVariableIsEmpty("CHAFT_IROH_ALLOW_PUBLIC_RELAYS");
  if (qEnvironmentVariableIsEmpty("CHAFT_IROH_ALLOW_PUBLIC_RELAYS")) {
    qputenv("CHAFT_IROH_ALLOW_PUBLIC_RELAYS", "0");
  }
  if (qEnvironmentVariableIsEmpty("CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY")) {
    qputenv("CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY", "0");
  }
}

} // namespace chaft::desktop
