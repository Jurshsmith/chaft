#include "updates/UpdateController.h"

#if defined(Q_OS_MACOS)
#include "updates/MacUpdateImage.h"
#endif

#include <QDesktopServices>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QRegularExpression>
#include <QSysInfo>
#include <QUrl>

#include <algorithm>

namespace chaft::desktop {

namespace {

#ifndef CHAFT_DISTRIBUTION_VERSION
#define CHAFT_DISTRIBUTION_VERSION CHAFT_DESKTOP_VERSION
#endif

#ifndef CHAFT_RELEASE_CHANNEL
#define CHAFT_RELEASE_CHANNEL "canary"
#endif

#ifndef CHAFT_RELEASE_TARGET
#define CHAFT_RELEASE_TARGET ""
#endif

#ifndef CHAFT_GIT_COMMIT
#define CHAFT_GIT_COMMIT "local"
#endif

struct ParsedSemVer {
  qulonglong major = 0;
  qulonglong minor = 0;
  qulonglong patch = 0;
  QStringList prerelease;
  bool valid = false;
};

ParsedSemVer parseSemVer(const QString &raw) {
  static const QRegularExpression pattern(
      QStringLiteral("^v?(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)"
                     "(?:-([0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*))?"
                     "(?:\\+[0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*)?$"));
  const auto match = pattern.match(raw.trimmed());
  if (!match.hasMatch()) {
    return {};
  }
  bool majorOk = false;
  bool minorOk = false;
  bool patchOk = false;
  ParsedSemVer parsed;
  parsed.major = match.captured(1).toULongLong(&majorOk);
  parsed.minor = match.captured(2).toULongLong(&minorOk);
  parsed.patch = match.captured(3).toULongLong(&patchOk);
  if (!majorOk || !minorOk || !patchOk) {
    return {};
  }
  const auto pre = match.captured(4);
  if (!pre.isEmpty()) {
    parsed.prerelease = pre.split(QLatin1Char('.'), Qt::KeepEmptyParts);
  }
  parsed.valid = true;
  return parsed;
}

bool isAllDigits(const QString &s) {
  if (s.isEmpty()) {
    return false;
  }
  for (const auto ch : s) {
    if (!ch.isDigit()) {
      return false;
    }
  }
  return true;
}

QString stripLeadingZeros(const QString &digits) {
  qsizetype pos = 0;
  while (pos + 1 < digits.size() && digits[pos] == QLatin1Char('0')) {
    ++pos;
  }
  return digits.mid(pos);
}

bool isSafeHttpsUrl(const QUrl &url) {
  return url.isValid() && url.scheme() == QStringLiteral("https") &&
         !url.host().isEmpty() && url.userInfo().isEmpty() &&
         !url.authority().contains(QLatin1Char('@'));
}

bool isTrustedUpdateHost(const QUrl &url) {
  if (!isSafeHttpsUrl(url)) {
    return false;
  }
  const auto host = url.host().toLower();
  if (host == QStringLiteral("chaft.ai") ||
      (host.size() > 9 && host.endsWith(QStringLiteral(".chaft.ai")) &&
       !host.startsWith(QLatin1Char('.'))) ||
      host == QStringLiteral("objects.githubusercontent.com") ||
      host == QStringLiteral("release-assets.githubusercontent.com")) {
    return true;
  }
  if (host == QStringLiteral("github.com")) {
    const auto path = url.path().toLower();
    const auto decodedPath = url.path(QUrl::FullyDecoded).toLower();
    return path.startsWith(QStringLiteral("/jurshsmith/chaft/")) &&
           decodedPath.startsWith(QStringLiteral("/jurshsmith/chaft/")) &&
           !path.contains(QStringLiteral("..")) &&
           !decodedPath.contains(QStringLiteral(".."));
  }
  return false;
}

bool isAllowedUpdateFeedUrl(const QUrl &url) {
  if (isSafeHttpsUrl(url)) {
    return true;
  }
#if !defined(CHAFT_RELEASE_HARDENED)
  if (url.isValid() && url.scheme() == QStringLiteral("http") &&
      url.userInfo().isEmpty() &&
      !url.authority().contains(QLatin1Char('@'))) {
    const auto host = url.host().toLower();
    if (host == QStringLiteral("127.0.0.1") ||
        host == QStringLiteral("localhost") ||
        host == QStringLiteral("::1")) {
      return true;
    }
  }
#endif
  return false;
}

} // namespace

UpdateController::UpdateController(QObject *parent)
    : QObject(parent),
      m_currentVersion(QStringLiteral(CHAFT_DISTRIBUTION_VERSION)),
      m_releaseChannel(QStringLiteral(CHAFT_RELEASE_CHANNEL)),
      m_releaseTarget(QStringLiteral(CHAFT_RELEASE_TARGET).isEmpty()
                          ? detectPlatformTarget()
                          : QStringLiteral(CHAFT_RELEASE_TARGET)),
      m_gitCommit(QStringLiteral(CHAFT_GIT_COMMIT)) {}

UpdateController::~UpdateController() {
#if defined(Q_OS_MACOS)
  m_verificationStopping.store(true);
  m_verificationWorker.waitForDone();
#endif
  if (!m_activeReply.isNull()) {
    m_activeReply->disconnect(this);
    m_activeReply->abort();
    m_activeReply->deleteLater();
    m_activeReply.clear();
  }
}

QString UpdateController::detectPlatformTarget() {
  const auto arch = QSysInfo::currentCpuArchitecture().toLower();
  const bool isArm64 =
      arch == QStringLiteral("arm64") || arch == QStringLiteral("aarch64");
#if defined(Q_OS_MACOS)
  return isArm64 ? QStringLiteral("macos-arm64")
                 : QStringLiteral("macos-x86_64");
#elif defined(Q_OS_WIN)
  return isArm64 ? QStringLiteral("windows-arm64")
                 : QStringLiteral("windows-x86_64");
#else
  return isArm64 ? QStringLiteral("linux-arm64")
                 : QStringLiteral("linux-x86_64");
#endif
}

int UpdateController::compareSemVer(const QString &lhs, const QString &rhs) {
  const auto a = parseSemVer(lhs);
  const auto b = parseSemVer(rhs);
  if (!a.valid || !b.valid) {
    return 0;
  }
  if (a.major != b.major) {
    return a.major < b.major ? -1 : 1;
  }
  if (a.minor != b.minor) {
    return a.minor < b.minor ? -1 : 1;
  }
  if (a.patch != b.patch) {
    return a.patch < b.patch ? -1 : 1;
  }
  if (a.prerelease.isEmpty() && b.prerelease.isEmpty()) {
    return 0;
  }
  if (a.prerelease.isEmpty()) {
    return 1; // Stable > prerelease
  }
  if (b.prerelease.isEmpty()) {
    return -1;
  }
  const auto count = std::min(a.prerelease.size(), b.prerelease.size());
  for (qsizetype i = 0; i < count; ++i) {
    const auto &ai = a.prerelease[i];
    const auto &bi = b.prerelease[i];
    if (ai == bi) {
      continue;
    }
    const bool aNum = isAllDigits(ai);
    const bool bNum = isAllDigits(bi);
    if (aNum && bNum) {
      bool aOk = false;
      bool bOk = false;
      const auto av = ai.toLongLong(&aOk);
      const auto bv = bi.toLongLong(&bOk);
      if (aOk && bOk) {
        if (av != bv) {
          return av < bv ? -1 : 1;
        }
        continue;
      }
      const auto aTrim = stripLeadingZeros(ai);
      const auto bTrim = stripLeadingZeros(bi);
      if (aTrim.size() != bTrim.size()) {
        return aTrim.size() < bTrim.size() ? -1 : 1;
      }
      const int cmp = QString::compare(aTrim, bTrim, Qt::CaseSensitive);
      if (cmp != 0) {
        return cmp < 0 ? -1 : 1;
      }
      continue;
    }
    if (aNum != bNum) {
      return aNum ? -1 : 1;
    }
    return QString::compare(ai, bi, Qt::CaseSensitive) < 0 ? -1 : 1;
  }
  if (a.prerelease.size() != b.prerelease.size()) {
    return a.prerelease.size() < b.prerelease.size() ? -1 : 1;
  }
  return 0;
}

QString UpdateController::configuredFeedUrl() const {
#if !defined(CHAFT_RELEASE_HARDENED)
  const auto overrideUrl =
      qEnvironmentVariable("CHAFT_UPDATE_FEED_URL").trimmed();
  if (!overrideUrl.isEmpty()) {
    return overrideUrl;
  }
#endif
  const auto channel =
      (m_releaseChannel == QStringLiteral("stable"))
          ? QStringLiteral("stable")
          : QStringLiteral("canary");
  return QStringLiteral("https://chaft.ai/releases/updates/v1/%1.json")
      .arg(channel);
}

void UpdateController::checkForUpdates() {
  if (m_checking) {
    return;
  }
  const QUrl url(configuredFeedUrl());
  if (!isAllowedUpdateFeedUrl(url)) {
    clearLatestReleaseMetadata();
    m_statusMessage = QStringLiteral("Invalid or untrusted update feed URL.");
    emit stateChanged();
    return;
  }
  clearImageVerification();
  m_checking = true;
  m_responseBuffer.clear();
  m_responseTooLarge = false;
  m_statusMessage = QStringLiteral("Checking for updates...");
  emit stateChanged();

  QNetworkRequest request(url);
  request.setAttribute(QNetworkRequest::RedirectPolicyAttribute,
                       QNetworkRequest::ManualRedirectPolicy);
  request.setTransferTimeout(10000);
  request.setHeader(QNetworkRequest::UserAgentHeader,
                    QStringLiteral("ChaftDesktop/%1 (%2)")
                        .arg(m_currentVersion, m_releaseTarget));

  constexpr qint64 kMaxUpdateFeedBytes = 256 * 1024;
  auto *reply = m_network.get(request);
  m_activeReply = reply;

  connect(reply, &QNetworkReply::metaDataChanged, this, [this, reply]() {
    const auto contentLengthHeader =
        reply->header(QNetworkRequest::ContentLengthHeader);
    if (contentLengthHeader.isValid() &&
        contentLengthHeader.toLongLong() > kMaxUpdateFeedBytes) {
      m_responseTooLarge = true;
      reply->abort();
    }
  });

  connect(reply, &QNetworkReply::readyRead, this, [this, reply]() {
    if (m_responseTooLarge) {
      return;
    }
    const qint64 remaining =
        (kMaxUpdateFeedBytes + 1) - m_responseBuffer.size();
    if (remaining <= 0) {
      m_responseTooLarge = true;
      reply->abort();
      return;
    }
    m_responseBuffer.append(reply->read(remaining));
    if (m_responseBuffer.size() > kMaxUpdateFeedBytes) {
      m_responseTooLarge = true;
      reply->abort();
    }
  });

  connect(reply, &QNetworkReply::finished, this, [this, reply]() {
    if (m_activeReply == reply) {
      m_activeReply.clear();
    }
    reply->deleteLater();
    m_checking = false;
    if (m_responseTooLarge) {
      m_responseBuffer.clear();
      clearLatestReleaseMetadata();
      m_statusMessage =
          QStringLiteral("Update feed response exceeded the 256 KB safety limit.");
      emit stateChanged();
      return;
    }
    if (reply->error() != QNetworkReply::NoError) {
      m_responseBuffer.clear();
      clearLatestReleaseMetadata();
      QString friendlyError;
      switch (reply->error()) {
      case QNetworkReply::TimeoutError:
      case QNetworkReply::OperationCanceledError:
        friendlyError = QStringLiteral("the update server timed out.");
        break;
      case QNetworkReply::HostNotFoundError:
      case QNetworkReply::ConnectionRefusedError:
      case QNetworkReply::NetworkSessionFailedError:
      case QNetworkReply::TemporaryNetworkFailureError:
        friendlyError =
            QStringLiteral("check your internet connection and try again.");
        break;
      case QNetworkReply::SslHandshakeFailedError:
        friendlyError = QStringLiteral("a secure connection could not be verified.");
        break;
      default:
        friendlyError = QStringLiteral("please try again later.");
        break;
      }
      m_statusMessage =
          QStringLiteral("Could not check for updates: %1").arg(friendlyError);
      emit stateChanged();
      return;
    }
    const int statusCode =
        reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (statusCode >= 300 && statusCode < 400) {
      m_responseBuffer.clear();
      clearLatestReleaseMetadata();
      m_statusMessage =
          QStringLiteral("Could not check for updates: unexpected redirect.");
      emit stateChanged();
      return;
    }
    const auto contentLengthHeader =
        reply->header(QNetworkRequest::ContentLengthHeader);
    if (contentLengthHeader.isValid() &&
        contentLengthHeader.toLongLong() > kMaxUpdateFeedBytes) {
      m_responseBuffer.clear();
      clearLatestReleaseMetadata();
      m_statusMessage =
          QStringLiteral("Update feed response exceeded the 256 KB safety limit.");
      emit stateChanged();
      return;
    }
    const qint64 remaining =
        (kMaxUpdateFeedBytes + 1) - m_responseBuffer.size();
    if (remaining > 0 && reply->bytesAvailable() > 0) {
      m_responseBuffer.append(reply->read(remaining));
    }
    const QByteArray payload = std::move(m_responseBuffer);
    m_responseBuffer.clear();
    if (payload.size() > kMaxUpdateFeedBytes) {
      clearLatestReleaseMetadata();
      m_statusMessage =
          QStringLiteral("Update feed response exceeded the 256 KB safety limit.");
      emit stateChanged();
      return;
    }
    QString parseError;
    if (!applyUpdateFeedPayload(payload, &parseError)) {
      clearLatestReleaseMetadata();
      m_statusMessage = parseError.isEmpty()
                            ? QStringLiteral("Update feed response was invalid.")
                            : parseError;
      emit stateChanged();
    }
  });
}

void UpdateController::clearLatestReleaseMetadata() {
  clearImageVerification();
  m_updateAvailable = false;
  m_latestVersion.clear();
  m_latestSigningStatus.clear();
  m_latestDownloadUrl.clear();
  m_latestReleasePageUrl.clear();
  m_latestSha256.clear();
  m_latestSizeBytes = 0;
}

void UpdateController::clearImageVerification() {
  ++m_releaseRevision;
  m_verifiedUpdatePath.clear();
  m_verifiedUpdateStaging.reset();
  m_updateImageStatus.clear();
  m_updateImageError = false;
}

bool UpdateController::applyUpdateFeedPayload(const QByteArray &jsonBytes,
                                              QString *errorMessage) {
  const auto doc = QJsonDocument::fromJson(jsonBytes);
  if (!doc.isObject()) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("Update feed is not a JSON object.");
    }
    return false;
  }
  const auto root = doc.object();
  if (root.value(QStringLiteral("schemaVersion")).toInt() != 1) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("Unsupported update feed schema version.");
    }
    return false;
  }
  const auto channel = root.value(QStringLiteral("channel")).toString().trimmed();
  if (channel != m_releaseChannel) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("Update feed channel mismatch.");
    }
    return false;
  }
  const auto targets = root.value(QStringLiteral("targets")).toObject();
  const auto entryVal = targets.value(m_releaseTarget);
  if (!entryVal.isObject()) {
    clearLatestReleaseMetadata();
    m_statusMessage = QStringLiteral("No published package found for %1.")
                          .arg(m_releaseTarget);
    emit stateChanged();
    return true;
  }

  const auto entry = entryVal.toObject();
  const auto version = entry.value(QStringLiteral("version")).toString().trimmed();
  if (version.isEmpty() || !parseSemVer(version).valid) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("Update entry has an invalid version.");
    }
    return false;
  }
  if (!parseSemVer(m_currentVersion).valid) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("Current application version is not a valid SemVer.");
    }
    return false;
  }

  const auto downloadUrl =
      entry.value(QStringLiteral("downloadUrl")).toString().trimmed();
  const auto releasePageUrl =
      entry.value(QStringLiteral("releasePageUrl")).toString().trimmed();
  if (!releasePageUrl.isEmpty() && !isTrustedUpdateHost(QUrl(releasePageUrl))) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("Update release page URL is not from a trusted host.");
    }
    return false;
  }

  const int cmp = compareSemVer(m_currentVersion, version);
  const bool hasTrustedDownload = isTrustedUpdateHost(QUrl(downloadUrl));
  if (!downloadUrl.isEmpty() && !hasTrustedDownload) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("Update download URL is not from a trusted host.");
    }
    return false;
  }
  if (cmp < 0 && !hasTrustedDownload) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("Update entry is missing a trusted download URL.");
    }
    return false;
  }

  clearImageVerification();
  m_latestVersion = version;
  m_latestSigningStatus =
      entry.value(QStringLiteral("signingStatus")).toString().trimmed();
  m_latestDownloadUrl = downloadUrl;
  m_latestReleasePageUrl = releasePageUrl;
  m_latestSha256 =
      entry.value(QStringLiteral("sha256")).toString().trimmed();
  m_latestSizeBytes = entry.value(QStringLiteral("sizeBytes")).toInteger();

  m_updateAvailable = cmp < 0 && hasTrustedDownload;
  if (m_updateAvailable) {
    m_statusMessage = QStringLiteral("Version %1 is available.").arg(m_latestVersion);
  } else if (cmp > 0) {
    m_statusMessage = QStringLiteral("Installed version %1 is newer than the published version %2.")
                          .arg(m_currentVersion, m_latestVersion);
  } else {
    m_statusMessage = QStringLiteral("You are up to date (%1).")
                          .arg(m_currentVersion);
  }
  emit stateChanged();
  return true;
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

void UpdateController::verifyUpdateImage(const QUrl &file) {
#if defined(Q_OS_MACOS)
  if (!updateImageVerificationAvailable() || m_verifyingUpdateImage) {
    return;
  }
  clearImageVerification();
  if (!file.isLocalFile() || !file.host().isEmpty()) {
    m_updateImageError = true;
    m_updateImageStatus = QStringLiteral("Choose a local Chaft disk image (.dmg).");
    emit stateChanged();
    return;
  }

  m_verifyingUpdateImage = true;
  m_updateImageStatus = QStringLiteral("Verifying the disk image and its Apple signature…");
  const auto revision = m_releaseRevision;
  const MacUpdateExpectation expected{
      m_latestVersion, m_releaseChannel, m_releaseTarget,
      QByteArray::fromHex(m_latestSha256.toLatin1()), m_latestSizeBytes};
  m_verificationWorker.start([this, path = file.toLocalFile(), expected, revision]() {
    const auto result = verifyMacUpdateImage(path, expected, m_verificationStopping);
    if (m_verificationStopping.load()) {
      return;
    }
    QMetaObject::invokeMethod(this, [this, result, revision]() {
      m_verifyingUpdateImage = false;
      if (revision == m_releaseRevision && updateImageVerificationAvailable()) {
        m_verifiedUpdatePath = result.path;
        m_verifiedUpdateStaging = result.staging;
        m_updateImageError = !result.error.isEmpty();
        m_updateImageStatus = m_updateImageError
                                  ? result.error
                                  : QStringLiteral("Chaft %1 verified. The Apple-notarized disk image is ready to open.").arg(m_latestVersion);
      }
      emit stateChanged();
    }, Qt::QueuedConnection);
  });
  emit stateChanged();
#else
  Q_UNUSED(file);
#endif
}

bool UpdateController::openVerifiedUpdateImage() {
  if (!updateImageVerificationAvailable() || !updateImageVerified()) {
    return false;
  }
  const bool opened = QDesktopServices::openUrl(QUrl::fromLocalFile(m_verifiedUpdatePath));
  if (opened) {
    m_openedUpdateStaging = m_verifiedUpdateStaging;
  }
  m_updateImageError = !opened;
  m_updateImageStatus = opened
                            ? QStringLiteral("Wait for the disk image to appear in Finder. Quit Chaft, replace it in Applications, then reopen it.")
                            : QStringLiteral("Could not open the verified disk image. Try opening it again.");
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

} // namespace chaft::desktop
