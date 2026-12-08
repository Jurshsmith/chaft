#include "updates/UpdateController.h"
#include "updates/UpdateStateStore.h"
#if defined(Q_OS_MACOS)
#include "updates/MacBundleUpdater.h"
#endif
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiTypes.h"

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLibrary>
#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QUuid>
#include <QtTest/QtTest>

namespace {

using chaft::desktop::FreeStringFn;
using chaft::desktop::UpdateController;
using chaft::desktop::UpdateStateSnapshot;
using chaft::desktop::VerifyUpdateFeedV2ResultJsonFn;
using chaft::desktop::loadUpdateState;
using chaft::desktop::saveUpdateState;
using chaft::desktop::updateInstallResultPath;

struct SignedTestFixtures {
  QByteArray trustStore;
  QByteArray available;
  QByteArray cve;
  QByteArray deprecated;
  QByteArray osUnsupported;
  QByteArray rolloutZero;
};

SignedTestFixtures buildPublicSignedFixtures() {
  // Public-key-only Ed25519 test vectors signed over chaft.signed-update-feed.v2.
  // Delegation notBefore=1799900000 (+30d), feeds publishedAt=1799971200,
  // deprecated sunsetAt=1800014400. Contains zero private keys.
  QFile file(QStringLiteral(CHAFT_TEST_FIXTURES_PATH));
  if (!file.open(QIODevice::ReadOnly)) {
    qFatal("Unable to open CHAFT_TEST_FIXTURES_PATH");
  }
  const auto root = QJsonDocument::fromJson(file.readAll()).object();
  auto compact = [&root](const QString &key) {
    return QJsonDocument(root.value(key).toObject())
        .toJson(QJsonDocument::Compact);
  };
  return {
      compact(QStringLiteral("trustStore")),
      compact(QStringLiteral("available")),
      compact(QStringLiteral("cve")),
      compact(QStringLiteral("deprecated")),
      compact(QStringLiteral("os_unsupported")),
      compact(QStringLiteral("rollout_zero")),
  };
}

} // namespace

class UpdateLifecycleTests : public QObject {
  Q_OBJECT

private slots:
  void updateStateStorePersistsMonotonicWatermarkAndStableBucket() {
    QTemporaryDir temp;
    QVERIFY(temp.isValid());

    const auto initial = loadUpdateState(temp.path());
    QVERIFY(!initial.installBucket.isEmpty());
    QCOMPARE(initial.minSeenDelegationVersion, quint64{0});
    QCOMPARE(initial.minSeenFeedSequence, quint64{0});

    UpdateStateSnapshot highWater = initial;
    highWater.minSeenDelegationVersion = 3;
    highWater.minSeenFeedSequence = 42;
    highWater.snoozedVersion = QStringLiteral("0.2.0");
    highWater.lastCheckedUnixSecs = 1800000000;
    highWater.lastVerifiedState = QStringLiteral("update_available");
    highWater.lastVerifiedVersion = QStringLiteral("0.2.0");
    QVERIFY(saveUpdateState(temp.path(), highWater));

    const auto reloaded = loadUpdateState(temp.path());
    QCOMPARE(reloaded.installBucket, initial.installBucket);
    QCOMPARE(reloaded.minSeenDelegationVersion, quint64{3});
    QCOMPARE(reloaded.minSeenFeedSequence, quint64{42});
    QCOMPARE(reloaded.snoozedVersion, QStringLiteral("0.2.0"));

    // Writing a lower watermark must never regress persisted delegation/sequence floors.
    UpdateStateSnapshot stale = reloaded;
    stale.minSeenDelegationVersion = 1;
    stale.minSeenFeedSequence = 5;
    QVERIFY(saveUpdateState(temp.path(), stale));

    const auto afterStaleWrite = loadUpdateState(temp.path());
    QCOMPARE(afterStaleWrite.minSeenDelegationVersion, quint64{3});
    QCOMPARE(afterStaleWrite.minSeenFeedSequence, quint64{42});
  }

  void updateControllerVerifiesSignedV2FeedViaRealFfiAndEnforcesPolicyStates() {
    QStringList ffiCandidates;
#ifdef CHAFT_TEST_FFI_LIBRARY_PATH
    ffiCandidates << QStringLiteral(CHAFT_TEST_FFI_LIBRARY_PATH);
#endif
    ffiCandidates << chaft::desktop::ffiLibraryCandidates();

    QLibrary ffiLib;
    VerifyUpdateFeedV2ResultJsonFn verifyFn = nullptr;
    FreeStringFn freeFn = nullptr;
    for (const auto &candidate : ffiCandidates) {
      if (candidate.trimmed().isEmpty()) {
        continue;
      }
      ffiLib.setFileName(candidate);
      if (!ffiLib.load()) {
        continue;
      }
      verifyFn = reinterpret_cast<VerifyUpdateFeedV2ResultJsonFn>(
          ffiLib.resolve("chaft_verify_update_feed_v2_result_json"));
      freeFn = reinterpret_cast<FreeStringFn>(ffiLib.resolve("chaft_string_free"));
      if (verifyFn != nullptr && freeFn != nullptr) {
        break;
      }
      verifyFn = nullptr;
      freeFn = nullptr;
      ffiLib.unload();
    }
    QVERIFY2(verifyFn != nullptr && freeFn != nullptr,
             "Real libchaft_ffi library with chaft_verify_update_feed_v2_result_json must load");

    const auto fixtures = buildPublicSignedFixtures();
    QTemporaryDir stateDir;
    QVERIFY(stateDir.isValid());

    UpdateController updater;
    if (updater.releaseChannel() != QStringLiteral("canary")) {
      QSKIP("Signed fixtures target the default canary channel build");
    }
    updater.setRuntimeDir(stateDir.path());
    updater.setTrustStoreJson(fixtures.trustStore);
    updater.setNowUnixSecsOverride(1800000000);
    updater.setCurrentOsVersionOverride(QStringLiteral("14.5"));
    updater.setFeedVerifier([verifyFn, freeFn](const QString &requestJson) {
      const auto utf8 = requestJson.toUtf8();
      char *raw = verifyFn(utf8.constData());
      QString err;
      return chaft::desktop::takeFfiString(raw, freeFn, &err);
    });

    // 1. Unsigned feeds must fail closed once active roots are configured.
    QString err;
    const QByteArray unsignedV2 = QJsonDocument(QJsonObject{
                                                    {QStringLiteral("schemaVersion"), 2},
                                                    {QStringLiteral("feedType"), QStringLiteral("chaft.update-feed.v2")},
                                                    {QStringLiteral("channel"), QStringLiteral("canary")},
                                                    {QStringLiteral("targets"), QJsonObject{}},
                                                })
                                      .toJson(QJsonDocument::Compact);
    QVERIFY(!updater.applyUpdateFeedPayload(unsignedV2, &err));
    QVERIFY(err.contains(QStringLiteral("signed")));

    // 2. Tampered Ed25519 signature must be rejected.
    err.clear();
    auto tamperedObj = QJsonDocument::fromJson(fixtures.available).object();
    tamperedObj.insert(QStringLiteral("signatureBase64"),
                       QByteArray(64, '\x01').toBase64().constData());
    QVERIFY(!updater.applyUpdateFeedPayload(
        QJsonDocument(tamperedObj).toJson(QJsonDocument::Compact), &err));
    QVERIFY(!err.isEmpty());

    // 3. Valid signed feed (sequence 5) transitions to update_available and supports snooze.
    err.clear();
    QVERIFY2(updater.applyUpdateFeedPayload(fixtures.available, &err), qPrintable(err));
    QVERIFY(updater.feedSignatureVerified());
    QVERIFY(updater.updateAvailable());
    QVERIFY(!updater.updateRequired());
    QVERIFY(!updater.syncBlocked());
    QCOMPARE(updater.policyState(), QStringLiteral("update_available"));
    QCOMPARE(updater.latestVersion(), QStringLiteral("9.9.9"));
    QVERIFY(!updater.snoozed());
    updater.snoozeCurrentUpdate();
    QVERIFY(updater.snoozed());

    // 4. Signed CVE revocation (sequence 6, blockSync=true) -> security_required + syncBlocked.
    err.clear();
    QVERIFY2(updater.applyUpdateFeedPayload(fixtures.cve, &err), qPrintable(err));
    QCOMPARE(updater.policyState(), QStringLiteral("security_required"));
    QCOMPARE(updater.policySeverity(), QStringLiteral("critical"));
    QVERIFY(updater.updateRequired());
    QVERIFY(updater.syncBlocked());
    QCOMPARE(updater.policyCve(), QStringLiteral("CVE-2027-0001"));
    QCOMPARE(updater.policyAdvisoryUrl(),
             QStringLiteral("https://chaft.ai/security/advisories/0001"));
    QVERIFY(!updater.snoozed());

    // Offline restart on the same un-upgraded version must preserve security enforcement & sync block.
    {
      UpdateController restartedUpdater;
      restartedUpdater.setRuntimeDir(stateDir.path());
      QCOMPARE(restartedUpdater.policyState(), QStringLiteral("security_required"));
      QVERIFY(restartedUpdater.updateRequired());
      QVERIFY(restartedUpdater.syncBlocked());
      QCOMPARE(restartedUpdater.policyCve(), QStringLiteral("CVE-2027-0001"));
      QCOMPARE(restartedUpdater.policyAdvisoryUrl(),
               QStringLiteral("https://chaft.ai/security/advisories/0001"));
    }

    // maxNumericBundleVersion prevents bundle downgrade below running binary.
    QCOMPARE(UpdateController::maxNumericBundleVersion(
                 QStringLiteral("100900"), QStringLiteral("100008")),
             QStringLiteral("100900"));
    QCOMPARE(UpdateController::maxNumericBundleVersion(
                 QStringLiteral("100900"), QStringLiteral("")),
             QStringLiteral("100900"));

    // Cancelling update download clears error and emits stateChanged.
    {
      QSignalSpy spy(&updater, &UpdateController::stateChanged);
      updater.cancelUpdateDownload();
      QCOMPARE(spy.count(), 1);
      QVERIFY(!updater.updateImageError());
      QCOMPARE(updater.updateImageStatus(),
               QStringLiteral("Update download cancelled."));
    }

    // 5. Anti-rollback: sequence 5 after seeing sequence 6 must be rejected!
    err.clear();
    QVERIFY(!updater.applyUpdateFeedPayload(fixtures.available, &err));
    QVERIFY(err.contains(QStringLiteral("rolled back")));
    // Prior required/blocked security state must remain intact on rejected feed.
    QVERIFY(updater.updateRequired());
    QVERIFY(updater.syncBlocked());

    // 6. Deprecation rule (sequence 7): deprecated before sunsetAt, sunset_required after sunsetAt.
    updater.setNowUnixSecsOverride(1800000000); // Before 2027-01-15T12:00:00Z (1800014400)
    err.clear();
    QVERIFY2(updater.applyUpdateFeedPayload(fixtures.deprecated, &err), qPrintable(err));
    QCOMPARE(updater.policyState(), QStringLiteral("deprecated"));
    QVERIFY(!updater.updateRequired());
    QVERIFY(!updater.syncBlocked());

    updater.setNowUnixSecsOverride(1800020000); // After sunsetAt
    err.clear();
    QVERIFY2(updater.applyUpdateFeedPayload(fixtures.deprecated, &err), qPrintable(err));
    QCOMPARE(updater.policyState(), QStringLiteral("sunset_required"));
    QVERIFY(updater.updateRequired());

    // 7. Unsupported OS (sequence 8): minimumOsVersion 99.0 vs macOS 14.5 -> os_unsupported.
    updater.setNowUnixSecsOverride(1800000000);
    err.clear();
    QVERIFY2(updater.applyUpdateFeedPayload(fixtures.osUnsupported, &err), qPrintable(err));
    QCOMPARE(updater.policyState(), QStringLiteral("os_unsupported"));
    QVERIFY(!updater.updateAvailable());

    // 8. Rollout 0% (sequence 9) -> rollout_deferred.
    err.clear();
    QVERIFY2(updater.applyUpdateFeedPayload(fixtures.rolloutZero, &err), qPrintable(err));
    QCOMPARE(updater.policyState(), QStringLiteral("rollout_deferred"));
    QVERIFY(!updater.updateAvailable());
  }

  void macInstallContextDetectsHomebrewTranslocationAndWritableBundle() {
#if defined(Q_OS_MACOS)
    QTemporaryDir temp;
    QVERIFY(temp.isValid());

    const auto caskApp = QStringLiteral("/opt/homebrew/Caskroom/chaft/0.1.0/Chaft.app/Contents/MacOS/Chaft");
    QCOMPARE(chaft::desktop::detectMacInstallContext(caskApp).mode,
             QStringLiteral("homebrew"));

    const auto intelCaskApp = QStringLiteral("/usr/local/Caskroom/chaft/0.1.0/Chaft.app/Contents/MacOS/Chaft");
    QCOMPARE(chaft::desktop::detectMacInstallContext(intelCaskApp).mode,
             QStringLiteral("homebrew"));

    // Symlink in ~/Applications pointing into Homebrew Caskroom must also detect homebrew.
    const QString fakeCaskBinDir = temp.path() + QStringLiteral("/opt/homebrew/Caskroom/chaft/0.1.0/Chaft.app/Contents/MacOS");
    QVERIFY(QDir().mkpath(fakeCaskBinDir));
    const QString realCaskBin = fakeCaskBinDir + QStringLiteral("/Chaft");
    QFile realFile(realCaskBin);
    QVERIFY(realFile.open(QIODevice::WriteOnly));
    realFile.close();
    const QString symlinkAppDir = temp.path() + QStringLiteral("/Applications/Chaft.app/Contents/MacOS");
    QVERIFY(QDir().mkpath(symlinkAppDir));
    const QString symlinkBin = symlinkAppDir + QStringLiteral("/Chaft");
    QVERIFY(QFile::link(realCaskBin, symlinkBin));
    QCOMPARE(chaft::desktop::detectMacInstallContext(symlinkBin).mode,
             QStringLiteral("homebrew"));

    const auto translocated = QStringLiteral(
        "/private/var/folders/xx/yy/T/AppTranslocation/1234/d/Chaft.app/Contents/MacOS/Chaft");
    QCOMPARE(chaft::desktop::detectMacInstallContext(translocated).mode,
             QStringLiteral("manual_dmg"));

    const auto dmgVolume = QStringLiteral("/Volumes/Chaft/Chaft.app/Contents/MacOS/Chaft");
    QCOMPARE(chaft::desktop::detectMacInstallContext(dmgVolume).mode,
             QStringLiteral("manual_dmg"));

    // Writable .app bundle with executable ChaftUpdateHelper -> atomic_bundle.
    const QString writableBundle = temp.path() + QStringLiteral("/Writable/Chaft.app");
    const QString writableMacOs = writableBundle + QStringLiteral("/Contents/MacOS");
    QVERIFY(QDir().mkpath(writableMacOs));
    const QString writableBin = writableMacOs + QStringLiteral("/Chaft");
    const QString writableHelper = writableMacOs + QStringLiteral("/ChaftUpdateHelper");
    {
      QFile f1(writableBin);
      QVERIFY(f1.open(QIODevice::WriteOnly));
      QFile f2(writableHelper);
      QVERIFY(f2.open(QIODevice::WriteOnly));
      QVERIFY(f2.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));
    }
    const auto writableCtx = chaft::desktop::detectMacInstallContext(writableBin);
    QCOMPARE(writableCtx.mode, QStringLiteral("atomic_bundle"));
    QCOMPARE(writableCtx.helperPath,
             QFileInfo(writableHelper).canonicalFilePath());
#endif
  }

  void helperOutcomeIsVisibleAcrossRestartUntilDismissed() {
    QTemporaryDir temp;
    QVERIFY(temp.isValid());
    UpdateController current;
    UpdateStateSnapshot state;
    state.enforcedForVersion = current.currentVersion();
    state.enforcedState = QStringLiteral("security_required");
    state.enforcedSyncBlocked = true;
    state.installAttemptId = QUuid::createUuid().toString(QUuid::WithoutBraces);
    state.installAttemptVersion = QStringLiteral("9.9.9");
    state.installAttemptStartedAt = QDateTime::currentSecsSinceEpoch();
    QVERIFY(saveUpdateState(temp.path(), state));

    const auto path = updateInstallResultPath(temp.path(), state.installAttemptId);
    QVERIFY(!path.isEmpty());
    {
      QFile result(path);
      QVERIFY(result.open(QIODevice::WriteOnly));
      QCOMPARE(result.write("replace_failed"), 14);
    }
    const auto restarted = [&temp] {
      auto updater = std::make_unique<UpdateController>();
      updater->setRuntimeDir(temp.path());
      return updater;
    };
    auto before = restarted();
    QVERIFY(before->updateRequired());
    QVERIFY(before->syncBlocked());
    QVERIFY(before->updateInstallResultError());
    QVERIFY(before->updateInstallResult().contains(QStringLiteral("could not replace")));
    auto after = restarted();
    QCOMPARE(before->updateInstallResult(), after->updateInstallResult());
    after->dismissUpdateInstallResult();
    auto dismissed = restarted();
    QVERIFY(dismissed->updateInstallResult().isEmpty());
    QVERIFY(dismissed->updateRequired());
    QVERIFY(!QFile::exists(path));

    state.installAttemptId = QUuid::createUuid().toString(QUuid::WithoutBraces);
    state.installAttemptVersion = current.currentVersion();
    QVERIFY(saveUpdateState(temp.path(), state));
    {
      QFile result(updateInstallResultPath(temp.path(), state.installAttemptId));
      QVERIFY(result.open(QIODevice::WriteOnly));
      QCOMPARE(result.write("relaunch_failed"), 15);
    }
    auto updated = restarted();
    QVERIFY(!updated->updateInstallResultError());
    QVERIFY(updated->updateInstallResult().contains(QStringLiteral("automatic restart")));
  }

  void macUpdateHelperPerformsAtomicBundleSwapAndValidation() {
#if defined(Q_OS_MACOS) && defined(CHAFT_TEST_UPDATE_HELPER_PATH)
    const QString helperPath = QStringLiteral(CHAFT_TEST_UPDATE_HELPER_PATH);
    QVERIFY2(QFileInfo(helperPath).isExecutable(), "ChaftUpdateHelper binary must exist");

    QTemporaryDir temp;
    QVERIFY(temp.isValid());
    const QString targetApp = temp.filePath(QStringLiteral("Chaft.app"));
    const QString stagingDir = temp.filePath(QStringLiteral(".Chaft-update-stage"));
    const QString stagedApp = stagingDir + QStringLiteral("/Chaft.app");
    const QString backupApp = temp.filePath(QStringLiteral(".Chaft-backup.app"));
    const QString resultPath = updateInstallResultPath(
        temp.path(), QUuid::createUuid().toString(QUuid::WithoutBraces));
    QVERIFY(QDir().mkpath(targetApp + QStringLiteral("/Contents/MacOS")));
    QVERIFY(QDir().mkpath(stagedApp + QStringLiteral("/Contents/MacOS")));

    {
      QFile oldMarker(targetApp + QStringLiteral("/Contents/old.txt"));
      QVERIFY(oldMarker.open(QIODevice::WriteOnly));
      oldMarker.write("v1");
      QFile newMarker(stagedApp + QStringLiteral("/Contents/new.txt"));
      QVERIFY(newMarker.open(QIODevice::WriteOnly));
      newMarker.write("v2");
    }

    // 1. Reject relative path without modifying target.app.
    QProcess badProc;
    badProc.start(helperPath, {
                                  QStringLiteral("--parent-pid"),
                                  QStringLiteral("9999999"),
                                  QStringLiteral("--target-app"),
                                  QStringLiteral("relative/Chaft.app"),
                                  QStringLiteral("--staged-app"),
                                  stagedApp,
                                  QStringLiteral("--backup-app"),
                                  backupApp,
                                  QStringLiteral("--result"),
                                  resultPath,
                              });
    QVERIFY(badProc.waitForFinished(5000));
    QVERIFY(badProc.exitCode() != 0);
    QVERIFY(QFileInfo::exists(targetApp + QStringLiteral("/Contents/old.txt")));
    {
      QFile result(resultPath);
      QVERIFY(result.open(QIODevice::ReadOnly));
      QCOMPARE(result.readAll(), QByteArray("invalid_paths"));
    }

    // 2. Spawn short-lived child process, let helper wait for exit and swap bundles atomically.
    QProcess sleeper;
    sleeper.start(QStringLiteral("/bin/sleep"), {QStringLiteral("0.2")});
    QVERIFY(sleeper.waitForStarted(2000));
    const qint64 pid = sleeper.processId();
    QVERIFY(pid > 1);

    QProcess swapProc;
    swapProc.start(helperPath, {
                                   QStringLiteral("--parent-pid"),
                                   QString::number(pid),
                                   QStringLiteral("--target-app"),
                                   targetApp,
                                   QStringLiteral("--staged-app"),
                                   stagedApp,
                                   QStringLiteral("--backup-app"),
                                   backupApp,
                                   QStringLiteral("--staging-dir"),
                                   stagingDir,
                                   QStringLiteral("--wait-timeout-ms"),
                                   QStringLiteral("10000"),
                                   QStringLiteral("--result"),
                                   resultPath,
                               });
    QVERIFY(sleeper.waitForFinished(5000));
    QVERIFY(swapProc.waitForFinished(5000));
    QCOMPARE(swapProc.exitStatus(), QProcess::NormalExit);
    QCOMPARE(swapProc.exitCode(), 0);
    QVERIFY(!QFileInfo::exists(targetApp + QStringLiteral("/Contents/old.txt")));
    QVERIFY(QFileInfo::exists(targetApp + QStringLiteral("/Contents/new.txt")));
    QVERIFY(!QFileInfo::exists(backupApp));
    QVERIFY(!QFileInfo::exists(stagingDir));
    {
      QFile result(resultPath);
      QVERIFY(result.open(QIODevice::ReadOnly));
      QCOMPARE(result.readAll(), QByteArray("installed"));
    }

    // A running parent is left untouched when it does not exit in time.
    QVERIFY(QDir().mkpath(stagedApp));
    QProcess timeoutProc;
    timeoutProc.start(helperPath, {
        QStringLiteral("--parent-pid"),
        QString::number(QCoreApplication::applicationPid()),
        QStringLiteral("--target-app"), targetApp,
        QStringLiteral("--staged-app"), stagedApp,
        QStringLiteral("--backup-app"), backupApp,
        QStringLiteral("--wait-timeout-ms"), QStringLiteral("100"),
        QStringLiteral("--result"), resultPath,
    });
    QVERIFY(timeoutProc.waitForFinished(5000));
    QCOMPARE(timeoutProc.exitCode(), 3);
    QVERIFY(QFileInfo::exists(targetApp + QStringLiteral("/Contents/new.txt")));
    QFile result(resultPath);
    QVERIFY(result.open(QIODevice::ReadOnly));
    QCOMPARE(result.readAll(), QByteArray("shutdown_timeout"));
#endif
  }
};

QTEST_MAIN(UpdateLifecycleTests)

#include "tst_UpdateLifecycle.moc"
