#include "updates/UpdateController.h"

#if defined(Q_OS_MACOS)
#include "updates/MacUpdateImage.h"
#endif

#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QUuid>

#include <algorithm>
#include <utility>

namespace chaft::desktop {
namespace {

constexpr qint64 kMaxDownloadSizeBytes = 512 * 1024 * 1024;
constexpr int kMaxUpdateDownloadRedirects = 3;

} // namespace

QString UpdateController::maxNumericBundleVersion(const QString &lhs,
                                                  const QString &rhs) {
  bool leftOk = false;
  bool rightOk = false;
  const qulonglong left = lhs.trimmed().toULongLong(&leftOk);
  const qulonglong right = rhs.trimmed().toULongLong(&rightOk);
  if (leftOk && rightOk) {
    const qulonglong best = std::max(left, right);
    return best > 0 ? QString::number(best) : QString();
  }
  if (leftOk && left > 0) {
    return QString::number(left);
  }
  if (rightOk && right > 0) {
    return QString::number(right);
  }
  return {};
}

bool UpdateController::openUpdateDownload() {
  if (!m_updateAvailable || m_checking) {
    return false;
  }
  const QUrl url(m_latestDownloadUrl);
  if (!isTrustedUpdateHost(url)) {
    m_statusMessage =
        QStringLiteral("Download link is missing or not from a trusted host.");
    emit stateChanged();
    return false;
  }
  if (!QDesktopServices::openUrl(url)) {
    m_statusMessage =
        QStringLiteral("Could not open your web browser for the download link.");
    emit stateChanged();
    return false;
  }
  return true;
}

bool UpdateController::updateImageVerificationAvailable() const {
#if defined(Q_OS_MACOS)
  static const QRegularExpression checksum(QStringLiteral("^[0-9a-fA-F]{64}$"));
  const QUrl download(m_latestDownloadUrl);
  return m_updateAvailable && !m_checking &&
         (m_releaseTarget == QStringLiteral("macos-arm64") ||
          m_releaseTarget == QStringLiteral("macos-x86_64")) &&
         m_latestSigningStatus == QStringLiteral("notarized") &&
         m_latestSizeBytes > 0 && m_latestSizeBytes <= kMaxMacUpdateImageBytes &&
         checksum.match(m_latestSha256).hasMatch() &&
         download.path().endsWith(QStringLiteral(".dmg"), Qt::CaseInsensitive);
#else
  return false;
#endif
}

void UpdateController::beginImageVerification(const QString &localPath,
                                              bool deleteDownloadAfter) {
#if defined(Q_OS_MACOS)
  m_verifyingUpdateImage = true;
  m_updateImageStatus =
      QStringLiteral("Verifying the disk image and its Apple signature…");
  const auto revision = m_releaseRevision;
  const QString stageParent =
      (installMode() == QStringLiteral("atomic_bundle") &&
       !m_installContext.appBundlePath.isEmpty())
          ? QFileInfo(m_installContext.appBundlePath).absolutePath()
          : QString();
  const MacUpdateExpectation expected{
      m_latestVersion,
      m_releaseChannel,
      m_releaseTarget,
      QByteArray::fromHex(m_latestSha256.toLatin1()),
      m_latestSizeBytes,
      maxNumericBundleVersion(m_currentBundleVersion, m_latestBundleVersion),
      stageParent};
  m_verificationWorker.start([this, localPath, expected, revision,
                              deleteDownloadAfter]() {
    const auto result =
        verifyMacUpdateImage(localPath, expected, m_verificationStopping);
    if (m_verificationStopping.load()) {
      if (!result.stagedBundleDir.isEmpty()) {
        QDir(result.stagedBundleDir).removeRecursively();
      }
      return;
    }
    QMetaObject::invokeMethod(
        this,
        [this, result, revision, deleteDownloadAfter]() {
          if (deleteDownloadAfter) {
            finishDownloadCleanup();
          }
          m_verifyingUpdateImage = false;
          if (revision == m_releaseRevision && updateImageVerificationAvailable()) {
            m_verifiedUpdatePath = result.path;
            m_verifiedUpdateStaging = result.staging;
            m_stagedBundleDir = result.stagedBundleDir;
            m_stagedAppPath = result.stagedAppPath;
            m_updateImageError = !result.error.isEmpty();
            if (m_updateImageError) {
              m_updateImageStatus = result.error;
            } else if (!m_stagedAppPath.isEmpty()) {
              m_updateImageStatus =
                  QStringLiteral("Chaft %1 verified and ready to install.")
                      .arg(m_latestVersion);
            } else {
              m_updateImageStatus = QStringLiteral(
                  "Chaft %1 verified. The Apple-notarized disk image is ready to open.")
                  .arg(m_latestVersion);
            }
          } else if (!result.stagedBundleDir.isEmpty()) {
            QDir(result.stagedBundleDir).removeRecursively();
          }
          emit stateChanged();
        },
        Qt::QueuedConnection);
  });
  emit stateChanged();
#else
  Q_UNUSED(localPath);
  Q_UNUSED(deleteDownloadAfter);
#endif
}

void UpdateController::verifyUpdateImage(const QUrl &file) {
#if defined(Q_OS_MACOS)
  if (!updateImageVerificationAvailable() || m_verifyingUpdateImage ||
      m_downloadingUpdate) {
    return;
  }
  clearImageVerification();
  if (!file.isLocalFile() || !file.host().isEmpty()) {
    m_updateImageError = true;
    m_updateImageStatus =
        QStringLiteral("Choose a local Chaft disk image (.dmg).");
    emit stateChanged();
    return;
  }
  beginImageVerification(file.toLocalFile(), false);
#else
  Q_UNUSED(file);
#endif
}

bool UpdateController::downloadAndStageUpdate() {
#if defined(Q_OS_MACOS)
  if (!updateImageVerificationAvailable() || m_checking ||
      m_verifyingUpdateImage || m_downloadingUpdate) {
    return false;
  }
  const QUrl url(m_latestDownloadUrl);
  if (!isTrustedUpdateHost(url)) {
    m_updateImageError = true;
    m_updateImageStatus =
        QStringLiteral("Download link is missing or not from a trusted host.");
    emit stateChanged();
    return false;
  }
  clearImageVerification();
  finishDownloadCleanup();

  auto staging = std::make_shared<QTemporaryDir>(
      QDir::tempPath() + QStringLiteral("/chaft-dl-XXXXXX"));
  if (!staging->isValid()) {
    m_updateImageError = true;
    m_updateImageStatus =
        QStringLiteral("Could not prepare temporary space for the update.");
    emit stateChanged();
    return false;
  }
  auto file = std::make_unique<QFile>(
      staging->filePath(QStringLiteral("Chaft-download.dmg")));
  if (!file->open(QIODevice::WriteOnly | QIODevice::Truncate)) {
    m_updateImageError = true;
    m_updateImageStatus =
        QStringLiteral("Could not create the temporary update file.");
    emit stateChanged();
    return false;
  }
  m_downloadStaging = std::move(staging);
  m_downloadFile = std::move(file);
  m_downloadedBytes = 0;
  m_downloadingUpdate = true;
  m_downloadProgress = 0.0;
  m_updateImageError = false;
  m_updateImageStatus =
      QStringLiteral("Downloading Chaft %1…").arg(m_latestVersion);
  emit stateChanged();

  startDownloadRequest(url, 0);
  return true;
#else
  return false;
#endif
}

void UpdateController::startDownloadRequest(const QUrl &url,
                                            int redirectDepth) {
  QNetworkRequest request(url);
  request.setAttribute(QNetworkRequest::RedirectPolicyAttribute,
                       QNetworkRequest::ManualRedirectPolicy);
  request.setTransferTimeout(120000);
  request.setHeader(QNetworkRequest::UserAgentHeader,
                    QStringLiteral("ChaftDesktop/%1 (%2)")
                        .arg(m_currentVersion, m_releaseTarget));

  auto *reply = m_network.get(request);
  m_downloadReply = reply;

  connect(reply, &QNetworkReply::metaDataChanged, this, [this, reply]() {
    const int statusCode =
        reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (statusCode >= 300 && statusCode < 400) {
      return;
    }
    const auto len = reply->header(QNetworkRequest::ContentLengthHeader);
    if (len.isValid() &&
        (len.toLongLong() > kMaxDownloadSizeBytes ||
         (m_latestSizeBytes > 0 && len.toLongLong() > m_latestSizeBytes))) {
      m_updateImageError = true;
      m_updateImageStatus = QStringLiteral(
          "Update package exceeded the expected release size.");
      reply->abort();
    }
  });

  connect(reply, &QNetworkReply::readyRead, this, [this, reply]() {
    if (!m_downloadingUpdate || m_downloadFile == nullptr) {
      return;
    }
    const int statusCode =
        reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (statusCode >= 300 && statusCode < 400) {
      return;
    }
    const QByteArray chunk = reply->readAll();
    if (chunk.isEmpty()) {
      return;
    }
    if ((m_latestSizeBytes > 0 &&
         m_downloadedBytes + chunk.size() > m_latestSizeBytes) ||
        m_downloadedBytes + chunk.size() > kMaxDownloadSizeBytes) {
      m_updateImageError = true;
      m_updateImageStatus = QStringLiteral(
          "Downloaded update exceeded the expected package size.");
      reply->abort();
      return;
    }
    if (m_downloadFile->write(chunk) != chunk.size()) {
      m_updateImageError = true;
      m_updateImageStatus =
          QStringLiteral("Could not save the downloaded update to disk.");
      reply->abort();
      return;
    }
    m_downloadedBytes += chunk.size();
    if (m_latestSizeBytes > 0) {
      m_downloadProgress =
          std::clamp(static_cast<double>(m_downloadedBytes) /
                         static_cast<double>(m_latestSizeBytes),
                     0.0, 1.0);
      emit stateChanged();
    }
  });

  connect(reply, &QNetworkReply::finished, this,
          [this, reply, url, redirectDepth]() {
            if (m_downloadReply == reply) {
              m_downloadReply.clear();
            }
            reply->deleteLater();
            if (!m_downloadingUpdate) {
              finishDownloadCleanup();
              return;
            }

            const int statusCode =
                reply->attribute(QNetworkRequest::HttpStatusCodeAttribute)
                    .toInt();
            if (reply->error() == QNetworkReply::NoError && statusCode >= 300 &&
                statusCode < 400) {
              if (redirectDepth >= kMaxUpdateDownloadRedirects) {
                m_downloadingUpdate = false;
                finishDownloadCleanup();
                m_updateImageError = true;
                m_updateImageStatus =
                    QStringLiteral("Update download redirected too many times.");
                emit stateChanged();
                return;
              }
              const QUrl nextUrl = url.resolved(
                  reply->attribute(QNetworkRequest::RedirectionTargetAttribute)
                      .toUrl());
              if (!isTrustedUpdateHost(nextUrl)) {
                m_downloadingUpdate = false;
                finishDownloadCleanup();
                m_updateImageError = true;
                m_updateImageStatus = QStringLiteral(
                    "Update download redirected to an untrusted host.");
                emit stateChanged();
                return;
              }
              startDownloadRequest(nextUrl, redirectDepth + 1);
              return;
            }

            m_downloadingUpdate = false;
            if (reply->error() != QNetworkReply::NoError || statusCode < 200 ||
                statusCode >= 300 || m_updateImageError) {
              finishDownloadCleanup();
              m_updateImageError = true;
              if (m_updateImageStatus.isEmpty()) {
                m_updateImageStatus =
                    QStringLiteral("Could not download the update package.");
              }
              emit stateChanged();
              return;
            }

            if (m_latestSizeBytes > 0 && m_downloadedBytes != m_latestSizeBytes) {
              finishDownloadCleanup();
              m_updateImageError = true;
              m_updateImageStatus =
                  QStringLiteral("Downloaded update was incomplete. Try again.");
              emit stateChanged();
              return;
            }

            if (m_downloadFile == nullptr || !m_downloadFile->flush()) {
              finishDownloadCleanup();
              m_updateImageError = true;
              m_updateImageStatus = QStringLiteral(
                  "Could not finish writing the downloaded update.");
              emit stateChanged();
              return;
            }
            const QString downloadedPath = m_downloadFile->fileName();
            m_downloadFile->close();
            m_downloadProgress = 1.0;
            beginImageVerification(downloadedPath, true);
          });
}

void UpdateController::abortDownloadInternal() {
  m_downloadingUpdate = false;
  m_downloadProgress = 0.0;
  if (!m_downloadReply.isNull()) {
    m_downloadReply->disconnect(this);
    m_downloadReply->abort();
    m_downloadReply->deleteLater();
    m_downloadReply.clear();
  }
  finishDownloadCleanup();
}

void UpdateController::cancelUpdateDownload() {
  abortDownloadInternal();
  m_updateImageError = false;
  m_updateImageStatus = QStringLiteral("Update download cancelled.");
  emit stateChanged();
}

void UpdateController::finishDownloadCleanup() {
  if (m_downloadFile != nullptr) {
    if (m_downloadFile->isOpen()) {
      m_downloadFile->close();
    }
    m_downloadFile.reset();
  }
  m_downloadStaging.reset();
  m_downloadedBytes = 0;
}

bool UpdateController::applyStagedUpdateAndRestart() {
#if defined(Q_OS_MACOS)
  if (!m_updateAvailable || !stagedUpdateReady() || m_installingUpdate ||
      m_updateInstallResultPending || installMode() != QStringLiteral("atomic_bundle")) {
    return false;
  }
  if (m_upgradeShutdownHandler && !m_upgradeShutdownHandler()) {
    offerManualUpdateAfterInstallFailure(
        QStringLiteral("Could not safely close local storage before updating."));
    return false;
  }

  const auto previousState = m_state;
  m_state.installAttemptId = QUuid::createUuid().toString(QUuid::WithoutBraces);
  m_state.installAttemptVersion = m_latestVersion;
  m_state.installAttemptStartedAt = QDateTime::currentSecsSinceEpoch();
  const QString resultPath = updateInstallResultPath(m_runtimeDir, m_state.installAttemptId);
  if (resultPath.isEmpty() || !saveUpdateState(m_runtimeDir, m_state)) {
    m_state = previousState;
    offerManualUpdateAfterInstallFailure(
        QStringLiteral("Could not save the updater’s recovery record."));
    return false;
  }

  QString swapError;
  if (!launchMacBundleSwap(m_installContext, m_stagedBundleDir, m_stagedAppPath,
                           resultPath, &swapError)) {
    m_state = previousState;
    saveUpdateState(m_runtimeDir, m_state);
    offerManualUpdateAfterInstallFailure(
        swapError.isEmpty() ? QStringLiteral("Could not start the Chaft update installer.")
                            : swapError);
    return false;
  }

  const auto previousResultPath =
      updateInstallResultPath(m_runtimeDir, previousState.installAttemptId);
  if (!previousResultPath.isEmpty()) {
    QFile::remove(previousResultPath);
  }
  // Hand ownership of m_stagedBundleDir to the detached ChaftUpdateHelper process.
  m_stagedBundleDir.clear();
  m_installingUpdate = true;
  m_updateImageError = false;
  m_updateImageStatus =
      QStringLiteral("Installing Chaft %1 and restarting…").arg(m_latestVersion);
  emit stateChanged();

  if (m_quitHandler) {
    m_quitHandler();
  } else {
    QCoreApplication::quit();
  }
  return true;
#else
  return false;
#endif
}

void UpdateController::offerManualUpdateAfterInstallFailure(const QString &explanation) {
  clearStagedBundle();
  m_manualInstallFallback = true;
  m_updateImageError = true;
  m_updateImageStatus =
      explanation + QStringLiteral(" Download a new copy of Chaft to install the update.");
  emit stateChanged();
}

void UpdateController::refreshUpdateInstallResult() {
  const auto path = updateInstallResultPath(m_runtimeDir, m_state.installAttemptId);
  if (path.isEmpty()) {
    return;
  }
  QByteArray outcome;
  const QFileInfo info(path);
  QFile file(path);
  if (info.isFile() && !info.isSymLink() && info.size() <= 32 &&
      file.open(QIODevice::ReadOnly)) {
    outcome = file.read(32);
  }

  const auto now = QDateTime::currentSecsSinceEpoch();
  const auto startedAt = m_state.installAttemptStartedAt;
  const bool wasPending = m_updateInstallResultPending;
  m_updateInstallResultPending = outcome.isEmpty() && startedAt > 0 &&
                                 startedAt <= now && now - startedAt < 45;
  if (m_updateInstallResultPending) {
    if (!wasPending) {
      emit stateChanged();
    }
    const auto attemptId = m_state.installAttemptId;
    QTimer::singleShot(1000, this, [this, attemptId] {
      if (m_state.installAttemptId == attemptId) {
        refreshUpdateInstallResult();
      }
    });
    return;
  }

  if (outcome == "installed" && m_currentVersion == m_state.installAttemptVersion) {
    clearUpdateInstallAttempt();
    if (wasPending) {
      emit stateChanged();
    }
    return;
  }
  if (outcome == "relaunch_failed" ||
      (outcome.isEmpty() && m_currentVersion == m_state.installAttemptVersion)) {
    m_updateInstallResult = QStringLiteral(
        "The update was installed. Chaft could not confirm the automatic restart.");
    m_updateInstallResultError = false;
  } else {
    QString explanation;
    if (outcome == "shutdown_timeout") {
      explanation = QStringLiteral("Chaft did not quit in time to install the update.");
    } else if (outcome == "invalid_paths") {
      explanation = QStringLiteral("The installer could not use the staged update.");
    } else if (outcome == "replace_failed") {
      explanation = QStringLiteral("The installer could not replace the Chaft app.");
    } else if (outcome == "rollback_failed") {
      explanation = QStringLiteral("The installer could not restore the previous Chaft app.");
    } else {
      explanation = QStringLiteral("Chaft could not confirm that the last update finished.");
    }
    m_updateInstallResult = explanation + QStringLiteral(
        " Download a fresh disk image and replace Chaft in Applications.");
    m_updateInstallResultError = true;
  }
  emit stateChanged();
}

void UpdateController::clearUpdateInstallAttempt() {
  const auto path = updateInstallResultPath(m_runtimeDir, m_state.installAttemptId);
  auto nextState = m_state;
  nextState.installAttemptId.clear();
  nextState.installAttemptVersion.clear();
  nextState.installAttemptStartedAt = 0;
  if (saveUpdateState(m_runtimeDir, nextState)) {
    m_state = nextState;
    if (!path.isEmpty()) {
      QFile::remove(path);
    }
  }
}

void UpdateController::dismissUpdateInstallResult() {
  if (m_updateInstallResult.isEmpty()) {
    return;
  }
  clearUpdateInstallAttempt();
  m_updateInstallResult.clear();
  m_updateInstallResultError = false;
  emit stateChanged();
}

bool UpdateController::openVerifiedUpdateImage() {
  if (!updateImageVerificationAvailable() || !updateImageVerified()) {
    return false;
  }
  const bool opened =
      QDesktopServices::openUrl(QUrl::fromLocalFile(m_verifiedUpdatePath));
  if (opened) {
    m_openedUpdateStaging = m_verifiedUpdateStaging;
  }
  m_updateImageError = !opened;
  m_updateImageStatus =
      opened
          ? QStringLiteral(
                "Wait for the disk image to appear in Finder. Quit Chaft, replace it in Applications, then reopen it.")
          : QStringLiteral(
                "Could not open the verified disk image. Try opening it again.");
  emit stateChanged();
  return opened;
}

bool UpdateController::openReleaseNotes() {
  const QUrl url(m_latestReleasePageUrl.isEmpty()
                     ? QStringLiteral("https://chaft.ai/releases")
                     : m_latestReleasePageUrl);
  if (!isTrustedUpdateHost(url)) {
    m_statusMessage =
        QStringLiteral("Release notes link is not from a trusted host.");
    emit stateChanged();
    return false;
  }
  if (!QDesktopServices::openUrl(url)) {
    m_statusMessage =
        QStringLiteral("Could not open your web browser for release notes.");
    emit stateChanged();
    return false;
  }
  return true;
}

bool UpdateController::openAdvisoryUrl() {
  if (m_policyAdvisoryUrl.isEmpty()) {
    return false;
  }
  const QUrl url(m_policyAdvisoryUrl);
  if (!isTrustedUpdateHost(url)) {
    m_statusMessage =
        QStringLiteral("Security advisory link is not from a trusted host.");
    emit stateChanged();
    return false;
  }
  if (!QDesktopServices::openUrl(url)) {
    m_statusMessage =
        QStringLiteral("Could not open your web browser for the advisory.");
    emit stateChanged();
    return false;
  }
  return true;
}

} // namespace chaft::desktop
