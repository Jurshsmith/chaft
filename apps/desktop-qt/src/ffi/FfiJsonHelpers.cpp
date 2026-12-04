#include "ffi/FfiJsonHelpers.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <cstdio>
#include <cstdlib>

namespace chaft::desktop {

QVariantMap snapshotFromJson(const QByteArray &json) {
  const auto document = QJsonDocument::fromJson(json);
  if (!document.isObject()) {
    return {};
  }

  return document.object().toVariantMap();
}

QJsonObject resultValueFromJson(const QByteArray &json, QString *errorMessage) {
  const auto document = QJsonDocument::fromJson(json);
  if (!document.isObject()) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("local service returned unreadable data");
    }
    return {};
  }

  const auto result = document.object();
  if (!result.value(QStringLiteral("ok")).toBool()) {
    const auto error = result.value(QStringLiteral("error")).toObject();
    const auto message = error.value(QStringLiteral("message"))
                             .toString(QStringLiteral("Action could not finish"));
    if (errorMessage != nullptr) {
      *errorMessage = message;
    }
    return {};
  }

  const auto value = result.value(QStringLiteral("value"));
  if (!value.isObject()) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("local service returned incomplete data");
    }
    return {};
  }

  return value.toObject();
}

QString resultErrorCodeFromJson(const QByteArray &json) {
  const auto document = QJsonDocument::fromJson(json);
  if (!document.isObject()) {
    return QStringLiteral("ffi_error");
  }

  const auto result = document.object();
  if (result.value(QStringLiteral("ok")).toBool()) {
    return {};
  }
  return result.value(QStringLiteral("error"))
      .toObject()
      .value(QStringLiteral("code"))
      .toString(QStringLiteral("ffi_error"));
}

bool isPeerProtocolFailureCode(const QString &code) {
  return code == QStringLiteral("runtime_peer_protocol_failed");
}

int jsonCountOrArraySize(const QJsonObject &object, const QString &countField,
                         const QString &arrayField) {
  const auto countValue = object.value(countField);
  if (countValue.isDouble()) {
    return std::max(0, countValue.toInt(0));
  }

  return object.value(arrayField).toArray().size();
}

WorkspaceHistoryCheck workspaceHistoryCheckFromJson(
    const QJsonObject &pullResult, const QJsonObject &snapshot,
    const QString &workspaceId) {
  WorkspaceHistoryCheck result;
  if (workspaceId.isEmpty()
      || pullResult.value(QStringLiteral("workspaceId")).toString() != workspaceId
      || snapshot.value(QStringLiteral("workspaceId")).toString() != workspaceId) {
    return result;
  }
  result.receivedEventCount = jsonCountOrArraySize(
      pullResult, QStringLiteral("fetchedEventCount"), QStringLiteral("fetchedEventIds"));
  const auto requestedCount = jsonCountOrArraySize(
      pullResult, QStringLiteral("requestedEventCount"), QStringLiteral("requestedEventIds"));
  result.pendingEventCount = std::max(
      {jsonCountOrArraySize(pullResult, QStringLiteral("gapCount"), QStringLiteral("gaps")),
       jsonCountOrArraySize(snapshot, QStringLiteral("gapCount"), QStringLiteral("gaps")),
       requestedCount - result.receivedEventCount});
  if (result.pendingEventCount > 0) {
    result.outcome = QStringLiteral("catching_up");
  } else if (pullResult.value(QStringLiteral("peerHasWorkspaceHistory"))
                 .toBool(result.receivedEventCount > 0)) {
    result.outcome = QStringLiteral("checked");
  } else {
    result.outcome = QStringLiteral("unavailable");
  }
  return result;
}

int openMlsCatchupEventCountFromJson(const QJsonObject &openMlsCatchup) {
  const auto countValue = openMlsCatchup.value(QStringLiteral("eventCount"));
  if (countValue.isDouble()) {
    return std::max(0, countValue.toInt(0));
  }

  auto eventCount =
      openMlsCatchup.value(QStringLiteral("workspaceAppliedEventIds"))
          .toArray()
          .size();
  eventCount +=
      openMlsCatchup.value(QStringLiteral("workspaceProvisionedEventIds"))
          .toArray()
          .size();
  if (!openMlsCatchup.value(QStringLiteral("workspaceJoinedEventId"))
           .toString()
           .isEmpty()) {
    eventCount += 1;
  }
  for (const auto &channelGroup :
       openMlsCatchup.value(QStringLiteral("channelGroups")).toArray()) {
    const auto channelGroupObject = channelGroup.toObject();
    const auto groupCount =
        channelGroupObject.value(QStringLiteral("eventCount"));
    if (groupCount.isDouble()) {
      eventCount += std::max(0, groupCount.toInt(0));
      continue;
    }
    eventCount += channelGroupObject.value(QStringLiteral("appliedEventIds"))
                      .toArray()
                      .size();
    eventCount +=
        channelGroupObject.value(QStringLiteral("provisionedEventIds"))
            .toArray()
            .size();
    if (!channelGroupObject.value(QStringLiteral("joinedEventId"))
             .toString()
             .isEmpty()) {
      eventCount += 1;
    }
  }

  return eventCount;
}

int openMlsCatchupLocalGeneratedCountFromJson(
    const QJsonObject &openMlsCatchup) {
  auto eventCount =
      openMlsCatchup.value(QStringLiteral("workspaceProvisionedEventIds"))
          .toArray()
          .size();
  for (const auto &channelGroup :
       openMlsCatchup.value(QStringLiteral("channelGroups")).toArray()) {
    eventCount += channelGroup.toObject()
                      .value(QStringLiteral("provisionedEventIds"))
                      .toArray()
                      .size();
  }
  return eventCount;
}

QString compromiseSkippedReasonLabel(const QString &reason) {
  if (reason == QStringLiteral("remote_signals_require_review")) {
    return QStringLiteral("ask another admin to review");
  }
  if (reason == QStringLiteral("local_signals_already_handled")) {
    return QStringLiteral("already handled");
  }
  if (reason == QStringLiteral("local_secret_state_missing")) {
    return QStringLiteral("local recovery state missing");
  }
  if (reason == QStringLiteral("no_signals")) {
    return QStringLiteral("no issues");
  }

  return reason;
}

QString compromiseResponseSummaryText(const QJsonValue &responseValue) {
  if (!responseValue.isObject()) {
    return {};
  }

  const auto response = responseValue.toObject();
  const auto report = response.value(QStringLiteral("report")).toObject();
  const auto signalCount = report.value(QStringLiteral("signalCount")).toInt(0);
  if (signalCount <= 0) {
    return {};
  }

  const auto rotation = response.value(QStringLiteral("rotation")).toObject();
  const auto rotationEventCount =
      jsonCountOrArraySize(rotation, QStringLiteral("rotatedEventCount"),
                           QStringLiteral("rotatedEventIds"));
  if (rotationEventCount > 0 ||
      response.value(QStringLiteral("rotatedLocalSecretState")).toBool(false)) {
    return QStringLiteral("access refreshed for %2 issue(s), %1 update(s)")
        .arg(rotationEventCount)
        .arg(signalCount);
  }

  const auto alreadyHandledCount = jsonCountOrArraySize(
      response, QStringLiteral("alreadyHandledSignalCount"),
      QStringLiteral("alreadyHandledSignalEventIds"));
  const auto respondedCount =
      jsonCountOrArraySize(response, QStringLiteral("respondedSignalCount"),
                           QStringLiteral("respondedSignalEventIds"));
  if (alreadyHandledCount > 0 && respondedCount == 0) {
    return QStringLiteral("security already handled %1 issue(s)")
        .arg(alreadyHandledCount);
  }

  const auto skippedReason = compromiseSkippedReasonLabel(
      response.value(QStringLiteral("skippedReason")).toString());
  if (!skippedReason.isEmpty()) {
    return QStringLiteral("security review found %1 issue(s), %2")
        .arg(signalCount)
        .arg(skippedReason);
  }

  return QStringLiteral("security reviewed %1 issue(s)").arg(signalCount);
}

int compromiseResponseLocalGeneratedCount(const QJsonValue &responseValue) {
  if (!responseValue.isObject()) {
    return 0;
  }

  const auto response = responseValue.toObject();
  const auto rotation = response.value(QStringLiteral("rotation")).toObject();
  const auto rotatedEventCount =
      jsonCountOrArraySize(rotation, QStringLiteral("rotatedEventCount"),
                           QStringLiteral("rotatedEventIds"));
  if (rotatedEventCount > 0) {
    return rotatedEventCount;
  }
  return response.value(QStringLiteral("rotatedLocalSecretState"))
                 .toBool(false)
             ? 1
             : 0;
}

QString compromiseReportSummaryText(const QJsonObject &report) {
  const auto signalCount = report.value(QStringLiteral("signalCount")).toInt(0);
  if (signalCount <= 0) {
    return QStringLiteral("security review found no issues");
  }

  QStringList parts;
  parts << QStringLiteral("%1 issue(s)").arg(signalCount);

  const auto localDeviceSignalCount =
      report.value(QStringLiteral("localDeviceSignalCount")).toInt(0);
  if (localDeviceSignalCount > 0) {
    parts << QStringLiteral("%1 on this device").arg(localDeviceSignalCount);
  }

  const auto invalidSignatureCount =
      report.value(QStringLiteral("invalidSignatureCount")).toInt(0);
  if (invalidSignatureCount > 0) {
    parts << QStringLiteral("%1 could not be verified")
                 .arg(invalidSignatureCount);
  }

  if (report.value(QStringLiteral("shouldRotateLocalSecretState"))
          .toBool(false)) {
    parts << QStringLiteral("access refresh recommended");
  } else {
    const auto recommendedAction =
        report.value(QStringLiteral("recommendedAction")).toString();
    if (!recommendedAction.isEmpty()) {
      parts << recommendedAction;
    }
  }

  return QStringLiteral("security review found %1").arg(parts.join(" | "));
}

QString reindexSearchSummaryText(const QJsonObject &report) {
  const auto indexedMessageCount =
      report.value(QStringLiteral("indexedMessageCount")).toInt(0);
  return QStringLiteral("search refreshed for %1 message(s)")
      .arg(indexedMessageCount);
}

QJsonObject latestRuntimeSnapshotValue(
    RuntimeSnapshotResultJsonFn snapshotFn,
    RuntimeSnapshotLatestResultJsonFn snapshotLatestFn, FreeStringFn freeString,
    const QByteArray &runtimeDirBytes, const QByteArray &identityFileBytes,
    const QByteArray &workspaceIdBytes, std::size_t timelineLimit,
    QString *errorMessage) {
  if (freeString == nullptr ||
      (snapshotFn == nullptr && snapshotLatestFn == nullptr)) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("workspace view unavailable");
    }
    return {};
  }

  char *raw =
      snapshotLatestFn != nullptr
          ? snapshotLatestFn(runtimeDirBytes.constData(),
                             identityFileBytes.isEmpty()
                                 ? nullptr
                                 : identityFileBytes.constData(),
                             workspaceIdBytes.constData(), timelineLimit)
          : snapshotFn(runtimeDirBytes.constData(),
                       identityFileBytes.isEmpty()
                           ? nullptr
                           : identityFileBytes.constData(),
                       workspaceIdBytes.constData());

  QString readError;
  const auto json = takeFfiString(raw, freeString, &readError);
  if (!readError.isEmpty()) {
    if (errorMessage != nullptr) {
      *errorMessage = readError;
    }
    return {};
  }
  if (json.isEmpty()) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("local service returned no data");
    }
    return {};
  }

  return resultValueFromJson(json, errorMessage);
}

QJsonObject latestRuntimeSnapshotValuePreservingTimeline(
    RuntimeSnapshotResultJsonFn snapshotFn,
    RuntimeSnapshotLatestResultJsonFn snapshotLatestFn,
    RuntimeChannelSnapshotLatestResultJsonFn channelSnapshotLatestFn,
    FreeStringFn freeString, const QByteArray &runtimeDirBytes,
    const QByteArray &identityFileBytes, const QByteArray &workspaceIdBytes,
    const QByteArray &timelineChannelIdBytes, std::size_t timelineLimit,
    QString *errorMessage) {
  if (timelineChannelIdBytes.isEmpty()) {
    return latestRuntimeSnapshotValue(
        snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
        identityFileBytes, workspaceIdBytes, timelineLimit, errorMessage);
  }

  QString channelError;
  if (freeString != nullptr && channelSnapshotLatestFn != nullptr) {
    char *raw = channelSnapshotLatestFn(
        runtimeDirBytes.constData(),
        identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
        workspaceIdBytes.constData(), timelineChannelIdBytes.constData(),
        timelineLimit);
    QString readError;
    const auto json = takeFfiString(raw, freeString, &readError);
    if (!readError.isEmpty()) {
      channelError = readError;
    } else if (json.isEmpty()) {
      channelError = QStringLiteral("local service returned no data");
    } else {
      auto value = resultValueFromJson(json, &channelError);
      if (!value.isEmpty() &&
          value.value(QStringLiteral("timelineChannelId"))
                  .toString()
                  .toUtf8() == timelineChannelIdBytes) {
        return value;
      }
      if (!value.isEmpty()) {
        channelError = QStringLiteral("room history snapshot was stale");
      }
    }
  } else {
    channelError = QStringLiteral("room history unavailable");
  }

  QString fallbackError;
  auto fallback = latestRuntimeSnapshotValue(
      snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
      identityFileBytes, workspaceIdBytes, timelineLimit, &fallbackError);
  if (!fallback.isEmpty()) {
    // A workspace-wide snapshot is deliberately unscoped. In particular, do
    // not leave the disappeared or inaccessible selected room attached to it.
    fallback.insert(QStringLiteral("timelineChannelId"), QString());
    if (errorMessage != nullptr) {
      errorMessage->clear();
    }
    return fallback;
  }

  if (errorMessage != nullptr) {
    *errorMessage = fallbackError.isEmpty() ? channelError : fallbackError;
  }
  return {};
}

QString runtimeSnapshotDeviceDisplayName(const QJsonObject &snapshot,
                                         const QString &deviceId) {
  const auto normalizedDeviceId = deviceId.trimmed();
  if (normalizedDeviceId.isEmpty()) {
    return {};
  }
  for (const auto &profileValue :
       snapshot.value(QStringLiteral("profiles")).toArray()) {
    const auto profile = profileValue.toObject();
    if (profile.value(QStringLiteral("deviceId")).toString().trimmed() ==
        normalizedDeviceId) {
      return profile.value(QStringLiteral("displayName")).toString().trimmed();
    }
  }
  return {};
}

QString runtimeSnapshotDeviceAvatarId(const QJsonObject &snapshot,
                                      const QString &deviceId) {
  const auto normalizedDeviceId = deviceId.trimmed();
  if (normalizedDeviceId.isEmpty()) {
    return {};
  }
  for (const auto &profileValue :
       snapshot.value(QStringLiteral("profiles")).toArray()) {
    const auto profile = profileValue.toObject();
    if (profile.value(QStringLiteral("deviceId")).toString().trimmed() ==
        normalizedDeviceId) {
      return profile.value(QStringLiteral("avatarId")).toString().trimmed();
    }
  }
  return {};
}

QString runtimeSnapshotLinkedPersonDisplayName(const QJsonObject &snapshot,
                                               const QString &deviceId) {
  const auto normalizedDeviceId = deviceId.trimmed();
  if (normalizedDeviceId.isEmpty()) {
    return {};
  }

  QString personId;
  for (const auto &linkValue :
       snapshot.value(QStringLiteral("personDeviceLinks")).toArray()) {
    const auto link = linkValue.toObject();
    if (link.value(QStringLiteral("deviceId")).toString().trimmed() !=
        normalizedDeviceId) {
      continue;
    }
    const auto linkedDisplayName =
        link.value(QStringLiteral("personDisplayName")).toString().trimmed();
    if (!linkedDisplayName.isEmpty()) {
      return linkedDisplayName;
    }
    personId = link.value(QStringLiteral("personId")).toString().trimmed();
    break;
  }
  if (personId.isEmpty()) {
    return {};
  }
  for (const auto &profileValue :
       snapshot.value(QStringLiteral("personProfiles")).toArray()) {
    const auto profile = profileValue.toObject();
    if (profile.value(QStringLiteral("personId")).toString().trimmed() ==
        personId) {
      return profile.value(QStringLiteral("displayName")).toString().trimmed();
    }
  }
  return {};
}

QString runtimeSnapshotLinkedPersonAvatarId(const QJsonObject &snapshot,
                                            const QString &deviceId) {
  const auto normalizedDeviceId = deviceId.trimmed();
  if (normalizedDeviceId.isEmpty()) {
    return {};
  }

  QString personId;
  for (const auto &linkValue :
       snapshot.value(QStringLiteral("personDeviceLinks")).toArray()) {
    const auto link = linkValue.toObject();
    if (link.value(QStringLiteral("deviceId")).toString().trimmed() !=
        normalizedDeviceId) {
      continue;
    }
    const auto linkedAvatarId =
        link.value(QStringLiteral("personAvatarId")).toString().trimmed();
    if (!linkedAvatarId.isEmpty()) {
      return linkedAvatarId;
    }
    personId = link.value(QStringLiteral("personId")).toString().trimmed();
    break;
  }
  if (personId.isEmpty()) {
    return {};
  }
  for (const auto &profileValue :
       snapshot.value(QStringLiteral("personProfiles")).toArray()) {
    const auto profile = profileValue.toObject();
    if (profile.value(QStringLiteral("personId")).toString().trimmed() ==
        personId) {
      return profile.value(QStringLiteral("avatarId")).toString().trimmed();
    }
  }
  return {};
}

bool runtimeSnapshotHasProfilePair(const QJsonObject &snapshot,
                                   const QString &deviceId,
                                   const QString &displayName,
                                   const QString &avatarId) {
  const auto normalizedDisplayName = displayName.trimmed();
  const auto normalizedAvatarId = avatarId.trimmed();
  const auto displayNamesMatch =
      !normalizedDisplayName.isEmpty() &&
      runtimeSnapshotDeviceDisplayName(snapshot, deviceId) ==
          normalizedDisplayName &&
      runtimeSnapshotLinkedPersonDisplayName(snapshot, deviceId) ==
          normalizedDisplayName;
  return displayNamesMatch &&
         (normalizedAvatarId.isEmpty() ||
          (runtimeSnapshotDeviceAvatarId(snapshot, deviceId) ==
               normalizedAvatarId &&
           runtimeSnapshotLinkedPersonAvatarId(snapshot, deviceId) ==
               normalizedAvatarId));
}

bool runtimeSnapshotHasDisplayNamePair(const QJsonObject &snapshot,
                                       const QString &deviceId,
                                       const QString &displayName) {
  return runtimeSnapshotHasProfilePair(snapshot, deviceId, displayName,
                                       QString());
}

QVariantList resultArrayValueFromJson(const QByteArray &json,
                                      QString *errorMessage) {
  const auto document = QJsonDocument::fromJson(json);
  if (!document.isObject()) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("local service returned unreadable data");
    }
    return {};
  }

  const auto result = document.object();
  if (!result.value(QStringLiteral("ok")).toBool()) {
    const auto error = result.value(QStringLiteral("error")).toObject();
    const auto code = error.value(QStringLiteral("code"))
                          .toString(QStringLiteral("ffi_error"));
    const auto message = error.value(QStringLiteral("message"))
                             .toString(QStringLiteral("unknown error"));
    if (errorMessage != nullptr) {
      *errorMessage = code + QStringLiteral(": ") + message;
    }
    return {};
  }

  const auto value = result.value(QStringLiteral("value"));
  if (!value.isArray()) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("local service returned incomplete data");
    }
    return {};
  }

  return value.toArray().toVariantList();
}

QVariantList workspaceSummariesFromRuntime(
    RuntimeListWorkspacesResultJsonFn listFn,
    RuntimeListWorkspacePageResultJsonFn listPageFn, FreeStringFn freeString,
    const QByteArray &runtimeDirBytes, const QByteArray &identityFileBytes,
    QString *errorMessage) {
  if (freeString == nullptr) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("workspace list unavailable");
    }
    return {};
  }

  const auto identityFile =
      identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData();
  constexpr qsizetype workspaceSummaryPageLimit = 128;
  constexpr qsizetype workspaceSummaryJsonMaxBytes = 512 * 1024;
  if (listPageFn == nullptr) {
    if (listFn == nullptr) {
      if (errorMessage != nullptr) {
        *errorMessage = QStringLiteral("workspace list unavailable");
      }
      return {};
    }
    QString readError;
    const auto json =
        takeBoundedFfiString(listFn(runtimeDirBytes.constData(), identityFile),
                             freeString, workspaceSummaryJsonMaxBytes,
                             QStringLiteral("workspace summary"), &readError);
    if (!readError.isEmpty()) {
      if (errorMessage != nullptr) {
        *errorMessage = readError;
      }
      return {};
    }
    auto summaries = resultArrayValueFromJson(json, errorMessage);
    while (summaries.size() > workspaceSummaryPageLimit) {
      summaries.removeLast();
    }
    return summaries;
  }

  QString pageError;
  const auto json = takeBoundedFfiString(
      listPageFn(runtimeDirBytes.constData(), identityFile, 0,
                 static_cast<std::size_t>(workspaceSummaryPageLimit)),
      freeString, workspaceSummaryJsonMaxBytes,
      QStringLiteral("workspace summary page"), &pageError);
  if (!pageError.isEmpty()) {
    if (errorMessage != nullptr) {
      *errorMessage = pageError;
    }
    return {};
  }
  const auto page = resultValueFromJson(json, &pageError);
  if (!pageError.isEmpty()) {
    if (errorMessage != nullptr) {
      *errorMessage = pageError;
    }
    return {};
  }

  const auto workspacesValue = page.value(QStringLiteral("workspaces"));
  if (!workspacesValue.isArray()) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("workspace page did not contain workspace rows");
    }
    return {};
  }
  return workspacesValue.toArray().toVariantList();
}

QByteArray fallbackSnapshotJson() {
  return R"json({
        "workspaceId": "",
        "name": "",
        "accessPolicy": "invite_only",
        "channels": [],
        "profiles": [],
        "members": [],
        "invites": [],
        "joinRequests": [],
        "keyPackages": [],
        "peerEndpoints": [],
        "recentCommits": [],
        "securityIssues": [],
        "resolvedChannels": {},
        "timeline": [],
        "timelineChannelId": "",
        "timelineWindow": {
            "startIndex": 0,
            "itemCount": 0,
            "totalCount": 0,
            "hasMoreBefore": false,
            "hasMoreAfter": false
        },
        "channelCount": 0,
        "memberCount": 0,
        "inviteCount": 0,
        "joinRequestCount": 0,
        "keyPackageCount": 0,
        "peerEndpointCount": 0,
        "syncStatus": ""
    })json";
}

QString ffiLibraryFileName() {
#if defined(Q_OS_WIN)
  return QStringLiteral("chaft_ffi.dll");
#elif defined(Q_OS_MACOS)
  return QStringLiteral("libchaft_ffi.dylib");
#else
  return QStringLiteral("libchaft_ffi.so");
#endif
}

bool desktopPathWithinLimit(const QString &path) {
  return !path.isEmpty() && path.toUtf8().size() <= kMaxDesktopPathBytes;
}

QString normalizedDesktopPath(QString path) {
  return desktopPathWithinLimit(path) ? path : QString();
}

QString normalizedEnvironmentPath(QString path) {
  if (path.trimmed().isEmpty()) {
    return {};
  }
  return normalizedDesktopPath(path);
}

QString normalizedEnvironmentPassphrase(QString passphrase) {
  if (passphrase.trimmed().isEmpty() ||
      passphrase.toUtf8().size() > kMaxDesktopPassphraseBytes) {
    return {};
  }
  return passphrase;
}

void appendDesktopPathCandidate(QStringList *candidates, const QString &path) {
  if (desktopPathWithinLimit(path)) {
    candidates->append(path);
  }
}

QStringList ffiLibraryCandidates() {
  QStringList candidates;
#if !defined(CHAFT_RELEASE_HARDENED)
  const auto envPath = qEnvironmentVariable("CHAFT_FFI_LIBRARY");
  appendDesktopPathCandidate(&candidates, normalizedEnvironmentPath(envPath));
#endif

  const auto libraryName = ffiLibraryFileName();
  const auto appDir = QCoreApplication::applicationDirPath();

#if defined(Q_OS_MACOS)
  appendDesktopPathCandidate(
      &candidates,
      QDir(appDir).filePath(QStringLiteral("../Frameworks/") + libraryName));
#endif
  appendDesktopPathCandidate(&candidates, QDir(appDir).filePath(libraryName));
#if defined(Q_OS_UNIX) && !defined(Q_OS_MACOS) && defined(CHAFT_INSTALL_LIBDIR)
  const auto installLibDir = QStringLiteral(CHAFT_INSTALL_LIBDIR).trimmed();
  if (!installLibDir.isEmpty() && installLibDir != QStringLiteral("lib")) {
    appendDesktopPathCandidate(
        &candidates,
        QDir(appDir).filePath(QStringLiteral("../") + installLibDir +
                              QStringLiteral("/") + libraryName));
  }
#endif
  appendDesktopPathCandidate(
      &candidates,
      QDir(appDir).filePath(QStringLiteral("../lib/") + libraryName));

#if !defined(CHAFT_RELEASE_HARDENED)
  const auto currentDir = QDir::currentPath();
  appendDesktopPathCandidate(
      &candidates,
      QDir(currentDir).filePath(QStringLiteral("target/debug/") + libraryName));
  appendDesktopPathCandidate(
      &candidates,
      QDir(currentDir).filePath(QStringLiteral("target/release/") + libraryName));
  appendDesktopPathCandidate(
      &candidates,
      QDir(currentDir)
          .filePath(QStringLiteral("../../target/debug/") + libraryName));
  appendDesktopPathCandidate(
      &candidates,
      QDir(currentDir)
          .filePath(QStringLiteral("../../target/release/") + libraryName));
#endif
  return candidates;
}

void addDesktopQmlImportPath(QQmlApplicationEngine *engine, QStringList *added,
                             const QString &path) {
  const QDir dir(path);
  if (!dir.exists()) {
    return;
  }

  auto normalized = dir.canonicalPath();
  if (normalized.isEmpty()) {
    normalized = dir.absolutePath();
  }
  if (added->contains(normalized)) {
    return;
  }

  engine->addImportPath(normalized);
  added->append(normalized);
}

void addDesktopQmlImportPaths(QQmlApplicationEngine *engine) {
  QStringList added;
  const auto appDir = QDir(QCoreApplication::applicationDirPath());
#if !defined(CHAFT_RELEASE_HARDENED)
  const auto currentDir = QDir::current();
  const auto envImportRoot = normalizedEnvironmentPath(
      qEnvironmentVariable("CHAFT_DESKTOP_QML_IMPORT_ROOT"));

  addDesktopQmlImportPath(engine, &added, envImportRoot);
  if (!envImportRoot.isEmpty()) {
    return;
  }
#endif
  addDesktopQmlImportPath(engine, &added, appDir.absolutePath());
#if !defined(CHAFT_RELEASE_HARDENED)
  addDesktopQmlImportPath(engine, &added, appDir.absoluteFilePath("../../.."));
#endif
  addDesktopQmlImportPath(engine, &added,
                          appDir.absoluteFilePath("../Resources/qml"));

#if !defined(CHAFT_RELEASE_HARDENED)
  for (const auto &preset :
       {QStringLiteral("desktop-debug"), QStringLiteral("desktop-release")}) {
    const auto buildModuleRoot =
        currentDir.absoluteFilePath(QStringLiteral("build/%1/apps/desktop-qt")
                                        .arg(preset));
    addDesktopQmlImportPath(engine, &added, buildModuleRoot);
    addDesktopQmlImportPath(engine, &added,
                            QDir(buildModuleRoot).filePath("Chaft/qml"));
  }

  addDesktopQmlImportPath(engine, &added,
                          currentDir.absoluteFilePath("apps/desktop-qt/qml"));
#endif
}

void loadDesktopQml(QQmlApplicationEngine *engine) {
#if !defined(CHAFT_RELEASE_HARDENED)
  const auto configuredFile =
      normalizedEnvironmentPath(qEnvironmentVariable("CHAFT_DESKTOP_QML_FILE"));
  const QFileInfo configuredInfo(configuredFile);
  if (!configuredFile.isEmpty() && configuredInfo.exists() &&
      configuredInfo.isFile()) {
    engine->load(QUrl::fromLocalFile(configuredInfo.absoluteFilePath()));
    return;
  }
#endif

  engine->loadFromModule("Chaft", "App");
}

[[noreturn]] void finishDesktopSmoke(int code) {
  std::fflush(stdout);
  std::fflush(stderr);
  std::_Exit(code);
}

QString activeRuntimeDirPointerPath() {
#if !defined(CHAFT_RELEASE_HARDENED)
  const auto overridePath = normalizedEnvironmentPath(
      qEnvironmentVariable("CHAFT_DESKTOP_PROFILE_STATE_FILE"));
  if (QFileInfo(overridePath).isAbsolute()) {
    return overridePath;
  }
#endif
  const auto appDataDir =
      QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
  if (!desktopPathWithinLimit(appDataDir)) {
    return {};
  }
  const auto pointerPath =
      QDir(appDataDir).filePath(QStringLiteral("active-runtime-dir.json"));
  return desktopPathWithinLimit(pointerPath) ? pointerPath : QString();
}

QJsonObject readRuntimeProfileSelection() {
  const auto path = activeRuntimeDirPointerPath();
  if (path.isEmpty()) {
    return {};
  }
  QFile file(path);
  constexpr qint64 maxSelectionBytes = 8 * kMaxDesktopPathBytes;
  if (!file.open(QIODevice::ReadOnly) || file.size() > maxSelectionBytes) {
    return {};
  }
  return QJsonDocument::fromJson(file.read(maxSelectionBytes + 1)).object();
}

QString defaultRuntimeDir() {
  const auto configuredRuntimeDir =
      normalizedEnvironmentPath(qEnvironmentVariable("CHAFT_RUNTIME_DIR"));
  if (!configuredRuntimeDir.isEmpty()) {
    return configuredRuntimeDir;
  }

  const auto pointedDir = normalizedDesktopPath(readRuntimeProfileSelection()
      .value(QStringLiteral("runtimeDir")).toString());
  if (QFileInfo(pointedDir).isAbsolute() && QFileInfo(pointedDir).isDir()) {
    return pointedDir;
  }

  return installedDefaultRuntimeDir();
}

QString installedDefaultRuntimeDir() {
  const auto appDataDir =
      QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
  if (desktopPathWithinLimit(appDataDir)) {
    return appDataDir;
  }

  const auto fallbackDir =
      QDir(QDir::homePath()).filePath(QStringLiteral(".chaft"));
  return desktopPathWithinLimit(fallbackDir) ? fallbackDir : QString();
}

QString defaultRuntimeIdentityFile(const QString &runtimeDir) {
  const auto overridePath = qEnvironmentVariable("CHAFT_IDENTITY_FILE");
  if (!overridePath.isEmpty()) {
    return overridePath;
  }
  const auto selection = readRuntimeProfileSelection();
  const auto active = normalizedDesktopPath(
      selection.value(QStringLiteral("runtimeDir")).toString());
  const auto current = QFileInfo(runtimeDir).canonicalFilePath();
  if (current.isEmpty() || QFileInfo(active).canonicalFilePath() != current) {
    return {};
  }
  const auto identity = normalizedDesktopPath(
      selection.value(QStringLiteral("identityFile")).toString());
  return QFileInfo(identity).isAbsolute() ? identity : QString();
}

QString friendlyRuntimeStatusText(const QString &status) {
  const auto trimmed = status.trimmed();
  const auto normalized = trimmed.toLower();
  if (normalized.contains(
          QStringLiteral("openmlschannelrevocationpending")) ||
      normalized.contains(
          QStringLiteral("open_mls_channel_revocation_pending")) ||
      normalized.contains(
          QStringLiteral("openmls_channel_revocation_pending")) ||
      normalized.contains(
          QStringLiteral("while openmls channel access is active"))) {
    return QStringLiteral(
        "Secure room access could not be revoked on this device, so room "
        "membership was not changed. Retry from an admin device that can "
        "open this room.");
  }
  if (normalized.contains(
          QStringLiteral("openmlsworkspacerevocationpending")) ||
      normalized.contains(
          QStringLiteral("open_mls_workspace_revocation_pending")) ||
      normalized.contains(
          QStringLiteral("openmls_workspace_revocation_pending")) ||
      normalized.contains(
          QStringLiteral("while openmls workspace access is active"))) {
    return QStringLiteral(
        "Secure workspace access could not be revoked on this device, so "
        "membership was not changed. Retry from an admin device that can "
        "open this workspace.");
  }
  if (normalized.contains(QStringLiteral("channel content key is missing")) ||
      normalized.contains(QStringLiteral("missing channel content key"))) {
    return QStringLiteral(
        "This private room is still waiting for its message key. Check for "
        "updates from a teammate, then try again.");
  }
  if (normalized.contains(QStringLiteral("workspace content key is missing"))) {
    return QStringLiteral(
        "This workspace is still waiting for its message key. Check for "
        "updates from a teammate, then try again.");
  }
  if (normalized.contains(QStringLiteral("database is locked")) ||
      normalized.contains(QStringLiteral("sqlite_busy"))) {
    return QStringLiteral(
        "Local storage is briefly busy. Please try again in a moment.");
  }
  if (normalized.contains(QStringLiteral("connection refused"))) {
    return QStringLiteral(
        "Could not reach that teammate address right now. Make sure their app "
        "is open and reachable.");
  }
  if (normalized.contains(QStringLiteral("timed out")) ||
      normalized.contains(QStringLiteral("timeout"))) {
    return QStringLiteral(
        "The connection timed out before the teammate responded.");
  }
  if (normalized.contains(QStringLiteral("wrong passphrase")) ||
      normalized.contains(QStringLiteral("incorrect passphrase")) ||
      normalized.contains(QStringLiteral("invalid passphrase")) ||
      normalized.contains(QStringLiteral("aead")) ||
      normalized.contains(QStringLiteral("decryption failed"))) {
    return QStringLiteral(
        "Passphrase did not unlock this encrypted file.");
  }
  if (normalized.contains(QStringLiteral("trailing bytes")) ||
      normalized.contains(QStringLiteral("expected eof")) ||
      normalized.contains(QStringLiteral("serde_json"))) {
    return QStringLiteral(
        "The selected file or pasted text is malformed or incomplete.");
  }
  return trimmed;
}

bool replaceTargetWithStagedFile(const QString &stagedPath,
                                 const QString &targetPath,
                                 const QString &suffix, QString *error) {
  if (QDir::cleanPath(stagedPath) == QDir::cleanPath(targetPath)) {
    const QFileInfo targetInfo(targetPath);
    if (targetInfo.exists() || targetInfo.isSymLink()) {
      return true;
    }
    if (error != nullptr) {
      *error = QStringLiteral("could not save the updated export file");
    }
    return false;
  }

  const QFileInfo targetInfo(targetPath);
  const bool targetExists = targetInfo.exists() || targetInfo.isSymLink();
  const auto targetDir = targetInfo.dir();
  QString backupPath;
  if (targetExists) {
    QString candidateToken = suffix.trimmed().left(8);
    for (int attempt = 0; attempt < 8; ++attempt) {
      if (candidateToken.isEmpty()) {
        candidateToken = QUuid::createUuid().toString(QUuid::Id128).left(8);
      }
      const auto candidate = targetDir.filePath(
          QStringLiteral(".chaft-export-%1.bak").arg(candidateToken));
      const QFileInfo candidateInfo(candidate);
      if (!candidateInfo.exists() && !candidateInfo.isSymLink() &&
          QDir::cleanPath(candidate) != QDir::cleanPath(stagedPath) &&
          QDir::cleanPath(candidate) != QDir::cleanPath(targetPath)) {
        backupPath = candidate;
        break;
      }
      candidateToken.clear();
    }
    if (backupPath.isEmpty()) {
      QFile::remove(stagedPath);
      if (error != nullptr) {
        *error = QStringLiteral("could not replace the existing export file");
      }
      return false;
    }
  }

  bool movedTargetToBackup = false;
  if (targetExists) {
    if (!QFile::rename(targetPath, backupPath)) {
      QFile::remove(stagedPath);
      if (error != nullptr) {
        *error = QStringLiteral("could not replace the existing export file");
      }
      return false;
    }
    movedTargetToBackup = true;
  }

  if (!QFile::rename(stagedPath, targetPath)) {
    if (movedTargetToBackup) {
      QFile::rename(backupPath, targetPath);
    }
    QFile::remove(stagedPath);
    if (error != nullptr) {
      *error = QStringLiteral("could not save the updated export file");
    }
    return false;
  }

  if (movedTargetToBackup) {
    QFile::remove(backupPath);
  }
  return true;
}

} // namespace chaft::desktop
