#include "platform/PlatformIntegration.h"

#include <QByteArray>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QLocalSocket>
#include <QMutex>
#include <QMutexLocker>
#include <QThread>

#include <atomic>
#include <cstdio>

namespace chaft::desktop {

namespace {

constexpr qint64 kMaxLogFileBytes = 2LL * 1024 * 1024;
constexpr int kMaxRotatedLogFiles = 3;

QMutex &logMutex() {
  static QMutex mutex;
  return mutex;
}

QString &logFilePath() {
  static QString path;
  return path;
}

std::atomic<QtMessageHandler> &previousMessageHandler() {
  static std::atomic<QtMessageHandler> prev{nullptr};
  return prev;
}

void rotateLogsLocked(const QString &path) {
  QFileInfo info(path);
  if (!info.exists() || info.size() < kMaxLogFileBytes) {
    return;
  }
  for (int i = kMaxRotatedLogFiles; i >= 1; --i) {
    const auto older = QStringLiteral("%1.%2").arg(path).arg(i);
    if (i == kMaxRotatedLogFiles) {
      QFile::remove(older);
    } else {
      const auto next = QStringLiteral("%1.%2").arg(path).arg(i + 1);
      QFile::remove(next);
      QFile::rename(older, next);
    }
  }
  QFile::rename(path, path + QStringLiteral(".1"));
}

const char *levelTag(QtMsgType type) {
  switch (type) {
  case QtDebugMsg:
    return "DEBUG";
  case QtInfoMsg:
    return "INFO";
  case QtWarningMsg:
    return "WARN";
  case QtCriticalMsg:
    return "ERROR";
  case QtFatalMsg:
    return "FATAL";
  }
  return "LOG";
}

void desktopLogMessageHandler(QtMsgType type, const QMessageLogContext &context,
                              const QString &msg) {
  {
    QMutexLocker locker(&logMutex());
    const auto &path = logFilePath();
    if (!path.isEmpty()) {
      rotateLogsLocked(path);
      QFile file(path);
      if (file.open(QIODevice::WriteOnly | QIODevice::Append |
                    QIODevice::Text)) {
        const auto line =
            QStringLiteral("%1 [%2] %3\n")
                .arg(QDateTime::currentDateTimeUtc().toString(Qt::ISODateWithMs),
                     QString::fromLatin1(levelTag(type)), msg);
        file.write(line.toUtf8());
      }
    }
  }

  if (auto prev = previousMessageHandler().load(std::memory_order_acquire);
      prev != nullptr) {
    prev(type, context, msg);
  } else if (type != QtDebugMsg) {
    std::fprintf(stderr, "[%s] %s\n", levelTag(type), qPrintable(msg));
  }
}

} // namespace

void installDesktopFileLogger(const QString &runtimeDir) {
  if (runtimeDir.isEmpty()) {
    return;
  }
  const auto logsDir = QDir(runtimeDir).filePath(QStringLiteral("logs"));
  if (!QDir().mkpath(logsDir)) {
    return;
  }
  {
    QMutexLocker locker(&logMutex());
    logFilePath() = QDir(logsDir).filePath(QStringLiteral("desktop.log"));
  }
  static std::atomic<bool> loggerInstalled{false};
  if (!loggerInstalled.exchange(true, std::memory_order_acq_rel)) {
    previousMessageHandler().store(
        qInstallMessageHandler(desktopLogMessageHandler),
        std::memory_order_release);
  }
}

QString singleInstanceServerName(const QString &runtimeDir) {
  const QFileInfo info(runtimeDir);
  auto canonical = info.canonicalFilePath();
  if (canonical.isEmpty()) {
    canonical = info.absoluteFilePath();
  }
  const auto hash = QCryptographicHash::hash(canonical.toUtf8(),
                                             QCryptographicHash::Sha256)
                        .toHex()
                        .left(20);
  return QStringLiteral("chaft-desktop-%1").arg(QString::fromLatin1(hash));
}

SingleInstanceGuard::SingleInstanceGuard(QObject *parent) : QObject(parent) {}

SingleInstanceGuard::~SingleInstanceGuard() {
  if (m_server) {
    m_server->close();
  }
}

SingleInstanceGuard::AcquireResult
SingleInstanceGuard::acquire(const QString &runtimeDir,
                             bool allowActivateExisting,
                             QString *diagnosticMessage) {
  if (runtimeDir.isEmpty()) {
    return AcquireResult::AcquiredPrimary;
  }
  if (!QDir().mkpath(runtimeDir)) {
    if (diagnosticMessage != nullptr) {
      *diagnosticMessage =
          QStringLiteral("chaft desktop could not create runtime directory: %1")
              .arg(runtimeDir);
    }
    return AcquireResult::FailedToCreateDir;
  }

  m_lockFile = std::make_unique<QLockFile>(
      QDir(runtimeDir).filePath(QStringLiteral("desktop-runtime.lock")));
  if (!m_lockFile->tryLock(0)) {
    const auto serverName = singleInstanceServerName(runtimeDir);
    if (allowActivateExisting) {
      constexpr int kMaxConnectAttempts = 5;
      constexpr unsigned long kRetryDelayMs = 40;
      for (int attempt = 0; attempt < kMaxConnectAttempts; ++attempt) {
        QLocalSocket probe;
        probe.connectToServer(serverName, QIODevice::ReadWrite);
        if (probe.waitForConnected(400)) {
          probe.write("ACTIVATE\n");
          probe.flush();
          probe.waitForBytesWritten(300);
          if (probe.waitForReadyRead(400) &&
              probe.readAll().trimmed() == "OK") {
            return AcquireResult::ActivatedExisting;
          }
        }
        if (attempt + 1 < kMaxConnectAttempts) {
          QThread::msleep(kRetryDelayMs);
        }
      }
    }

    qint64 holderPid = 0;
    QString holderHost;
    QString holderApplication;
    m_lockFile->getLockInfo(&holderPid, &holderHost, &holderApplication);
    if (diagnosticMessage != nullptr) {
      *diagnosticMessage =
          QStringLiteral(
              "chaft desktop runtime is already open: %1 (pid=%2 host=%3 app=%4)")
              .arg(runtimeDir)
              .arg(holderPid)
              .arg(holderHost, holderApplication);
    }
    return AcquireResult::LockedByUnresponsivePeer;
  }

  const auto serverName = singleInstanceServerName(runtimeDir);
  QLocalServer::removeServer(serverName);
  m_server = std::make_unique<QLocalServer>(this);
  m_server->setSocketOptions(QLocalServer::UserAccessOption);
  if (m_server->listen(serverName)) {
    connect(m_server.get(), &QLocalServer::newConnection, this,
            &SingleInstanceGuard::handleIncomingConnection);
  }
  return AcquireResult::AcquiredPrimary;
}

void SingleInstanceGuard::setActivateCallback(std::function<void()> callback) {
  m_activateCallback = std::move(callback);
}

void SingleInstanceGuard::handleIncomingConnection() {
  if (!m_server) {
    return;
  }
  while (auto *client = m_server->nextPendingConnection()) {
    auto buffer = std::make_shared<QByteArray>();
    connect(client, &QLocalSocket::readyRead, client,
            [this, client, buffer]() {
              buffer->append(client->readAll());
              constexpr qsizetype kMaxCommandBytes = 256;
              const auto newlineIdx = buffer->indexOf('\n');
              if (newlineIdx < 0) {
                if (buffer->size() > kMaxCommandBytes) {
                  client->disconnectFromServer();
                }
                return;
              }
              const auto command = buffer->left(newlineIdx).trimmed();
              if (command == "ACTIVATE") {
                client->write("OK\n");
                client->flush();
                if (m_activateCallback) {
                  m_activateCallback();
                }
              }
              client->disconnectFromServer();
            });
    connect(client, &QLocalSocket::disconnected, client,
            &QLocalSocket::deleteLater);
  }
}

} // namespace chaft::desktop
