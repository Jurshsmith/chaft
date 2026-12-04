#include "platform/MacNotifications.h"

#include <QGuiApplication>
#include <QMetaObject>
#include <QPointer>

#import <UserNotifications/UserNotifications.h>

@interface ChaftNotificationDelegate : NSObject <UNUserNotificationCenterDelegate>
@property(nonatomic, copy) void (^activate)(NSDictionary *);
@end

@implementation ChaftNotificationDelegate
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completionHandler {
  (void)center;
  const auto sound = notification.request.content.sound == nil
                         ? UNNotificationPresentationOptionNone
                         : UNNotificationPresentationOptionSound;
  completionHandler(UNNotificationPresentationOptionBanner |
                    UNNotificationPresentationOptionList | sound);
}

- (void)userNotificationCenter:(UNUserNotificationCenter *)center
    didReceiveNotificationResponse:(UNNotificationResponse *)response
             withCompletionHandler:(void (^)(void))completionHandler {
  (void)center;
  if ([response.actionIdentifier isEqualToString:UNNotificationDefaultActionIdentifier] &&
      self.activate != nil) {
    self.activate(response.notification.request.content.userInfo);
  }
  completionHandler();
}
@end

namespace chaft::desktop {

struct MacNotifications::Platform {
  UNUserNotificationCenter *center;
  ChaftNotificationDelegate *delegate;
};

namespace {

QString readPayloadId(NSDictionary *payload, NSString *key) {
  id value = payload[key];
  if (![value isKindOfClass:[NSString class]] || [value length] > 256) {
    return {};
  }
  return QString::fromNSString(value).trimmed();
}

QString authorizationLabel(UNNotificationSettings *settings) {
  switch (settings.authorizationStatus) {
  case UNAuthorizationStatusDenied:
    return QStringLiteral("denied");
  case UNAuthorizationStatusNotDetermined:
    return QStringLiteral("not_requested");
  case UNAuthorizationStatusAuthorized:
  case UNAuthorizationStatusProvisional:
    return settings.alertSetting == UNNotificationSettingDisabled
               ? QStringLiteral("alerts_disabled") : QStringLiteral("allowed");
  default:
    return QStringLiteral("unavailable");
  }
}

} // namespace

MacNotifications::MacNotifications(QObject *parent) : QObject(parent) {
  if (QGuiApplication::platformName() != QStringLiteral("cocoa") ||
      NSBundle.mainBundle.bundleIdentifier.length == 0) {
    return;
  }
  m_platform = std::make_unique<Platform>();
  m_platform->center = UNUserNotificationCenter.currentNotificationCenter;
  if (m_platform->center == nil) {
    m_platform.reset();
    return;
  }
  m_authorization = QStringLiteral("checking");
  m_platform->delegate = [[ChaftNotificationDelegate alloc] init];
  const QPointer<MacNotifications> guard(this);
  m_platform->delegate.activate = ^(NSDictionary *payload) {
    if (readPayloadId(payload, @"kind") != QStringLiteral("chaft.message-notification.v1")) {
      return;
    }
    const auto workspaceId = readPayloadId(payload, @"workspaceId");
    const auto channelId = readPayloadId(payload, @"channelId");
    const auto messageId = readPayloadId(payload, @"messageId");
    const auto eventId = readPayloadId(payload, @"eventId");
    if (guard && !workspaceId.isEmpty() && !channelId.isEmpty() && !messageId.isEmpty() && !eventId.isEmpty()) {
      QMetaObject::invokeMethod(guard.data(), [guard, workspaceId, channelId, messageId]() {
        if (guard) {
          emit guard->activated(workspaceId, channelId, messageId);
        }
      }, Qt::QueuedConnection);
    }
  };
  m_platform->center.delegate = m_platform->delegate;
  refreshAuthorization();
}

MacNotifications::~MacNotifications() {
  if (m_platform && m_platform->center.delegate == m_platform->delegate) {
    m_platform->center.delegate = nil;
  }
}

void MacNotifications::setAuthorization(const QString &value) {
  if (m_authorization != value) {
    m_authorization = value;
    emit authorizationChanged();
  }
}

void MacNotifications::refreshAuthorization() {
  if (!m_platform) {
    return;
  }
  const QPointer<MacNotifications> guard(this);
  [m_platform->center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *settings) {
    const auto value = authorizationLabel(settings);
    if (guard) {
      QMetaObject::invokeMethod(guard.data(), [guard, value]() {
        if (guard) {
          guard->setAuthorization(value);
        }
      }, Qt::QueuedConnection);
    }
  }];
}

void MacNotifications::requestAuthorization() {
  if (!m_platform || m_authorization != QStringLiteral("not_requested")) {
    return;
  }
  setAuthorization(QStringLiteral("checking"));
  const QPointer<MacNotifications> guard(this);
  [m_platform->center requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound
      completionHandler:^(BOOL, NSError *) {
        if (guard) {
          QMetaObject::invokeMethod(guard.data(), [guard]() {
            if (guard) {
              guard->refreshAuthorization();
            }
          }, Qt::QueuedConnection);
        }
      }];
}

bool MacNotifications::show(const QString &title, const QString &body, bool playSound,
                            const QString &workspaceId, const QString &channelId,
                            const QString &messageId, const QString &eventId) {
  if (!m_platform || (m_authorization != QStringLiteral("allowed") &&
                      m_authorization != QStringLiteral("alerts_disabled"))) {
    return false;
  }
  if (workspaceId.isEmpty() || channelId.isEmpty() || messageId.isEmpty() || eventId.isEmpty()) {
    return false;
  }
  UNMutableNotificationContent *content = [[UNMutableNotificationContent alloc] init];
  content.title = title.toNSString();
  content.body = body.toNSString();
  content.threadIdentifier = (workspaceId + QStringLiteral("/") + channelId).toNSString();
  if (playSound) {
    content.sound = UNNotificationSound.defaultSound;
  }
  content.userInfo = @{
      @"kind": @"chaft.message-notification.v1",
      @"workspaceId": workspaceId.toNSString(),
      @"channelId": channelId.toNSString(),
      @"messageId": messageId.toNSString(),
      @"eventId": eventId.toNSString(),
  };
  const auto identifier = (workspaceId + QStringLiteral("/") + eventId).toNSString();
  UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:identifier
                                                                         content:content
                                                                         trigger:nil];
  [m_platform->center addNotificationRequest:request withCompletionHandler:nil];
  return true;
}

void MacNotifications::clearReadRoom(const QString &workspaceId,
                                     const QString &channelId, qint64 readStartedAtMs) {
  if (!m_platform || workspaceId.isEmpty() || channelId.isEmpty()) {
    return;
  }
  UNUserNotificationCenter *center = m_platform->center;
  NSString *thread = (workspaceId + QStringLiteral("/") + channelId).toNSString();
  NSDate *cutoff = [NSDate dateWithTimeIntervalSince1970:readStartedAtMs / 1000.0];
  [center getDeliveredNotificationsWithCompletionHandler:^(NSArray<UNNotification *> *delivered) {
    NSMutableArray<NSString *> *read = [NSMutableArray array];
    for (UNNotification *notification in delivered) {
      if ([notification.request.content.threadIdentifier isEqualToString:thread] &&
          [notification.date compare:cutoff] != NSOrderedDescending) {
        [read addObject:notification.request.identifier];
      }
    }
    [center removeDeliveredNotificationsWithIdentifiers:read];
  }];
}

} // namespace chaft::desktop
