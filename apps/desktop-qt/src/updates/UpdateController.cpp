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
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QRegularExpression>
#include <QSysInfo>
#include <QVersionNumber>
#include <QTemporaryDir>

#include <algorithm>
#include <limits>
#include <utility>

static inline void chaftEnsureUpdateResourcesInitialized() {
  Q_INIT_RESOURCE(chaft_update_trust_anchors);
}

namespace chaft::desktop {

namespace {

#ifndef CHAFT_DISTRIBUTION_VERSION
#define CHAFT_DISTRIBUTION_VERSION CHAFT_DESKTOP_VERSION
#endif

#ifndef CHAFT_BUNDLE_VERSION
#define CHAFT_BUNDLE_VERSION "1"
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

constexpr qint64 kMaxUpdateFeedBytes = 256 * 1024;
constexpr int kUpdateCheckIntervalMs = 6 * 60 * 60 * 1000;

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

bool isAllowedUpdateFeedUrl(const QUrl &url) {
  if (isSafeHttpsUrl(url)) {
    return true;
  }
#if !defined(CHAFT_RELEASE_HARDENED)
  if (url.isValid() && url.scheme() == QStringLiteral("http") &&
      url.userInfo().isEmpty() &&
      !url.authority().contains(QLatin1Char('@'))) {
    const auto host = url.host().toLower();
    return host == QStringLiteral("127.0.0.1") ||
           host == QStringLiteral("localhost") ||
           host == QStringLiteral("::1");
  }
#endif
  return false;
}

bool trustStoreHasActiveRoots(const QByteArray &trustStoreJson) {
  const auto doc = QJsonDocument::fromJson(trustStoreJson);
  if (!doc.isObject()) {
    return false;
  }
  const auto obj = doc.object();
  if (obj.value(QStringLiteral("ceremonyPending")).toBool(false)) {
    return false;
  }
  return !obj.value(QStringLiteral("roots")).toArray().isEmpty();
}

QString statusForPolicyDecision(const QString &state,
                                const QString &currentVersion,
                                const QString &latestVersion,
                                const QString &reason) {
  const auto suffix =
      reason.trimmed().isEmpty() ? QString() : QStringLiteral(" ") + reason.trimmed();
  if (state == QStringLiteral("security_required")) {
    return QStringLiteral("Security update required: Chaft %1 is blocked; upgrade to %2.%3")
        .arg(currentVersion, latestVersion, suffix);
  }
  if (state == QStringLiteral("sunset_required")) {
    return QStringLiteral("Update required: Chaft %1 has reached end of support; upgrade to %2.%3")
        .arg(currentVersion, latestVersion, suffix);
  }
  if (state == QStringLiteral("deprecated")) {
    return QStringLiteral("Update recommended: Chaft %1 is deprecated; %2 is available.%3")
        .arg(currentVersion, latestVersion, suffix);
  }
  if (state == QStringLiteral("os_unsupported")) {
    return QStringLiteral("OS upgrade required: Chaft %1 is unsupported on this macOS version.%2")
        .arg(latestVersion, suffix);
  }
  if (state == QStringLiteral("update_available")) {
    return QStringLiteral("Chaft %1 is available (currently running %2).")
        .arg(latestVersion, currentVersion);
  }
  return QStringLiteral("Chaft %1 is up to date.").arg(currentVersion);
}

} // namespace

bool UpdateController::isTrustedUpdateHost(const QUrl &url) {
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

UpdateController::UpdateController(QObject *parent)
    : QObject(parent),
      m_currentVersion(QStringLiteral(CHAFT_DISTRIBUTION_VERSION)),
      m_currentBundleVersion(QStringLiteral(CHAFT_BUNDLE_VERSION)),
      m_releaseChannel(QStringLiteral(CHAFT_RELEASE_CHANNEL)),
      m_releaseTarget(QStringLiteral(CHAFT_RELEASE_TARGET).isEmpty()
                          ? detectPlatformTarget()
                          : QStringLiteral(CHAFT_RELEASE_TARGET)),
      m_gitCommit(QStringLiteral(CHAFT_GIT_COMMIT)) {
  chaftEnsureUpdateResourcesInitialized();
#if defined(Q_OS_MACOS)
  m_installContext = detectMacInstallContext();
#endif
  m_state = loadUpdateState(QString());
  m_periodicCheckTimer.setInterval(kUpdateCheckIntervalMs);
  m_periodicCheckTimer.setSingleShot(false);
  connect(&m_periodicCheckTimer, &QTimer::timeout, this,
          &UpdateController::checkForUpdates);
}

UpdateController::~UpdateController() {
#if defined(Q_OS_MACOS)
  m_verificationStopping.store(true);
  m_verificationWorker.waitForDone();
#endif
  m_periodicCheckTimer.stop();
  abortDownloadInternal();
  clearStagedBundle();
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
    return 1;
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

QString UpdateController::installMode() const {
  if (m_installContextOverridden) {
    return m_overrideInstallMode;
  }
#if defined(Q_OS_MACOS)
  return m_installContext.mode.isEmpty() ||
                 (m_installContext.mode == QStringLiteral("atomic_bundle") &&
                  (m_manualInstallFallback || m_updateInstallResultError))
             ? QStringLiteral("manual_dmg")
             : m_installContext.mode;
#else
  return QStringLiteral("manual_dmg");
#endif
}

QString UpdateController::installModeReason() const {
  if (m_installContextOverridden) {
    return m_overrideInstallReason;
  }
#if defined(Q_OS_MACOS)
  return m_installContext.reason;
#else
  return {};
#endif
}

QString UpdateController::homebrewUpgradeCommand() const {
  return QStringLiteral("brew upgrade --cask chaft");
}

bool UpdateController::snoozed() const {
  return m_policyState == QStringLiteral("update_available") &&
         !m_updateRequired && !m_latestVersion.isEmpty() &&
         m_state.snoozedVersion == m_latestVersion;
}

void UpdateController::setRuntimeDir(const QString &runtimeDir) {
  m_runtimeDir = runtimeDir.trimmed();
  if (m_runtimeDir.isEmpty()) {
    return;
  }
  m_state = loadUpdateState(m_runtimeDir);
  if (!m_state.enforcedForVersion.isEmpty() &&
      m_state.enforcedForVersion != m_currentVersion) {
    m_state.enforcedForVersion.clear();
    m_state.enforcedState.clear();
    m_state.enforcedSyncBlocked = false;
    m_state.enforcedReason.clear();
    m_state.enforcedCve.clear();
    m_state.enforcedAdvisoryUrl.clear();
    m_state.enforcedLatestVersion.clear();
  } else if (m_state.enforcedForVersion == m_currentVersion &&
             (m_state.enforcedState == QStringLiteral("security_required") ||
              m_state.enforcedState == QStringLiteral("sunset_required"))) {
    m_policyState = m_state.enforcedState;
    m_policySeverity = QStringLiteral("critical");
    m_updateRequired = true;
    m_syncBlocked = m_state.enforcedSyncBlocked;
    m_policyReason = m_state.enforcedReason;
    m_policyCve = m_state.enforcedCve;
    m_policyAdvisoryUrl =
        isTrustedUpdateHost(QUrl(m_state.enforcedAdvisoryUrl))
            ? m_state.enforcedAdvisoryUrl
            : QString();
    m_latestVersion = m_state.enforcedLatestVersion;
    m_feedSignatureVerified = true;
    m_statusMessage = statusForPolicyDecision(m_policyState, m_currentVersion,
                                              m_latestVersion, m_policyReason);
    emit stateChanged();
  }
  saveUpdateState(m_runtimeDir, m_state);
  refreshUpdateInstallResult();
}

void UpdateController::setFeedVerifier(
    std::function<QString(const QString &)> verifier) {
  m_feedVerifier = std::move(verifier);
}

void UpdateController::setUpgradeShutdownHandler(std::function<bool()> handler) {
  m_upgradeShutdownHandler = std::move(handler);
}

void UpdateController::setQuitHandler(std::function<void()> handler) {
  m_quitHandler = std::move(handler);
}

void UpdateController::setTrustStoreJson(const QByteArray &trustStoreJson) {
  m_trustStoreOverrideJson = trustStoreJson;
}

void UpdateController::setNowUnixSecsOverride(std::optional<qint64> nowSecs) {
  m_nowUnixSecsOverride = nowSecs;
}

void UpdateController::setCurrentOsVersionOverride(const QString &osVersion) {
  m_currentOsVersionOverride = osVersion.trimmed();
}

void UpdateController::setInstallContextOverride(const QString &mode,
                                               const QString &appBundlePath,
                                               const QString &helperPath,
                                               const QString &reason) {
  m_installContextOverridden = true;
  m_overrideInstallMode = mode.trimmed();
  m_overrideInstallReason = reason.trimmed();
#if defined(Q_OS_MACOS)
  m_installContext.mode = m_overrideInstallMode;
  m_installContext.appBundlePath = appBundlePath;
  m_installContext.helperPath = helperPath;
  m_installContext.reason = m_overrideInstallReason;
#else
  Q_UNUSED(appBundlePath);
  Q_UNUSED(helperPath);
#endif
  emit stateChanged();
}

void UpdateController::startPeriodicChecks() {
  if (!m_periodicCheckTimer.isActive()) {
    m_periodicCheckTimer.start();
  }
  QTimer::singleShot(5000, this, &UpdateController::checkForUpdates);
}

QByteArray UpdateController::effectiveTrustStoreJson() const {
  if (!m_trustStoreOverrideJson.isEmpty()) {
    return m_trustStoreOverrideJson;
  }
  QFile resourceFile(QStringLiteral(":/update-keys/root-trust-anchors.json"));
  if (resourceFile.open(QIODevice::ReadOnly)) {
    return resourceFile.readAll();
  }
  return QByteArrayLiteral(
      "{\"schemaVersion\":2,\"threshold\":1,\"ceremonyPending\":true,\"roots\":[]}");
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
  return QStringLiteral("https://chaft.ai/releases/updates/v2/%1.json")
      .arg(channel);
}

void UpdateController::checkForUpdates() {
  if (m_checking) {
    return;
  }
  const QUrl url(configuredFeedUrl());
  if (!isAllowedUpdateFeedUrl(url)) {
    if (!m_updateRequired) {
      clearLatestReleaseMetadata();
    }
    m_updateCheckError = QStringLiteral("Chaft could not use the update feed address.");
    m_statusMessage = m_updateCheckError;
    emit stateChanged();
    return;
  }
  clearImageVerification();
  m_checking = true;
  m_responseBuffer.clear();
  m_responseTooLarge = false;
  m_updateCheckError.clear();
  m_statusMessage = QStringLiteral("Checking for updates...");
  emit stateChanged();

  QNetworkRequest request(url);
  request.setAttribute(QNetworkRequest::RedirectPolicyAttribute,
                       QNetworkRequest::ManualRedirectPolicy);
  request.setTransferTimeout(10000);
  request.setHeader(QNetworkRequest::UserAgentHeader,
                    QStringLiteral("ChaftDesktop/%1 (%2)")
                        .arg(m_currentVersion, m_releaseTarget));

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

    auto failCheck = [this](const QString &msg) {
      m_responseBuffer.clear();
      if (!m_updateRequired) {
        clearLatestReleaseMetadata();
      }
      m_statusMessage = msg;
      m_updateCheckError = QStringLiteral("Could not check for updates. %1").arg(msg);
      emit stateChanged();
    };

    if (m_responseTooLarge) {
      failCheck(
          QStringLiteral("Update feed response exceeded the 256 KB safety limit."));
      return;
    }
    if (reply->error() != QNetworkReply::NoError) {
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
        friendlyError =
            QStringLiteral("a secure connection could not be verified.");
        break;
      default:
        friendlyError = QStringLiteral("please try again later.");
        break;
      }
      failCheck(
          QStringLiteral("Could not check for updates: %1").arg(friendlyError));
      return;
    }
    const int statusCode =
        reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (statusCode >= 300 && statusCode < 400) {
      failCheck(
          QStringLiteral("Could not check for updates: unexpected redirect."));
      return;
    }
    const auto contentLengthHeader =
        reply->header(QNetworkRequest::ContentLengthHeader);
    if (contentLengthHeader.isValid() &&
        contentLengthHeader.toLongLong() > kMaxUpdateFeedBytes) {
      failCheck(
          QStringLiteral("Update feed response exceeded the 256 KB safety limit."));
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
      failCheck(
          QStringLiteral("Update feed response exceeded the 256 KB safety limit."));
      return;
    }
    QString parseError;
    if (!applyUpdateFeedPayload(payload, &parseError)) {
      failCheck(parseError.isEmpty()
                    ? QStringLiteral("Update feed response was invalid.")
                    : parseError);
    }
  });
}

void UpdateController::clearPolicyMetadata() {
  m_updateRequired = false;
  m_syncBlocked = false;
  m_feedSignatureVerified = false;
  m_policyState = QStringLiteral("up_to_date");
  m_policySeverity = QStringLiteral("none");
  m_policyReason.clear();
  m_updateCompatibilityMessage.clear();
  m_policyCve.clear();
  m_policyAdvisoryUrl.clear();
  m_policySunsetAt.clear();
  m_minimumSupportedVersion.clear();
  m_recommendedVersion.clear();
}

void UpdateController::clearStagedBundle() {
  if (!m_stagedBundleDir.isEmpty()) {
    QDir(m_stagedBundleDir).removeRecursively();
  }
  m_stagedBundleDir.clear();
  m_stagedAppPath.clear();
}

void UpdateController::clearLatestReleaseMetadata() {
  clearImageVerification();
  m_updateAvailable = false;
  clearPolicyMetadata();
  m_latestVersion.clear();
  m_latestBundleVersion.clear();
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
  clearStagedBundle();
  m_updateImageStatus.clear();
  m_updateImageError = false;
}

bool UpdateController::applyUpdateFeedPayload(const QByteArray &jsonBytes,
                                              QString *errorMessage) {
  auto fail = [errorMessage](const QString &msg) {
    if (errorMessage != nullptr) {
      *errorMessage = msg;
    }
    return false;
  };

  if (jsonBytes.size() > kMaxUpdateFeedBytes) {
    return fail(QStringLiteral("Update feed payload exceeds the 256 KB limit."));
  }
  const auto doc = QJsonDocument::fromJson(jsonBytes);
  if (!doc.isObject()) {
    return fail(QStringLiteral("Update feed is not a JSON object."));
  }
  const auto root = doc.object();
  const auto trustStoreJson = effectiveTrustStoreJson();
  const bool hasActiveRoots = trustStoreHasActiveRoots(trustStoreJson);

  if (root.value(QStringLiteral("envelopeVersion")).toInt() == 2 &&
      root.value(QStringLiteral("kind")).toString() ==
          QStringLiteral("chaft.signed-update-feed.v2")) {
    return applySignedUpdateFeedV2(jsonBytes, trustStoreJson, errorMessage);
  }

  if (hasActiveRoots || (m_updateRequired && m_feedSignatureVerified)) {
    return fail(QStringLiteral("Update feed must be cryptographically signed."));
  }

#if defined(CHAFT_RELEASE_HARDENED)
  if (m_releaseChannel == QStringLiteral("stable")) {
    return fail(QStringLiteral(
        "Update trust anchors are not configured in this release build."));
  }
#endif

  if (root.value(QStringLiteral("schemaVersion")).toInt() == 2 &&
      root.value(QStringLiteral("feedType")).toString() ==
          QStringLiteral("chaft.update-feed.v2")) {
    return applyUnsignedUpdateFeedV2(root, errorMessage);
  }
  return applyLegacyUpdateFeedV1(root, errorMessage);
}

bool UpdateController::applySignedUpdateFeedV2(const QByteArray &jsonBytes,
                                               const QByteArray &trustStoreJson,
                                               QString *errorMessage) {
  auto fail = [errorMessage](const QString &msg) {
    if (errorMessage != nullptr) {
      *errorMessage = msg;
    }
    return false;
  };
  if (!m_feedVerifier) {
    return fail(QStringLiteral("Update signature verifier is unavailable."));
  }
  if (!parseSemVer(m_currentVersion).valid) {
    return fail(
        QStringLiteral("Current application version is not a valid SemVer."));
  }

  QJsonObject req;
  req.insert(QStringLiteral("envelopeJson"), QString::fromUtf8(jsonBytes));
  req.insert(QStringLiteral("trustStoreJson"), QString::fromUtf8(trustStoreJson));
  req.insert(QStringLiteral("expectedChannel"), m_releaseChannel);
  req.insert(QStringLiteral("currentVersion"), m_currentVersion);
  req.insert(QStringLiteral("target"), m_releaseTarget);
  const QString osVersion = !m_currentOsVersionOverride.isEmpty()
                                ? m_currentOsVersionOverride
                                : QSysInfo::productVersion().trimmed();
  if (!osVersion.isEmpty()) {
    req.insert(QStringLiteral("currentOsVersion"), osVersion);
  }
  if (!m_state.installBucket.isEmpty()) {
    req.insert(QStringLiteral("installBucket"), m_state.installBucket);
  }
  if (m_nowUnixSecsOverride.has_value()) {
    req.insert(QStringLiteral("nowUnixSecs"), m_nowUnixSecsOverride.value());
  }
  req.insert(QStringLiteral("minSeenDelegationVersion"),
             static_cast<qint64>(m_state.minSeenDelegationVersion));
  req.insert(QStringLiteral("minSeenFeedSequence"),
             static_cast<qint64>(m_state.minSeenFeedSequence));

  const QString responseJson =
      m_feedVerifier(QString::fromUtf8(QJsonDocument(req).toJson(QJsonDocument::Compact)));
  if (responseJson.trimmed().isEmpty()) {
    return fail(QStringLiteral("Update signature verifier returned no response."));
  }
  const auto responseDoc = QJsonDocument::fromJson(responseJson.toUtf8());
  if (!responseDoc.isObject()) {
    return fail(QStringLiteral("Update signature verifier returned invalid JSON."));
  }
  const auto responseObj = responseDoc.object();
  if (!responseObj.value(QStringLiteral("ok")).toBool(false)) {
    const auto errMsg = responseObj.value(QStringLiteral("error"))
                            .toObject()
                            .value(QStringLiteral("message"))
                            .toString()
                            .trimmed();
    return fail(errMsg.isEmpty()
                    ? QStringLiteral("Update feed signature verification failed.")
                    : errMsg);
  }

  const auto value = responseObj.value(QStringLiteral("value")).toObject();
  const auto verified = value.value(QStringLiteral("verified")).toObject();
  const auto feedObj = verified.value(QStringLiteral("feed")).toObject();
  const auto decision = value.value(QStringLiteral("decision")).toObject();
  if (decision.isEmpty() || feedObj.isEmpty()) {
    return fail(QStringLiteral("Verified update feed result was incomplete."));
  }

  const auto targetEntry = decision.value(QStringLiteral("targetEntry")).toObject();
  const QString downloadUrl =
      targetEntry.value(QStringLiteral("downloadUrl")).toString().trimmed();
  const QString releasePageUrl =
      targetEntry.value(QStringLiteral("releasePageUrl")).toString().trimmed();
  const QString advisoryUrl =
      decision.value(QStringLiteral("advisoryUrl")).toString().trimmed();

  if (!downloadUrl.isEmpty() && !isTrustedUpdateHost(QUrl(downloadUrl))) {
    return fail(QStringLiteral("Update download URL is not from a trusted host."));
  }
  if (!releasePageUrl.isEmpty() && !isTrustedUpdateHost(QUrl(releasePageUrl))) {
    return fail(
        QStringLiteral("Update release page URL is not from a trusted host."));
  }
  if (!advisoryUrl.isEmpty() && !isTrustedUpdateHost(QUrl(advisoryUrl))) {
    return fail(QStringLiteral("Update advisory URL is not from a trusted host."));
  }

  clearImageVerification();
  m_policyState = decision.value(QStringLiteral("state"))
                      .toString(QStringLiteral("up_to_date"))
                      .trimmed();
  m_policySeverity = decision.value(QStringLiteral("severity"))
                         .toString(QStringLiteral("none"))
                         .trimmed();
  m_updateRequired =
      decision.value(QStringLiteral("updateRequired")).toBool(false);
  m_syncBlocked = decision.value(QStringLiteral("blockSync")).toBool(false);
  m_updateCompatibilityMessage =
      decision.value(QStringLiteral("targetOsCompatibilityReason")).toString();
  m_feedSignatureVerified = true;
  m_policyReason =
      decision.value(QStringLiteral("reason")).toString().trimmed();
  m_policyCve = decision.value(QStringLiteral("cve")).toString().trimmed();
  m_policyAdvisoryUrl = advisoryUrl;
  m_policySunsetAt =
      decision.value(QStringLiteral("sunsetAt")).toString().trimmed();
  m_minimumSupportedVersion =
      decision.value(QStringLiteral("minimumSupportedVersion"))
          .toString()
          .trimmed();
  m_recommendedVersion = decision.value(QStringLiteral("recommendedVersion"))
                             .toString()
                             .trimmed();

  if (!targetEntry.isEmpty()) {
    m_latestVersion =
        targetEntry.value(QStringLiteral("version")).toString().trimmed();
    m_latestBundleVersion =
        targetEntry.value(QStringLiteral("bundleVersion")).toString().trimmed();
    m_latestSigningStatus =
        targetEntry.value(QStringLiteral("signingStatus")).toString().trimmed();
    m_latestDownloadUrl = downloadUrl;
    m_latestReleasePageUrl = releasePageUrl;
    m_latestSha256 =
        targetEntry.value(QStringLiteral("sha256")).toString().trimmed();
    m_latestSizeBytes =
        targetEntry.value(QStringLiteral("sizeBytes")).toInteger(0);
  } else {
    m_latestVersion =
        decision.value(QStringLiteral("latestVersion")).toString().trimmed();
    m_latestBundleVersion.clear();
    m_latestSigningStatus.clear();
    m_latestDownloadUrl.clear();
    m_latestReleasePageUrl.clear();
    m_latestSha256.clear();
    m_latestSizeBytes = 0;
  }

  const bool hasTrustedDownload = isTrustedUpdateHost(QUrl(m_latestDownloadUrl));
  m_updateAvailable =
      decision.value(QStringLiteral("updateAvailable")).toBool(false) &&
      hasTrustedDownload && m_updateCompatibilityMessage.isEmpty();
  if (!m_updateCompatibilityMessage.isEmpty() && !m_updateRequired) {
    m_statusMessage = m_updateCompatibilityMessage;
  } else {
    m_statusMessage = statusForPolicyDecision(m_policyState, m_currentVersion,
                                              m_latestVersion, m_policyReason);
  }

  const qint64 delegationVersion =
      verified.value(QStringLiteral("delegationVersion")).toInteger(0);
  const qint64 feedSequence =
      feedObj.value(QStringLiteral("sequence")).toInteger(0);
  if (delegationVersion > 0) {
    m_state.minSeenDelegationVersion = std::max(
        m_state.minSeenDelegationVersion,
        static_cast<quint64>(delegationVersion));
  }
  if (feedSequence > 0) {
    m_state.minSeenFeedSequence =
        std::max(m_state.minSeenFeedSequence, static_cast<quint64>(feedSequence));
  }
  if (m_updateRequired || m_state.snoozedVersion != m_latestVersion) {
    m_state.snoozedVersion.clear();
  }
  m_state.lastCheckedUnixSecs =
      m_nowUnixSecsOverride.value_or(QDateTime::currentSecsSinceEpoch());
  m_state.lastVerifiedState = m_policyState;
  m_state.lastVerifiedVersion = m_latestVersion;
  if (m_updateRequired) {
    m_state.enforcedForVersion = m_currentVersion;
    m_state.enforcedState = m_policyState;
    m_state.enforcedSyncBlocked = m_syncBlocked;
    m_state.enforcedReason = m_policyReason;
    m_state.enforcedCve = m_policyCve;
    m_state.enforcedAdvisoryUrl = m_policyAdvisoryUrl;
    m_state.enforcedLatestVersion = m_latestVersion;
  } else {
    m_state.enforcedForVersion.clear();
    m_state.enforcedState.clear();
    m_state.enforcedSyncBlocked = false;
    m_state.enforcedReason.clear();
    m_state.enforcedCve.clear();
    m_state.enforcedAdvisoryUrl.clear();
    m_state.enforcedLatestVersion.clear();
  }
  if (!m_runtimeDir.isEmpty()) {
    saveUpdateState(m_runtimeDir, m_state);
  }

  emit stateChanged();
  return true;
}

bool UpdateController::applyUnsignedUpdateFeedV2(const QJsonObject &root,
                                                 QString *errorMessage) {
  auto fail = [errorMessage](const QString &msg) {
    if (errorMessage != nullptr) {
      *errorMessage = msg;
    }
    return false;
  };
  const auto channel = root.value(QStringLiteral("channel")).toString().trimmed();
  if (channel != m_releaseChannel) {
    return fail(QStringLiteral("Update feed channel mismatch."));
  }
  if (!parseSemVer(m_currentVersion).valid) {
    return fail(
        QStringLiteral("Current application version is not a valid SemVer."));
  }

  const auto targets = root.value(QStringLiteral("targets")).toObject();
  const auto entryVal = targets.value(m_releaseTarget);
  if (!entryVal.isObject()) {
    clearLatestReleaseMetadata();
    m_statusMessage =
        QStringLiteral("No published package found for %1.").arg(m_releaseTarget);
    emit stateChanged();
    return true;
  }

  const auto entry = entryVal.toObject();
  const auto version = entry.value(QStringLiteral("version")).toString().trimmed();
  if (version.isEmpty() || !parseSemVer(version).valid) {
    return fail(QStringLiteral("Update entry has an invalid version."));
  }
  const auto downloadUrl =
      entry.value(QStringLiteral("downloadUrl")).toString().trimmed();
  const auto releasePageUrl =
      entry.value(QStringLiteral("releasePageUrl")).toString().trimmed();
  if (!releasePageUrl.isEmpty() && !isTrustedUpdateHost(QUrl(releasePageUrl))) {
    return fail(
        QStringLiteral("Update release page URL is not from a trusted host."));
  }
  const int cmp = compareSemVer(m_currentVersion, version);
  const bool hasTrustedDownload = isTrustedUpdateHost(QUrl(downloadUrl));
  if (!downloadUrl.isEmpty() && !hasTrustedDownload) {
    return fail(
        QStringLiteral("Update download URL is not from a trusted host."));
  }
  if (cmp < 0 && !hasTrustedDownload) {
    return fail(QStringLiteral("Update entry is missing a trusted download URL."));
  }

  clearImageVerification();
  clearPolicyMetadata();
  m_latestVersion = version;
  m_latestBundleVersion =
      entry.value(QStringLiteral("bundleVersion")).toString().trimmed();
  m_latestSigningStatus =
      entry.value(QStringLiteral("signingStatus")).toString().trimmed();
  m_latestDownloadUrl = downloadUrl;
  m_latestReleasePageUrl = releasePageUrl;
  m_latestSha256 = entry.value(QStringLiteral("sha256")).toString().trimmed();
  m_latestSizeBytes = entry.value(QStringLiteral("sizeBytes")).toInteger(0);
  const auto minimumOs = entry.value(QStringLiteral("minimumOsVersion"));
  if (cmp < 0 && m_releaseTarget.startsWith(QStringLiteral("macos-")) &&
      !minimumOs.isUndefined() && !minimumOs.isNull()) {
    const auto requiredOs = minimumOs.toString().trimmed();
    const auto currentOs = m_currentOsVersionOverride.isEmpty()
                               ? QSysInfo::productVersion()
                               : m_currentOsVersionOverride;
    qsizetype requiredSuffix = 0;
    qsizetype currentSuffix = 0;
    const auto required = QVersionNumber::fromString(requiredOs, &requiredSuffix);
    const auto current = QVersionNumber::fromString(currentOs, &currentSuffix);
    if (required.isNull() || requiredSuffix != requiredOs.size()) {
      m_updateCompatibilityMessage = QStringLiteral(
          "Chaft could not verify the macOS requirement for this release.");
    } else if (current.isNull() || currentSuffix != currentOs.size()) {
      m_updateCompatibilityMessage = QStringLiteral(
          "Chaft %1 requires macOS %2 or later. Chaft couldn’t verify this Mac’s macOS version.")
                                         .arg(version, requiredOs);
    } else if (current.normalized() < required.normalized()) {
      m_updateCompatibilityMessage = QStringLiteral(
          "Chaft %1 requires macOS %2 or later. Update macOS in System Settings, then check again.")
                                         .arg(version, requiredOs);
    }
  }
  m_updateAvailable = cmp < 0 && hasTrustedDownload &&
                      m_updateCompatibilityMessage.isEmpty();
  if (!m_updateCompatibilityMessage.isEmpty()) {
    m_policyState = QStringLiteral("os_unsupported");
    m_policySeverity = QStringLiteral("warning");
  } else if (m_updateAvailable) {
    m_policyState = QStringLiteral("update_available");
    m_policySeverity = QStringLiteral("info");
  }

  const auto policyObj = root.value(QStringLiteral("policy")).toObject();
  m_minimumSupportedVersion =
      policyObj.value(QStringLiteral("minimumSupportedVersion"))
          .toString()
          .trimmed();
  m_recommendedVersion = policyObj.value(QStringLiteral("recommendedVersion"))
                             .toString()
                             .trimmed();

  if (!m_updateCompatibilityMessage.isEmpty()) {
    m_statusMessage = m_updateCompatibilityMessage;
  } else if (m_updateAvailable) {
    m_statusMessage =
        QStringLiteral("Version %1 is available.").arg(m_latestVersion);
  } else if (cmp > 0) {
    m_statusMessage =
        QStringLiteral(
            "Installed version %1 is newer than the published version %2.")
            .arg(m_currentVersion, m_latestVersion);
  } else {
    m_statusMessage =
        QStringLiteral("You are up to date (%1).").arg(m_currentVersion);
  }
  emit stateChanged();
  return true;
}

bool UpdateController::applyLegacyUpdateFeedV1(const QJsonObject &root,
                                               QString *errorMessage) {
  auto fail = [errorMessage](const QString &msg) {
    if (errorMessage != nullptr) {
      *errorMessage = msg;
    }
    return false;
  };
  if (root.value(QStringLiteral("schemaVersion")).toInt() != 1) {
    return fail(QStringLiteral("Unsupported update feed schema version."));
  }
  const auto channel = root.value(QStringLiteral("channel")).toString().trimmed();
  if (channel != m_releaseChannel) {
    return fail(QStringLiteral("Update feed channel mismatch."));
  }
  const auto targets = root.value(QStringLiteral("targets")).toObject();
  const auto entryVal = targets.value(m_releaseTarget);
  if (!entryVal.isObject()) {
    clearLatestReleaseMetadata();
    m_statusMessage =
        QStringLiteral("No published package found for %1.").arg(m_releaseTarget);
    emit stateChanged();
    return true;
  }

  const auto entry = entryVal.toObject();
  const auto version = entry.value(QStringLiteral("version")).toString().trimmed();
  if (version.isEmpty() || !parseSemVer(version).valid) {
    return fail(QStringLiteral("Update entry has an invalid version."));
  }
  if (!parseSemVer(m_currentVersion).valid) {
    return fail(
        QStringLiteral("Current application version is not a valid SemVer."));
  }

  const auto downloadUrl =
      entry.value(QStringLiteral("downloadUrl")).toString().trimmed();
  const auto releasePageUrl =
      entry.value(QStringLiteral("releasePageUrl")).toString().trimmed();
  if (!releasePageUrl.isEmpty() && !isTrustedUpdateHost(QUrl(releasePageUrl))) {
    return fail(
        QStringLiteral("Update release page URL is not from a trusted host."));
  }

  const int cmp = compareSemVer(m_currentVersion, version);
  const bool hasTrustedDownload = isTrustedUpdateHost(QUrl(downloadUrl));
  if (!downloadUrl.isEmpty() && !hasTrustedDownload) {
    return fail(
        QStringLiteral("Update download URL is not from a trusted host."));
  }
  if (cmp < 0 && !hasTrustedDownload) {
    return fail(QStringLiteral("Update entry is missing a trusted download URL."));
  }

  clearImageVerification();
  clearPolicyMetadata();
  m_latestVersion = version;
  m_latestBundleVersion.clear();
  m_latestSigningStatus =
      entry.value(QStringLiteral("signingStatus")).toString().trimmed();
  m_latestDownloadUrl = downloadUrl;
  m_latestReleasePageUrl = releasePageUrl;
  m_latestSha256 = entry.value(QStringLiteral("sha256")).toString().trimmed();
  m_latestSizeBytes = entry.value(QStringLiteral("sizeBytes")).toInteger();

  m_updateAvailable = cmp < 0 && hasTrustedDownload;
  m_policyState = m_updateAvailable ? QStringLiteral("update_available")
                                    : QStringLiteral("up_to_date");
  m_policySeverity =
      m_updateAvailable ? QStringLiteral("info") : QStringLiteral("none");
  if (m_updateAvailable) {
    m_statusMessage =
        QStringLiteral("Version %1 is available.").arg(m_latestVersion);
  } else if (cmp > 0) {
    m_statusMessage =
        QStringLiteral(
            "Installed version %1 is newer than the published version %2.")
            .arg(m_currentVersion, m_latestVersion);
  } else {
    m_statusMessage =
        QStringLiteral("You are up to date (%1).").arg(m_currentVersion);
  }
  emit stateChanged();
  return true;
}

void UpdateController::snoozeCurrentUpdate() {
  if (m_updateRequired || m_policyState != QStringLiteral("update_available") ||
      m_latestVersion.isEmpty()) {
    return;
  }
  m_state.snoozedVersion = m_latestVersion;
  if (!m_runtimeDir.isEmpty()) {
    saveUpdateState(m_runtimeDir, m_state);
  }
  emit stateChanged();
}

} // namespace chaft::desktop
