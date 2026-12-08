#include "access/AccessPayloadHelpers.h"
#include "controller/ChaftController.h"
#include "ffi/FfiJsonHelpers.h"
#include "platform/PlatformIntegration.h"
#include "smoke/DesktopSmokeHarness.h"
#include "updates/UpdateController.h"
#include "validation/PeerEndpointValidation.h"

#if defined(Q_OS_MACOS)
#include "platform/MacRuntimeMonitor.h"
#endif

#include <QApplication>
#include <QAction>
#include <QClipboard>
#include <QCoreApplication>
#include <QDesktopServices>
#include <QEvent>
#include <QFileInfo>
#include <QFont>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QIcon>
#include <QKeySequence>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QPushButton>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWindow>
#include <QRect>
#include <QScreen>
#include <QStandardPaths>
#include <QStringList>
#include <QTimer>
#include <QWindow>

#include <cstdio>
#include <functional>
#include <memory>
#include <utility>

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

void fitDesktopWindowToDisplay(QWindow *window, bool keepPosition) {
  if (window->windowState() &
      (Qt::WindowMinimized | Qt::WindowMaximized | Qt::WindowFullScreen)) {
    return;
  }
  QScreen *target = nullptr;
  if (keepPosition) {
    int bestOverlap = 0;
    for (auto *screen : QGuiApplication::screens()) {
      const auto overlap =
          screen->availableGeometry().intersected(window->geometry());
      const int area = overlap.width() * overlap.height();
      if (area > bestOverlap) {
        target = screen;
        bestOverlap = area;
      }
    }
  }
  if (target == nullptr) {
    target = window->screen() != nullptr ? window->screen()
                                         : QGuiApplication::primaryScreen();
  }
  if (target == nullptr || target->availableGeometry().isEmpty()) {
    return;
  }

  const auto contentArea = target->availableGeometry().marginsRemoved(window->frameMargins());
  if (contentArea.isEmpty()) {
    return;
  }
  const auto available = contentArea;
  const auto width = qMin(window->width(), available.width());
  const auto height = qMin(window->height(), available.height());
  window->setMinimumWidth(qMin(window->minimumWidth(), available.width()));
  window->setMinimumHeight(qMin(window->minimumHeight(), available.height()));
  const QRect fitted(
      keepPosition ? qBound(available.x(), window->x(), available.right() - width + 1)
                   : available.x() + (available.width() - width) / 2,
      keepPosition ? qBound(available.y(), window->y(), available.bottom() - height + 1)
                   : available.y() + (available.height() - height) / 2,
      width, height);
  if (window->geometry() != fitted) {
    window->setGeometry(fitted);
  }
}

bool retryProfileStartup(chaft::desktop::SingleInstanceGuard::AcquireResult result,
                         const QString &runtimeDir, const QString &diagnostic) {
  using Result = chaft::desktop::SingleInstanceGuard::AcquireResult;
  const bool profileBusy = result == Result::LockedByUnresponsivePeer;
  QMessageBox alert(QMessageBox::Critical,
                    QStringLiteral("Chaft couldn’t open"),
                    profileBusy
                        ? QStringLiteral("This Chaft profile is already in use.")
                        : QStringLiteral("Chaft couldn’t write to its data folder."));
  alert.setTextFormat(Qt::PlainText);
  alert.setInformativeText(
      profileBusy
          ? QStringLiteral("Quit the other Chaft window and try again.")
          : QStringLiteral("Check that you can write to the data folder and that your Mac has free storage."));
  alert.setDetailedText(diagnostic);
  auto *retry = alert.addButton(QMessageBox::Retry);
  alert.addButton(QMessageBox::Close);
  auto *copy = alert.addButton(QStringLiteral("Copy support details"),
                               QMessageBox::ActionRole);
  const QFileInfo profile(runtimeDir);
  const auto folder = profile.isDir() ? profile.absoluteFilePath()
                                      : profile.absolutePath();
  auto *reveal = QFileInfo(folder).isDir()
      ? alert.addButton(QStringLiteral("Show data folder"), QMessageBox::ActionRole)
      : nullptr;
  alert.setDefaultButton(retry);

  while (true) {
    alert.exec();
    if (alert.clickedButton() == copy) {
      QApplication::clipboard()->setText(diagnostic);
      copy->setText(QStringLiteral("Details copied"));
      continue;
    }
    if (reveal && alert.clickedButton() == reveal) {
      if (!QDesktopServices::openUrl(QUrl::fromLocalFile(folder))) {
        alert.setInformativeText(QStringLiteral("Open this folder to check your access: %1")
                                     .arg(folder));
      }
      continue;
    }
    return alert.clickedButton() == retry;
  }
}

#ifdef Q_OS_MACOS
class MacActivationFilter final : public QObject {
public:
  explicit MacActivationFilter(std::function<void()> reopen)
      : m_reopen(std::move(reopen)) {}

protected:
  bool eventFilter(QObject *watched, QEvent *event) override {
    if (watched == qApp && event->type() == QEvent::ApplicationActivate) {
      QTimer::singleShot(0, this, m_reopen);
    }
    return false;
  }

private:
  std::function<void()> m_reopen;
};

std::unique_ptr<QMenuBar>
createMacMenuBar(QQmlApplicationEngine &engine,
                 const std::function<void()> &activateDesktopWindow) {
  auto menuBar = std::make_unique<QMenuBar>();
  menuBar->setNativeMenuBar(true);

  const auto addAction = [&engine, activateDesktopWindow](
      QMenu *menu, const QString &label, const QString &command,
      const QKeySequence &shortcut = {}, QAction::MenuRole role = QAction::NoRole,
      bool showsWindow = false) {
    auto *action = new QAction(label, menu);
    action->setMenuRole(role);
    action->setShortcut(shortcut);
    QObject::connect(action, &QAction::triggered, &engine,
                     [&engine, command, showsWindow, activateDesktopWindow]() {
      if (showsWindow) {
        activateDesktopWindow();
      }
      if (auto *window = engine.rootObjects().value(0)) {
        QMetaObject::invokeMethod(window, "runDesktopMenuAction",
                                  Q_ARG(QVariant, QVariant(command)));
      }
    });
    menu->addAction(action);
  };

  auto *fileMenu = menuBar->addMenu(QStringLiteral("File"));
  addAction(fileMenu, QStringLiteral("About Chaft"), QStringLiteral("about"), {},
            QAction::AboutRole, true);
  addAction(fileMenu, QStringLiteral("Settings…"), QStringLiteral("settings"),
            QKeySequence(QKeySequence::Preferences), QAction::PreferencesRole, true);
  addAction(fileMenu, QStringLiteral("Check for Updates…"), QStringLiteral("updates"), {},
            QAction::ApplicationSpecificRole, true);
  addAction(fileMenu, QStringLiteral("New Message…"), QStringLiteral("new-message"),
            QKeySequence(QKeySequence::New), QAction::NoRole, true);
  addAction(fileMenu, QStringLiteral("New Workspace…"), QStringLiteral("new-workspace"),
            {}, QAction::NoRole, true);
  addAction(fileMenu, QStringLiteral("Join Workspace…"), QStringLiteral("join-workspace"),
            {}, QAction::NoRole, true);
  addAction(fileMenu, QStringLiteral("Close Window"), QStringLiteral("close"),
            QKeySequence(QKeySequence::Close));

  auto *editMenu = menuBar->addMenu(QStringLiteral("Edit"));
  addAction(editMenu, QStringLiteral("Undo"), QStringLiteral("undo"), QKeySequence(QKeySequence::Undo));
  addAction(editMenu, QStringLiteral("Redo"), QStringLiteral("redo"), QKeySequence(QKeySequence::Redo));
  editMenu->addSeparator();
  addAction(editMenu, QStringLiteral("Cut"), QStringLiteral("cut"), QKeySequence(QKeySequence::Cut));
  addAction(editMenu, QStringLiteral("Copy"), QStringLiteral("copy"), QKeySequence(QKeySequence::Copy));
  addAction(editMenu, QStringLiteral("Paste"), QStringLiteral("paste"), QKeySequence(QKeySequence::Paste));
  addAction(editMenu, QStringLiteral("Select All"), QStringLiteral("selectAll"),
            QKeySequence(QKeySequence::SelectAll));

  auto *windowMenu = menuBar->addMenu(QStringLiteral("Window"));
  addAction(windowMenu, QStringLiteral("Minimize"), QStringLiteral("minimize"),
            QKeySequence(Qt::CTRL | Qt::Key_M));
  addAction(windowMenu, QStringLiteral("Zoom"), QStringLiteral("zoom"));
  windowMenu->addSeparator();
  addAction(windowMenu, QStringLiteral("Main Window"), QStringLiteral("reopen"),
            QKeySequence(Qt::CTRL | Qt::Key_0), QAction::NoRole, true);

  auto *helpMenu = menuBar->addMenu(QStringLiteral("Help"));
  addAction(helpMenu, QStringLiteral("Keyboard Shortcuts"), QStringLiteral("shortcuts"),
            {}, QAction::NoRole, true);
  return menuBar;
}
#endif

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
      QStringLiteral(CHAFT_DISTRIBUTION_VERSION));
#ifdef Q_OS_LINUX
  QGuiApplication::setDesktopFileName(
      QStringLiteral("io.github.jurshsmith.chaft"));
#endif

  qputenv("QT_QUICK_CONTROLS_STYLE", "ChaftStyle");
  if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_FALLBACK_STYLE")) {
    qputenv("QT_QUICK_CONTROLS_FALLBACK_STYLE", "Basic");
  }

  QApplication app(argc, argv);
#ifdef Q_OS_MACOS
  app.setQuitOnLastWindowClosed(false);
#else
  app.setWindowIcon(QIcon(QStringLiteral(":/branding/chaft-mark.png")));
#endif
  WorkspaceOpenRequestQueue workspaceOpenRequests;
  app.installEventFilter(&workspaceOpenRequests);

  const auto runtimeDir = defaultRuntimeDir();
  SingleInstanceGuard instanceGuard;
  const bool smoke = desktopSmokeRequested();
  QString lockDiagnostic;
  while (true) {
    lockDiagnostic.clear();
    const auto acquireResult = instanceGuard.acquire(
        runtimeDir, !smoke, &lockDiagnostic);
    if (acquireResult == SingleInstanceGuard::AcquireResult::ActivatedExisting) {
      return 0;
    }
    if (acquireResult == SingleInstanceGuard::AcquireResult::AcquiredPrimary) {
      break;
    }
    std::fprintf(stderr, "%s\n", qPrintable(lockDiagnostic));
    if (smoke || !retryProfileStartup(acquireResult, runtimeDir, lockDiagnostic)) {
      return 73;
    }
  }

  installDesktopFileLogger(runtimeDir);
  loadBundledDesktopFonts();

  ChaftController chaftController(initialWorkspaceSnapshot());
  UpdateController updateController;
  updateController.setRuntimeDir(runtimeDir);
  chaftController.setUpdateSyncBlocked(updateController.syncBlocked());
  updateController.setFeedVerifier([&chaftController](const QString &requestJson) {
    return chaftController.verifyUpdateFeedV2Json(requestJson);
  });
  QObject::connect(&updateController, &UpdateController::stateChanged,
                   &chaftController, [&chaftController, &updateController]() {
                     chaftController.setUpdateSyncBlocked(
                         updateController.syncBlocked());
                   });
  if (!smoke && !qEnvironmentVariableIsSet("CHAFT_DISABLE_AUTO_UPDATE_CHECK")) {
    updateController.startPeriodicChecks();
  }
#ifdef Q_OS_MACOS
  MacRuntimeMonitor runtimeMonitor;
#endif
  QQmlApplicationEngine engine;
  engine.rootContext()->setContextProperty("initialWorkspaceSnapshot",
                                           chaftController.workspaceSnapshot());
  engine.rootContext()->setContextProperty("chaftController", &chaftController);
  engine.rootContext()->setContextProperty("updateController",
                                           &updateController);
  engine.rootContext()->setContextProperty("workspaceOpenRequests",
                                           &workspaceOpenRequests);
#ifdef Q_OS_MACOS
  engine.rootContext()->setContextProperty("desktopRuntimeMonitor", &runtimeMonitor);
#endif

  bool reopenOnActivation = false;
  const auto activateDesktopWindow = [&engine, &reopenOnActivation]() {
    for (auto *rootObject : engine.rootObjects()) {
      if (auto *window = qobject_cast<QWindow *>(rootObject)) {
        if (window->windowState() & Qt::WindowMinimized) {
          window->showNormal();
        } else if (!window->isVisible()) {
          fitDesktopWindowToDisplay(window, true);
          window->show();
        }
        reopenOnActivation = false;
        window->raise();
        window->requestActivate();
        break;
      }
    }
  };
  instanceGuard.setActivateCallback(activateDesktopWindow);
#ifdef Q_OS_MACOS
  const auto reopenClosedWindow = [&reopenOnActivation, activateDesktopWindow]() {
    if (reopenOnActivation) {
      activateDesktopWindow();
    }
  };
  MacActivationFilter macActivationFilter(reopenClosedWindow);
  app.installEventFilter(&macActivationFilter);
  QObject::connect(&app, &QGuiApplication::lastWindowClosed, &engine,
                   [&reopenOnActivation] { reopenOnActivation = true; });
  QObject::connect(&app, &QGuiApplication::applicationStateChanged, &engine,
                   [reopenClosedWindow](Qt::ApplicationState state) {
                     if (state == Qt::ApplicationActive) {
                       reopenClosedWindow();
                     }
                   });
#endif
  QObject::connect(&workspaceOpenRequests, &WorkspaceOpenRequestQueue::pendingChanged,
                   &engine, [&workspaceOpenRequests, activateDesktopWindow]() {
                     if (workspaceOpenRequests.hasPending()) {
                       activateDesktopWindow();
                     }
                   });

  QObject::connect(
      &engine, &QQmlApplicationEngine::objectCreationFailed, &app,
      []() { QCoreApplication::exit(-1); }, Qt::QueuedConnection);
  // Keep the runtime usable if scheduling an update fails. The helper waits
  // for this process to exit, including the storage checkpoint on quit.
  QObject::connect(&app, &QCoreApplication::aboutToQuit, &chaftController,
                   [&chaftController]() { chaftController.shutdown(); });

  addDesktopQmlImportPaths(&engine);
#ifdef Q_OS_MACOS
  const auto menuBar = createMacMenuBar(engine, activateDesktopWindow);
#endif
  loadDesktopQml(&engine);
  for (auto *rootObject : engine.rootObjects()) {
    if (auto *window = qobject_cast<QQuickWindow *>(rootObject)) {
      fitDesktopWindowToDisplay(window, window->property("hasSavedWindowPosition").toBool());
      const auto fitOnDisplayChange = [window]() {
        QTimer::singleShot(0, window, [window] { fitDesktopWindowToDisplay(window, true); });
      };
      const auto watchAvailableGeometry = [window, fitOnDisplayChange](QScreen *screen) {
        QObject::connect(screen, &QScreen::availableGeometryChanged, window,
                         fitOnDisplayChange);
      };
      for (auto *screen : QGuiApplication::screens()) {
        watchAvailableGeometry(screen);
      }
      QObject::connect(&app, &QGuiApplication::screenAdded, window,
                       [watchAvailableGeometry, fitOnDisplayChange](QScreen *screen) {
                         watchAvailableGeometry(screen);
                         fitOnDisplayChange();
                       });
      QObject::connect(&app, &QGuiApplication::screenRemoved, window,
                       fitOnDisplayChange);
      break;
    }
  }
  configureDesktopSmoke(&app, &chaftController, &engine);
  chaftController.refreshStorageFormatStatus();

  return app.exec();
}
