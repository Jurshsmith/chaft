#pragma once

#include <QLocalServer>
#include <QLockFile>
#include <QObject>
#include <QString>

#include <functional>
#include <memory>

namespace chaft::desktop {

/// Installs a thread-safe rotating file logger under `<runtimeDir>/logs/desktop.log`
/// while preserving stderr output for warnings/errors.
void installDesktopFileLogger(const QString &runtimeDir);

/// Computes the deterministic local IPC server name for `runtimeDir`.
QString singleInstanceServerName(const QString &runtimeDir);

/// Acquires the per-runtime directory lock and listens for window-activation
/// requests from secondary launches.
class SingleInstanceGuard : public QObject {
  Q_OBJECT

public:
  enum class AcquireResult {
    AcquiredPrimary,
    ActivatedExisting,
    LockedByUnresponsivePeer,
    FailedToCreateDir,
  };

  explicit SingleInstanceGuard(QObject *parent = nullptr);
  ~SingleInstanceGuard() override;

  AcquireResult acquire(const QString &runtimeDir, bool allowActivateExisting,
                        QString *diagnosticMessage = nullptr);

  void setActivateCallback(std::function<void()> callback);

private:
  void handleIncomingConnection();

  std::unique_ptr<QLockFile> m_lockFile;
  std::unique_ptr<QLocalServer> m_server;
  std::function<void()> m_activateCallback;
};

} // namespace chaft::desktop
