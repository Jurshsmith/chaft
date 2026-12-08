#pragma once

#include <QString>
#include <QtGlobal>

namespace chaft::desktop {

struct UpdateStateSnapshot {
  int schemaVersion = 1;
  QString installBucket;
  quint64 minSeenDelegationVersion = 0;
  quint64 minSeenFeedSequence = 0;
  QString snoozedVersion;
  qint64 lastCheckedUnixSecs = 0;
  QString lastVerifiedState;
  QString lastVerifiedVersion;
  QString enforcedForVersion;
  QString enforcedState;
  bool enforcedSyncBlocked = false;
  QString enforcedReason;
  QString enforcedCve;
  QString enforcedAdvisoryUrl;
  QString enforcedLatestVersion;
  QString installAttemptId;
  QString installAttemptVersion;
  qint64 installAttemptStartedAt = 0;
};

QString updateStatePath(const QString &runtimeDir);
QString updateInstallResultPath(const QString &runtimeDir, const QString &attemptId);

UpdateStateSnapshot loadUpdateState(const QString &runtimeDir);

bool saveUpdateState(const QString &runtimeDir,
                     const UpdateStateSnapshot &state);

} // namespace chaft::desktop
