#pragma once

#include <QByteArray>
#include <QString>

#include <atomic>
#include <memory>

class QTemporaryDir;

namespace chaft::desktop {

inline constexpr qint64 kMaxMacUpdateImageBytes = 512 * 1024 * 1024;

struct MacUpdateExpectation {
  QString version;
  QString channel;
  QString target;
  QByteArray sha256;
  qint64 sizeBytes;
  QString minBundleVersion;
  QString stageAppParentDir;
};

struct VerifiedMacUpdateImage {
  std::shared_ptr<QTemporaryDir> staging;
  QString path;
  QString stagedBundleDir;
  QString stagedAppPath;
  QString error;
};

VerifiedMacUpdateImage verifyMacUpdateImage(const QString &sourcePath,
                                            const MacUpdateExpectation &expected,
                                            const std::atomic<bool> &stopping);

} // namespace chaft::desktop
