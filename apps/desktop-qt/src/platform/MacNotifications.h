#pragma once

#include <QObject>
#include <QString>

#include <memory>

namespace chaft::desktop {

class MacNotifications : public QObject {
  Q_OBJECT

public:
  explicit MacNotifications(QObject *parent = nullptr);
  ~MacNotifications() override;

  QString authorization() const { return m_authorization; }
  void refreshAuthorization();
  void requestAuthorization();
  bool show(const QString &title, const QString &body, bool playSound,
            const QString &workspaceId, const QString &channelId,
            const QString &messageId, const QString &eventId);
  void clearReadRoom(const QString &workspaceId, const QString &channelId,
                     qint64 readStartedAtMs);

signals:
  void authorizationChanged();
  void activated(const QString &workspaceId, const QString &channelId,
                 const QString &messageId);

private:
  void setAuthorization(const QString &value);

  struct Platform;
  std::unique_ptr<Platform> m_platform;
  QString m_authorization = QStringLiteral("unavailable");
};

} // namespace chaft::desktop
