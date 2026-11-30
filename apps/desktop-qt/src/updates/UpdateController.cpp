#include "updates/UpdateController.h"

#include <QDesktopServices>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QRegularExpression>
#include <QSysInfo>
#include <QUrl>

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
  int major = 0;
  int minor = 0;
  int patch = 0;
  QStringList prerelease;
  bool valid = false;
};

ParsedSemVer parseSemVer(const QString &raw) {
  static const QRegularExpression pattern(
      QStringLiteral("^v?([0-9]+)\\.([0-9]+)\\.([0-9]+)(?:-([0-9A-Za-z.-]+))?"
                     "(?:\\+[0-9A-Za-z.-]+)?$"));
  const auto match = pattern.match(raw.trimmed());
  if (!match.hasMatch()) {
    return {};
  }
  ParsedSemVer parsed;
  parsed.major = match.captured(1).toInt();
  parsed.minor = match.captured(2).toInt();
  parsed.patch = match.captured(3).toInt();
  const auto pre = match.captured(4);
  if (!pre.isEmpty()) {
    parsed.prerelease = pre.split(QLatin1Char('.'), Qt::SkipEmptyParts);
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

bool isSafeHttpsUrl(const QUrl &url) {
  return url.isValid() && url.scheme() == QStringLiteral("https") &&
         !url.host().isEmpty();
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

QString UpdateController::detectPlatformTarget() {
  const auto arch = QSysInfo::currentCpuArchitecture().toLower();
#if defined(Q_OS_MACOS)
  return (arch == QStringLiteral("arm64") || arch == QStringLiteral("aarch64"))
             ? QStringLiteral("macos-arm64")
             : QStringLiteral("macos-x86_64");
#elif defined(Q_OS_WIN)
  return QStringLiteral("windows-x86_64");
#else
  return QStringLiteral("linux-x86_64");
#endif
}

int UpdateController::compareSemVer(const QString &lhs, const QString &rhs) {
  const auto a = parseSemVer(lhs);
  const auto b = parseSemVer(rhs);
  if (!a.valid || !b.valid) {
    return QString::compare(lhs.trimmed(), rhs.trimmed(), Qt::CaseSensitive);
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
      const auto av = ai.toLongLong();
      const auto bv = bi.toLongLong();
      return av < bv ? -1 : 1;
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
  if (!url.isValid()) {
    m_statusMessage = QStringLiteral("Invalid update feed URL.");
    emit stateChanged();
    return;
  }
  m_checking = true;
  m_statusMessage = QStringLiteral("Checking for updates...");
  emit stateChanged();

  QNetworkRequest request(url);
  request.setTransferTimeout(10000);
  request.setHeader(QNetworkRequest::UserAgentHeader,
                    QStringLiteral("ChaftDesktop/%1 (%2)")
                        .arg(m_currentVersion, m_releaseTarget));

  auto *reply = m_network.get(request);
  connect(reply, &QNetworkReply::finished, this, [this, reply]() {
    reply->deleteLater();
    m_checking = false;
    if (reply->error() != QNetworkReply::NoError) {
      m_statusMessage =
          QStringLiteral("Could not check for updates: %1")
              .arg(reply->errorString());
      emit stateChanged();
      return;
    }
    QString parseError;
    if (!applyUpdateFeedPayload(reply->readAll(), &parseError)) {
      m_statusMessage = parseError.isEmpty()
                            ? QStringLiteral("Update feed response was invalid.")
                            : parseError;
      emit stateChanged();
    }
  });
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
  const auto targets = root.value(QStringLiteral("targets")).toObject();
  const auto entryVal = targets.value(m_releaseTarget);
  if (!entryVal.isObject()) {
    m_updateAvailable = false;
    m_statusMessage = QStringLiteral("No published package found for %1.")
                          .arg(m_releaseTarget);
    emit stateChanged();
    return true;
  }

  const auto entry = entryVal.toObject();
  const auto version = entry.value(QStringLiteral("version")).toString().trimmed();
  if (version.isEmpty()) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("Update entry is missing version.");
    }
    return false;
  }

  m_latestVersion = version;
  m_latestSigningStatus =
      entry.value(QStringLiteral("signingStatus")).toString().trimmed();
  m_latestDownloadUrl =
      entry.value(QStringLiteral("downloadUrl")).toString().trimmed();
  m_latestReleasePageUrl =
      entry.value(QStringLiteral("releasePageUrl")).toString().trimmed();
  m_latestSha256 =
      entry.value(QStringLiteral("sha256")).toString().trimmed();

  const int cmp = compareSemVer(m_currentVersion, m_latestVersion);
  m_updateAvailable = cmp < 0;
  if (m_updateAvailable) {
    m_statusMessage =
        QStringLiteral("Update available: %1 (your data stays intact on upgrade).")
            .arg(m_latestVersion);
  } else {
    m_statusMessage = QStringLiteral("You are up to date (%1).")
                          .arg(m_currentVersion);
  }
  emit stateChanged();
  return true;
}

bool UpdateController::openUpdateDownload() const {
  const QUrl url(m_latestDownloadUrl);
  if (!isSafeHttpsUrl(url)) {
    return false;
  }
  return QDesktopServices::openUrl(url);
}

bool UpdateController::openReleaseNotes() const {
  const QUrl url(m_latestReleasePageUrl.isEmpty()
                     ? QStringLiteral("https://chaft.ai/releases")
                     : m_latestReleasePageUrl);
  if (!isSafeHttpsUrl(url)) {
    return false;
  }
  return QDesktopServices::openUrl(url);
}

} // namespace chaft::desktop
