#include "controller/ChaftController.h"

#include "access/AccessPayloadHelpers.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "validation/PeerEndpointValidation.h"

#include <QClipboard>
#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QMetaObject>
#include <QMutexLocker>
#include <QPointer>
#include <QSaveFile>
#include <QScopeGuard>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <utility>

namespace chaft::desktop {

void ChaftController::runWorkspaceStorageHealthRefresh(quint64 generation,
                                        const QString &workspaceId) {
    const QPointer<ChaftController> guard(this);
    const auto healthFn = m_workspaceStorageHealthJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    m_executor.submit([guard, healthFn, freeString, runtimeDir,
                                    identityFile, workspaceId, generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = healthFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, workspaceId, generation]() {
            if (guard.isNull()) {
              return;
            }
            if (generation != guard->m_workspaceStorageHealthGeneration ||
                guard->m_workspaceId != workspaceId) {
              return;
            }

            if (value.isEmpty()) {
              guard->handleRuntimeUnlockFailure(error);
              QVariantMap health;
              health.insert(QStringLiteral("workspaceId"), workspaceId);
              if (!error.isEmpty()) {
                health.insert(QStringLiteral("error"),
                              friendlyRuntimeStatusText(error));
              }
              guard->setWorkspaceStorageHealth(health);
              return;
            }

            guard->setWorkspaceStorageHealth(value.toVariantMap());
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceStorageMetadataRepair() {
    const auto operationId = beginSyncOperation();
    const auto generation = ++m_workspaceStorageHealthGeneration;
    const QPointer<ChaftController> guard(this);
    const auto repairFn = m_repairWorkspaceStorageMetadataJson;
    const auto healthFn = m_workspaceStorageHealthJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, repairFn, healthFn, freeString,
                                    runtimeDir, identityFile, workspaceId,
                                    generation, operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = repairFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      QJsonObject healthValue;
      QString healthError;
      if (!value.isEmpty() && healthFn != nullptr) {
        const auto healthJson =
            takeFfiString(healthFn(runtimeDirBytes.constData(),
                                   identityFileBytes.isEmpty()
                                       ? nullptr
                                       : identityFileBytes.constData(),
                                   workspaceIdBytes.constData()),
                          freeString, &healthError);
        if (healthError.isEmpty()) {
          healthValue = resultValueFromJson(healthJson, &healthError);
        }
      }

      const auto repairedCount =
          jsonCountOrArraySize(value, QStringLiteral("repairedMetadataCount"),
                               QStringLiteral("repairedMetadataEventIds"));
      const auto promotedCount = jsonCountOrArraySize(
          value, QStringLiteral("promotedServableMetadataCount"),
          QStringLiteral("promotedServableEventIds"));
      const auto clearedCount = jsonCountOrArraySize(
          value, QStringLiteral("clearedUnservableMetadataCount"),
          QStringLiteral("clearedUnservableEventIds"));
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, healthValue, error, healthError, workspaceId,
           generation, repairedCount, promotedCount, clearedCount,
           operationId]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, operationId]() {
                  if (!guard.isNull()) {
                    guard->finishSyncOperation(operationId);
                  }
                });
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(QStringLiteral(
                  "history fixed after switching workspaces"));
              return;
            }
            if (value.isEmpty()) {
              guard->handleRuntimeUnlockFailure(error);
              QVariantMap health;
              health.insert(QStringLiteral("workspaceId"), workspaceId);
              if (!error.isEmpty()) {
                health.insert(QStringLiteral("error"), error);
              }
              guard->setWorkspaceStorageHealth(health);
              guard->setSyncStatus(error);
              return;
            }

            if (generation == guard->m_workspaceStorageHealthGeneration) {
              if (!healthValue.isEmpty()) {
                guard->setWorkspaceStorageHealth(healthValue.toVariantMap());
              } else if (!healthError.isEmpty()) {
                QVariantMap health;
                health.insert(QStringLiteral("workspaceId"), workspaceId);
                health.insert(QStringLiteral("error"), healthError);
                guard->setWorkspaceStorageHealth(health);
              }
            }

            guard->setSyncStatus(
                QStringLiteral(
                    "fixed %1 history issue(s), restored %2, cleared %3")
                    .arg(repairedCount)
                    .arg(promotedCount)
                    .arg(clearedCount));
            guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runStoreSnapshotHydration(quint64 generation,
                                 const QString &workspaceId) {
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_storeSnapshotJson;
    const auto snapshotLatestFn = m_storeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto eventStorePath = m_eventStorePath;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, snapshotFn, snapshotLatestFn,
                                    freeString, eventStorePath, workspaceId,
                                    generation, timelineLimit]() {
      const auto eventStorePathBytes = eventStorePath.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw =
          snapshotLatestFn != nullptr
              ? snapshotLatestFn(eventStorePathBytes.constData(),
                                 workspaceIdBytes.constData(), timelineLimit)
              : snapshotFn(eventStorePathBytes.constData(),
                           workspaceIdBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, workspaceId, generation]() {
            if (guard.isNull()) {
              return;
            }
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration ||
                guard->m_workspaceId != workspaceId) {
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            guard->applyRuntimeSnapshot(value, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("local history preview"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runStoreTimelinePageLoad(qulonglong timelineStart,
                                qulonglong timelineCount, quint64 generation) {
    const auto operationId = beginTimelineLoad();
    const auto runtimeWriteGeneration = m_runtimeWriteGeneration;
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_storeSnapshotWindowJson;
    const auto freeString = m_freeString;
    const auto eventStorePath = m_eventStorePath;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, snapshotFn, freeString,
                                    eventStorePath, workspaceId, timelineStart,
                                    timelineCount, generation,
                                    runtimeWriteGeneration, operationId]() {
      const auto eventStorePathBytes = eventStorePath.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = snapshotFn(eventStorePathBytes.constData(),
                             workspaceIdBytes.constData(),
                             static_cast<std::size_t>(timelineStart),
                             static_cast<std::size_t>(timelineCount));

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, workspaceId, generation,
           runtimeWriteGeneration, operationId]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, operationId]() {
                  if (!guard.isNull()) {
                    guard->finishTimelineLoad(operationId);
                  }
                });
            if (guard->m_timelinePageGeneration != generation ||
                guard->m_runtimeWriteGeneration != runtimeWriteGeneration) {
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(QStringLiteral(
                  "history loaded after switching workspaces"));
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            const auto timelineCount =
                value.value(QStringLiteral("timeline")).toArray().size();
            guard->mergeTimelineWindow(value.toVariantMap());
            guard->setSyncStatus(
                QStringLiteral("loaded %1 older %2")
                    .arg(timelineCount)
                    .arg(timelineCount == 1 ? QStringLiteral("message")
                                            : QStringLiteral("messages")));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runRuntimeSnapshotRefresh(quint64 generation, bool updateStatus) {
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto channelSnapshotLatestFn = m_runtimeChannelSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineChannelId =
        m_workspaceSnapshot.value(QStringLiteral("timelineChannelId"))
            .toString()
            .trimmed();
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, snapshotFn, snapshotLatestFn,
                                    channelSnapshotLatestFn, freeString,
                                    runtimeDir, identityFile, workspaceId,
                                    timelineChannelId, generation, updateStatus,
                                    timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto timelineChannelIdBytes = timelineChannelId.toUtf8();
          QString error;
          const auto value = latestRuntimeSnapshotValuePreservingTimeline(
              snapshotFn, snapshotLatestFn, channelSnapshotLatestFn, freeString,
              runtimeDirBytes, identityFileBytes, workspaceIdBytes,
              timelineChannelIdBytes, timelineLimit, &error);

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, value, error, workspaceId, generation, updateStatus]() {
                if (guard.isNull()) {
                  return;
                }
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration ||
                    guard->m_workspaceId != workspaceId) {
                  return;
                }
                if (value.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }

                if (!guard->runtimeSnapshotMatchesCurrentView(value)) {
                  guard->applyRuntimeSnapshot(value, updateStatus);
                } else if (updateStatus) {
                  guard->setSyncStatus(QStringLiteral("messages ready"));
                }
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runRuntimeSnapshotReconcile(quint64 runtimeWriteGeneration,
                                   quint64 workspaceSnapshotRevision,
                                   quint64 operationId) {
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto channelSnapshotLatestFn = m_runtimeChannelSnapshotLatestJson;
    const auto reconcileAccessFn = m_reconcileOpenMlsAccessJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto attemptAccessReconcile =
        reconcileAccessFn != nullptr &&
        shouldAttemptOpenMlsAccessReconcile(workspaceId);
    const auto timelineChannelId =
        m_workspaceSnapshot.value(QStringLiteral("timelineChannelId"))
            .toString()
            .trimmed();
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, snapshotFn, snapshotLatestFn, channelSnapshotLatestFn,
         reconcileAccessFn, freeString, runtimeDir, identityFile, workspaceId,
         timelineChannelId, timelineLimit, runtimeWriteGeneration,
         workspaceSnapshotRevision, operationId, attemptAccessReconcile]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto timelineChannelIdBytes = timelineChannelId.toUtf8();
          QString reconcileAccessError;
          if (attemptAccessReconcile) {
            const auto reconcileJson = takeFfiString(
                reconcileAccessFn(
                    runtimeDirBytes.constData(),
                    identityFileBytes.isEmpty()
                        ? nullptr
                        : identityFileBytes.constData(),
                    workspaceIdBytes.constData()),
                freeString, &reconcileAccessError);
            if (reconcileAccessError.isEmpty()) {
              QString resultError;
              resultValueFromJson(reconcileJson, &resultError);
              reconcileAccessError = resultError;
            }
          }
          QString error;
          const auto value = latestRuntimeSnapshotValuePreservingTimeline(
              snapshotFn, snapshotLatestFn, channelSnapshotLatestFn, freeString,
              runtimeDirBytes, identityFileBytes, workspaceIdBytes,
              timelineChannelIdBytes, timelineLimit, &error);

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, value, error, reconcileAccessError, workspaceId,
               runtimeWriteGeneration, workspaceSnapshotRevision,
               operationId, attemptAccessReconcile]() {
                if (guard.isNull()) {
                  return;
                }
                const auto current =
                    operationId ==
                        guard->m_runtimeSnapshotReconcileOperationGeneration &&
                    guard->m_workspaceId == workspaceId &&
                    guard->m_runtimeWriteGeneration == runtimeWriteGeneration &&
                    guard->m_workspaceSnapshotRevision ==
                        workspaceSnapshotRevision;
                const auto snapshotAccepted = current && !value.isEmpty();
                const auto accessRecovered =
                    current && attemptAccessReconcile &&
                    reconcileAccessError.isEmpty() &&
                    guard->m_openMlsAccessReconcileFailureCount > 0;
                qint64 accessRetryDelayMs = 0;
                if (current && attemptAccessReconcile) {
                  guard->m_lastOpenMlsAccessReconcileAttemptFinishedAtMs =
                      QDateTime::currentMSecsSinceEpoch();
                  if (reconcileAccessError.isEmpty()) {
                    guard->resetOpenMlsAccessReconcileBackoff();
                  } else {
                    accessRetryDelayMs =
                        guard->recordOpenMlsAccessReconcileFailure();
                  }
                }
                if (snapshotAccepted &&
                    !guard->runtimeSnapshotMatchesCurrentView(value)) {
                  guard->applyRuntimeSnapshot(value, false);
                }
                if (snapshotAccepted && !reconcileAccessError.isEmpty()) {
                  qWarning("Chaft private-room access maintenance failed: %s",
                           qPrintable(reconcileAccessError));
                  guard->setSyncStatus(QStringLiteral(
                      "Messages are up to date, but private-room access is "
                      "still catching up. Chaft will retry in about %1 "
                      "seconds.")
                                           .arg(std::max<qint64>(
                                               1, accessRetryDelayMs / 1000)));
                } else if (snapshotAccepted && accessRecovered) {
                  guard->setSyncStatus(QStringLiteral(
                      "Messages and private-room access are up to date."));
                } else if (current && !snapshotAccepted &&
                    operationId == guard->m_hostedStoreRefreshOperationId) {
                  const auto detail = friendlyRuntimeStatusText(error);
                  guard->setSyncStatus(
                      detail.isEmpty()
                          ? QStringLiteral(
                                "New updates arrived, but the conversation "
                                "could not refresh yet. Retrying.")
                          : detail);
                }
                guard->finishRuntimeSnapshotReconcile(operationId);
                guard->finishHostedStoreRefreshAttempt(operationId,
                                                       snapshotAccepted);
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runDeviceKeyPackagePublish(const QString &protocol,
                                  const QString &filePath, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto publishFn = m_publishDeviceKeyPackageJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, publishFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, protocol,
                                    filePath, generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto protocolBytes = protocol.toUtf8();
      const auto filePathBytes = filePath.toUtf8();
      char *raw = publishFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), protocolBytes.constData(),
          filePathBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!value.isEmpty()) {
        snapshotValue = latestRuntimeSnapshotValue(
            snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
            identityFileBytes, workspaceIdBytes, timelineLimit, &snapshotError);
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, snapshotValue, error, snapshotError, workspaceId,
           generation]() {
            if (guard.isNull()) {
              return;
            }
            guard->finishRuntimeWriteSnapshot(
                value, snapshotValue, error, snapshotError, workspaceId,
                generation, QStringLiteral("access details shared"),
                QStringLiteral("access details shared after switching workspaces"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runPeerEndpointPublish(const QString &endpointId,
                              const QString &endpoint, const QString &transport,
                              bool isBackupPeer, bool hasExpiresAtMs,
                              qint64 expiresAtMs, const QString &successStatus,
                              quint64 generation,
                              const QString &replicaStorageClass,
                              const QString &replicaRetentionHint) {
    QString metadataError;
    if (!validatePeerEndpointForPublish(endpointId, endpoint, transport,
                                        &metadataError)) {
      setSyncStatus(metadataError);
      return;
    }

    const QPointer<ChaftController> guard(this);
    const auto publishFn = m_publishPeerEndpointJson;
    const auto publishWithCapabilityFn =
        m_publishPeerEndpointWithReplicaCapabilityJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, publishFn, publishWithCapabilityFn,
                                    snapshotFn, snapshotLatestFn, freeString,
                                    runtimeDir, identityFile, workspaceId,
                                    endpointId, endpoint, transport,
                                    isBackupPeer, hasExpiresAtMs, expiresAtMs,
                                    successStatus, generation, timelineLimit,
                                    replicaStorageClass,
                                    replicaRetentionHint]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto endpointIdBytes = endpointId.toUtf8();
      const auto endpointBytes = endpoint.toUtf8();
      const auto transportBytes = transport.toUtf8();
      const auto replicaStorageClassBytes =
          replicaStorageClass.trimmed().toUtf8();
      const auto replicaRetentionHintBytes =
          replicaRetentionHint.trimmed().toUtf8();
      char *raw = nullptr;
      if (publishWithCapabilityFn != nullptr) {
        raw = publishWithCapabilityFn(
            runtimeDirBytes.constData(),
            identityFileBytes.isEmpty() ? nullptr
                                        : identityFileBytes.constData(),
            workspaceIdBytes.constData(), endpointIdBytes.constData(),
            endpointBytes.constData(), transportBytes.constData(), isBackupPeer,
            hasExpiresAtMs, expiresAtMs,
            replicaStorageClassBytes.isEmpty()
                ? nullptr
                : replicaStorageClassBytes.constData(),
            replicaRetentionHintBytes.isEmpty()
                ? nullptr
                : replicaRetentionHintBytes.constData());
      } else {
        raw = publishFn(
            runtimeDirBytes.constData(),
            identityFileBytes.isEmpty() ? nullptr
                                        : identityFileBytes.constData(),
            workspaceIdBytes.constData(), endpointIdBytes.constData(),
            endpointBytes.constData(), transportBytes.constData(), isBackupPeer,
            hasExpiresAtMs, static_cast<std::uint64_t>(expiresAtMs));
      }

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!value.isEmpty()) {
        snapshotValue = latestRuntimeSnapshotValue(
            snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
            identityFileBytes, workspaceIdBytes, timelineLimit, &snapshotError);
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, snapshotValue, error, snapshotError, workspaceId,
           successStatus, generation]() {
            if (guard.isNull()) {
              return;
            }
            guard->finishRuntimeWriteSnapshot(
                value, snapshotValue, error, snapshotError, workspaceId,
                generation, successStatus,
                QStringLiteral("sharing address updated after switching workspaces"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceCreate(const QString &workspaceName,
                          const QString &channelName,
                          const QString &accessPolicy,
                          const QString &previousWorkspaceId,
                          bool hadRuntimeWorkspace, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto createFn = m_createWorkspaceWithAccessPolicyJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, createFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceName, channelName,
                                    accessPolicy, previousWorkspaceId,
                                    hadRuntimeWorkspace, generation,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceNameBytes = workspaceName.toUtf8();
      const auto channelNameBytes = channelName.toUtf8();
      const auto accessPolicyBytes = accessPolicy.toUtf8();
      char *raw = createFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceNameBytes.constData(), channelNameBytes.constData(),
          accessPolicyBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto createdWorkspaceId =
          value.value(QStringLiteral("workspaceId")).toString();
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!createdWorkspaceId.isEmpty()) {
        const auto createdWorkspaceIdBytes = createdWorkspaceId.toUtf8();
        snapshotValue = latestRuntimeSnapshotValue(
            snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
            identityFileBytes, createdWorkspaceIdBytes, timelineLimit,
            &snapshotError);
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, snapshotValue, error, snapshotError,
           createdWorkspaceId, previousWorkspaceId, hadRuntimeWorkspace,
           generation]() {
            if (guard.isNull()) {
              return;
            }
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              if (!createdWorkspaceId.isEmpty()) {
                guard->queueWorkspaceSummariesRefresh();
                guard->queueRuntimeSnapshotRefreshIfCurrent(true,
                                                            createdWorkspaceId);
              }
              const auto succeeded =
                  !value.isEmpty() && !createdWorkspaceId.isEmpty();
              emit guard->workspaceCreateFinished(
                  createdWorkspaceId, succeeded, false,
                  succeeded
                      ? QStringLiteral(
                            "workspace created after another local update")
                      : (!error.isEmpty()
                             ? error
                             : QStringLiteral("workspace creation failed")));
              return;
            }
            if (value.isEmpty()) {
              const auto friendlyError = friendlyRuntimeStatusText(error);
              guard->setSyncStatus(error);
              emit guard->workspaceCreateFinished(
                  createdWorkspaceId, false, false,
                  !friendlyError.isEmpty()
                      ? friendlyError
                      : QStringLiteral("workspace creation failed"));
              return;
            }
            if (createdWorkspaceId.isEmpty()) {
              const auto message =
                  QStringLiteral("workspace creation returned no workspace");
              guard->setSyncStatus(message);
              emit guard->workspaceCreateFinished(createdWorkspaceId, false,
                                                  false, message);
              return;
            }
            if (guard->m_workspaceId != previousWorkspaceId) {
              const auto message =
                  QStringLiteral("workspace created after switching workspaces");
              guard->setSyncStatus(message);
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              emit guard->workspaceCreateFinished(createdWorkspaceId, true,
                                                  false, message);
              return;
            }

            guard->m_workspaceId = createdWorkspaceId;
            guard->syncDefaultPeerEndpointForWorkspace(createdWorkspaceId);
            guard->persistDesktopConfig();
            guard->applyWorkspaceLoadingSnapshot(createdWorkspaceId);
            emit guard->selectedWorkspaceChanged();
            if (!hadRuntimeWorkspace) {
              emit guard->runtimeWorkspaceChanged();
            }

            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            if (!snapshotValue.isEmpty()) {
              guard->applyRuntimeSnapshot(snapshotValue, false);
            } else {
              guard->queueWorkspaceSummariesRefresh();
              guard->queueRuntimeSnapshotRefreshIfCurrent(true,
                                                          createdWorkspaceId);
              if (!snapshotError.isEmpty()) {
                guard->setSyncStatus(snapshotError);
                emit guard->workspaceCreateFinished(
                    createdWorkspaceId, true, true,
                    QStringLiteral(
                        "workspace created; its latest view will retry loading"));
                return;
              }
            }
            guard->setSyncStatus(QStringLiteral("workspace created"));
            emit guard->workspaceCreateFinished(
                createdWorkspaceId, true, true,
                QStringLiteral("workspace created"));
            if (guard->peerHosting()) {
              guard->refreshHostedPeerEndpointHint();
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::applyWorkspaceSummariesResult(const QVariantList &summaries,
                                     const QString &error) {
    if (!error.isEmpty()) {
      setSyncStatus(error);
      return;
    }
    if (summaries != m_workspaceSummaries) {
      m_workspaceSummaries = summaries;
      emit workspaceSummariesChanged();
    }
  }

QJsonObject ChaftController::resultValueFromWorkerJson(const QByteArray &json,
                                               QString *error) {
    if (json.isEmpty()) {
      if (error != nullptr && error->isEmpty()) {
        *error = QStringLiteral("local service returned no data");
      }
      return {};
    }
    return resultValueFromJson(json, error);
  }

QByteArray ChaftController::takeWorkerFfiString(char *raw, FreeStringFn freeString,
                                        QString *error) {
    return takeBoundedFfiString(raw, freeString, kMaxDesktopFfiJsonBytes,
                                QStringLiteral("local service worker"),
                                error);
  }

void ChaftController::stopWorkerPeer(RuntimeStopDirectPeerResultJsonFn stopFn,
                             FreeStringFn freeString, const QString &peerId) {
    if (stopFn == nullptr || freeString == nullptr || peerId.isEmpty()) {
      return;
    }

    const auto peerIdBytes = peerId.toUtf8();
    const auto json =
        takeWorkerFfiString(stopFn(peerIdBytes.constData()), freeString);
    Q_UNUSED(json);
  }

bool ChaftController::registerPendingStartedPeer(
    const QString &peerId, const RuntimeExecutor::AliveToken &alive) {
    if (peerId.isEmpty()) {
      return false;
    }
    QMutexLocker locker(&m_pendingHostedPeersMutex);
    if (!alive->load(std::memory_order_acquire)) {
      return false;
    }
    if (!m_pendingStartedPeerIds.contains(peerId)) {
      m_pendingStartedPeerIds.append(peerId);
    }
    return true;
  }

bool ChaftController::takePendingStartedPeer(const QString &peerId) {
    if (peerId.isEmpty()) {
      return false;
    }
    QMutexLocker locker(&m_pendingHostedPeersMutex);
    return m_pendingStartedPeerIds.removeAll(peerId) > 0;
  }

QStringList ChaftController::takeAllPendingStartedPeers() {
    QMutexLocker locker(&m_pendingHostedPeersMutex);
    QStringList pending;
    pending.swap(m_pendingStartedPeerIds);
    return pending;
  }

void ChaftController::expireHostedPeerEndpointBlocking() {
    if (!hasRuntimeWorkspace() || m_publishPeerEndpointJson == nullptr ||
        m_freeString == nullptr || m_hostedPeerEndpointId.isEmpty() ||
        m_hostedPeerEndpoint.trimmed().isEmpty() ||
        m_hostedPeerTransport.isEmpty()) {
      return;
    }
    QString metadataError;
    const auto normalizedEndpoint = m_hostedPeerEndpoint.trimmed();
    if (!validatePeerEndpointForPublish(
            m_hostedPeerEndpointId, normalizedEndpoint, m_hostedPeerTransport,
            &metadataError)) {
      setSyncStatus(metadataError);
      return;
    }

    const auto runtimeDirBytes = m_runtimeDir.toUtf8();
    const auto identityFileBytes = m_identityFile.toUtf8();
    const auto workspaceIdBytes = m_workspaceId.toUtf8();
    const auto endpointIdBytes = m_hostedPeerEndpointId.toUtf8();
    const auto endpointBytes = normalizedEndpoint.toUtf8();
    const auto transportBytes = m_hostedPeerTransport.toUtf8();
    char *raw = nullptr;
    if (m_publishPeerEndpointWithReplicaCapabilityJson != nullptr) {
      raw = m_publishPeerEndpointWithReplicaCapabilityJson(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), endpointIdBytes.constData(),
          endpointBytes.constData(), transportBytes.constData(), false, true,
          QDateTime::currentMSecsSinceEpoch(), nullptr, nullptr);
    } else {
      raw = m_publishPeerEndpointJson(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), endpointIdBytes.constData(),
          endpointBytes.constData(), transportBytes.constData(), false, true,
          QDateTime::currentMSecsSinceEpoch());
    }
    const auto json = takeWorkerFfiString(raw, m_freeString);
    Q_UNUSED(json);
  }

void ChaftController::stopLocalPeerBlocking() {
    if (m_hostedPeerId.isEmpty()) {
      return;
    }

    stopRuntimeStoreWatcher();

    expireHostedPeerEndpointBlocking();

    if (m_stopDirectPeerJson == nullptr || m_freeString == nullptr) {
      return;
    }

    const auto peerIdBytes = m_hostedPeerId.toUtf8();
    const auto json = takeWorkerFfiString(
        m_stopDirectPeerJson(peerIdBytes.constData()), m_freeString);
    Q_UNUSED(json);
    m_hostedPeerId.clear();
    m_hostedPeerEndpoint.clear();
    m_hostedPeerEndpointId.clear();
    m_hostedPeerTransport.clear();
  }

void ChaftController::publishHostedPeerEndpoint(const QString &endpointId,
                                 const QString &endpoint,
                                 const QString &transport,
                                 const QString &successStatus) {
    if (!hasRuntimeWorkspace() || m_publishPeerEndpointJson == nullptr ||
        endpoint.trimmed().isEmpty()) {
      return;
    }
    QString metadataError;
    const auto normalizedEndpoint = endpoint.trimmed();
    if (!validatePeerEndpointForPublish(endpointId, normalizedEndpoint,
                                        transport, &metadataError)) {
      setSyncStatus(metadataError);
      return;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    runPeerEndpointPublish(
        endpointId, normalizedEndpoint, transport, false, true,
        hostedPeerEndpointExpiresAtMs(),
        successStatus.isEmpty()
            ? QStringLiteral("sharing address %1")
                  .arg(normalizedEndpoint)
            : successStatus,
        generation);
  }

void ChaftController::expireHostedPeerEndpoint(const QString &endpointId,
                                const QString &endpoint,
                                const QString &transport) {
    if (!hasRuntimeWorkspace() || m_publishPeerEndpointJson == nullptr ||
        endpointId.isEmpty() || endpoint.trimmed().isEmpty() ||
        transport.isEmpty()) {
      return;
    }
    QString metadataError;
    const auto normalizedEndpoint = endpoint.trimmed();
    if (!validatePeerEndpointForPublish(endpointId, normalizedEndpoint,
                                        transport, &metadataError)) {
      setSyncStatus(metadataError);
      return;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    runPeerEndpointPublish(endpointId, normalizedEndpoint, transport, false,
                           true, QDateTime::currentMSecsSinceEpoch(),
                           QStringLiteral("sharing address expired"),
                           generation);
  }

void ChaftController::runDirectPeerStart(const QString &listenEndpoint) {
    setPeerHostingInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto alive = m_executor.aliveToken();
    const auto startFn = m_startDirectPeerJson;
    const auto stopFn = m_stopDirectPeerJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const bool submitted = m_executor.submit([alive, guard, startFn, stopFn,
                                              freeString, runtimeDir,
                                              identityFile, listenEndpoint]() {
      if (!alive->load(std::memory_order_acquire)) {
        return;
      }
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto listenBytes = listenEndpoint.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          startFn(runtimeDirBytes.constData(),
                  identityFileBytes.isEmpty() ? nullptr
                                              : identityFileBytes.constData(),
                  listenBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto peerId = value.value(QStringLiteral("peerId")).toString();
      const auto endpoint = value.value(QStringLiteral("endpoint")).toString();
      const bool invalidStartedPeer =
          !value.isEmpty() && (peerId.isEmpty() || endpoint.isEmpty());
      if (invalidStartedPeer) {
        stopWorkerPeer(stopFn, freeString, peerId);
      }
      bool registeredPendingPeer = false;
      if (!invalidStartedPeer && !peerId.isEmpty()) {
        if (guard.isNull() ||
            !guard->registerPendingStartedPeer(peerId, alive)) {
          stopWorkerPeer(stopFn, freeString, peerId);
          return;
        }
        registeredPendingPeer = true;
      }
      if (!alive->load(std::memory_order_acquire) || guard.isNull()) {
        if (registeredPendingPeer && !guard.isNull() &&
            guard->takePendingStartedPeer(peerId)) {
          stopWorkerPeer(stopFn, freeString, peerId);
        }
        return;
      }
      const bool posted = QMetaObject::invokeMethod(
          guard.data(),
          [alive, guard, stopFn, freeString, registeredPendingPeer, value,
           error, peerId, endpoint]() {
            if (guard.isNull() || guard->m_shutDown ||
                !alive->load(std::memory_order_acquire)) {
              if (registeredPendingPeer && !guard.isNull() &&
                  guard->takePendingStartedPeer(peerId)) {
                stopWorkerPeer(stopFn, freeString, peerId);
              }
              return;
            }
            guard->setPeerHostingInFlight(false);
            if (!guard->m_incomingPeerConnectionsAllowed) {
              if (registeredPendingPeer && guard->takePendingStartedPeer(peerId)) {
                stopWorkerPeer(stopFn, freeString, peerId);
              }
              guard->setSyncStatus(QStringLiteral("Incoming peer connections are off."));
              return;
            }
            if (value.isEmpty()) {
              if (guard->m_backgroundReachabilityFallbackPending) {
                guard->scheduleBackgroundReachabilityRetry(error);
                return;
              }
              guard->setSyncStatus(error);
              return;
            }
            if (peerId.isEmpty() || endpoint.isEmpty()) {
              if (guard->m_backgroundReachabilityFallbackPending) {
                guard->scheduleBackgroundReachabilityRetry(
                    QStringLiteral(
                        "hosting did not return a sharing address"));
                return;
              }
              guard->setSyncStatus(
                  QStringLiteral("hosting did not return a sharing address"));
              return;
            }

            if (guard->m_backgroundReachabilityFallbackPending) {
              guard->m_backgroundReachabilityFallbackPending = false;
              guard->m_backgroundReachabilityRetryAttempt = 0;
            }
            guard->takePendingStartedPeer(peerId);
            guard->m_hostedPeerId = peerId;
            guard->m_hostedPeerEndpoint = endpoint;
            guard->m_hostedPeerEndpointId = QStringLiteral("hosted-direct");
            guard->m_hostedPeerTransport = QStringLiteral("direct-tcp");
            emit guard->hostedPeerChanged();
            guard->startRuntimeStoreWatcher();
            const auto sharedEndpoint = guard->shareableHostedPeerEndpoint();
            if (sharedEndpoint.isEmpty()) {
              guard->setSyncStatus(QStringLiteral("local address ready on this device"));
            } else {
              const auto status = QStringLiteral("sharing address %1").arg(sharedEndpoint);
              guard->setSyncStatus(status);
              guard->publishHostedPeerEndpoint(guard->m_hostedPeerEndpointId,
                                               sharedEndpoint,
                                               guard->m_hostedPeerTransport,
                                               status);
            }
            guard->queueJoinRequestInboxRefresh(false);
            guard->scheduleJoinRequestInboxPoll();
          },
          Qt::QueuedConnection);
      if (!posted && registeredPendingPeer && !guard.isNull() &&
          guard->takePendingStartedPeer(peerId)) {
        stopWorkerPeer(stopFn, freeString, peerId);
      }
    });
    if (!submitted) {
      setPeerHostingInFlight(false);
    }
  }

void ChaftController::runIrohPeerStart(bool allowPublicRelays,
                        bool allowPublicDiscovery,
                        bool requireExplicitPolicy) {
    if (requireExplicitPolicy && m_startIrohPeerWithPolicyJson == nullptr) {
      setSyncStatus(QStringLiteral("relay policy control unavailable"));
      return;
    }
    setPeerHostingInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto alive = m_executor.aliveToken();
    const auto startFn = m_startIrohPeerJson;
    const auto startWithPolicyFn = m_startIrohPeerWithPolicyJson;
    const auto stopFn = m_stopDirectPeerJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const bool submitted = m_executor.submit([alive, guard, startFn,
                                              startWithPolicyFn, stopFn,
                                              freeString, runtimeDir,
                                              identityFile, allowPublicRelays,
                                              allowPublicDiscovery,
                                              requireExplicitPolicy]() {
      if (!alive->load(std::memory_order_acquire)) {
        return;
      }
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          startWithPolicyFn != nullptr
              ? startWithPolicyFn(
                    runtimeDirBytes.constData(),
                    identityFileBytes.isEmpty()
                        ? nullptr
                        : identityFileBytes.constData(),
                    allowPublicRelays, allowPublicDiscovery)
              : startFn(runtimeDirBytes.constData(),
                        identityFileBytes.isEmpty()
                            ? nullptr
                            : identityFileBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto peerId = value.value(QStringLiteral("peerId")).toString();
      const auto endpoint = value.value(QStringLiteral("endpoint")).toString();
      const bool invalidStartedPeer =
          !value.isEmpty() && (peerId.isEmpty() || endpoint.isEmpty());
      if (invalidStartedPeer) {
        stopWorkerPeer(stopFn, freeString, peerId);
      }
      bool registeredPendingPeer = false;
      if (!invalidStartedPeer && !peerId.isEmpty()) {
        if (guard.isNull() ||
            !guard->registerPendingStartedPeer(peerId, alive)) {
          stopWorkerPeer(stopFn, freeString, peerId);
          return;
        }
        registeredPendingPeer = true;
      }
      if (!alive->load(std::memory_order_acquire) || guard.isNull()) {
        if (registeredPendingPeer && !guard.isNull() &&
            guard->takePendingStartedPeer(peerId)) {
          stopWorkerPeer(stopFn, freeString, peerId);
        }
        return;
      }
      const bool posted = QMetaObject::invokeMethod(
          guard.data(),
          [alive, guard, stopFn, freeString, registeredPendingPeer, value,
           error, peerId, endpoint, requireExplicitPolicy]() {
            if (guard.isNull() || guard->m_shutDown ||
                !alive->load(std::memory_order_acquire)) {
              if (registeredPendingPeer && !guard.isNull() &&
                  guard->takePendingStartedPeer(peerId)) {
                stopWorkerPeer(stopFn, freeString, peerId);
              }
              return;
            }
            guard->setPeerHostingInFlight(false);
            if (!guard->m_incomingPeerConnectionsAllowed) {
              if (registeredPendingPeer && guard->takePendingStartedPeer(peerId)) {
                stopWorkerPeer(stopFn, freeString, peerId);
              }
              const auto detail = QStringLiteral("Incoming peer connections are off.");
              guard->setSyncStatus(detail);
              if (requireExplicitPolicy) {
                emit guard->relayHostingFinished(false, detail);
              }
              return;
            }
            if (value.isEmpty()) {
              if (guard->m_backgroundReachabilityFallbackPending &&
                  developmentLoopbackFallbackEnabled() &&
                  guard->m_startDirectPeerJson != nullptr) {
                guard->setSyncStatus(
                    QStringLiteral("using local peer access..."));
                guard->runDirectPeerStart(QStringLiteral("127.0.0.1:0"));
                return;
              }
              if (guard->m_backgroundReachabilityFallbackPending) {
                guard->scheduleBackgroundReachabilityRetry(error);
                return;
              }
              guard->m_backgroundReachabilityFallbackPending = false;
              guard->setSyncStatus(error);
              if (requireExplicitPolicy) {
                emit guard->relayHostingFinished(false, guard->syncStatus());
              }
              return;
            }
            if (peerId.isEmpty() || endpoint.isEmpty()) {
              if (guard->m_backgroundReachabilityFallbackPending &&
                  developmentLoopbackFallbackEnabled() &&
                  guard->m_startDirectPeerJson != nullptr) {
                guard->setSyncStatus(
                    QStringLiteral("using local peer access..."));
                guard->runDirectPeerStart(QStringLiteral("127.0.0.1:0"));
                return;
              }
              if (guard->m_backgroundReachabilityFallbackPending) {
                guard->scheduleBackgroundReachabilityRetry(QStringLiteral(
                    "relay did not return a sharing address"));
                return;
              }
              guard->m_backgroundReachabilityFallbackPending = false;
              const auto detail = QStringLiteral("The relay did not return a sharing address.");
              guard->setSyncStatus(detail);
              if (requireExplicitPolicy) {
                emit guard->relayHostingFinished(false, detail);
              }
              return;
            }

            guard->m_backgroundReachabilityFallbackPending = false;
            guard->m_backgroundReachabilityRetryAttempt = 0;
            guard->takePendingStartedPeer(peerId);
            guard->m_hostedPeerId = peerId;
            guard->m_hostedPeerEndpoint = endpoint;
            guard->m_hostedPeerEndpointId = QStringLiteral("hosted-iroh");
            guard->m_hostedPeerTransport = QStringLiteral("iroh");
            emit guard->hostedPeerChanged();
            guard->startRuntimeStoreWatcher();
            guard->setSyncStatus(
                QStringLiteral("sharing address %1").arg(endpoint));
            guard->publishHostedPeerEndpoint(
                guard->m_hostedPeerEndpointId, endpoint,
                guard->m_hostedPeerTransport,
                QStringLiteral("sharing address %1").arg(endpoint));
            guard->queueJoinRequestInboxRefresh(false);
            guard->scheduleJoinRequestInboxPoll();
            if (requireExplicitPolicy) {
              emit guard->relayHostingFinished(true, {});
            }
          },
          Qt::QueuedConnection);
      if (!posted && registeredPendingPeer && !guard.isNull() &&
          guard->takePendingStartedPeer(peerId)) {
        stopWorkerPeer(stopFn, freeString, peerId);
      }
    });
    if (!submitted) {
      setPeerHostingInFlight(false);
      if (requireExplicitPolicy) {
        emit relayHostingFinished(false, QStringLiteral("Could not start a relay address. Try again."));
      }
    }
  }

void ChaftController::runPeerStop(const QString &peerId, const QString &endpoint,
                   const QString &endpointId, const QString &transport) {
    setPeerHostingInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto stopFn = m_stopDirectPeerJson;
    const auto freeString = m_freeString;
    m_executor.submit([guard, stopFn, freeString, peerId, endpoint,
                                    endpointId, transport]() {
      const auto peerIdBytes = peerId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(stopFn(peerIdBytes.constData()),
                                            freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, peerId, endpoint, endpointId, transport]() {
            if (guard.isNull()) {
              return;
            }
            guard->setPeerHostingInFlight(false);
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            if (guard->m_hostedPeerId == peerId) {
              guard->stopRuntimeStoreWatcher();
              guard->expireHostedPeerEndpoint(endpointId, endpoint, transport);
              guard->m_hostedPeerId.clear();
              guard->m_hostedPeerEndpoint.clear();
              guard->m_hostedPeerEndpointId.clear();
              guard->m_hostedPeerTransport.clear();
              emit guard->hostedPeerChanged();
            }
            guard->setSyncStatus(
                endpoint.isEmpty()
                    ? QStringLiteral("device no longer reachable")
                    : QStringLiteral("stopped sharing %1").arg(endpoint));
            if (guard->m_incomingPeerConnectionsAllowed) {
              guard->startBackgroundReachability();
            }
          },
          Qt::QueuedConnection);
    });
  }

} // namespace chaft::desktop
