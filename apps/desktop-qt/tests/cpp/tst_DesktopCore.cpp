#include "async/RuntimeExecutor.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "models/TimelineListModel.h"
#include "updates/UpdateController.h"
#include "validation/PeerEndpointValidation.h"

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest/QtTest>

#include <atomic>
#include <cstring>

using namespace chaft::desktop;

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

    QVERIFY(saveDesktopConfig(
        tempDir.path(), QStringLiteral("wrk_updated"),
        QStringLiteral("direct+tcp://127.0.0.1:4100"), {}, {}, true,
        QStringLiteral("midnight"), QStringLiteral("manual"),
        QStringLiteral("midnight"), QStringLiteral("paper"), false, false, true,
        true, false, true, {}, {}, {}, {}, {}));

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

  void ffiStringPtrFreesExactlyOnceAndSecureWipes() {
    gFreedCount = 0;
    const char *sample = "hello-ffi";
    char *heapBuf = new char[std::strlen(sample) + 1];
    std::strcpy(heapBuf, sample);

    QString err;
    const auto bytes = takeFfiString(heapBuf, mockFreeString, &err);
    QCOMPARE(bytes, QByteArray("hello-ffi"));
    QVERIFY(err.isEmpty());
    QCOMPARE(gFreedCount, 1);

    QString secret = QStringLiteral("top-secret-passphrase");
    secureWipeString(secret);
    QVERIFY(secret.isEmpty());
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

    UpdateController updater;
    const auto target = updater.releaseTarget();
    const QJsonObject feed{
        {QStringLiteral("schemaVersion"), 1},
        {QStringLiteral("channel"), QStringLiteral("canary")},
        {QStringLiteral("targets"),
         QJsonObject{
             {target,
              QJsonObject{
                  {QStringLiteral("version"), QStringLiteral("9.9.9")},
                  {QStringLiteral("signingStatus"),
                   QStringLiteral("notarized")},
                  {QStringLiteral("downloadUrl"),
                   QStringLiteral("https://chaft.ai/releases/download/v9.9.9/Chaft.dmg")},
                  {QStringLiteral("releasePageUrl"),
                   QStringLiteral("https://chaft.ai/releases")},
                  {QStringLiteral("sha256"),
                   QStringLiteral("deadbeef")},
              }},
         }},
    };
    QString parseError;
    QVERIFY(updater.applyUpdateFeedPayload(
        QJsonDocument(feed).toJson(QJsonDocument::Compact), &parseError));
    QVERIFY(parseError.isEmpty());
    QVERIFY(updater.updateAvailable());
    QCOMPARE(updater.latestVersion(), QStringLiteral("9.9.9"));
    QCOMPARE(updater.latestSigningStatus(), QStringLiteral("notarized"));
  }
};

QTEST_MAIN(DesktopCoreTests)
#include "tst_DesktopCore.moc"
