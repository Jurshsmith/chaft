#pragma once

#include "ffi/FfiStringPtr.h"
#include "ffi/FfiTypes.h"

#include <QByteArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QQmlApplicationEngine>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

#include <cstddef>

namespace chaft::desktop {

QVariantMap snapshotFromJson(const QByteArray &json);
QJsonObject resultValueFromJson(const QByteArray &json, QString *errorMessage);
QString resultErrorCodeFromJson(const QByteArray &json);
bool isPeerProtocolFailureCode(const QString &code);
int jsonCountOrArraySize(const QJsonObject &object, const QString &countField,
                         const QString &arrayField);

struct WorkspaceHistoryCheck {
  QString outcome = QStringLiteral("failed");
  int receivedEventCount = 0;
  int pendingEventCount = 0;
};

WorkspaceHistoryCheck workspaceHistoryCheckFromJson(
    const QJsonObject &pullResult, const QJsonObject &snapshot,
    const QString &workspaceId);

int openMlsCatchupEventCountFromJson(const QJsonObject &openMlsCatchup);
int openMlsCatchupLocalGeneratedCountFromJson(
    const QJsonObject &openMlsCatchup);
QString compromiseSkippedReasonLabel(const QString &reason);
QString compromiseResponseSummaryText(const QJsonValue &responseValue);
int compromiseResponseLocalGeneratedCount(const QJsonValue &responseValue);
QString compromiseReportSummaryText(const QJsonObject &report);
QString reindexSearchSummaryText(const QJsonObject &report);
QJsonObject latestRuntimeSnapshotValue(
    RuntimeSnapshotResultJsonFn snapshotFn,
    RuntimeSnapshotLatestResultJsonFn snapshotLatestFn,
    FreeStringFn freeString, const QByteArray &runtimeDirBytes,
    const QByteArray &identityFileBytes, const QByteArray &workspaceIdBytes,
    std::size_t timelineLimit, QString *errorMessage);
QJsonObject latestRuntimeSnapshotValuePreservingTimeline(
    RuntimeSnapshotResultJsonFn snapshotFn,
    RuntimeSnapshotLatestResultJsonFn snapshotLatestFn,
    RuntimeChannelSnapshotLatestResultJsonFn channelSnapshotLatestFn,
    FreeStringFn freeString, const QByteArray &runtimeDirBytes,
    const QByteArray &identityFileBytes, const QByteArray &workspaceIdBytes,
    const QByteArray &timelineChannelIdBytes, std::size_t timelineLimit,
    QString *errorMessage);
QString runtimeSnapshotDeviceDisplayName(const QJsonObject &snapshot,
                                         const QString &deviceId);
QString runtimeSnapshotDeviceAvatarId(const QJsonObject &snapshot,
                                      const QString &deviceId);
QString runtimeSnapshotLinkedPersonDisplayName(const QJsonObject &snapshot,
                                               const QString &deviceId);
QString runtimeSnapshotLinkedPersonAvatarId(const QJsonObject &snapshot,
                                            const QString &deviceId);
bool runtimeSnapshotHasProfilePair(const QJsonObject &snapshot,
                                   const QString &deviceId,
                                   const QString &displayName,
                                   const QString &avatarId);
bool runtimeSnapshotHasDisplayNamePair(const QJsonObject &snapshot,
                                       const QString &deviceId,
                                       const QString &displayName);
QVariantList resultArrayValueFromJson(const QByteArray &json,
                                      QString *errorMessage);
QVariantList workspaceSummariesFromRuntime(
    RuntimeListWorkspacesResultJsonFn listWorkspacesFn,
    RuntimeListWorkspacePageResultJsonFn listWorkspacePageFn,
    FreeStringFn freeString, const QByteArray &runtimeDirBytes,
    const QByteArray &identityFileBytes, QString *errorMessage);
QByteArray fallbackSnapshotJson();
QString ffiLibraryFileName();
bool desktopPathWithinLimit(const QString &path);
QString normalizedDesktopPath(QString path);
QString normalizedEnvironmentPath(QString path);
QString normalizedEnvironmentPassphrase(QString passphrase);
void appendDesktopPathCandidate(QStringList *candidates, const QString &path);
QStringList ffiLibraryCandidates();
void addDesktopQmlImportPaths(QQmlApplicationEngine *engine);
void loadDesktopQml(QQmlApplicationEngine *engine);
[[noreturn]] void finishDesktopSmoke(int code);
QString defaultRuntimeDir();
QString installedDefaultRuntimeDir();
QString defaultRuntimeIdentityFile(const QString &runtimeDir);
QString activeRuntimeDirPointerPath();
QJsonObject readRuntimeProfileSelection();
QString friendlyRuntimeStatusText(const QString &status);
bool replaceTargetWithStagedFile(const QString &stagedPath,
                                 const QString &targetPath,
                                 const QString &suffix, QString *error);

} // namespace chaft::desktop
