#include "updates/MacUpdateImage.h"

#include <QCryptographicHash>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QProcessEnvironment>
#include <QTemporaryDir>
#include <QUuid>

#include <utility>

#include <fcntl.h>
#include <sys/stat.h>
#include <sys/xattr.h>
#include <unistd.h>

namespace chaft::desktop {
namespace {

constexpr auto kCodeSign = "/usr/bin/codesign";
constexpr auto kDiskUtility = "/usr/bin/hdiutil";
const auto kBundleName = QStringLiteral("Chaft.app");
const auto kExecutablePath = QStringLiteral("/Contents/MacOS/Chaft");
const auto kBundleRequirement = QStringLiteral(" and identifier \"app.chaft.desktop\"");
// Developer ID Application team in Chaft's public macOS release signatures.
// A release signing team change also requires updating this trust policy.
const auto kDeveloperIdRequirement =
    QStringLiteral("anchor apple generic and "
                   "certificate 1[field.1.2.840.113635.100.6.2.6] exists and "
                   "certificate leaf[field.1.2.840.113635.100.6.1.13] exists and "
                   "certificate leaf[subject.OU] = \"R2F22CC8AV\"");

struct CommandResult {
  bool ok = false;
  QByteArray output;
};

CommandResult runMacTool(const QString &program, const QStringList &arguments,
                         const std::atomic<bool> &stopping, int timeoutMs = 20000) {
  if (stopping.load()) {
    return {};
  }
  QProcess process;
  process.setProcessChannelMode(QProcess::MergedChannels);
  auto environment = QProcessEnvironment::systemEnvironment();
  environment.insert(QStringLiteral("LC_ALL"), QStringLiteral("C"));
  process.setProcessEnvironment(environment);
  process.start(program, arguments, QIODevice::ReadOnly);
  if (!process.waitForStarted(2000)) {
    return {};
  }

  QElapsedTimer timer;
  timer.start();
  QByteArray output;
  while (process.state() != QProcess::NotRunning) {
    process.waitForFinished(100);
    if (output.size() < 64 * 1024) {
      output.append(process.readAll().left(64 * 1024 - output.size()));
    } else {
      process.readAll();
    }
    if (stopping.load() || timer.elapsed() >= timeoutMs) {
      process.kill();
      process.waitForFinished(1000);
      return {};
    }
  }
  output.append(process.readAll().left(64 * 1024 - output.size()));
  return {process.exitStatus() == QProcess::NormalExit && process.exitCode() == 0,
          std::move(output)};
}

VerifiedMacUpdateImage rejected(const QString &error) {
  return {nullptr, {}, {}, {}, error};
}

bool hasSignature(const QString &path, const QString &requirement,
                  const std::atomic<bool> &stopping, bool appBundle) {
  QStringList arguments{QStringLiteral("--verify"), QStringLiteral("--strict"),
                        QStringLiteral("-R=") + requirement};
  if (appBundle) {
    arguments.append(QStringLiteral("--deep"));
    arguments.append(QStringLiteral("--all-architectures"));
  }
  arguments.append(path);
  return runMacTool(QLatin1String(kCodeSign), arguments, stopping).ok;
}

QString plistValue(const QString &plist, const QString &key, const std::atomic<bool> &stopping) {
  const auto result =
      runMacTool(QStringLiteral("/usr/bin/plutil"),
                 {QStringLiteral("-extract"), key, QStringLiteral("raw"), QStringLiteral("-expect"),
                  QStringLiteral("string"), QStringLiteral("-o"), QStringLiteral("-"), plist},
                 stopping);
  return result.ok ? QString::fromUtf8(result.output).trimmed() : QString{};
}

bool matchesRelease(const QString &candidateInfo, const MacUpdateExpectation &expected,
                    const std::atomic<bool> &stopping) {
  if (!expected.minBundleVersion.trimmed().isEmpty()) {
    bool expectedOk = false;
    bool candidateOk = false;
    const auto expectedBundle =
        expected.minBundleVersion.trimmed().toULongLong(&expectedOk);
    const auto candidateBundleStr =
        plistValue(candidateInfo, QStringLiteral("CFBundleVersion"), stopping);
    const auto candidateBundle = candidateBundleStr.toULongLong(&candidateOk);
    if (!expectedOk || !candidateOk || candidateBundle == 0 ||
        candidateBundle < expectedBundle) {
      return false;
    }
  }
  const auto version =
      plistValue(candidateInfo, QStringLiteral("ChaftDistributionVersion"), stopping);
  const auto channel = plistValue(candidateInfo, QStringLiteral("ChaftReleaseChannel"), stopping);
  const auto target = plistValue(candidateInfo, QStringLiteral("ChaftReleaseTarget"), stopping);
  if (version == expected.version && channel == expected.channel && target == expected.target) {
    return true;
  }
  // This already-published release signed the distribution version in its bundle and
  // exact target in its disk image identifier before the bundle carried both fields.
  return version == expected.version && channel.isEmpty() && target.isEmpty() &&
         expected.version == QStringLiteral("0.1.0-canary.6") &&
         expected.channel == QStringLiteral("canary") &&
         plistValue(candidateInfo, QStringLiteral("CFBundleShortVersionString"), stopping) ==
             QStringLiteral("0.1.0");
}

void preserveDownloadQuarantine(QFile &source, QFile &staged) {
  constexpr auto key = "com.apple.quarantine";
  char value[1024];
  const auto size = fgetxattr(source.handle(), key, value, sizeof(value), 0, 0);
  if (size > 0) {
    fsetxattr(staged.handle(), key, value, static_cast<size_t>(size), 0, 0);
  }
}

} // namespace

VerifiedMacUpdateImage verifyMacUpdateImage(const QString &sourcePath,
                                            const MacUpdateExpectation &expected,
                                            const std::atomic<bool> &stopping) {
  if (!QFileInfo(sourcePath).isAbsolute() ||
      QFileInfo(sourcePath).suffix().compare(QLatin1String("dmg"), Qt::CaseInsensitive) != 0) {
    return rejected(QStringLiteral("Choose the downloaded Chaft disk image (.dmg)."));
  }

  // Check the open file instead of trusting a path that can change during staging.
  const auto nativeSource = QFile::encodeName(sourcePath);
  const int sourceHandle =
      ::open(nativeSource.constData(), O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC);
  struct stat sourceDetails{};
  QFile source;
  if (sourceHandle < 0 || fstat(sourceHandle, &sourceDetails) != 0 ||
      !S_ISREG(sourceDetails.st_mode) ||
      !source.open(sourceHandle, QIODevice::ReadOnly, QFileDevice::AutoCloseHandle)) {
    if (sourceHandle >= 0) {
      ::close(sourceHandle);
    }
    return rejected(
        QStringLiteral("Could not read the disk image. Choose a local download and try again."));
  }
  if (expected.sizeBytes <= 0 || expected.sizeBytes > kMaxMacUpdateImageBytes ||
      sourceDetails.st_size != expected.sizeBytes) {
    return rejected(QStringLiteral(
        "This disk image has a different size from the release. Download it again and retry."));
  }

  auto staging =
      std::make_shared<QTemporaryDir>(QDir::tempPath() + QStringLiteral("/chaft-update-XXXXXX"));
  if (!staging->isValid()) {
    return rejected(QStringLiteral("Could not prepare the disk image for verification. Check "
                                   "available disk space and try again."));
  }
  const auto stagedPath = staging->filePath(QStringLiteral("Chaft.dmg"));
  QFile staged(stagedPath);
  if (!staged.open(QIODevice::WriteOnly | QIODevice::NewOnly)) {
    return rejected(QStringLiteral("Could not prepare the disk image for verification. Check "
                                   "available disk space and try again."));
  }

  QCryptographicHash digest(QCryptographicHash::Sha256);
  qint64 stagedBytes = 0;
  while (stagedBytes < expected.sizeBytes && !stopping.load()) {
    const auto chunk = source.read(qMin<qint64>(1024 * 1024, expected.sizeBytes - stagedBytes));
    if (chunk.isEmpty() || staged.write(chunk) != chunk.size()) {
      return rejected(QStringLiteral("Could not copy the disk image for verification. Check the "
                                     "download and available disk space."));
    }
    digest.addData(chunk);
    stagedBytes += chunk.size();
  }
  if (stagedBytes != expected.sizeBytes || !source.atEnd() || digest.result() != expected.sha256 ||
      stopping.load()) {
    return rejected(QStringLiteral(
        "This disk image differs from the release checksum. Download it again and retry."));
  }
  preserveDownloadQuarantine(source, staged);
  if (!staged.flush() || !staged.setPermissions(QFileDevice::ReadOwner)) {
    return rejected(QStringLiteral("Could not finish staging the verified disk image. Try again."));
  }
  staged.close();

  const auto architecture = expected.target == QStringLiteral("macos-arm64")
                                ? QStringLiteral("arm64")
                                : QStringLiteral("x86_64");
  const auto imageRequirement =
      kDeveloperIdRequirement +
      QStringLiteral(" and identifier \"Chaft-%1-macOS-%2\"").arg(expected.version, architecture);
  if (!hasSignature(stagedPath, imageRequirement, stopping, false)) {
    return rejected(
        QStringLiteral("Could not verify the signature for the selected Chaft disk image."));
  }
  const auto assessment =
      runMacTool(QStringLiteral("/usr/sbin/spctl"),
                 {QStringLiteral("--assess"), QStringLiteral("--type"), QStringLiteral("open"),
                  QStringLiteral("--context"), QStringLiteral("context:primary-signature"),
                  QStringLiteral("--verbose=4"), stagedPath},
                 stopping);
  if (!assessment.ok || !assessment.output.split('\n').contains("source=Notarized Developer ID")) {
    return rejected(QStringLiteral("macOS could not confirm Apple notarization for this disk "
                                   "image. Check your connection and try again."));
  }

  const auto mountPath =
      QFileInfo(staging->path()).canonicalFilePath() + QStringLiteral("/mounted");
  if (!QDir().mkdir(mountPath)) {
    return rejected(QStringLiteral("Could not prepare the disk image for inspection. Try again."));
  }
  const auto mounted = runMacTool(QLatin1String(kDiskUtility),
                                  {QStringLiteral("attach"), QStringLiteral("-readonly"),
                                   QStringLiteral("-nobrowse"), QStringLiteral("-noautoopen"),
                                   QStringLiteral("-mountpoint"), mountPath, stagedPath},
                                  stopping);
  const auto candidate = mountPath + QLatin1Char('/') + kBundleName;
  const auto candidateInfo = candidate + QStringLiteral("/Contents/Info.plist");
  const auto candidateExecutable = candidate + kExecutablePath;
  const bool matchingBundle =
      mounted.ok && QFileInfo(candidate).canonicalFilePath() == candidate &&
      QFileInfo(candidateExecutable).canonicalFilePath() == candidateExecutable &&
      hasSignature(candidate, kDeveloperIdRequirement + kBundleRequirement, stopping, true);
  const bool matchingRelease = matchingBundle && matchesRelease(candidateInfo, expected, stopping);

  QString stagedBundleDir;
  QString stagedAppPath;
  QString stageError;
  if (matchingRelease && !expected.stageAppParentDir.trimmed().isEmpty()) {
    const QString parentDir = expected.stageAppParentDir.trimmed();
    stagedBundleDir = QDir(parentDir).filePath(
        QStringLiteral(".Chaft-update-%1")
            .arg(QUuid::createUuid().toString(QUuid::WithoutBraces)));
    stagedAppPath = QDir(stagedBundleDir).filePath(kBundleName);
    if (!QDir().mkpath(stagedBundleDir)) {
      stageError = QStringLiteral(
          "Could not create temporary staging directory inside %1.")
                       .arg(parentDir);
    } else {
      ::chmod(QFile::encodeName(stagedBundleDir).constData(), 0700);
      const auto copied =
          runMacTool(QStringLiteral("/usr/bin/ditto"),
                     {QStringLiteral("--norsrc"), candidate, stagedAppPath},
                     stopping, 120000);
      if (!copied.ok) {
        stageError =
            QStringLiteral("Could not stage the verified Chaft app bundle.");
      } else {
        runMacTool(QStringLiteral("/usr/bin/xattr"),
                   {QStringLiteral("-dr"), QStringLiteral("com.apple.quarantine"),
                    stagedAppPath},
                   stopping, 20000);
        if (!hasSignature(stagedAppPath,
                          kDeveloperIdRequirement + kBundleRequirement, stopping,
                          true)) {
          stageError = QStringLiteral(
              "The staged Chaft app bundle failed post-copy signature verification.");
        }
      }
      if (!stageError.isEmpty()) {
        QDir(stagedBundleDir).removeRecursively();
        stagedBundleDir.clear();
        stagedAppPath.clear();
      }
    }
  }

  // Cleanup must run even if the app is quitting or attach only partially finished.
  const std::atomic<bool> cleanupStopping{false};
  const auto detached = runMacTool(QLatin1String(kDiskUtility),
                                   {QStringLiteral("detach"), mountPath}, cleanupStopping, 3000);
  if (!detached.ok && !QDir().rmdir(mountPath)) {
    runMacTool(QLatin1String(kDiskUtility),
               {QStringLiteral("detach"), QStringLiteral("-force"), mountPath}, cleanupStopping,
               3000);
    if (!QDir().rmdir(mountPath)) {
      staging->setAutoRemove(false);
    }
    if (!stagedBundleDir.isEmpty()) {
      QDir(stagedBundleDir).removeRecursively();
    }
    return rejected(QStringLiteral(
        "Could not close the inspected disk image. Eject it in Disk Utility and try again."));
  }
  if (!matchingBundle) {
    return rejected(
        QStringLiteral("Could not verify the signed Chaft app inside this disk image."));
  }
  if (!matchingRelease) {
    return rejected(QStringLiteral("The signed app does not identify the selected version, release "
                                   "channel, and Mac package."));
  }
  if (!stageError.isEmpty()) {
    return rejected(stageError);
  }
  return {std::move(staging), stagedPath, stagedBundleDir, stagedAppPath, {}};
}

} // namespace chaft::desktop
