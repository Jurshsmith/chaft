#include "updates/MacBundleUpdater.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileDevice>
#include <QFileInfo>
#include <QProcess>
#include <QUuid>

#include <unistd.h>

namespace chaft::desktop {
namespace {

bool isHomebrewPath(const QString &path) {
  return path.contains(QStringLiteral("/opt/homebrew/Caskroom/")) ||
         path.contains(QStringLiteral("/usr/local/Caskroom/")) ||
         path.contains(QStringLiteral("/opt/homebrew/Cellar/")) ||
         path.contains(QStringLiteral("/usr/local/Cellar/"));
}

bool isTranslocatedOrMountedImagePath(const QString &path) {
  return path.contains(QStringLiteral("/AppTranslocation/")) ||
         path.startsWith(QStringLiteral("/Volumes/"));
}

QString resolveBundlePathFromExecutable(const QString &executablePath) {
  const auto normalized = QDir::cleanPath(executablePath);
  const auto marker = QStringLiteral(".app/Contents/MacOS/");
  const qsizetype idx = normalized.lastIndexOf(marker);
  if (idx <= 0) {
    return {};
  }
  return normalized.left(idx + 4); // include ".app"
}

} // namespace

MacInstallContext
detectMacInstallContext(const QString &executablePathOverride) {
  MacInstallContext ctx;
  const QString rawExe = executablePathOverride.trimmed().isEmpty()
                             ? QCoreApplication::applicationFilePath()
                             : QDir::cleanPath(executablePathOverride.trimmed());
  const QFileInfo rawExeInfo(rawExe);
  const QString canonicalExe = rawExeInfo.canonicalFilePath();

  const QString rawBundle = resolveBundlePathFromExecutable(rawExe);
  const QString canonicalBundle =
      canonicalExe.isEmpty() ? QString()
                             : resolveBundlePathFromExecutable(canonicalExe);

  if (isHomebrewPath(rawExe) || isHomebrewPath(canonicalExe) ||
      isHomebrewPath(rawBundle) || isHomebrewPath(canonicalBundle)) {
    ctx.mode = QStringLiteral("homebrew");
    ctx.appBundlePath = !canonicalBundle.isEmpty() ? canonicalBundle : rawBundle;
    ctx.reason = QStringLiteral(
        "Chaft appears to be managed by Homebrew Cask.");
    return ctx;
  }

  if (isTranslocatedOrMountedImagePath(rawExe) ||
      isTranslocatedOrMountedImagePath(canonicalExe) || rawBundle.isEmpty()) {
    ctx.mode = QStringLiteral("manual_dmg");
    ctx.appBundlePath = rawBundle;
    ctx.reason = QStringLiteral(
        "Move Chaft.app into Applications to enable automatic in-app updates.");
    return ctx;
  }

  const QFileInfo bundleInfo(rawBundle);
  const QString resolvedBundle =
      bundleInfo.canonicalFilePath().isEmpty()
          ? rawBundle
          : bundleInfo.canonicalFilePath();
  if (!resolvedBundle.endsWith(QStringLiteral(".app")) || !bundleInfo.isDir()) {
    ctx.mode = QStringLiteral("manual_dmg");
    ctx.appBundlePath = rawBundle;
    ctx.reason = QStringLiteral(
        "Chaft is not running from an installed .app bundle.");
    return ctx;
  }

  ctx.appBundlePath = resolvedBundle;
  const QString parentDir = QFileInfo(resolvedBundle).absolutePath();
  const auto encodedParent = QFile::encodeName(parentDir);
  if (::access(encodedParent.constData(), W_OK | X_OK) != 0) {
    ctx.mode = QStringLiteral("manual_dmg");
    ctx.reason = QStringLiteral(
        "Chaft does not have permission to replace %1 directly.")
                     .arg(resolvedBundle);
    return ctx;
  }

  ctx.helperPath =
      resolvedBundle + QStringLiteral("/Contents/MacOS/ChaftUpdateHelper");
  const QFileInfo helperInfo(ctx.helperPath);
  if (!helperInfo.exists() || !helperInfo.isFile() || !helperInfo.isExecutable()) {
    ctx.mode = QStringLiteral("manual_dmg");
    ctx.reason = QStringLiteral(
        "This build does not include the atomic update helper binary.");
    return ctx;
  }

  ctx.mode = QStringLiteral("atomic_bundle");
  return ctx;
}

bool launchMacBundleSwap(const MacInstallContext &context,
                         const QString &stagedBundleDir,
                         const QString &stagedAppPath,
                         const QString &resultPath,
                         QString *errorMessage) {
  auto fail = [errorMessage](const QString &msg) {
    if (errorMessage != nullptr) {
      *errorMessage = msg;
    }
    return false;
  };

  if (context.mode != QStringLiteral("atomic_bundle") ||
      context.appBundlePath.isEmpty() || context.helperPath.isEmpty()) {
    return fail(QStringLiteral(
        "In-app atomic installation is unavailable for this installation."));
  }
  const QFileInfo stagedAppInfo(stagedAppPath);
  const QFileInfo stagedDirInfo(stagedBundleDir);
  if (!stagedDirInfo.exists() || !stagedDirInfo.isDir() ||
      !stagedAppInfo.exists() || !stagedAppInfo.isDir() ||
      !stagedAppPath.endsWith(QStringLiteral(".app"))) {
    return fail(QStringLiteral("Staged update bundle is missing."));
  }

  const QString copiedHelperPath =
      QDir(stagedBundleDir).filePath(QStringLiteral("ChaftUpdateHelper"));
  QFile::remove(copiedHelperPath);
  if (!QFile::copy(context.helperPath, copiedHelperPath) ||
      !QFile::setPermissions(copiedHelperPath,
                             QFileDevice::ReadOwner | QFileDevice::WriteOwner |
                                 QFileDevice::ExeOwner)) {
    return fail(QStringLiteral("Could not stage the update installer helper."));
  }

  const QString parentDir = QFileInfo(context.appBundlePath).absolutePath();
  const QString backupAppPath =
      QDir(parentDir).filePath(QStringLiteral(".Chaft-backup-%1.app")
                                   .arg(QUuid::createUuid().toString(
                                       QUuid::WithoutBraces)));

  const QStringList args{
      QStringLiteral("--parent-pid"),
      QString::number(QCoreApplication::applicationPid()),
      QStringLiteral("--target-app"),
      context.appBundlePath,
      QStringLiteral("--staged-app"),
      stagedAppPath,
      QStringLiteral("--backup-app"),
      backupAppPath,
      QStringLiteral("--staging-dir"),
      stagedBundleDir,
      QStringLiteral("--result"),
      resultPath,
      QStringLiteral("--relaunch"),
  };

  if (!QProcess::startDetached(copiedHelperPath, args, parentDir)) {
    return fail(QStringLiteral("Could not start the update installer helper."));
  }
  return true;
}

} // namespace chaft::desktop
