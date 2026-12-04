#pragma once

#include <QByteArray>
#include <QNetworkAccessManager>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QThreadPool>
#include <QVariantMap>

#include <atomic>
#include <memory>

class QNetworkReply;
class QTemporaryDir;

namespace chaft::desktop {

/// Checks the static Chaft update feed (`https://chaft.ai/releases/updates/v1/<channel>.json`)
/// and surfaces signed/notarized download details for the active platform target.
class UpdateController : public QObject {
  Q_OBJECT
  Q_PROPERTY(QString currentVersion READ currentVersion CONSTANT)
  Q_PROPERTY(QString releaseChannel READ releaseChannel CONSTANT)
  Q_PROPERTY(QString releaseTarget READ releaseTarget CONSTANT)
  Q_PROPERTY(QString gitCommit READ gitCommit CONSTANT)
  Q_PROPERTY(bool checking READ checking NOTIFY stateChanged)
  Q_PROPERTY(bool updateAvailable READ updateAvailable NOTIFY stateChanged)
  Q_PROPERTY(QString latestVersion READ latestVersion NOTIFY stateChanged)
  Q_PROPERTY(QString latestSigningStatus READ latestSigningStatus NOTIFY
                 stateChanged)
  Q_PROPERTY(QString latestDownloadUrl READ latestDownloadUrl NOTIFY
                 stateChanged)
  Q_PROPERTY(QString latestReleasePageUrl READ latestReleasePageUrl NOTIFY
                 stateChanged)
  Q_PROPERTY(QString latestSha256 READ latestSha256 NOTIFY stateChanged)
  Q_PROPERTY(QString statusMessage READ statusMessage NOTIFY stateChanged)
  Q_PROPERTY(bool updateImageVerificationAvailable READ updateImageVerificationAvailable NOTIFY stateChanged)
  Q_PROPERTY(bool verifyingUpdateImage READ verifyingUpdateImage NOTIFY stateChanged)
  Q_PROPERTY(bool updateImageVerified READ updateImageVerified NOTIFY stateChanged)
  Q_PROPERTY(bool updateImageError READ updateImageError NOTIFY stateChanged)
  Q_PROPERTY(QString updateImageStatus READ updateImageStatus NOTIFY stateChanged)

public:
  explicit UpdateController(QObject *parent = nullptr);
  ~UpdateController() override;

  QString currentVersion() const { return m_currentVersion; }
  QString releaseChannel() const { return m_releaseChannel; }
  QString releaseTarget() const { return m_releaseTarget; }
  QString gitCommit() const { return m_gitCommit; }
  bool checking() const { return m_checking; }
  bool updateAvailable() const { return m_updateAvailable; }
  QString latestVersion() const { return m_latestVersion; }
  QString latestSigningStatus() const { return m_latestSigningStatus; }
  QString latestDownloadUrl() const { return m_latestDownloadUrl; }
  QString latestReleasePageUrl() const { return m_latestReleasePageUrl; }
  QString latestSha256() const { return m_latestSha256; }
  QString statusMessage() const { return m_statusMessage; }
  bool updateImageVerificationAvailable() const;
  bool verifyingUpdateImage() const { return m_verifyingUpdateImage; }
  bool updateImageVerified() const { return !m_verifiedUpdatePath.isEmpty(); }
  bool updateImageError() const { return m_updateImageError; }
  QString updateImageStatus() const { return m_updateImageStatus; }

  Q_INVOKABLE void checkForUpdates();
  Q_INVOKABLE bool openUpdateDownload();
  Q_INVOKABLE bool openReleaseNotes();
  Q_INVOKABLE void verifyUpdateImage(const QUrl &file);
  Q_INVOKABLE bool openVerifiedUpdateImage();

  /// Parses an update feed payload directly (used internally and by unit tests).
  bool applyUpdateFeedPayload(const QByteArray &jsonBytes,
                              QString *errorMessage = nullptr);

  /// Clears previously cached update feed metadata after a failed recheck.
  void clearLatestReleaseMetadata();

  /// SemVer comparator returning < 0 if `lhs < rhs`, 0 if equal, > 0 if `lhs > rhs`.
  static int compareSemVer(const QString &lhs, const QString &rhs);

  static QString detectPlatformTarget();

signals:
  void stateChanged();

private:
  QString configuredFeedUrl() const;
  void clearImageVerification();

  QString m_currentVersion;
  QString m_releaseChannel;
  QString m_releaseTarget;
  QString m_gitCommit;
  bool m_checking = false;
  bool m_updateAvailable = false;
  bool m_responseTooLarge = false;
  QByteArray m_responseBuffer;
  QString m_latestVersion;
  QString m_latestSigningStatus;
  QString m_latestDownloadUrl;
  QString m_latestReleasePageUrl;
  QString m_latestSha256;
  qint64 m_latestSizeBytes = 0;
  QString m_statusMessage;
  QString m_updateImageStatus;
  QString m_verifiedUpdatePath;
  std::shared_ptr<QTemporaryDir> m_verifiedUpdateStaging;
  std::shared_ptr<QTemporaryDir> m_openedUpdateStaging;
  bool m_verifyingUpdateImage = false;
  bool m_updateImageError = false;
  quint64 m_releaseRevision = 0;
#if defined(Q_OS_MACOS)
  std::atomic<bool> m_verificationStopping{false};
  QThreadPool m_verificationWorker;
#endif
  QPointer<QNetworkReply> m_activeReply;
  QNetworkAccessManager m_network;
};

} // namespace chaft::desktop
