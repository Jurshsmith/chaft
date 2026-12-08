#include "updates/UpdateStateStore.h"

#include "ffi/FfiJsonHelpers.h"

#include <QDir>
#include <QFile>
#include <QFileDevice>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QUuid>

#include <algorithm>

namespace chaft::desktop {
namespace {

constexpr qint64 kMaxUpdateStateBytes = 64 * 1024;
constexpr int kCurrentUpdateStateSchemaVersion = 1;

quint64 parseNonNegativeU64(const QJsonValue &value) {
  if (!value.isDouble()) {
    return 0;
  }
  const qint64 signedVal = value.toInteger(-1);
  return signedVal > 0 ? static_cast<quint64>(signedVal) : 0;
}

UpdateStateSnapshot parseUpdateStateObject(const QJsonObject &obj) {
  UpdateStateSnapshot state;
  const int schema = obj.value(QStringLiteral("schemaVersion")).toInt(0);
  state.schemaVersion =
      std::max(kCurrentUpdateStateSchemaVersion, schema);
  state.installBucket =
      obj.value(QStringLiteral("installBucket")).toString().trimmed();
  state.minSeenDelegationVersion =
      parseNonNegativeU64(obj.value(QStringLiteral("minSeenDelegationVersion")));
  state.minSeenFeedSequence =
      parseNonNegativeU64(obj.value(QStringLiteral("minSeenFeedSequence")));
  state.snoozedVersion =
      obj.value(QStringLiteral("snoozedVersion")).toString().trimmed();
  const qint64 checked =
      obj.value(QStringLiteral("lastCheckedUnixSecs")).toInteger(0);
  state.lastCheckedUnixSecs = checked > 0 ? checked : 0;
  state.lastVerifiedState =
      obj.value(QStringLiteral("lastVerifiedState")).toString().trimmed();
  state.lastVerifiedVersion =
      obj.value(QStringLiteral("lastVerifiedVersion")).toString().trimmed();
  state.enforcedForVersion =
      obj.value(QStringLiteral("enforcedForVersion")).toString().trimmed();
  state.enforcedState =
      obj.value(QStringLiteral("enforcedState")).toString().trimmed();
  state.enforcedSyncBlocked =
      obj.value(QStringLiteral("enforcedSyncBlocked")).toBool(false);
  state.enforcedReason =
      obj.value(QStringLiteral("enforcedReason")).toString().trimmed();
  state.enforcedCve =
      obj.value(QStringLiteral("enforcedCve")).toString().trimmed();
  state.enforcedAdvisoryUrl =
      obj.value(QStringLiteral("enforcedAdvisoryUrl")).toString().trimmed();
  state.enforcedLatestVersion =
      obj.value(QStringLiteral("enforcedLatestVersion")).toString().trimmed();
  state.installAttemptId = obj.value(QStringLiteral("installAttemptId")).toString();
  state.installAttemptVersion = obj.value(QStringLiteral("installAttemptVersion")).toString();
  state.installAttemptStartedAt =
      obj.value(QStringLiteral("installAttemptStartedAt")).toInteger(0);
  return state;
}

} // namespace

QString updateStatePath(const QString &runtimeDir) {
  const auto trimmed = runtimeDir.trimmed();
  if (trimmed.isEmpty() || !desktopPathWithinLimit(trimmed)) {
    return {};
  }
  const auto path =
      QDir(trimmed).filePath(QStringLiteral("update-state.json"));
  return desktopPathWithinLimit(path) ? path : QString();
}

QString updateInstallResultPath(const QString &runtimeDir, const QString &attemptId) {
  const auto stateFile = updateStatePath(runtimeDir);
  if (stateFile.isEmpty() || attemptId.size() != 36 ||
      QUuid::fromString(attemptId).isNull()) {
    return {};
  }
  const auto path = QFileInfo(stateFile).absoluteDir().filePath(
      QStringLiteral("update-install-%1.result").arg(attemptId));
  return desktopPathWithinLimit(path) ? path : QString();
}

UpdateStateSnapshot loadUpdateState(const QString &runtimeDir) {
  UpdateStateSnapshot state;
  const auto path = updateStatePath(runtimeDir);
  if (!path.isEmpty()) {
    const QFileInfo info(path);
    if (info.exists() && info.isFile() && !info.isSymLink() &&
        info.size() > 0 && info.size() <= kMaxUpdateStateBytes) {
      QFile file(path);
      if (file.open(QIODevice::ReadOnly)) {
        const auto bytes = file.read(kMaxUpdateStateBytes + 1);
        if (bytes.size() <= kMaxUpdateStateBytes) {
          const auto doc = QJsonDocument::fromJson(bytes);
          if (doc.isObject()) {
            state = parseUpdateStateObject(doc.object());
          }
        }
      }
    }
  }
  if (state.installBucket.isEmpty()) {
    state.installBucket =
        QUuid::createUuid().toString(QUuid::WithoutBraces);
  }
  return state;
}

bool saveUpdateState(const QString &runtimeDir,
                     const UpdateStateSnapshot &state) {
  const auto path = updateStatePath(runtimeDir);
  if (path.isEmpty()) {
    return false;
  }
  const QFileInfo info(path);
  if (!info.dir().exists() && !QDir().mkpath(info.absolutePath())) {
    return false;
  }

  // Never regress monotonic anti-rollback watermarks if a newer file is on disk.
  UpdateStateSnapshot merged = state;
  if (info.exists() && info.isFile() && !info.isSymLink() &&
      info.size() <= kMaxUpdateStateBytes) {
    QFile existingFile(path);
    if (existingFile.open(QIODevice::ReadOnly)) {
      const auto existingBytes = existingFile.read(kMaxUpdateStateBytes + 1);
      const auto existingDoc = QJsonDocument::fromJson(existingBytes);
      if (existingDoc.isObject()) {
        const auto existing = parseUpdateStateObject(existingDoc.object());
        merged.schemaVersion =
            std::max(merged.schemaVersion, existing.schemaVersion);
        merged.minSeenDelegationVersion = std::max(
            merged.minSeenDelegationVersion, existing.minSeenDelegationVersion);
        merged.minSeenFeedSequence =
            std::max(merged.minSeenFeedSequence, existing.minSeenFeedSequence);
        if (merged.installBucket.trimmed().isEmpty()) {
          merged.installBucket = existing.installBucket;
        }
      }
    }
  }
  if (merged.installBucket.trimmed().isEmpty()) {
    merged.installBucket =
        QUuid::createUuid().toString(QUuid::WithoutBraces);
  }
  merged.schemaVersion =
      std::max(kCurrentUpdateStateSchemaVersion, merged.schemaVersion);

  QJsonObject obj;
  obj.insert(QStringLiteral("schemaVersion"), merged.schemaVersion);
  obj.insert(QStringLiteral("installBucket"), merged.installBucket.trimmed());
  obj.insert(QStringLiteral("minSeenDelegationVersion"),
             static_cast<qint64>(merged.minSeenDelegationVersion));
  obj.insert(QStringLiteral("minSeenFeedSequence"),
             static_cast<qint64>(merged.minSeenFeedSequence));
  obj.insert(QStringLiteral("snoozedVersion"), merged.snoozedVersion.trimmed());
  obj.insert(QStringLiteral("lastCheckedUnixSecs"), merged.lastCheckedUnixSecs);
  obj.insert(QStringLiteral("lastVerifiedState"),
             merged.lastVerifiedState.trimmed());
  obj.insert(QStringLiteral("lastVerifiedVersion"),
             merged.lastVerifiedVersion.trimmed());
  obj.insert(QStringLiteral("enforcedForVersion"),
             merged.enforcedForVersion.trimmed());
  obj.insert(QStringLiteral("enforcedState"), merged.enforcedState.trimmed());
  obj.insert(QStringLiteral("enforcedSyncBlocked"), merged.enforcedSyncBlocked);
  obj.insert(QStringLiteral("enforcedReason"), merged.enforcedReason.trimmed());
  obj.insert(QStringLiteral("enforcedCve"), merged.enforcedCve.trimmed());
  obj.insert(QStringLiteral("enforcedAdvisoryUrl"),
             merged.enforcedAdvisoryUrl.trimmed());
  obj.insert(QStringLiteral("enforcedLatestVersion"),
             merged.enforcedLatestVersion.trimmed());

  if (!merged.installAttemptId.isEmpty()) {
    obj.insert(QStringLiteral("installAttemptId"), merged.installAttemptId);
    obj.insert(QStringLiteral("installAttemptVersion"), merged.installAttemptVersion);
    obj.insert(QStringLiteral("installAttemptStartedAt"), merged.installAttemptStartedAt);
  }

  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    return false;
  }
  const auto jsonBytes = QJsonDocument(obj).toJson(QJsonDocument::Indented);
  if (file.write(jsonBytes) != jsonBytes.size() || !file.commit()) {
    return false;
  }
  QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
  return true;
}

} // namespace chaft::desktop
