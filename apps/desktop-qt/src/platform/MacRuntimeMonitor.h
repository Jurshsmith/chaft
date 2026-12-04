#pragma once

#include <QObject>
#include <QString>
#include <QTimer>

#include <memory>

namespace chaft::desktop {

class MacRuntimeMonitor : public QObject {
  Q_OBJECT
  Q_PROPERTY(quint64 networkRevision READ networkRevision NOTIFY recoveryRequested)
  Q_PROPERTY(bool localNetworkSettingAvailable READ localNetworkSettingAvailable CONSTANT)

public:
  explicit MacRuntimeMonitor(QObject *parent = nullptr);
  ~MacRuntimeMonitor() override;

  quint64 networkRevision() const {
    return m_networkRevision;
  }
  bool localNetworkSettingAvailable() const;
  Q_INVOKABLE static bool directListenerAddressUnavailable(const QString &endpoint);

signals:
  void recoveryRequested();

private:
  void scheduleRecovery();

  struct Platform;
  std::unique_ptr<Platform> m_platform;
  QTimer m_debounce;
  quint64 m_networkRevision = 0;
};

} // namespace chaft::desktop
