#include "smoke/DesktopSmokeHarness.h"

#include "controller/ChaftController.h"
#include "ffi/FfiJsonHelpers.h"
#include "validation/PeerEndpointValidation.h"

#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaObject>
#include <QPointer>
#include <QQuickItem>
#include <QQuickItemGrabResult>
#include <QQuickWindow>
#include <QSaveFile>
#include <QSharedPointer>
#include <QTimer>
#include <QVariantMap>
#include <QWindow>

#include <cstdio>
#include <functional>
#include <memory>

namespace chaft::desktop {

namespace {

void setLaunchEnvironmentValue(const char *name, const QString &value) {
  const auto normalized = value.trimmed();
  if (!normalized.isEmpty()) {
    qputenv(name, normalized.toUtf8());
  }
}

} // namespace

bool launchOptionValue(const QString &argument, const QString &option,
                       int *index, int argc, char *argv[],
                       QString *value) {
  const auto prefix = option + QStringLiteral("=");
  if (argument.startsWith(prefix)) {
    *value = argument.mid(prefix.size());
    return true;
  }
  if (argument == option && *index + 1 < argc) {
    ++(*index);
    *value = QString::fromLocal8Bit(argv[*index]);
    return true;
  }
  return false;
}

void applyDesktopLaunchEnvironment(int argc, char *argv[]) {
  for (int index = 1; index < argc; ++index) {
    const auto argument = QString::fromLocal8Bit(argv[index]);
    QString value;
#if !defined(CHAFT_RELEASE_HARDENED)
    if (argument == QStringLiteral("--local-development-networking")) {
      qputenv("CHAFT_DESKTOP_ALLOW_LOOPBACK_FALLBACK", "1");
      qputenv("CHAFT_IROH_ALLOW_PUBLIC_RELAYS", "0");
      qputenv("CHAFT_IROH_ALLOW_PUBLIC_DISCOVERY", "0");
      continue;
    }
    if (launchOptionValue(argument, QStringLiteral("--ffi-library"), &index,
                          argc, argv, &value)) {
      setLaunchEnvironmentValue("CHAFT_FFI_LIBRARY", value);
      continue;
    }
    if (launchOptionValue(argument, QStringLiteral("--qml-import-root"), &index,
                          argc, argv, &value)) {
      setLaunchEnvironmentValue("CHAFT_DESKTOP_QML_IMPORT_ROOT", value);
      continue;
    }
#endif
    if (launchOptionValue(argument, QStringLiteral("--runtime-dir"), &index,
                          argc, argv, &value)) {
      setLaunchEnvironmentValue("CHAFT_RUNTIME_DIR", value);
    } else if (launchOptionValue(argument, QStringLiteral("--instance-label"),
                                 &index, argc, argv, &value)) {
      setLaunchEnvironmentValue("CHAFT_DESKTOP_INSTANCE_LABEL", value);
    } else if (launchOptionValue(argument, QStringLiteral("--workspace-id"),
                                 &index, argc, argv, &value)) {
      setLaunchEnvironmentValue("CHAFT_WORKSPACE_ID", value);
    } else if (launchOptionValue(argument, QStringLiteral("--identity-file"),
                                 &index, argc, argv, &value)) {
      setLaunchEnvironmentValue("CHAFT_IDENTITY_FILE", value);
    } else if (launchOptionValue(argument, QStringLiteral("--peer-endpoint"),
                                 &index, argc, argv, &value)) {
      setLaunchEnvironmentValue("CHAFT_PEER_ENDPOINT", value);
    }
  }
}

#if defined(CHAFT_ENABLE_DESKTOP_SMOKE)
namespace {

bool desktopSmokeFlagEnabled() {
  const auto value = qEnvironmentVariable("CHAFT_DESKTOP_SMOKE")
                         .trimmed()
                         .toLower();
  return value == QStringLiteral("1") || value == QStringLiteral("true") ||
         value == QStringLiteral("yes") || value == QStringLiteral("on");
}

bool desktopSmokeExpectNoWorkspace() {
  const auto value = qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_EXPECT_NO_WORKSPACE")
                         .trimmed()
                         .toLower();
  return value == QStringLiteral("1") || value == QStringLiteral("true") ||
         value == QStringLiteral("yes") || value == QStringLiteral("on");
}

bool desktopSmokeExpectReachable() {
  return parseEnabledFlag(
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_EXPECT_REACHABLE"));
}

bool desktopSmokeReadyRequiresSync() {
  const auto value =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_READY_REQUIRES_SYNC")
          .trimmed();
  return value.isEmpty() || parseEnabledFlag(value);
}

QString desktopSmokeExpectedReachabilityRoute() {
  const auto route =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_EXPECT_ROUTE").trimmed().toLower();
  if (route == QStringLiteral("iroh") ||
      route == QStringLiteral("iroh-direct") ||
      route == QStringLiteral("iroh-relay") ||
      route == QStringLiteral("iroh-discovery") ||
      route == QStringLiteral("direct")) {
    return route;
  }
  return {};
}

bool desktopSmokeReachabilityMatches(ChaftController *controller,
                                     const QString &expectedRoute) {
  if (controller == nullptr || !controller->peerHosting()) {
    return false;
  }
  if (expectedRoute.isEmpty()) {
    return true;
  }
  const auto endpoint = controller->hostedPeerEndpoint().trimmed().toLower();
  const auto isIroh = endpoint.startsWith(QStringLiteral("iroh://"));
  if (expectedRoute == QStringLiteral("direct")) {
    return !isIroh;
  }
  if (!isIroh) {
    return false;
  }
  if (expectedRoute == QStringLiteral("iroh-direct")) {
    return endpoint.contains(QStringLiteral("?addr=")) &&
           !endpoint.contains(QStringLiteral("relay="));
  }
  if (expectedRoute == QStringLiteral("iroh-relay")) {
    return endpoint.contains(QStringLiteral("relay="));
  }
  if (expectedRoute == QStringLiteral("iroh-discovery")) {
    return !endpoint.contains(QLatin1Char('?'));
  }
  return true;
}

bool desktopSmokeQuickItemCaptureEnabled() {
  const auto value = qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_QUICK_ITEM_CAPTURE")
                         .trimmed()
                         .toLower();
  return value == QStringLiteral("1") || value == QStringLiteral("true") ||
         value == QStringLiteral("yes") || value == QStringLiteral("on");
}

int desktopSmokeTimeoutMs() {
  const auto value =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_TIMEOUT_MS").trimmed();
  bool ok = false;
  const auto parsed = value.toInt(&ok);
  if (!ok) {
    return 15000;
  }
  return qBound(1000, parsed, 60000);
}

int desktopSmokeScreenshotDelayMs() {
  const auto value =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_SCREENSHOT_DELAY_MS").trimmed();
  bool ok = false;
  const auto parsed = value.toInt(&ok);
  if (!ok) {
    return 250;
  }
  return qBound(0, parsed, 10000);
}

int desktopSmokeScreenshotCaptureTimeoutMs() {
  const auto value =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_CAPTURE_TIMEOUT_MS").trimmed();
  bool ok = false;
  const auto parsed = value.toInt(&ok);
  if (!ok) {
    return 10000;
  }
  return qBound(1000, parsed, 60000);
}

int desktopSmokePositiveIntEnv(const char *name) {
  const auto value = qEnvironmentVariable(name).trimmed();
  if (value.isEmpty()) {
    return 0;
  }
  bool ok = false;
  const int parsed = value.toInt(&ok);
  return (ok && parsed > 0) ? parsed : 0;
}

void applyDesktopSmokeWindowOverride(QQmlApplicationEngine *engine) {
  if (engine == nullptr) {
    return;
  }
  const int targetW = desktopSmokePositiveIntEnv("CHAFT_DESKTOP_SMOKE_WINDOW_WIDTH");
  const int targetH = desktopSmokePositiveIntEnv("CHAFT_DESKTOP_SMOKE_WINDOW_HEIGHT");
  if (targetW <= 0 && targetH <= 0) {
    return;
  }
  for (auto *root : engine->rootObjects()) {
    if (auto *window = qobject_cast<QQuickWindow *>(root)) {
      const int nextW =
          targetW > 0 ? qMax(window->minimumWidth(), targetW) : window->width();
      const int nextH = targetH > 0 ? qMax(window->minimumHeight(), targetH)
                                    : window->height();
      window->resize(nextW, nextH);
      break;
    }
  }
}

void collectDesktopSmokeOverflowErrors(QQuickItem *item, const QQuickWindow *win,
                                       QStringList *errors) {
  if (item == nullptr || !item->isVisible() || item->opacity() <= 0.01) {
    return;
  }
  if (win != nullptr && item->width() > 0 && item->height() > 0) {
    const QPointF topLeft = item->mapToScene(QPointF(0, 0));
    const QString objName = item->objectName();
    if (objName == QStringLiteral("syncStatusPill") ||
        objName == QStringLiteral("composerBlockedAction") ||
        objName == QStringLiteral("settingsNavButton") ||
        objName == QStringLiteral("peopleAccessButton") ||
        objName == QStringLiteral("addWorkspaceButton")) {
      if (topLeft.x() + item->width() > win->width() + 1.0 ||
          topLeft.y() + item->height() > win->height() + 1.0 ||
          topLeft.x() < -1.0 || topLeft.y() < -1.0) {
        errors->append(
            QStringLiteral("chrome control '%1' overflows viewport (%2x%3 at "
                           "%4,%5 in %6x%7)")
                .arg(objName)
                .arg(item->width())
                .arg(item->height())
                .arg(topLeft.x())
                .arg(topLeft.y())
                .arg(win->width())
                .arg(win->height()));
      }
    }
  }
  for (auto *child : item->childItems()) {
    collectDesktopSmokeOverflowErrors(child, win, errors);
  }
}

bool validateDesktopSmokeLayout(QQmlApplicationEngine *engine,
                                bool requireRoomInspector,
                                QString *errorMessage) {
  if (engine == nullptr) {
    return true;
  }
  QQuickItem *rootItem = nullptr;
  for (auto *root : engine->rootObjects()) {
    if (auto *window = qobject_cast<QQuickWindow *>(root)) {
      rootItem = window->contentItem();
      break;
    }
  }
  if (rootItem == nullptr) {
    return true;
  }
  QStringList errors;
  collectDesktopSmokeOverflowErrors(rootItem, rootItem->window(), &errors);
  if (requireRoomInspector) {
    const auto *window = rootItem->window();
    const auto *inspector = window->findChild<QQuickItem *>(
        QStringLiteral("conversationInspectorPane"));
    const auto *title = window->findChild<QQuickItem *>(
        QStringLiteral("conversationHeaderTitle"));
    const auto *status = window->findChild<QQuickItem *>(
        QStringLiteral("syncStatusPill"));
    if (inspector == nullptr || !inspector->isVisible()
        || inspector->width() <= 0 || inspector->height() <= 0) {
      errors.append(QStringLiteral("room details panel must be open"));
    } else if (title == nullptr || !title->isVisible()
               || title->property("truncated").toBool()
               || status == nullptr || !status->isVisible()) {
      errors.append(QStringLiteral("opening details hid the room title or status"));
    } else {
      const auto inspectorBounds = inspector->mapRectToScene(
          QRectF(0, 0, inspector->width(), inspector->height()));
      const auto titleBounds = title->mapRectToScene(
          QRectF(0, 0, title->width(), title->height()));
      const auto statusBounds = status->mapRectToScene(
          QRectF(0, 0, status->width(), status->height()));
      if (inspectorBounds.intersects(titleBounds)
          || inspectorBounds.intersects(statusBounds)) {
        errors.append(QStringLiteral("details panel covers the room title or status"));
      }
    }
  }
  if (!errors.isEmpty()) {
    if (errorMessage != nullptr) {
      *errorMessage = errors.join(QStringLiteral("; "));
    }
    return false;
  }
  return true;
}

bool desktopSmokeSnapshotContainsText(const QVariantMap &snapshot,
                                      const QString &expectedText) {
  if (expectedText.isEmpty()) {
    return !snapshot.value(QStringLiteral("workspaceId")).toString().isEmpty();
  }

  const auto timeline = snapshot.value(QStringLiteral("timeline")).toList();
  for (const auto &itemValue : timeline) {
    const auto item = itemValue.toMap();
    if (item.value(QStringLiteral("body")).toString() == expectedText) {
      return true;
    }
  }
  return false;
}

bool desktopSmokeSnapshotSettled(ChaftController *controller,
                                 const QVariantMap &snapshot,
                                 const QString &expectedText,
                                 const QString &expectedChannelId,
                                 const QString &directMessageChannelId) {
  if (controller == nullptr || controller->workspaceOperationInFlight() ||
      controller->timelineLoadInFlight()) {
    return false;
  }
  if (controller->smokeUiState() == QStringLiteral("direct-message")) {
    return !directMessageChannelId.isEmpty() &&
           snapshot.value(QStringLiteral("timelineChannelId")).toString() ==
               directMessageChannelId;
  }
  if (!desktopSmokeSnapshotContainsText(snapshot, expectedText)) {
    return false;
  }
  return expectedChannelId.isEmpty() ||
         snapshot.value(QStringLiteral("timelineChannelId")).toString() ==
             expectedChannelId;
}

bool desktopSmokeReadyForEmptyRuntime(ChaftController *controller,
                                      const QVariantMap &snapshot) {
  if (controller == nullptr) {
    return false;
  }
  if (!snapshot.value(QStringLiteral("workspaceId")).toString().isEmpty()) {
    return false;
  }
  const auto status = controller->syncStatus().trimmed().toLower();
  return !status.isEmpty() && !status.startsWith(QStringLiteral("loading"));
}

bool ensureDesktopSmokeScreenshotDirectory(const QString &path,
                                           QString *errorMessage) {
  const QFileInfo fileInfo(path);
  const auto outputDir = fileInfo.absoluteDir();
  if (outputDir.exists() || QDir().mkpath(outputDir.absolutePath())) {
    return true;
  }
  if (errorMessage != nullptr) {
    *errorMessage =
        QStringLiteral("failed to create screenshot directory: %1")
            .arg(outputDir.absolutePath());
  }
  return false;
}

bool writeDesktopSmokeReadyFile(const QString &path,
                                const QVariantMap &snapshot,
                                ChaftController *controller,
                                QString *errorMessage) {
  if (!ensureDesktopSmokeScreenshotDirectory(path, errorMessage)) {
    return false;
  }

  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("failed to open desktop smoke ready file: %1")
              .arg(path);
    }
    return false;
  }
  QJsonObject ready;
  ready.insert(QStringLiteral("workspaceId"),
               snapshot.value(QStringLiteral("workspaceId")).toString());
  ready.insert(QStringLiteral("hostedPeerEndpoint"),
               controller == nullptr ? QString()
                                     : controller->hostedPeerEndpoint());
  auto payload = QJsonDocument(ready).toJson(QJsonDocument::Compact);
  payload.append('\n');
  if (file.write(payload) != payload.size() || !file.commit()) {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("failed to write desktop smoke ready file: %1")
              .arg(path);
    }
    return false;
  }
  return true;
}

QQuickItem *desktopSmokeRootQuickItem(QQmlApplicationEngine *engine) {
  if (engine == nullptr) {
    return nullptr;
  }
  const auto roots = engine->rootObjects();
  for (auto *root : roots) {
    if (auto *item = qobject_cast<QQuickItem *>(root)) {
      return item;
    }
    if (auto *window = qobject_cast<QQuickWindow *>(root)) {
      return window->contentItem();
    }
  }
  return nullptr;
}

bool saveDesktopSmokeScreenshot(const QString &path, QString *errorMessage) {
  if (path.isEmpty()) {
    return true;
  }

  QWindow *window = nullptr;
  const auto windows = QGuiApplication::topLevelWindows();
  for (auto *candidate : windows) {
    if (candidate != nullptr && candidate->isVisible()) {
      window = candidate;
      break;
    }
  }
  if (window == nullptr && !windows.isEmpty()) {
    window = windows.first();
  }
  if (window == nullptr) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("no desktop window to capture");
    }
    return false;
  }

  auto *screen = window->screen();
  if (screen == nullptr) {
    screen = QGuiApplication::primaryScreen();
  }
  if (screen == nullptr) {
    if (errorMessage != nullptr) {
      *errorMessage = QStringLiteral("no screen available for desktop capture");
    }
    return false;
  }

  if (!ensureDesktopSmokeScreenshotDirectory(path, errorMessage)) {
    return false;
  }

  QString captureError;
  const auto writeFailure = [&path, errorMessage]() {
    if (errorMessage != nullptr) {
      *errorMessage =
          QStringLiteral("failed to write desktop screenshot: %1").arg(path);
    }
    return false;
  };
  const auto captureWithScreen = [&]() {
    const auto pixmap = screen->grabWindow(window->winId());
    if (pixmap.isNull()) {
      captureError = QStringLiteral("desktop screenshot capture returned null");
      return false;
    }
    return pixmap.save(path, "PNG") ? true : writeFailure();
  };
  const auto captureWithQuickWindow = [&]() {
    auto *quickWindow = qobject_cast<QQuickWindow *>(window);
    if (quickWindow == nullptr) {
      captureError = QStringLiteral("desktop window is not a quick window");
      return false;
    }
    const auto image = quickWindow->grabWindow();
    if (image.isNull()) {
      captureError =
          QStringLiteral("desktop quick screenshot capture returned null");
      return false;
    }
    return image.save(path, "PNG") ? true : writeFailure();
  };

  const auto platformName = QGuiApplication::platformName();
  auto preferQuickWindow =
      platformName == QStringLiteral("offscreen") ||
      platformName == QStringLiteral("minimal");
  auto allowScreenCapture = true;
#ifdef Q_OS_DARWIN
  // macOS screen capture can trigger the system screen-recording permission
  // prompt, which pollutes smoke screenshots. QQuickWindow capture stays inside
  // the app window and avoids that OS-level overlay.
  preferQuickWindow = true;
  allowScreenCapture = false;
#endif
  if (preferQuickWindow && captureWithQuickWindow()) {
    return true;
  }
  if (allowScreenCapture && captureWithScreen()) {
    return true;
  }
  if (!preferQuickWindow && captureWithQuickWindow()) {
    return true;
  }

  if (errorMessage != nullptr) {
    *errorMessage = captureError.isEmpty()
                        ? QStringLiteral("desktop screenshot capture failed")
                        : captureError;
  }
  return false;
}

void saveDesktopSmokeScreenshotAsync(
    QQmlApplicationEngine *engine, const QString &path, QObject *context,
    int timeoutMs, std::function<void(bool, const QString &)> completed) {
  QString errorMessage;
  if (!ensureDesktopSmokeScreenshotDirectory(path, &errorMessage)) {
    completed(false, errorMessage);
    return;
  }
  auto *rootItem = desktopSmokeRootQuickItem(engine);
  if (rootItem == nullptr) {
    completed(false, QStringLiteral("no QML root item to capture"));
    return;
  }
  auto grab = rootItem->grabToImage();
  if (grab.isNull()) {
    completed(false,
              QStringLiteral("desktop quick item capture did not start"));
    return;
  }
  auto finished = std::make_shared<bool>(false);
  QTimer::singleShot(timeoutMs, context, [finished, completed]() {
    if (*finished) {
      return;
    }
    *finished = true;
    completed(false,
              QStringLiteral("desktop quick item capture timed out"));
  });
  QObject::connect(grab.data(), &QQuickItemGrabResult::ready, context,
                   [grab, path, finished, completed]() {
                     if (*finished) {
                       return;
                     }
                     *finished = true;
                     const auto image = grab->image();
                     if (image.isNull()) {
                       completed(false,
                                 QStringLiteral(
                                     "desktop quick item capture returned null"));
                       return;
                     }
                     if (!image.save(path, "PNG")) {
                       completed(false,
                                 QStringLiteral(
                                     "failed to write desktop screenshot: %1")
                                     .arg(path));
                       return;
                     }
                     completed(true, QString());
                   });
}

} // namespace

void configureDesktopSmoke(QCoreApplication *app,
                           ChaftController *controller,
                           QQmlApplicationEngine *engine) {
  if (!desktopSmokeFlagEnabled()) {
    return;
  }

  applyDesktopSmokeWindowOverride(engine);

  const auto expectedText =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_EXPECT_TEXT").trimmed();
  const auto expectedChannelId =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_EXPECT_CHANNEL_ID").trimmed();
  const auto readyFilePath =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_READY_FILE").trimmed();
  const auto readyText =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_READY_TEXT").trimmed();
  const auto readyRequiresSync = desktopSmokeReadyRequiresSync();
  const auto expectNoWorkspace = desktopSmokeExpectNoWorkspace();
  const auto expectReachable = desktopSmokeExpectReachable();
  const auto expectedReachabilityRoute =
      desktopSmokeExpectedReachabilityRoute();
  const auto screenshotPath =
      qEnvironmentVariable("CHAFT_DESKTOP_SMOKE_SCREENSHOT").trimmed();
  const auto screenshotDelayMs = desktopSmokeScreenshotDelayMs();
  const auto timeoutMs = desktopSmokeTimeoutMs();
  const auto completed = std::make_shared<bool>(false);
  auto *timeoutTimer = new QTimer(app);
  timeoutTimer->setSingleShot(true);
  timeoutTimer->setInterval(timeoutMs);
  const auto readyFileWritten = std::make_shared<bool>(readyFilePath.isEmpty());
  const auto observedSyncStart =
      std::make_shared<bool>(controller->syncInFlight());
  const auto observedSyncCompletion =
      std::make_shared<bool>(!readyRequiresSync);
  const auto directMessageChannelId = std::make_shared<QString>();

  const auto checkSnapshot = [app, controller, engine, expectedText,
                              expectedChannelId, readyFilePath, readyText,
                              readyFileWritten, observedSyncCompletion,
                              screenshotPath, expectNoWorkspace, completed,
                              screenshotDelayMs, expectReachable,
                              expectedReachabilityRoute, timeoutTimer,
                              directMessageChannelId]() {
    if (*completed) {
      return;
    }
    const auto snapshot = controller->workspaceSnapshot();
    if (!*readyFileWritten) {
      if (!*observedSyncCompletion ||
          !desktopSmokeSnapshotSettled(controller, snapshot, readyText,
                                       expectedChannelId,
                                       *directMessageChannelId) ||
          (expectReachable && !desktopSmokeReachabilityMatches(
                                  controller, expectedReachabilityRoute))) {
        return;
      }
      QString readyError;
      if (!writeDesktopSmokeReadyFile(readyFilePath, snapshot, controller,
                                      &readyError)) {
        *completed = true;
        const auto error = readyError.toUtf8();
        std::fprintf(stderr, "desktop smoke readiness failed: %s\n",
                     error.constData());
        finishDesktopSmoke(126);
        return;
      }
      *readyFileWritten = true;
      timeoutTimer->start();
      const auto readyPath = readyFilePath.toUtf8();
      std::fprintf(stderr, "desktop smoke ready: %s\n", readyPath.constData());
    }
    if (expectNoWorkspace) {
      if (!desktopSmokeReadyForEmptyRuntime(controller, snapshot)) {
        return;
      }
    } else if (!desktopSmokeSnapshotSettled(
                   controller, snapshot, expectedText, expectedChannelId,
                   *directMessageChannelId)) {
      return;
    }
    if (expectReachable && !desktopSmokeReachabilityMatches(
                               controller, expectedReachabilityRoute)) {
      return;
    }

    *completed = true;
    const auto workspaceId =
        snapshot.value(QStringLiteral("workspaceId")).toString().toUtf8();
    if (screenshotPath.isEmpty()) {
      std::fprintf(stderr, "desktop smoke passed: workspace=%s\n",
                   workspaceId.constData());
      finishDesktopSmoke(0);
      return;
    }

    const auto requireRoomInspector =
        controller->smokeUiState() == QStringLiteral("private-channel-inspector");
    QTimer::singleShot(screenshotDelayMs, app,
                       [engine, screenshotPath, workspaceId, requireRoomInspector]() {
      const auto finishScreenshot = [engine, screenshotPath, workspaceId,
                                     requireRoomInspector](
                                        bool ok, const QString &errorMessage) {
        if (!ok) {
          const auto error = errorMessage.toUtf8();
          std::fprintf(stderr, "desktop smoke screenshot failed: %s\n",
                       error.constData());
          finishDesktopSmoke(125);
          return;
        }

        const auto screenshot = screenshotPath.toUtf8();
        QString layoutError;
        if (!validateDesktopSmokeLayout(engine, requireRoomInspector, &layoutError)) {
          const auto errBytes = layoutError.toUtf8();
          std::fprintf(stderr, "desktop smoke layout check failed: %s\n",
                       errBytes.constData());
          finishDesktopSmoke(123);
          return;
        }
        std::fprintf(stderr,
                     "desktop smoke passed: workspace=%s screenshot=%s\n",
                     workspaceId.constData(), screenshot.constData());
        finishDesktopSmoke(0);
      };
      if (desktopSmokeQuickItemCaptureEnabled()) {
        saveDesktopSmokeScreenshotAsync(engine, screenshotPath,
                                        QCoreApplication::instance(),
                                        desktopSmokeScreenshotCaptureTimeoutMs(),
                                        finishScreenshot);
        return;
      }
      QString errorMessage;
      finishScreenshot(saveDesktopSmokeScreenshot(screenshotPath, &errorMessage),
                       errorMessage);
    });
  };

  QObject::connect(
      controller, &ChaftController::syncInFlightChanged, app,
      [controller, observedSyncStart, observedSyncCompletion]() {
        if (controller->syncInFlight()) {
          *observedSyncStart = true;
        } else if (*observedSyncStart) {
          *observedSyncCompletion = true;
        }
      });
  QObject::connect(controller, &ChaftController::workspaceSnapshotChanged, app,
                   checkSnapshot, Qt::QueuedConnection);
  QObject::connect(controller, &ChaftController::syncStatusChanged, app,
                   checkSnapshot, Qt::QueuedConnection);
  QObject::connect(controller, &ChaftController::syncInFlightChanged, app,
                   checkSnapshot, Qt::QueuedConnection);
  QObject::connect(controller, &ChaftController::timelineLoadInFlightChanged,
                   app, checkSnapshot, Qt::QueuedConnection);
  QObject::connect(controller,
                   &ChaftController::workspaceOperationInFlightChanged, app,
                   checkSnapshot, Qt::QueuedConnection);
  if (controller->smokeUiState() == QStringLiteral("direct-message")) {
    QObject::connect(
        controller, &ChaftController::directMessageOpenFinished, app,
        [controller, directMessageChannelId, checkSnapshot](
            const QString &workspaceId, const QString &deviceId,
            const QString &channelId, const QString &outcome) {
          if (workspaceId != controller->selectedWorkspaceId() ||
              deviceId != QStringLiteral("dev_visual_smoke_member") ||
              outcome != QStringLiteral("saved")) {
            return;
          }
          *directMessageChannelId = channelId;
          checkSnapshot();
        },
        Qt::QueuedConnection);
  }
  QObject::connect(controller, &ChaftController::hostedPeerChanged, app,
                   checkSnapshot, Qt::QueuedConnection);
  QTimer::singleShot(0, app, checkSnapshot);
  QObject::connect(timeoutTimer, &QTimer::timeout, app,
                   [controller, expectedText, completed]() {
                     if (*completed) {
                       return;
                     }
                     *completed = true;
                     const auto snapshot = controller->workspaceSnapshot();
                     const auto workspaceId =
                         snapshot.value(QStringLiteral("workspaceId"))
                             .toString()
                             .toUtf8();
                     const auto syncStatus = controller->syncStatus().toUtf8();
                     const auto expected = expectedText.toUtf8();
                     std::fprintf(
                         stderr,
                         "desktop smoke timed out: workspace=%s expected=%s "
                         "status=%s\n",
                         workspaceId.constData(), expected.constData(),
                         syncStatus.constData());
                     finishDesktopSmoke(124);
                   });
  timeoutTimer->start();
}
#else
void configureDesktopSmoke(QCoreApplication *, ChaftController *,
                           QQmlApplicationEngine *) {}
#endif

} // namespace chaft::desktop
