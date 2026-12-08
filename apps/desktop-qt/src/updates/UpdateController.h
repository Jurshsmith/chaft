#pragma once

#include "updates/UpdateStateStore.h"
#if defined(Q_OS_MACOS)
#include "updates/MacBundleUpdater.h"
#endif

#include <QByteArray>
#include <QFile>
#include <QNetworkAccessManager>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QThreadPool>
#include <QTimer>
#include <QUrl>

#include <atomic>
#include <functional>
#include <memory>
#include <optional>

class QNetworkReply;
class QTemporaryDir;

namespace chaft::desktop {

/// Checks the static Chaft update feed (`https://chaft.ai/releases/updates/v2/<channel>.json`),
/// verifies Ed25519 signatures and lifecycle policy over FFI, and orchestrates macOS updates.
class UpdateController : public QObject {
  Q_OBJECT
  Q_PROPERTY(QString currentVersion READ currentVersion CONSTANT)
  Q_PROPERTY(QString currentBundleVersion READ currentBundleVersion CONSTANT)
  Q_PROPERTY(QString releaseChannel READ releaseChannel CONSTANT)
  Q_PROPERTY(QString releaseTarget READ releaseTarget CONSTANT)
  Q_PROPERTY(QString gitCommit READ gitCommit CONSTANT)
  Q_PROPERTY(bool checking READ checking NOTIFY stateChanged)
  Q_PROPERTY(bool updateAvailable READ updateAvailable NOTIFY stateChanged)
  Q_PROPERTY(bool updateRequired READ updateRequired NOTIFY stateChanged)
  Q_PROPERTY(bool syncBlocked READ syncBlocked NOTIFY stateChanged)
  Q_PROPERTY(bool feedSignatureVerified READ feedSignatureVerified NOTIFY stateChanged)
  Q_PROPERTY(QString policyState READ policyState NOTIFY stateChanged)
  Q_PROPERTY(QString policySeverity READ policySeverity NOTIFY stateChanged)
  Q_PROPERTY(QString policyReason READ policyReason NOTIFY stateChanged)
  Q_PROPERTY(QString policyCve READ policyCve NOTIFY stateChanged)
  Q_PROPERTY(QString policyAdvisoryUrl READ policyAdvisoryUrl NOTIFY stateChanged)
  Q_PROPERTY(QString policySunsetAt READ policySunsetAt NOTIFY stateChanged)
  Q_PROPERTY(QString minimumSupportedVersion READ minimumSupportedVersion NOTIFY stateChanged)
  Q_PROPERTY(QString recommendedVersion READ recommendedVersion NOTIFY stateChanged)
  Q_PROPERTY(QString installMode READ installMode NOTIFY stateChanged)
  Q_PROPERTY(QString installModeReason READ installModeReason NOTIFY stateChanged)
  Q_PROPERTY(QString homebrewUpgradeCommand READ homebrewUpgradeCommand CONSTANT)
  Q_PROPERTY(QString latestVersion READ latestVersion NOTIFY stateChanged)
  Q_PROPERTY(QString latestSigningStatus READ latestSigningStatus NOTIFY stateChanged)
  Q_PROPERTY(QString latestDownloadUrl READ latestDownloadUrl NOTIFY stateChanged)
  Q_PROPERTY(QString latestReleasePageUrl READ latestReleasePageUrl NOTIFY stateChanged)
  Q_PROPERTY(QString latestSha256 READ latestSha256 NOTIFY stateChanged)
  Q_PROPERTY(QString statusMessage READ statusMessage NOTIFY stateChanged)
  Q_PROPERTY(QString updateCheckError READ updateCheckError NOTIFY stateChanged)
  Q_PROPERTY(QString updateCompatibilityMessage READ updateCompatibilityMessage NOTIFY stateChanged)
  Q_PROPERTY(bool updateImageVerificationAvailable READ updateImageVerificationAvailable NOTIFY stateChanged)
  Q_PROPERTY(bool verifyingUpdateImage READ verifyingUpdateImage NOTIFY stateChanged)
  Q_PROPERTY(bool updateImageVerified READ updateImageVerified NOTIFY stateChanged)
  Q_PROPERTY(bool updateImageError READ updateImageError NOTIFY stateChanged)
  Q_PROPERTY(QString updateImageStatus READ updateImageStatus NOTIFY stateChanged)
  Q_PROPERTY(QString updateInstallResult READ updateInstallResult NOTIFY stateChanged)
  Q_PROPERTY(bool updateInstallResultError READ updateInstallResultError NOTIFY stateChanged)
  Q_PROPERTY(bool updateInstallResultPending READ updateInstallResultPending NOTIFY stateChanged)
  Q_PROPERTY(bool downloadingUpdate READ downloadingUpdate NOTIFY stateChanged)
  Q_PROPERTY(double downloadProgress READ downloadProgress NOTIFY stateChanged)
  Q_PROPERTY(bool stagedUpdateReady READ stagedUpdateReady NOTIFY stateChanged)
  Q_PROPERTY(bool installingUpdate READ installingUpdate NOTIFY stateChanged)
  Q_PROPERTY(bool snoozed READ snoozed NOTIFY stateChanged)

public:
  explicit UpdateController(QObject *parent = nullptr);
  ~UpdateController() override;

  QString currentVersion() const { return m_currentVersion; }
  QString currentBundleVersion() const { return m_currentBundleVersion; }
  QString releaseChannel() const { return m_releaseChannel; }
  QString releaseTarget() const { return m_releaseTarget; }
  QString gitCommit() const { return m_gitCommit; }
  bool checking() const { return m_checking; }
  bool updateAvailable() const { return m_updateAvailable; }
  bool updateRequired() const { return m_updateRequired; }
  bool syncBlocked() const { return m_syncBlocked; }
  bool feedSignatureVerified() const { return m_feedSignatureVerified; }
  QString policyState() const { return m_policyState; }
  QString policySeverity() const { return m_policySeverity; }
  QString policyReason() const { return m_policyReason; }
  QString policyCve() const { return m_policyCve; }
  QString policyAdvisoryUrl() const { return m_policyAdvisoryUrl; }
  QString policySunsetAt() const { return m_policySunsetAt; }
  QString minimumSupportedVersion() const { return m_minimumSupportedVersion; }
  QString recommendedVersion() const { return m_recommendedVersion; }
  QString installMode() const;
  QString installModeReason() const;
  QString homebrewUpgradeCommand() const;
  QString latestVersion() const { return m_latestVersion; }
  QString latestSigningStatus() const { return m_latestSigningStatus; }
  QString latestDownloadUrl() const { return m_latestDownloadUrl; }
  QString latestReleasePageUrl() const { return m_latestReleasePageUrl; }
  QString latestSha256() const { return m_latestSha256; }
  QString statusMessage() const { return m_statusMessage; }
  QString updateCheckError() const { return m_updateCheckError; }
  QString updateCompatibilityMessage() const { return m_updateCompatibilityMessage; }
  bool updateImageVerificationAvailable() const;
  bool verifyingUpdateImage() const { return m_verifyingUpdateImage; }
  bool updateImageVerified() const { return !m_verifiedUpdatePath.isEmpty(); }
  bool updateImageError() const { return m_updateImageError; }
  QString updateImageStatus() const { return m_updateImageStatus; }
  QString updateInstallResult() const { return m_updateInstallResult; }
  bool updateInstallResultError() const { return m_updateInstallResultError; }
  bool updateInstallResultPending() const { return m_updateInstallResultPending; }
  bool downloadingUpdate() const { return m_downloadingUpdate; }
  double downloadProgress() const { return m_downloadProgress; }
  bool stagedUpdateReady() const { return !m_stagedAppPath.isEmpty(); }
  bool installingUpdate() const { return m_installingUpdate; }
  bool snoozed() const;

  Q_INVOKABLE void checkForUpdates();
  Q_INVOKABLE bool openUpdateDownload();
  Q_INVOKABLE bool openReleaseNotes();
  Q_INVOKABLE bool openAdvisoryUrl();
  Q_INVOKABLE void verifyUpdateImage(const QUrl &file);
  Q_INVOKABLE bool openVerifiedUpdateImage();
  Q_INVOKABLE bool downloadAndStageUpdate();
  Q_INVOKABLE void cancelUpdateDownload();
  Q_INVOKABLE bool applyStagedUpdateAndRestart();
  Q_INVOKABLE void snoozeCurrentUpdate();
  Q_INVOKABLE void dismissUpdateInstallResult();

  void setRuntimeDir(const QString &runtimeDir);
  void setFeedVerifier(std::function<QString(const QString &)> verifier);
  void setUpgradeShutdownHandler(std::function<bool()> handler);
  void setQuitHandler(std::function<void()> handler);
  void setTrustStoreJson(const QByteArray &trustStoreJson);
  void setNowUnixSecsOverride(std::optional<qint64> nowSecs);
  void setCurrentOsVersionOverride(const QString &osVersion);
  void setInstallContextOverride(const QString &mode,
                                 const QString &appBundlePath,
                                 const QString &helperPath,
                                 const QString &reason = {});
  void startPeriodicChecks();

  /// Parses an update feed payload directly (used internally and by unit tests).
  bool applyUpdateFeedPayload(const QByteArray &jsonBytes,
                              QString *errorMessage = nullptr);

  /// Clears previously cached update feed metadata after a failed recheck.
  void clearLatestReleaseMetadata();

  /// SemVer comparator returning < 0 if `lhs < rhs`, 0 if equal, > 0 if `lhs > rhs`.
  static int compareSemVer(const QString &lhs, const QString &rhs);

  /// Returns the numerically larger positive integer macOS CFBundleVersion string.
  static QString maxNumericBundleVersion(const QString &lhs, const QString &rhs);

  static QString detectPlatformTarget();

signals:
  void stateChanged();

private:
  static bool isTrustedUpdateHost(const QUrl &url);
  QString configuredFeedUrl() const;
  QByteArray effectiveTrustStoreJson() const;
  void clearImageVerification();
  void clearStagedBundle();
  void clearPolicyMetadata();
  void refreshUpdateInstallResult();
  void clearUpdateInstallAttempt();
  void offerManualUpdateAfterInstallFailure(const QString &explanation);
  void beginImageVerification(const QString &localPath, bool deleteDownloadAfter);
  void startDownloadRequest(const QUrl &url, int redirectDepth);
  void abortDownloadInternal();
  void finishDownloadCleanup();
  bool applySignedUpdateFeedV2(const QByteArray &jsonBytes,
                               const QByteArray &trustStoreJson,
                               QString *errorMessage);
  bool applyUnsignedUpdateFeedV2(const QJsonObject &root,
                                 QString *errorMessage);
  bool applyLegacyUpdateFeedV1(const QJsonObject &root, QString *errorMessage);

  QString m_currentVersion;
  QString m_currentBundleVersion;
  QString m_releaseChannel;
  QString m_releaseTarget;
  QString m_gitCommit;
  QString m_runtimeDir;
  UpdateStateSnapshot m_state;
  std::function<QString(const QString &)> m_feedVerifier;
  std::function<bool()> m_upgradeShutdownHandler;
  std::function<void()> m_quitHandler;
  QByteArray m_trustStoreOverrideJson;
  std::optional<qint64> m_nowUnixSecsOverride;
  QString m_currentOsVersionOverride;
#if defined(Q_OS_MACOS)
  MacInstallContext m_installContext;
#endif
  bool m_installContextOverridden = false;
  QString m_overrideInstallMode;
  QString m_overrideInstallReason;

  bool m_checking = false;
  bool m_updateAvailable = false;
  bool m_updateRequired = false;
  bool m_syncBlocked = false;
  bool m_feedSignatureVerified = false;
  bool m_responseTooLarge = false;
  QByteArray m_responseBuffer;
  QString m_policyState = QStringLiteral("up_to_date");
  QString m_policySeverity = QStringLiteral("none");
  QString m_policyReason;
  QString m_policyCve;
  QString m_policyAdvisoryUrl;
  QString m_policySunsetAt;
  QString m_minimumSupportedVersion;
  QString m_recommendedVersion;
  QString m_latestVersion;
  QString m_latestBundleVersion;
  QString m_latestSigningStatus;
  QString m_latestDownloadUrl;
  QString m_latestReleasePageUrl;
  QString m_latestSha256;
  qint64 m_latestSizeBytes = 0;
  QString m_statusMessage;
  QString m_updateCheckError;
  QString m_updateCompatibilityMessage;
  QString m_updateImageStatus;
  QString m_updateInstallResult;
  bool m_updateInstallResultError = false;
  bool m_manualInstallFallback = false;
  bool m_updateInstallResultPending = false;
  QString m_verifiedUpdatePath;
  QString m_stagedBundleDir;
  QString m_stagedAppPath;
  std::shared_ptr<QTemporaryDir> m_verifiedUpdateStaging;
  std::shared_ptr<QTemporaryDir> m_openedUpdateStaging;
  std::shared_ptr<QTemporaryDir> m_downloadStaging;
  std::unique_ptr<QFile> m_downloadFile;
  qint64 m_downloadedBytes = 0;
  bool m_downloadingUpdate = false;
  double m_downloadProgress = 0.0;
  bool m_installingUpdate = false;
  bool m_verifyingUpdateImage = false;
  bool m_updateImageError = false;
  quint64 m_releaseRevision = 0;
#if defined(Q_OS_MACOS)
  std::atomic<bool> m_verificationStopping{false};
  QThreadPool m_verificationWorker;
#endif
  QPointer<QNetworkReply> m_activeReply;
  QPointer<QNetworkReply> m_downloadReply;
  QTimer m_periodicCheckTimer;
  QNetworkAccessManager m_network;
};

} // namespace chaft::desktop
