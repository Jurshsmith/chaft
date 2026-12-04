#include "access/AccessPayloadHelpers.h"
#include "controller/ChaftController.h"
#include "ffi/FfiJsonHelpers.h"
#include "platform/PlatformIntegration.h"
#include "smoke/DesktopSmokeHarness.h"
#include "updates/UpdateController.h"
#include "validation/PeerEndpointValidation.h"

#include <QApplication>
#include <QAction>
#include <QClipboard>
#include <QCoreApplication>
#include <QDesktopServices>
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
#include <QWindow>

#include <cstdio>
#include <memory>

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
std::unique_ptr<QMenuBar> createMacMenuBar(QQmlApplicationEngine &engine) {
  auto menuBar = std::make_unique<QMenuBar>();
  menuBar->setNativeMenuBar(true);

  const auto addAction = [&engine](QMenu *menu, const QString &label,
                                   const QString &command, const QKeySequence &shortcut = {},
                                   QAction::MenuRole role = QAction::NoRole) {
    auto *action = new QAction(label, menu);
    action->setMenuRole(role);
    action->setShortcut(shortcut);
    QObject::connect(action, &QAction::triggered, &engine, [&engine, command]() {
      if (auto *window = engine.rootObjects().value(0)) {
        QMetaObject::invokeMethod(window, "runDesktopMenuAction",
                                  Q_ARG(QVariant, QVariant(command)));
      }
    });
    menu->addAction(action);
  };

  auto *fileMenu = menuBar->addMenu(QStringLiteral("File"));
  addAction(fileMenu, QStringLiteral("About Chaft"), QStringLiteral("about"), {},
            QAction::AboutRole);
  addAction(fileMenu, QStringLiteral("Settings…"), QStringLiteral("settings"),
            QKeySequence(QKeySequence::Preferences), QAction::PreferencesRole);
  addAction(fileMenu, QStringLiteral("Check for Updates…"), QStringLiteral("updates"), {},
            QAction::ApplicationSpecificRole);
  addAction(fileMenu, QStringLiteral("New Workspace…"), QStringLiteral("new-workspace"),
            QKeySequence(QKeySequence::New));
  addAction(fileMenu, QStringLiteral("Join Workspace…"), QStringLiteral("join-workspace"));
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

  auto *helpMenu = menuBar->addMenu(QStringLiteral("Help"));
  addAction(helpMenu, QStringLiteral("Keyboard Shortcuts"), QStringLiteral("shortcuts"));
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
#ifdef Q_OS_MACOS
  const auto menuBar = createMacMenuBar(engine);
#endif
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
