#include "platform/MacRuntimeMonitor.h"
#include "validation/PeerEndpointValidation.h"

#include <QHostAddress>
#include <QNetworkInterface>

#import <AppKit/AppKit.h>
#import <SystemConfiguration/SystemConfiguration.h>

namespace chaft::desktop {

struct MacRuntimeMonitor::Platform {
  id wakeObserver = nil;
  SCDynamicStoreRef networkStore = nullptr;
};

MacRuntimeMonitor::MacRuntimeMonitor(QObject *parent)
    : QObject(parent), m_platform(std::make_unique<Platform>()) {
  m_debounce.setInterval(750);
  m_debounce.setSingleShot(true);
  connect(&m_debounce, &QTimer::timeout, this, [this]() {
    ++m_networkRevision;
    emit recoveryRequested();
  });

  NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
  m_platform->wakeObserver =
      [workspace.notificationCenter addObserverForName:NSWorkspaceDidWakeNotification
                                                object:workspace
                                                 queue:NSOperationQueue.mainQueue
                                            usingBlock:^(__unused NSNotification *notification) {
                                              scheduleRecovery();
                                            }];

  SCDynamicStoreContext context{};
  context.info = this;
  auto store = SCDynamicStoreCreate(
      kCFAllocatorDefault, CFSTR("Chaft network changes"),
      [](__unused SCDynamicStoreRef store, __unused CFArrayRef changedKeys, void *monitor) {
        static_cast<MacRuntimeMonitor *>(monitor)->scheduleRecovery();
      },
      &context);
  // Watch route and per-interface address changes. A peer may be reachable on a
  // LAN with no default route, so Internet reachability alone cannot drive this.
  NSArray<NSString *> *keys = @[ @"State:/Network/Global/IPv4", @"State:/Network/Global/IPv6" ];
  NSArray<NSString *> *patterns = @[ @"State:/Network/Interface/[^/]+/(IPv4|IPv6|Link)$" ];
  if (store &&
      SCDynamicStoreSetNotificationKeys(store, (__bridge CFArrayRef)keys,
                                        (__bridge CFArrayRef)patterns) &&
      SCDynamicStoreSetDispatchQueue(store, dispatch_get_main_queue())) {
    m_platform->networkStore = store;
  } else if (store) {
    CFRelease(store);
  }
}

MacRuntimeMonitor::~MacRuntimeMonitor() {
  [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:m_platform->wakeObserver];
  if (m_platform->networkStore) {
    SCDynamicStoreSetDispatchQueue(m_platform->networkStore, nullptr);
    CFRelease(m_platform->networkStore);
  }
}

void MacRuntimeMonitor::scheduleRecovery() { m_debounce.start(); }

bool MacRuntimeMonitor::localNetworkSettingAvailable() const {
  if (@available(macOS 15.0, *)) {
    return true;
  }
  return false;
}

bool MacRuntimeMonitor::directListenerAddressUnavailable(const QString &endpoint) {
  if (supportedPeerEndpointRoute(endpoint) != PeerEndpointRoute::DirectTcp) {
    return false;
  }
  const auto normalized = endpoint.trimmed();
  const auto schemeEnd = normalized.indexOf(QStringLiteral("://"));
  const auto endpointAddress = schemeEnd >= 0 ? normalized.mid(schemeEnd + 3) : normalized;
  QString host;
  QString port;
  bool bracketedIpv6 = false;
  if (!splitHostPort(endpointAddress, &host, &port, &bracketedIpv6)) {
    return false;
  }
  const QHostAddress address(host);
  if (address.isNull() || address.isLoopback() || address == QHostAddress::AnyIPv4 ||
      address == QHostAddress::AnyIPv6) {
    return false;
  }
  const auto interfaces = QNetworkInterface::allInterfaces();
  for (const auto &interface : interfaces) {
    if (!interface.flags().testFlag(QNetworkInterface::IsUp) ||
        (!address.scopeId().isEmpty() && interface.name() != address.scopeId() &&
         QString::number(interface.index()) != address.scopeId())) {
      continue;
    }
    for (const auto &entry : interface.addressEntries()) {
      auto local = entry.ip();
      local.setScopeId(address.scopeId());
      if (local.isEqual(address, QHostAddress::ConvertV4MappedToIPv4)) {
        return false;
      }
    }
  }
  return true;
}

} // namespace chaft::desktop
