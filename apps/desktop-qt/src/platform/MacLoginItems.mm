#include "platform/MacLoginItems.h"

#include <QDesktopServices>
#include <QUrl>

#import <Foundation/Foundation.h>
#import <ServiceManagement/ServiceManagement.h>

namespace chaft::desktop {

QString macOpenAtLoginStatus() {
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 130000
  if (@available(macOS 13.0, *)) {
    NSBundle *bundle = NSBundle.mainBundle;
    if (bundle.bundleIdentifier.length == 0 ||
        ![bundle.bundleURL.pathExtension.lowercaseString isEqualToString:@"app"]) {
      return QStringLiteral("unavailable");
    }
    id readOnly = nil;
    [bundle.bundleURL getResourceValue:&readOnly forKey:NSURLVolumeIsReadOnlyKey error:nil];
    if ([readOnly boolValue] ||
        [bundle.bundleURL.pathComponents containsObject:@"AppTranslocation"]) {
      return QStringLiteral("install_required");
    }
    SMAppService *service = SMAppService.mainAppService;
    if (service == nil) {
      return QStringLiteral("unavailable");
    }
    switch (service.status) {
    case SMAppServiceStatusNotRegistered:
      return QStringLiteral("off");
    case SMAppServiceStatusEnabled:
      return QStringLiteral("on");
    case SMAppServiceStatusRequiresApproval:
      return QStringLiteral("approval_required");
    case SMAppServiceStatusNotFound:
      return QStringLiteral("unavailable");
    }
    return QStringLiteral("unavailable");
  }
#endif
  return QStringLiteral("system_preferences");
}

bool macSetOpenAtLoginEnabled(bool enabled) {
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 130000
  if (@available(macOS 13.0, *)) {
    const auto status = macOpenAtLoginStatus();
    if (status == QStringLiteral("unavailable") ||
        status == QStringLiteral("install_required")) {
      return false;
    }
    if ((enabled && (status == QStringLiteral("on") ||
                     status == QStringLiteral("approval_required"))) ||
        (!enabled && status == QStringLiteral("off"))) {
      return true;
    }
    SMAppService *service = SMAppService.mainAppService;
    NSError *error = nil;
    const auto accepted = enabled ? [service registerAndReturnError:&error]
                                  : [service unregisterAndReturnError:&error];
    if (!accepted && error != nil) {
      qWarning("Chaft Open at Login could not change (%s %ld)",
               qPrintable(QString::fromNSString(error.domain)), static_cast<long>(error.code));
    }
    return accepted;
  }
#else
  (void)enabled;
#endif
  return false;
}

bool macOpenLoginItemsSettings() {
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 130000
  if (@available(macOS 13.0, *)) {
    [SMAppService openSystemSettingsLoginItems];
    return true;
  }
#endif
  return QDesktopServices::openUrl(QUrl(QStringLiteral(
      "x-apple.systempreferences:com.apple.preferences.users?LoginItems")));
}

} // namespace chaft::desktop
