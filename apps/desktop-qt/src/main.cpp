#include "access/AccessPayloadHelpers.h"
#include "controller/ChaftController.h"
#include "ffi/FfiJsonHelpers.h"
#include "platform/PlatformIntegration.h"
#include "smoke/DesktopSmokeHarness.h"
#include "updates/UpdateController.h"
#include "validation/PeerEndpointValidation.h"

#include <QApplication>
#include <QCoreApplication>
#include <QFont>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWindow>
#include <QRect>
#include <QScreen>
#include <QStandardPaths>
#include <QStringList>
#include <QWindow>

#include <cstdio>

namespace {

void loadBundledDesktopFonts() {
  const QStringList fontResources = {
      QStringLiteral(":/fonts/SpaceGrotesk-Regular.ttf"),
      QStringLiteral(":/fonts/SpaceGrotesk-Medium.ttf"),
      QStringLiteral(":/fonts/SpaceGrotesk-Bold.ttf"),
      QStringLiteral(":/fonts/JetBrainsMono-Regular.ttf"),
      QStringLiteral(":/fonts/JetBrainsMono-Medium.ttf"),
      QStringLiteral(":/fonts/JetBrainsMono-SemiBold.ttf"),
  };
  for (const auto &fontResource : fontResources) {
    if (QFontDatabase::addApplicationFont(fontResource) < 0) {
      qWarning("chaft desktop could not load bundled font %s",
               qPrintable(fontResource));
    }
  }
  if (QFontDatabase::hasFamily(QStringLiteral("Space Grotesk"))) {
    QGuiApplication::setFont(QFont(QStringLiteral("Space Grotesk")));
  }
}

bool desktopSmokeRequested() {
  const auto value =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE").trimmed().toLower();
  return value == QStringLiteral("1") || value == QStringLiteral("true") ||
         value == QStringLiteral("yes") || value == QStringLiteral("on");
}

} // namespace

int main(int argc, char *argv[]) {
  using namespace chaft::desktop;

  applyDesktopLaunchEnvironment(argc, argv);
  applyDesktopReachabilityDefaults();

  // Keep applicationName="ChaftDesktop" and empty organizationName to preserve
  // QStandardPaths::AppDataLocation (~/Library/Application Support/ChaftDesktop)
  // across every release upgrade.
  QCoreApplication::setApplicationName(QStringLiteral("ChaftDesktop"));
  QGuiApplication::setApplicationDisplayName(QStringLiteral("Chaft"));
  QCoreApplication::setApplicationVersion(
      QStringLiteral(CHAFT_DESKTOP_VERSION));
#ifdef Q_OS_LINUX
  QGuiApplication::setDesktopFileName(
      QStringLiteral("io.github.jurshsmith.chaft"));
#endif

  qputenv("QT_QUICK_CONTROLS_STYLE", "ChaftStyle");
  if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_FALLBACK_STYLE")) {
    qputenv("QT_QUICK_CONTROLS_FALLBACK_STYLE", "Basic");
  }

  QApplication app(argc, argv);
  app.setWindowIcon(QIcon(QStringLiteral(":/branding/chaft-mark.png")));
  WorkspaceOpenRequestQueue workspaceOpenRequests;
  app.installEventFilter(&workspaceOpenRequests);

  const auto runtimeDir = defaultRuntimeDir();
  SingleInstanceGuard instanceGuard;
  QString lockDiagnostic;
  const auto acquireResult = instanceGuard.acquire(
      runtimeDir, !desktopSmokeRequested(), &lockDiagnostic);
  if (acquireResult == SingleInstanceGuard::AcquireResult::ActivatedExisting) {
    return 0;
  }
  if (acquireResult != SingleInstanceGuard::AcquireResult::AcquiredPrimary) {
    std::fprintf(stderr, "%s\n", qPrintable(lockDiagnostic));
    return 73;
  }

  installDesktopFileLogger(runtimeDir);
  loadBundledDesktopFonts();

  ChaftController chaftController(initialWorkspaceSnapshot());
  UpdateController updateController;
  QQmlApplicationEngine engine;
  engine.rootContext()->setContextProperty("initialWorkspaceSnapshot",
                                           chaftController.workspaceSnapshot());
  engine.rootContext()->setContextProperty("chaftController", &chaftController);
  engine.rootContext()->setContextProperty("updateController",
                                           &updateController);
  engine.rootContext()->setContextProperty("workspaceOpenRequests",
                                           &workspaceOpenRequests);

  const auto activateDesktopWindow = [&engine]() {
    for (auto *rootObject : engine.rootObjects()) {
      if (auto *window = qobject_cast<QWindow *>(rootObject)) {
        if (window->windowState() & Qt::WindowMinimized) {
          window->showNormal();
        }
        window->raise();
        window->requestActivate();
        break;
      }
    }
  };
  instanceGuard.setActivateCallback(activateDesktopWindow);
  QObject::connect(&workspaceOpenRequests, &WorkspaceOpenRequestQueue::pendingChanged,
                   &engine, [&workspaceOpenRequests, activateDesktopWindow]() {
                     if (workspaceOpenRequests.hasPending()) {
                       activateDesktopWindow();
                     }
                   });

  QObject::connect(
      &engine, &QQmlApplicationEngine::objectCreationFailed, &app,
      []() { QCoreApplication::exit(-1); }, Qt::QueuedConnection);
  QObject::connect(&app, &QCoreApplication::aboutToQuit, &chaftController,
                   [&chaftController]() { chaftController.shutdown(); });

  addDesktopQmlImportPaths(&engine);
  loadDesktopQml(&engine);
  for (auto *rootObject : engine.rootObjects()) {
    if (auto *window = qobject_cast<QQuickWindow *>(rootObject)) {
      const bool hasSavedPos =
          window->property("hasSavedWindowPosition").toBool();
      const auto screens = QGuiApplication::screens();
      QScreen *targetScreen = nullptr;
      if (hasSavedPos && !screens.isEmpty()) {
        const QRect windowRect(window->x(), window->y(),
                               qMax(1, window->width()),
                               qMax(1, window->height()));
        int bestOverlapArea = -1;
        for (auto *candidate : screens) {
          if (candidate == nullptr) {
            continue;
          }
          const QRect overlap =
              candidate->availableGeometry().intersected(windowRect);
          const int area =
              overlap.isValid() ? overlap.width() * overlap.height() : 0;
          if (area > bestOverlapArea) {
            bestOverlapArea = area;
            targetScreen = candidate;
          }
        }
        if (bestOverlapArea <= 0) {
          targetScreen = QGuiApplication::screenAt(windowRect.center());
        }
      }
      if (targetScreen == nullptr) {
        targetScreen = window->screen() ? window->screen()
                                        : QGuiApplication::primaryScreen();
      }
      if (targetScreen != nullptr) {
        const auto avail = targetScreen->availableGeometry();
        if (avail.width() > 0 && avail.height() > 0) {
          const int clampedW = qMin(window->width(), avail.width());
          const int clampedH = qMin(window->height(), avail.height());
          window->setMinimumWidth(qMin(window->minimumWidth(), avail.width()));
          window->setMinimumHeight(qMin(window->minimumHeight(), avail.height()));
          if (clampedW != window->width() || clampedH != window->height()) {
            window->resize(clampedW, clampedH);
          }
          if (hasSavedPos) {
            const int maxX =
                avail.x() + qMax(0, avail.width() - window->width());
            const int maxY =
                avail.y() + qMax(0, avail.height() - window->height());
            window->setX(qBound(avail.x(), window->x(), maxX));
            window->setY(qBound(avail.y(), window->y(), maxY));
          } else {
            window->setX(avail.x() +
                         qMax(0, avail.width() - window->width()) / 2);
            window->setY(avail.y() +
                         qMax(0, avail.height() - window->height()) / 2);
          }
        }
      }
      break;
    }
  }
  configureDesktopSmoke(&app, &chaftController, &engine);
  chaftController.refreshStorageFormatStatus();

  return app.exec();
}
