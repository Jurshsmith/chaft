#include "access/AccessPayloadHelpers.h"
#include "async/RuntimeExecutor.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "models/TimelineListModel.h"
#include "platform/PlatformIntegration.h"
#include "updates/UpdateController.h"
#include "validation/PeerEndpointValidation.h"

#if defined(Q_OS_MACOS)
#include "platform/MacRuntimeMonitor.h"
#endif

#include <QByteArray>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileOpenEvent>
#include <QJsonDocument>
#include <QJsonObject>
#include <QScopeGuard>
#include <QSet>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QVariantList>
#include <QVariantMap>
#include <QtTest/QtTest>

#include <atomic>
#include <cstring>

using namespace chaft::desktop;

#if defined(Q_OS_MACOS)
void postMacWakeNotificationForTest();
#endif

namespace {

int gFreedCount = 0;
void mockFreeString(char *ptr) {
  ++gFreedCount;
  delete[] ptr;
}

} // namespace

class DesktopCoreTests : public QObject {
  Q_OBJECT

private slots:
  void signedDenialStatusSurvivesConfigOnlyForTheExactKindOfRequest() {
    const auto status = verifiedInviteDenialStatus(QStringLiteral("exhausted"));
    QCOMPARE(status, QStringLiteral("invite_denied_exhausted"));
    QVERIFY(verifiedInviteDenialStatus(QStringLiteral("unavailable")).isEmpty());
    const auto requestId = QStringLiteral("request-one");
    QVariantMap row{
        {QStringLiteral("requestId"), requestId},
        {QStringLiteral("workspaceId"), QStringLiteral("workspace-one")},
        {QStringLiteral("sourceInviteId"), QStringLiteral("invite-one")},
        {QStringLiteral("sourceType"), QStringLiteral("invite_claim")},
        {QStringLiteral("status"), status},
        {QStringLiteral("artifact"), QStringLiteral("{}")},
    };
    const auto snapshot = [&]() {
      return sanitizedPendingJoinRequests({{requestId, row}}).value(requestId).toMap();
    };
    QCOMPARE(snapshot().value(QStringLiteral("status")).toString(), status);
    row.remove(QStringLiteral("sourceInviteId"));
    QCOMPARE(snapshot().value(QStringLiteral("status")).toString(),
             QStringLiteral("unverified_response"));
    row.insert(QStringLiteral("status"), QStringLiteral("closed"));
    QCOMPARE(snapshot().value(QStringLiteral("status")).toString(),
             QStringLiteral("unverified_response"));
  }

  void coordinatedInviteHandoffFiltersRoutesAtUseTime() {
    const auto expired = QStringLiteral("direct+tcp://192.0.2.10:4000");
    const auto first = QStringLiteral("direct+tcp://192.0.2.20:4000");
    const auto second = QStringLiteral("direct+tcp://192.0.2.30:4000");
    const auto makePeer = [](const QString &deviceId, const QString &endpoint, qint64 expires) {
      return QJsonObject{{QStringLiteral("deviceId"), deviceId},
                         {QStringLiteral("endpoint"), endpoint},
                         {QStringLiteral("expiresAtMs"), expires}};
    };
    const QJsonArray peers{
        makePeer(QStringLiteral("expired"), expired, 150),
        makePeer(QStringLiteral("invalid"), QStringLiteral("bad-address"), 300),
        makePeer(QStringLiteral("member-one"), first, 250),
        makePeer(QStringLiteral("duplicate"), first, 250),
        makePeer(QStringLiteral("member-two"), second, 400),
    };
    const QJsonObject coordination{{QStringLiteral("registration"), QJsonObject{}},
                                   {QStringLiteral("claim"), QJsonObject{}},
                                   {QStringLiteral("peers"), peers}};
    QJsonObject request{{QStringLiteral("kind"),
                         QStringLiteral("chaft.workspace-invite-claim.v1")},
                        {QStringLiteral("coordination"), coordination}};
    QVERIFY(workspaceInviteClaimRunsOnMember(request));
    QCOMPARE(workspaceInviteHandoffEndpoints(request, expired, 200),
             (QStringList{first, second}));
    QCOMPARE(workspaceInviteHandoffEndpoints(request, expired, 350), QStringList{second});
    request.insert(QStringLiteral("deliveryPeerEndpoint"), expired);
    QVERIFY(workspaceInviteHandoffEndpoints(request, expired, 401).isEmpty());
    const auto issuer = QStringLiteral("direct+tcp://192.0.2.40:4000");
    request.insert(QStringLiteral("deliveryPeerEndpoint"), issuer);
    QCOMPARE(workspaceInviteHandoffEndpoints(request, expired, 401), QStringList{issuer});
    request.remove(QStringLiteral("coordination"));
    QVERIFY(!workspaceInviteClaimRunsOnMember(request));
    QCOMPARE(workspaceInviteHandoffEndpoints(request, expired, 401), QStringList{expired});
    request.insert(QStringLiteral("kind"), QStringLiteral("chaft.workspace-join-request.v1"));
    request.insert(QStringLiteral("coordination"), coordination);
    QVERIFY(!workspaceInviteClaimRunsOnMember(request));
  }

  void accessRoleIsScopedToTheSelectedWorkspace() {
    const auto workspaceId = QStringLiteral("workspace-one");
    const auto deviceId = QStringLiteral("device-one");
    const QVariantList members{
        QVariantMap{{QStringLiteral("deviceId"), deviceId},
                    {QStringLiteral("role"), QStringLiteral("member")}},
        QVariantMap{{QStringLiteral("deviceId"), QStringLiteral("device-two")},
                    {QStringLiteral("role"), QStringLiteral("admin")}},
    };
    const QVariantMap snapshot{{QStringLiteral("workspaceId"), workspaceId},
                               {QStringLiteral("members"), members}};
    QVERIFY(!workspaceMemberCanManageAccess(snapshot, workspaceId, deviceId));
    QVERIFY(workspaceMemberCanManageAccess(snapshot, workspaceId, QStringLiteral("device-two")));
    QVERIFY(!workspaceMemberCanManageAccess(snapshot, QStringLiteral("workspace-other"),
                                            QStringLiteral("device-two")));
  }

  void macRuntimeMonitorCoalescesWakeAndDistinguishesLocalAddresses() {
#if defined(Q_OS_MACOS)
    MacRuntimeMonitor monitor;
    QSignalSpy recovery(&monitor, &MacRuntimeMonitor::recoveryRequested);
    QCOMPARE(monitor.networkRevision(), 0);
    QVERIFY(!monitor.directListenerAddressUnavailable(QStringLiteral("direct+tcp://127.0.0.1:42000")));
    QVERIFY(!monitor.directListenerAddressUnavailable(QStringLiteral("localhost:42000")));
    QVERIFY(!monitor.directListenerAddressUnavailable(QStringLiteral("iroh://not-a-local-bind")));
    // The documentation-only TEST-NET-1 address is not bound in the fixture.
    QVERIFY(monitor.directListenerAddressUnavailable(QStringLiteral("tcp://192.0.2.11:42000")));

    postMacWakeNotificationForTest();
    QTest::qWait(100);
    postMacWakeNotificationForTest();
    QCOMPARE(recovery.count(), 0);
    QTRY_COMPARE(recovery.count(), 1);
    QCOMPARE(monitor.networkRevision(), 1);
    QTest::qWait(300);
    QCOMPARE(recovery.count(), 1);
#else
    QSKIP("The native wake signal is available on macOS");
#endif
  }

  void nativeWorkspaceOpenQueuesOnlySupportedCredentialHandoffs() {
    WorkspaceOpenRequestQueue queue;
    auto *app = QCoreApplication::instance();
    app->installEventFilter(&queue);

    QFileOpenEvent endpoint(QUrl(QStringLiteral("direct+tcp://127.0.0.1:4100")));
    QCoreApplication::sendEvent(app, &endpoint);
    QFileOpenEvent arbitraryJson(QStringLiteral("/tmp/ordinary.json"));
    QCoreApplication::sendEvent(app, &arbitraryJson);
    QVERIFY(!queue.hasPending());

    const auto link = QStringLiteral("chaft-invite:?payload=%7B%22note%22%3A%22a%26b%22%7D");
    QFileOpenEvent invite{QUrl(link)};
    QCoreApplication::sendEvent(app, &invite);
    QFileOpenEvent duplicate{QUrl(link)};
    QCoreApplication::sendEvent(app, &duplicate);
    QFileOpenEvent recovery(QStringLiteral("/tmp/Message keys.CHAFTRECOVERY"));
    QCoreApplication::sendEvent(app, &recovery);
    const auto linkRequest = queue.takeNext();
    QCOMPARE(linkRequest.value(QStringLiteral("format")).toString(),
             QStringLiteral("invite"));
    QCOMPARE(linkRequest.value(QStringLiteral("source")).toString(), link);
    QVERIFY(!linkRequest.value(QStringLiteral("file")).toBool());
    const auto recoveryRequest = queue.takeNext();
    QCOMPARE(recoveryRequest.value(QStringLiteral("format")).toString(),
             QStringLiteral("recovery"));
    QCOMPARE(recoveryRequest.value(QStringLiteral("source")).toString(),
             QStringLiteral("/tmp/Message keys.CHAFTRECOVERY"));
    QVERIFY(recoveryRequest.value(QStringLiteral("file")).toBool());
    QVERIFY(!queue.hasPending());

    const auto claimLink = QStringLiteral("chaft-request:?payload=%7B%22claim%22%3Atrue%7D");
    QFileOpenEvent claim{QUrl(claimLink)};
    QFileOpenEvent claimFile(QStringLiteral("/tmp/Teammate.CHAFTREQUEST"));
    QCoreApplication::sendEvent(app, &claim);
    QCoreApplication::sendEvent(app, &claimFile);
    const auto claimRequest = queue.peekNext();
    QCOMPARE(claimRequest.value(QStringLiteral("format")).toString(),
             QStringLiteral("request"));
    QCOMPARE(claimRequest.value(QStringLiteral("source")).toString(), claimLink);
    QCOMPARE(queue.takeNext(), claimRequest);
    const auto claimFileRequest = queue.takeNext();
    QCOMPARE(claimFileRequest.value(QStringLiteral("format")).toString(),
             QStringLiteral("request"));
    QVERIFY(claimFileRequest.value(QStringLiteral("file")).toBool());
    QVERIFY(!queue.hasPending());

    QFileOpenEvent ambiguous(QUrl(QStringLiteral("chaft-workspace://host/?payload=%7B%7D")));
    QCoreApplication::sendEvent(app, &ambiguous);
    const auto rejected = queue.takeNext();
    QCOMPARE(rejected.value(QStringLiteral("format")).toString(),
             QStringLiteral("invalid"));
    QVERIFY(rejected.value(QStringLiteral("source")).toString().isEmpty());
  }

#if !defined(CHAFT_RELEASE_HARDENED)
  void startupUsesTheIdentityForTheSelectedProfileOnly() {
    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());
    const QDir profileFiles(tempDir.path());
    QVERIFY(profileFiles.mkdir(QStringLiteral("current")));
    QVERIFY(profileFiles.mkdir(QStringLiteral("previous")));
    const auto current = profileFiles.filePath(QStringLiteral("current"));
    const auto previous = profileFiles.filePath(QStringLiteral("previous"));
    const auto currentIdentity = profileFiles.filePath(QStringLiteral("current-device.json"));
    const auto previousIdentity = profileFiles.filePath(QStringLiteral("previous-device.json"));
    const auto pointerPath = profileFiles.filePath(QStringLiteral("profile-selection.json"));
    const auto settingsBefore = qgetenv("CHAFT_DESKTOP_PROFILE_STATE_FILE");
    const auto workspaceBefore = qgetenv("CHAFT_RUNTIME_DIR");
    const auto identityBefore = qgetenv("CHAFT_IDENTITY_FILE");
    const auto restoreEnvironment = qScopeGuard([&] {
      for (const auto &entry : {
               qMakePair("CHAFT_DESKTOP_PROFILE_STATE_FILE", settingsBefore),
               qMakePair("CHAFT_RUNTIME_DIR", workspaceBefore),
               qMakePair("CHAFT_IDENTITY_FILE", identityBefore)}) {
        if (entry.second.isNull()) {
          qunsetenv(entry.first);
        } else {
          qputenv(entry.first, entry.second);
        }
      }
    });
    qputenv("CHAFT_DESKTOP_PROFILE_STATE_FILE", pointerPath.toUtf8());
    qunsetenv("CHAFT_RUNTIME_DIR");
    qunsetenv("CHAFT_IDENTITY_FILE");

    {
      QFile pointer(pointerPath);
      QVERIFY(pointer.open(QIODevice::WriteOnly));
      const auto bytes = QJsonDocument(QJsonObject{
          {QStringLiteral("runtimeDir"), current},
          {QStringLiteral("identityFile"), currentIdentity},
          {QStringLiteral("previousRuntimeDir"), previous},
          {QStringLiteral("previousIdentityFile"), previousIdentity},
      }).toJson(QJsonDocument::Compact);
      QCOMPARE(pointer.write(bytes), bytes.size());
    }
    QCOMPARE(defaultRuntimeDir(), current);
    QCOMPARE(defaultRuntimeIdentityFile(current), currentIdentity);
    QVERIFY(defaultRuntimeIdentityFile(previous).isEmpty());

    qputenv("CHAFT_RUNTIME_DIR", previous.toUtf8());
    QCOMPARE(defaultRuntimeDir(), previous);
    QVERIFY(defaultRuntimeIdentityFile(defaultRuntimeDir()).isEmpty());
    qputenv("CHAFT_IDENTITY_FILE", previousIdentity.toUtf8());
    QCOMPARE(defaultRuntimeIdentityFile(defaultRuntimeDir()), previousIdentity);
  }
#endif

  void configStorePreservesUnknownKeysAndSchemaVersion() {
    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());

    const auto configPath =
        QDir(tempDir.path()).filePath(QStringLiteral("desktop.json"));
    {
      QFile seed(configPath);
      QVERIFY(seed.open(QIODevice::WriteOnly));
      const QByteArray payload =
          R"({"workspaceId":"wrk_seed","futureFlag":true,"futureNested":{"tier":"beta"}})";
      QCOMPARE(seed.write(payload), static_cast<qint64>(payload.size()));
    }

    const auto loaded = loadDesktopConfigSnapshot(tempDir.path());
    QCOMPARE(loaded.workspaceId, QStringLiteral("wrk_seed"));

    const auto joinedWorkspace = QStringLiteral("wrk_updated");
    const auto recoveredWorkspace = QStringLiteral("wrk_other");
    const QVariantMap pendingHistory{
        {joinedWorkspace, QVariantMap{{QStringLiteral("source"),
                                       QStringLiteral("access")}}},
        {recoveredWorkspace, QVariantMap{{QStringLiteral("source"),
                                          QStringLiteral("recovery")},
                                         {QStringLiteral("privateRoomCount"), 2}}}};
    QVERIFY(saveDesktopConfig(
        tempDir.path(), joinedWorkspace,
        QStringLiteral("direct+tcp://127.0.0.1:4100"), {}, {}, {}, true,
        QStringLiteral("midnight"), QStringLiteral("manual"),
        QStringLiteral("midnight"), QStringLiteral("paper"), false, false, true,
        true, false, true, {}, {}, {}, {}, {}, pendingHistory));

    const auto reloadedObj = loadDesktopConfig(tempDir.path());
    QCOMPARE(reloadedObj.value(QStringLiteral("schemaVersion")).toInt(),
             kDesktopConfigSchemaVersion);
    QCOMPARE(reloadedObj.value(QStringLiteral("workspaceId")).toString(),
             QStringLiteral("wrk_updated"));
    QCOMPARE(reloadedObj.value(QStringLiteral("futureFlag")).toBool(), true);
    QCOMPARE(reloadedObj.value(QStringLiteral("futureNested"))
                 .toObject()
                 .value(QStringLiteral("tier"))
                 .toString(),
             QStringLiteral("beta"));
    QCOMPARE(loadDesktopConfigSnapshot(tempDir.path()).pendingFirstHistory,
             pendingHistory);
  }

  void firstHistoryRetainsOnlyUsableBootstrapAddresses() {
    const auto workspace = QStringLiteral("wrk_history");
    const auto primary = QStringLiteral("direct+tcp://192.0.2.10:4100");
    const auto member = QStringLiteral("direct+tcp://192.0.2.20:4100");
    const auto expiry = QDateTime::currentMSecsSinceEpoch() + 60000;
    const auto route = [](const QString &endpoint, qint64 expires) {
      return QVariantMap{{QStringLiteral("endpoint"), endpoint},
                         {QStringLiteral("expiresAtMs"), expires}};
    };
    const QVariantList input{route(member, expiry),
                             route(member, expiry),
                             route(QStringLiteral("https://invalid.example/"), expiry),
                             route(QStringLiteral("direct+tcp://192.0.2.30:4100"), 1)};
    const QVariantMap unfiltered{{QStringLiteral("source"), QStringLiteral("access")},
                                 {QStringLiteral("primaryEndpoint"), primary},
                                 {QStringLiteral("bootstrapRoutes"), input}};
    const auto filtered = sanitizedPendingFirstHistory({{workspace, unfiltered}})
                              .value(workspace).toMap();
    QCOMPARE(filtered.value(QStringLiteral("primaryEndpoint")).toString(), primary);
    QCOMPARE(filtered.value(QStringLiteral("bootstrapRoutes")).toList(),
             QVariantList{route(member, expiry)});
  }

  void firstHistoryRequiresAnInboundWorkspaceInventoryAndNoMissingEvents() {
    const auto workspace = QStringLiteral("wrk_history");
    const QJsonObject snapshot{{QStringLiteral("workspaceId"), workspace}};
    const QJsonObject outboundOnly{{QStringLiteral("workspaceId"), workspace},
                                   {QStringLiteral("publishedEventCount"), 3}};
    QCOMPARE(workspaceHistoryCheckFromJson(outboundOnly, snapshot, workspace).outcome,
             QStringLiteral("unavailable"));

    QJsonObject pull{{QStringLiteral("workspaceId"), workspace},
                     {QStringLiteral("peerHasWorkspaceHistory"), true},
                     {QStringLiteral("requestedEventCount"), 0},
                     {QStringLiteral("fetchedEventCount"), 0}};
    QCOMPARE(workspaceHistoryCheckFromJson(pull, snapshot, workspace).outcome,
             QStringLiteral("checked"));

    pull.insert(QStringLiteral("requestedEventCount"), 3);
    pull.insert(QStringLiteral("fetchedEventCount"), 1);
    const auto partial = workspaceHistoryCheckFromJson(pull, snapshot, workspace);
    QCOMPARE(partial.outcome, QStringLiteral("catching_up"));
    QCOMPARE(partial.pendingEventCount, 2);
    QCOMPARE(partial.receivedEventCount, 1);

    pull.insert(QStringLiteral("fetchedEventCount"), 3);
    auto gappedSnapshot = snapshot;
    gappedSnapshot.insert(QStringLiteral("gapCount"), 1);
    QCOMPARE(workspaceHistoryCheckFromJson(pull, gappedSnapshot, workspace).outcome,
             QStringLiteral("catching_up"));
    QCOMPARE(workspaceHistoryCheckFromJson(pull, snapshot, workspace).outcome,
             QStringLiteral("checked"));
    QCOMPARE(workspaceHistoryCheckFromJson(pull, snapshot, QStringLiteral("wrk_other")).outcome,
             QStringLiteral("failed"));
  }

  void networkingPreferencesPersistIndependently() {
    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());
    const auto saveNetworking = [&](bool automatic, bool incoming) {
      return saveDesktopConfig(
          tempDir.path(), QStringLiteral("wrk_network"), {}, {}, {}, {}, false,
          {}, {}, {}, {}, false, false, true, true, false, true, {}, {}, {}, {},
          {}, {}, automatic, incoming);
    };

    auto config = loadDesktopConfigSnapshot(tempDir.path());
    QVERIFY(config.automaticSyncEnabled);
    QVERIFY(config.incomingPeerConnectionsAllowed);

    QVERIFY(saveNetworking(false, true));
    config = loadDesktopConfigSnapshot(tempDir.path());
    QVERIFY(!config.automaticSyncEnabled);
    QVERIFY(config.incomingPeerConnectionsAllowed);

    QVERIFY(saveNetworking(true, false));
    config = loadDesktopConfigSnapshot(tempDir.path());
    QVERIFY(config.automaticSyncEnabled);
    QVERIFY(!config.incomingPeerConnectionsAllowed);

    QVERIFY(saveNetworking(true, true));
    config = loadDesktopConfigSnapshot(tempDir.path());
    QVERIFY(config.automaticSyncEnabled);
    QVERIFY(config.incomingPeerConnectionsAllowed);
  }

  void runtimeExecutorRunsJobsAndDrainsOnShutdown() {
    RuntimeExecutor executor(2);
    std::atomic<int> completed{0};
    for (int i = 0; i < 8; ++i) {
      QVERIFY(executor.submit([&completed]() {
        completed.fetch_add(1, std::memory_order_relaxed);
      }));
    }
    executor.drain();
    QCOMPARE(completed.load(), 8);
    QVERIFY(executor.isShuttingDown());
    QVERIFY(!executor.aliveToken()->load());
    QVERIFY(!executor.submit([&completed]() {
      completed.fetch_add(100, std::memory_order_relaxed);
    }));
    QCOMPARE(completed.load(), 8);
  }

  void timelineModelDiffsIncrementallyWithoutFullReset() {
    TimelineListModel model;
    QSignalSpy insertedSpy(&model, &QAbstractItemModel::rowsInserted);
    QSignalSpy removedSpy(&model, &QAbstractItemModel::rowsRemoved);
    QSignalSpy changedSpy(&model, &QAbstractItemModel::dataChanged);
    QSignalSpy resetSpy(&model, &QAbstractItemModel::modelReset);

    QVariantList initial = {
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_1")},
                    {QStringLiteral("bodyText"), QStringLiteral("hello")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_2")},
                    {QStringLiteral("bodyText"), QStringLiteral("world")}},
    };
    model.syncFromVariantList(initial);
    QCOMPARE(model.rowCount(), 2);
    QCOMPARE(insertedSpy.count(), 1);
    QCOMPARE(resetSpy.count(), 0);

    // Edit row 1 + append row 3 (pure append fast path)
    QVariantList updated = {
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_1")},
                    {QStringLiteral("bodyText"), QStringLiteral("hello")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_2")},
                    {QStringLiteral("bodyText"), QStringLiteral("edited")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_3")},
                    {QStringLiteral("bodyText"), QStringLiteral("third")}},
    };
    model.syncFromVariantList(updated);
    QCOMPARE(model.rowCount(), 3);
    QCOMPARE(changedSpy.count(), 1);
    QCOMPARE(insertedSpy.count(), 2);
    QCOMPARE(removedSpy.count(), 0);
    QCOMPARE(resetSpy.count(), 0);
    QCOMPARE(model.rowAt(1).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("edited"));

    // Delete middle row
    QVariantList pruned = {updated.at(0), updated.at(2)};
    model.syncFromVariantList(pruned);
    QCOMPARE(model.rowCount(), 2);
    QCOMPARE(removedSpy.count(), 1);
    QCOMPARE(resetSpy.count(), 0);
    QCOMPARE(model.indexOfKey(QStringLiteral("evt:evt_3")), 1);
  }

  void timelineModelHandlesDuplicateKeysWithoutStaleTrailingRows() {
    TimelineListModel model;
    QVariantList duplicated = {
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_dup")},
                    {QStringLiteral("bodyText"), QStringLiteral("first")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_dup")},
                    {QStringLiteral("bodyText"), QStringLiteral("second")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_dup")},
                    {QStringLiteral("bodyText"), QStringLiteral("third")}},
    };
    model.syncFromVariantList(duplicated);
    QCOMPARE(model.rowCount(), 3);
    QCOMPARE(model.rowAt(0).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("first"));
    QCOMPARE(model.rowAt(1).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("second"));
    QCOMPARE(model.rowAt(2).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("third"));

    // Shrinking duplicate list must not leave stale trailing rows behind.
    QVariantList shrunk = {
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("evt_dup")},
                    {QStringLiteral("bodyText"), QStringLiteral("only-one")}},
    };
    model.syncFromVariantList(shrunk);
    QCOMPARE(model.rowCount(), 1);
    QCOMPARE(model.rowAt(0).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("only-one"));
  }

  void timelineModelPreventsDuplicateSuffixKeyCollision() {
    TimelineListModel model;
    QVariantList colliding = {
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("a")},
                    {QStringLiteral("bodyText"), QStringLiteral("first-a")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("a#dup:1")},
                    {QStringLiteral("bodyText"), QStringLiteral("literal-dup1")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("a")},
                    {QStringLiteral("bodyText"), QStringLiteral("second-a")}},
    };
    model.syncFromVariantList(colliding);
    QCOMPARE(model.rowCount(), 3);
    QSet<QString> keys;
    for (int i = 0; i < model.rowCount(); ++i) {
      keys.insert(
          model.data(model.index(i, 0), TimelineListModel::RowKeyRole).toString());
    }
    QCOMPARE(keys.size(), 3);
    QCOMPARE(model.rowAt(0).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("first-a"));
    QCOMPARE(model.rowAt(1).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("literal-dup1"));
    QCOMPARE(model.rowAt(2).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("second-a"));

    // Also test reverse ordering where duplicate appears before literal #dup:1.
    QVariantList reverseColliding = {
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("a")},
                    {QStringLiteral("bodyText"), QStringLiteral("first-a")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("a")},
                    {QStringLiteral("bodyText"), QStringLiteral("second-a")}},
        QVariantMap{{QStringLiteral("eventId"), QStringLiteral("a#dup:1")},
                    {QStringLiteral("bodyText"), QStringLiteral("literal-dup1")}},
    };
    model.syncFromVariantList(reverseColliding);
    QCOMPARE(model.rowCount(), 3);
    keys.clear();
    for (int i = 0; i < model.rowCount(); ++i) {
      keys.insert(
          model.data(model.index(i, 0), TimelineListModel::RowKeyRole).toString());
    }
    QCOMPARE(keys.size(), 3);
    QCOMPARE(model.rowAt(0).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("first-a"));
    QCOMPARE(model.rowAt(1).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("second-a"));
    QCOMPARE(model.rowAt(2).value(QStringLiteral("bodyText")).toString(),
             QStringLiteral("literal-dup1"));
  }

  void ffiStringPtrFreesExactlyOnceAndSecureWipes() {
    gFreedCount = 0;
    const char *sample = "hello-ffi";
    const auto sampleLen = std::strlen(sample) + 1;
    char *heapBuf = new char[sampleLen];
    std::memcpy(heapBuf, sample, sampleLen);

    QString err;
    const auto bytes = takeFfiString(heapBuf, mockFreeString, &err);
    QCOMPARE(bytes, QByteArray("hello-ffi"));
    QVERIFY(err.isEmpty());
    QCOMPARE(gFreedCount, 1);

    QString secret = QStringLiteral("top-secret-passphrase");
    secureWipeString(secret);
    QVERIFY(secret.isEmpty());
  }

  void localDirectAddressesCannotReachOtherDevices() {
    QVERIFY(directPeerEndpointUsesLoopback(QStringLiteral("127.0.0.1:4100")));
    QVERIFY(directPeerEndpointUsesLoopback(QStringLiteral("tcp://localhost:4100")));
    QVERIFY(directPeerEndpointUsesLoopback(QStringLiteral("direct+tcp://[::1]:4100")));
    QVERIFY(!directPeerEndpointUsesLoopback(QStringLiteral("192.0.2.1:4100")));
    QVERIFY(!directPeerEndpointUsesLoopback(QStringLiteral("tcp://localhost")));
  }

  void peerEndpointValidationRejectsInvalidRoutes() {
    QString err;
    QVERIFY(validatePeerEndpointForUse(
        QStringLiteral("direct+tcp://127.0.0.1:4100"), &err));
    QVERIFY(!validatePeerEndpointForUse(
        QStringLiteral("http://example.com:80"), &err));
    QVERIFY(!err.isEmpty());
  }

  void updateControllerComparesSemVerAndParsesFeed() {
    QVERIFY(UpdateController::compareSemVer(QStringLiteral("0.1.0-canary.4"),
                                            QStringLiteral("0.1.0-canary.5")) <
            0);
    QVERIFY(UpdateController::compareSemVer(QStringLiteral("0.1.0-canary.10"),
                                            QStringLiteral("0.1.0-canary.2")) >
            0);
    QVERIFY(UpdateController::compareSemVer(QStringLiteral("0.1.0-canary.9"),
                                            QStringLiteral("0.1.0")) < 0);
    QCOMPARE(UpdateController::compareSemVer(QStringLiteral("0.1.0"),
                                             QStringLiteral("0.1.0")),
             0);
    // Equal numeric prerelease identifiers must continue comparing instead of
    // returning > 0.
    QCOMPARE(UpdateController::compareSemVer(QStringLiteral("0.1.0-canary.01"),
                                             QStringLiteral("0.1.0-canary.1")),
             0);
    QVERIFY(UpdateController::compareSemVer(QStringLiteral("0.1.0-canary.01.a"),
                                            QStringLiteral("0.1.0-canary.1.b")) <
            0);
    // Huge numeric prerelease identifiers overflowing 64-bit integers.
    QVERIFY(UpdateController::compareSemVer(
                QStringLiteral("0.1.0-canary.99999999999999999999998"),
                QStringLiteral("0.1.0-canary.99999999999999999999999")) < 0);
    // Malformed versions must never fall back to lexicographic QString compare.
    QCOMPARE(UpdateController::compareSemVer(QStringLiteral("0.1.0"),
                                             QStringLiteral("zzz-not-semver")),
             0);

    UpdateController updater;
    const auto target = updater.releaseTarget();
    const auto channel = updater.releaseChannel();
    const auto buildFeed = [](const QString &feedChannel,
                              const QJsonObject &targetsObj) {
      return QJsonDocument(
                 QJsonObject{{QStringLiteral("schemaVersion"), 1},
                             {QStringLiteral("channel"), feedChannel},
                             {QStringLiteral("targets"), targetsObj}})
          .toJson(QJsonDocument::Compact);
    };

    const QJsonObject validEntry{
        {QStringLiteral("version"), QStringLiteral("9.9.9")},
        {QStringLiteral("signingStatus"), QStringLiteral("notarized")},
        {QStringLiteral("downloadUrl"),
         QStringLiteral("https://chaft.ai/releases/download/v9.9.9/Chaft.dmg")},
        {QStringLiteral("releasePageUrl"),
         QStringLiteral("https://chaft.ai/releases")},
        {QStringLiteral("sha256"), QStringLiteral("deadbeef")},
    };

    // Reject channel mismatch.
    QString parseError;
    const auto wrongChannel =
        channel == QStringLiteral("canary") ? QStringLiteral("stable")
                                            : QStringLiteral("canary");
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(wrongChannel, QJsonObject{{target, validEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    // Reject invalid SemVer version.
    parseError.clear();
    auto badVersionEntry = validEntry;
    badVersionEntry.insert(QStringLiteral("version"),
                           QStringLiteral("zzz-invalid"));
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, badVersionEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    // Reject untrusted downloadUrl.
    parseError.clear();
    auto untrustedDownloadEntry = validEntry;
    untrustedDownloadEntry.insert(
        QStringLiteral("downloadUrl"),
        QStringLiteral("https://evil.example/Chaft.dmg"));
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, untrustedDownloadEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    // Reject untrusted releasePageUrl.
    parseError.clear();
    auto untrustedReleaseEntry = validEntry;
    untrustedReleaseEntry.insert(
        QStringLiteral("releasePageUrl"),
        QStringLiteral("https://evil.example/releases"));
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, untrustedReleaseEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    // Reject arbitrary attacker GitHub repository paths.
    parseError.clear();
    auto attackerGithubEntry = validEntry;
    attackerGithubEntry.insert(
        QStringLiteral("downloadUrl"),
        QStringLiteral(
            "https://github.com/attacker/repo/releases/download/v0.2.0/Chaft.dmg"));
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, attackerGithubEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    // Reject GitHub repository prefix collisions and path traversal.
    parseError.clear();
    auto prefixCollisionGithubEntry = validEntry;
    prefixCollisionGithubEntry.insert(
        QStringLiteral("downloadUrl"),
        QStringLiteral(
            "https://github.com/Jurshsmith/chaft-evil/releases/download/v0.2.0/Chaft.dmg"));
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, prefixCollisionGithubEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    // Reject URLs containing embedded userinfo credentials.
    parseError.clear();
    auto userInfoReleaseEntry = validEntry;
    userInfoReleaseEntry.insert(
        QStringLiteral("releasePageUrl"),
        QStringLiteral("https://user:pass@chaft.ai/releases"));
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, userInfoReleaseEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    parseError.clear();
    auto userInfoDownloadEntry = validEntry;
    userInfoDownloadEntry.insert(
        QStringLiteral("downloadUrl"),
        QStringLiteral(
            "https://user:pass@chaft.ai/releases/download/v9.9.9/Chaft.dmg"));
    QVERIFY(!updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, userInfoDownloadEntry}}),
        &parseError));
    QVERIFY(!parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());

    // Accept valid feed with official GitHub release download URL.
    parseError.clear();
    auto githubReleaseDownloadEntry = validEntry;
    githubReleaseDownloadEntry.insert(
        QStringLiteral("downloadUrl"),
        QStringLiteral(
            "https://github.com/Jurshsmith/chaft/releases/download/v9.9.9/Chaft.dmg"));
    githubReleaseDownloadEntry.insert(
        QStringLiteral("releasePageUrl"),
        QStringLiteral("https://github.com/Jurshsmith/chaft/releases"));
    QVERIFY(updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, githubReleaseDownloadEntry}}),
        &parseError));
    QVERIFY(parseError.isEmpty());
    QVERIFY(updater.updateAvailable());
    QCOMPARE(updater.latestDownloadUrl(),
             QStringLiteral(
                 "https://github.com/Jurshsmith/chaft/releases/download/v9.9.9/Chaft.dmg"));

    // Accept valid feed with trusted host (also verify github/subdomain hosts).
    parseError.clear();
    auto githubEntry = validEntry;
    githubEntry.insert(
        QStringLiteral("downloadUrl"),
        QStringLiteral(
            "https://objects.githubusercontent.com/chaft/Chaft.dmg"));
    githubEntry.insert(
        QStringLiteral("releasePageUrl"),
        QStringLiteral("https://github.com/Jurshsmith/chaft/releases"));
    QVERIFY(updater.applyUpdateFeedPayload(
        buildFeed(channel, QJsonObject{{target, githubEntry}}), &parseError));
    QVERIFY(parseError.isEmpty());
    QVERIFY(updater.updateAvailable());
    QCOMPARE(updater.latestVersion(), QStringLiteral("9.9.9"));
    QCOMPARE(updater.latestSigningStatus(), QStringLiteral("notarized"));

    // When target entry is absent, stale latest* fields must be cleared.
    parseError.clear();
    QVERIFY(updater.applyUpdateFeedPayload(buildFeed(channel, QJsonObject{}),
                                           &parseError));
    QVERIFY(parseError.isEmpty());
    QVERIFY(!updater.updateAvailable());
    QVERIFY(updater.latestVersion().isEmpty());
    QVERIFY(updater.latestSigningStatus().isEmpty());
    QVERIFY(updater.latestDownloadUrl().isEmpty());
    QVERIFY(updater.latestReleasePageUrl().isEmpty());
    QVERIFY(updater.latestSha256().isEmpty());
  }

  void macUpdateVerificationRejectsStaleTamperedAndUnsignedImages() {
#if defined(Q_OS_MACOS)
    UpdateController updater;
    const auto feed = [&updater](const QString &version, const QString &signing,
                                const QByteArray &checksum, qint64 size) {
      const QJsonObject entry{
          {QStringLiteral("version"), version},
          {QStringLiteral("signingStatus"), signing},
          {QStringLiteral("downloadUrl"), QStringLiteral("https://chaft.ai/Chaft.dmg")},
          {QStringLiteral("sha256"), QString::fromLatin1(checksum)},
          {QStringLiteral("sizeBytes"), size},
      };
      return QJsonDocument(QJsonObject{
                               {QStringLiteral("schemaVersion"), 1},
                               {QStringLiteral("channel"), updater.releaseChannel()},
                               {QStringLiteral("targets"), QJsonObject{{updater.releaseTarget(), entry}}},
                           }).toJson(QJsonDocument::Compact);
    };
    const auto newer = QStringLiteral("999.99.99");
    const auto notarized = QStringLiteral("notarized");
    const QByteArray bytes("disposable fixture, not a signed disk image");
    const auto digest = QCryptographicHash::hash(bytes, QCryptographicHash::Sha256).toHex();
    QTemporaryDir fixture;
    QVERIFY(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("Test Chaft.dmg"));
    QFile image(path);
    QVERIFY(image.open(QIODevice::WriteOnly));
    QCOMPARE(image.write(bytes), bytes.size());
    image.close();
    const auto url = QUrl::fromLocalFile(path);

    QVERIFY(updater.applyUpdateFeedPayload(feed(updater.currentVersion(), notarized, digest, bytes.size())));
    QVERIFY(!updater.openUpdateDownload());
    QVERIFY(!updater.updateImageVerificationAvailable());
    QVERIFY(!updater.openVerifiedUpdateImage());
    QVERIFY(updater.applyUpdateFeedPayload(feed(QStringLiteral("0.0.0"), notarized, digest, bytes.size())));
    QVERIFY(!updater.openUpdateDownload());
    QVERIFY(updater.statusMessage().contains(QStringLiteral("newer than")));
    QVERIFY(updater.applyUpdateFeedPayload(feed(newer, QStringLiteral("unsigned"), digest, bytes.size())));
    QVERIFY(!updater.updateImageVerificationAvailable());
    QVERIFY(updater.applyUpdateFeedPayload(feed(newer, notarized, QByteArray("short"), bytes.size())));
    QVERIFY(!updater.updateImageVerificationAvailable());

    QVERIFY(updater.applyUpdateFeedPayload(feed(newer, notarized, digest, bytes.size() + 1)));
    QVERIFY(updater.updateImageVerificationAvailable());
    updater.verifyUpdateImage(url);
    QTRY_VERIFY(!updater.verifyingUpdateImage());
    QVERIFY(updater.updateImageError());
    QVERIFY(updater.updateImageStatus().contains(QStringLiteral("different size")));
    QVERIFY(!updater.openVerifiedUpdateImage());

    QVERIFY(updater.applyUpdateFeedPayload(feed(newer, notarized, QByteArray(64, '0'), bytes.size())));
    updater.verifyUpdateImage(url);
    QTRY_VERIFY(!updater.verifyingUpdateImage());
    QVERIFY(updater.updateImageError());
    QVERIFY(updater.updateImageStatus().contains(QStringLiteral("checksum")));
    QVERIFY(!updater.openVerifiedUpdateImage());

    QVERIFY(updater.applyUpdateFeedPayload(feed(newer, notarized, digest, bytes.size())));
    updater.verifyUpdateImage(url);
    QVERIFY(updater.verifyingUpdateImage());
    QTRY_VERIFY(!updater.verifyingUpdateImage());
    QVERIFY(updater.updateImageError());
    QVERIFY(updater.updateImageStatus().contains(QStringLiteral("signature")));
    QVERIFY(!updater.openVerifiedUpdateImage());

    updater.verifyUpdateImage(url);
    QVERIFY(updater.verifyingUpdateImage());
    updater.clearLatestReleaseMetadata();
    QTRY_VERIFY(!updater.verifyingUpdateImage());
    QVERIFY(updater.updateImageStatus().isEmpty());
    QVERIFY(!updater.updateImageVerified());
    QVERIFY(!updater.openVerifiedUpdateImage());
    QVERIFY(image.open(QIODevice::ReadOnly));
    QCOMPARE(image.readAll(), bytes);
#else
    QSKIP("macOS disk image verification is not available on this platform");
#endif
  }

  void windowGeometrySanitizerClampsBoundsAndPerWorkspaceEndpointsPersist() {
    const auto undersized = sanitizedWindowGeometry(
        {{QStringLiteral("width"), 320},
         {QStringLiteral("height"), 240},
         {QStringLiteral("x"), 100},
         {QStringLiteral("y"), 120}});
    QVERIFY(!undersized.contains(QStringLiteral("width")));
    QVERIFY(!undersized.contains(QStringLiteral("height")));
    QCOMPARE(undersized.value(QStringLiteral("x")).toInt(), 100);

    const auto outOfScreen = sanitizedWindowGeometry(
        {{QStringLiteral("width"), 1280},
         {QStringLiteral("height"), 720},
         {QStringLiteral("x"), 999999},
         {QStringLiteral("y"), 40}});
    QCOMPARE(outOfScreen.value(QStringLiteral("width")).toInt(), 1280);
    QCOMPARE(outOfScreen.value(QStringLiteral("height")).toInt(), 720);
    QVERIFY(!outOfScreen.contains(QStringLiteral("x")));

    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());
    const QVariantMap workspaceEndpoints{
        {QStringLiteral("wrk_alpha"),
         QStringLiteral("direct+tcp://127.0.0.1:4101")},
        {QStringLiteral("wrk_beta"),
         QStringLiteral("direct+tcp://127.0.0.1:4102")},
    };
    QVERIFY(saveDesktopConfig(
        tempDir.path(), QStringLiteral("wrk_alpha"),
        QStringLiteral("direct+tcp://127.0.0.1:4101"), workspaceEndpoints, {},
        {}, false, QStringLiteral("chaft-signal"), QStringLiteral("manual"),
        QStringLiteral("chaft-signal"), QStringLiteral("chaft-canvas"), false,
        false, true, true, false, true, {}, {}, {}, {}, {}));
    const auto snapshot = loadDesktopConfigSnapshot(tempDir.path());
    QCOMPARE(snapshot.defaultPeerEndpointsByWorkspace
                 .value(QStringLiteral("wrk_alpha"))
                 .toString(),
             QStringLiteral("direct+tcp://127.0.0.1:4101"));
    QCOMPARE(snapshot.defaultPeerEndpointsByWorkspace
                 .value(QStringLiteral("wrk_beta"))
                 .toString(),
             QStringLiteral("direct+tcp://127.0.0.1:4102"));
  }

  void peerEndpointValidationDistinguishesPolicyFromUnsupportedSyntax() {
    const auto prevRelays = qEnvironmentVariable("CHAFT_IROH_ALLOW_PUBLIC_RELAYS");
    qputenv("CHAFT_IROH_ALLOW_PUBLIC_RELAYS", "0");
    QString policyErr;
    QVERIFY(!validatePeerEndpointForUse(
        QStringLiteral("iroh://0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef?relay=https://relay.example"),
        &policyErr));
    QVERIFY(policyErr.contains(QStringLiteral("policy"), Qt::CaseInsensitive));

    QString syntaxErr;
    QVERIFY(!validatePeerEndpointForUse(QStringLiteral("ftp://bad.host"),
                                        &syntaxErr));
    QVERIFY(syntaxErr.contains(QStringLiteral("not supported"),
                               Qt::CaseInsensitive));

    if (prevRelays.isEmpty()) {
      qunsetenv("CHAFT_IROH_ALLOW_PUBLIC_RELAYS");
    } else {
      qputenv("CHAFT_IROH_ALLOW_PUBLIC_RELAYS", prevRelays.toUtf8());
    }
  }

  void updateControllerClearMetadataResetsCachedUpdate() {
    UpdateController updater;
    const auto target = updater.releaseTarget();
    const auto channel = updater.releaseChannel();
    const QJsonObject validEntry{
        {QStringLiteral("version"), QStringLiteral("9.9.9")},
        {QStringLiteral("signingStatus"), QStringLiteral("notarized")},
        {QStringLiteral("downloadUrl"),
         QStringLiteral("https://chaft.ai/releases/download/v9.9.9/Chaft.dmg")},
    };
    const auto payload =
        QJsonDocument(QJsonObject{
                          {QStringLiteral("schemaVersion"), 1},
                          {QStringLiteral("channel"), channel},
                          {QStringLiteral("targets"),
                           QJsonObject{{target, validEntry}}}})
            .toJson(QJsonDocument::Compact);
    QString parseError;
    QVERIFY(updater.applyUpdateFeedPayload(payload, &parseError));
    QVERIFY(updater.updateAvailable());
    QCOMPARE(updater.latestVersion(), QStringLiteral("9.9.9"));

    updater.clearLatestReleaseMetadata();
    QVERIFY(!updater.updateAvailable());
    QVERIFY(updater.latestVersion().isEmpty());
    QVERIFY(updater.latestDownloadUrl().isEmpty());
  }

  void updateControllerInvalidFeedUrlClearsCachedUpdate() {
    const auto prevOverride = qEnvironmentVariable("CHAFT_UPDATE_FEED_URL");
    qputenv("CHAFT_UPDATE_FEED_URL", "http://untrusted.example.com/feed.json");
    UpdateController updater;
    const auto target = updater.releaseTarget();
    const auto channel = updater.releaseChannel();
    const QJsonObject validEntry{
        {QStringLiteral("version"), QStringLiteral("9.9.9")},
        {QStringLiteral("signingStatus"), QStringLiteral("notarized")},
        {QStringLiteral("downloadUrl"),
         QStringLiteral("https://chaft.ai/releases/download/v9.9.9/Chaft.dmg")},
    };
    const auto payload =
        QJsonDocument(QJsonObject{
                          {QStringLiteral("schemaVersion"), 1},
                          {QStringLiteral("channel"), channel},
                          {QStringLiteral("targets"),
                           QJsonObject{{target, validEntry}}}})
            .toJson(QJsonDocument::Compact);
    QString parseError;
    QVERIFY(updater.applyUpdateFeedPayload(payload, &parseError));
    QVERIFY(updater.updateAvailable());

    updater.checkForUpdates();
    QVERIFY(!updater.checking());
    QVERIFY(!updater.updateAvailable());
    QVERIFY(updater.latestVersion().isEmpty());
    QVERIFY(updater.latestDownloadUrl().isEmpty());

    if (prevOverride.isEmpty()) {
      qunsetenv("CHAFT_UPDATE_FEED_URL");
    } else {
      qputenv("CHAFT_UPDATE_FEED_URL", prevOverride.toUtf8());
    }
  }

  void replaceTargetWithStagedFileEdgeCases() {
    QTemporaryDir tempDir;
    QVERIFY(tempDir.isValid());
    const QDir dir(tempDir.path());

    // 1. Long filename near NAME_MAX does not overflow with suffix
    const QString longName = QString(240, QLatin1Char('a')) + QStringLiteral(".json");
    const QString targetPath = dir.filePath(longName);
    const QString stagedPath = dir.filePath(QStringLiteral(".chaft-export-abc12345.tmp"));
    {
      QFile existing(targetPath);
      QVERIFY(existing.open(QIODevice::WriteOnly));
      existing.write("old");
    }
    {
      QFile staged(stagedPath);
      QVERIFY(staged.open(QIODevice::WriteOnly));
      staged.write("new");
    }
    QString err;
    QVERIFY(replaceTargetWithStagedFile(stagedPath, targetPath,
                                        QStringLiteral("abc12345"), &err));
    QVERIFY(err.isEmpty());
    {
      QFile readBack(targetPath);
      QVERIFY(readBack.open(QIODevice::ReadOnly));
      QCOMPARE(readBack.readAll(), QByteArray("new"));
    }

    // 2. stagedPath == targetPath is a safe no-op
    QVERIFY(replaceTargetWithStagedFile(targetPath, targetPath,
                                        QStringLiteral("deadbeef"), &err));
    QVERIFY(QFileInfo::exists(targetPath));

    // 3. Pre-existing unrelated backup with matching token is never overwritten
    const QString conflictingBak =
        dir.filePath(QStringLiteral(".chaft-export-deadbeef.bak"));
    {
      QFile bak(conflictingBak);
      QVERIFY(bak.open(QIODevice::WriteOnly));
      bak.write("unrelated");
    }
    const QString stagedPath2 = dir.filePath(QStringLiteral(".chaft-export-deadbeef.tmp"));
    {
      QFile staged(stagedPath2);
      QVERIFY(staged.open(QIODevice::WriteOnly));
      staged.write("newer");
    }
    QVERIFY(replaceTargetWithStagedFile(stagedPath2, targetPath,
                                        QStringLiteral("deadbeef"), &err));
    {
      QFile bakRead(conflictingBak);
      QVERIFY(bakRead.open(QIODevice::ReadOnly));
      QCOMPARE(bakRead.readAll(), QByteArray("unrelated"));
    }

    // 4. Dangling symlink target is safely replaced
    const QString symlinkTarget = dir.filePath(QStringLiteral("dangling.json"));
    QVERIFY(QFile::link(dir.filePath(QStringLiteral("nonexistent-target.json")),
                        symlinkTarget));
    const QString stagedPath3 = dir.filePath(QStringLiteral(".chaft-export-11223344.tmp"));
    {
      QFile staged(stagedPath3);
      QVERIFY(staged.open(QIODevice::WriteOnly));
      staged.write("from-symlink");
    }
    QVERIFY(replaceTargetWithStagedFile(stagedPath3, symlinkTarget,
                                        QStringLiteral("11223344"), &err));
    QVERIFY(!QFileInfo(symlinkTarget).isSymLink());
    {
      QFile readSym(symlinkTarget);
      QVERIFY(readSym.open(QIODevice::ReadOnly));
      QCOMPARE(readSym.readAll(), QByteArray("from-symlink"));
    }
  }
};

QTEST_MAIN(DesktopCoreTests)
#include "tst_DesktopCore.moc"
