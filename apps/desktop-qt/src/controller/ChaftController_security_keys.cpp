#include "controller/ChaftController.h"

#include "access/AccessPayloadHelpers.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "validation/PeerEndpointValidation.h"

#ifdef Q_OS_MACOS
#include "platform/MacNotifications.h"
#endif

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
#include <QPointer>
#include <QSaveFile>
#include <QScopeGuard>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <utility>

namespace chaft::desktop {

void ChaftController::runWorkspaceJsonExport(RuntimeExportWorkspaceKeyResultJsonFn exportFn,
                              const QString &successStatus) {
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, exportFn, freeString, runtimeDir,
                                    identityFile, workspaceId,
                                    successStatus]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          exportFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto exportedJson =
          value.isEmpty() ? QString()
                          : QString::fromUtf8(QJsonDocument(value).toJson(
                                QJsonDocument::Compact));

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, exportedJson, error, successStatus]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            if (exportedJson.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            guard->setKeyTransferJson(exportedJson);
            guard->setSyncStatus(successStatus);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelKeyExport(const QString &channelId,
                           const QString &successStatus) {
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto exportFn = m_exportChannelKeyJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, exportFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId,
                                    successStatus]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          exportFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), channelIdBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto exportedJson =
          value.isEmpty() ? QString()
                          : QString::fromUtf8(QJsonDocument(value).toJson(
                                QJsonDocument::Compact));

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, exportedJson, error, successStatus]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            if (exportedJson.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            guard->setKeyTransferJson(exportedJson);
            guard->setSyncStatus(successStatus);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelKeyRotation(const QString &channelId, quint64 generation) {
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto rotateFn = m_rotateChannelKeyJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, rotateFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId,
                                    generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          rotateFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), channelIdBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto rotationJson =
          value.isEmpty() ? QString()
                          : QString::fromUtf8(QJsonDocument(value).toJson(
                                QJsonDocument::Compact));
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
          [guard, value, rotationJson, snapshotValue, error, snapshotError,
           workspaceId, generation]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                          workspaceId);
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(
                  QStringLiteral("room access refreshed after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }
            guard->setKeyTransferJson(rotationJson);
            if (snapshotValue.isEmpty()) {
              guard->setSyncStatus(snapshotError);
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("room access refreshed"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runRecoveryBundleExport(const QString &passphrase,
                               const QString &successStatus) {
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto exportFn = m_exportRecoveryBundleJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, exportFn, freeString, runtimeDir,
                                    identityFile, workspaceId, passphrase,
                                    successStatus]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto passphraseBytes = passphrase.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          exportFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), passphraseBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto exportedJson =
          value.isEmpty() ? QString()
                          : QString::fromUtf8(QJsonDocument(value).toJson(
                                QJsonDocument::Compact));

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, exportedJson, error, successStatus, workspaceId, runtimeDir]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            if (guard->m_workspaceId != workspaceId || guard->m_runtimeDir != runtimeDir
                || guard->runtimeLocked()) {
              guard->setSyncStatus(QStringLiteral(
                  "Workspace access changed. Create a fresh message key backup."));
              return;
            }
            if (exportedJson.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            guard->setKeyTransferJson(exportedJson);
            guard->setSyncStatus(successStatus);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceCompromiseRotation(quint64 generation) {
    setKeyTransferJson(QString());
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto rotateFn = m_rotateWorkspaceForSuspectedCompromiseJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, rotateFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, generation,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          rotateFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto rotationJson =
          value.isEmpty() ? QString()
                          : QString::fromUtf8(QJsonDocument(value).toJson(
                                QJsonDocument::Compact));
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
          [guard, value, rotationJson, snapshotValue, error, snapshotError,
           workspaceId, generation]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                          workspaceId);
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(
                  QStringLiteral("workspace access refreshed after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }
            guard->setKeyTransferJson(rotationJson);
            if (snapshotValue.isEmpty()) {
              guard->setSyncStatus(snapshotError);
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("workspace access refreshed"));
          },
          Qt::QueuedConnection);
    });
  }

bool ChaftController::runWorkspaceCompromiseDetection() {
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto detectFn = m_detectCompromiseJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const bool accepted = m_executor.submit([guard, detectFn, freeString, runtimeDir,
                                              identityFile, workspaceId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          detectFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const bool success = value.value(QStringLiteral("signalCount")).isDouble();
      const int signalCount = value.value(QStringLiteral("signalCount")).toInt();
      const auto status = success
          ? compromiseReportSummaryText(value)
          : (error.isEmpty() ? QStringLiteral("security review failed") : error);

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, status, workspaceId, runtimeDir, success, signalCount]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            if (guard->m_workspaceId != workspaceId || guard->m_runtimeDir != runtimeDir) {
              return;
            }
            guard->setSyncStatus(status);
            emit guard->workspaceAccessCheckFinished(workspaceId, success, signalCount, status);
          },
          Qt::QueuedConnection);
    });
    if (!accepted) {
      setKeyTransferInFlight(false);
      setSyncStatus(QStringLiteral("could not start the security review"));
    }
    return accepted;
  }

void ChaftController::runWorkspaceKeyImport(RuntimeImportWorkspaceKeyResultJsonFn importFn,
                             const QString &keyJson,
                             const QString &previousWorkspaceId,
                             bool hadRuntimeWorkspace, quint64 generation,
                             const QString &successStatus) {
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto listFn = m_listWorkspacesJson;
    const auto listPageFn = m_listWorkspacePageJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, importFn, listFn, listPageFn,
                                    snapshotFn, snapshotLatestFn, freeString,
                                    runtimeDir, identityFile, keyJson,
                                    previousWorkspaceId, hadRuntimeWorkspace,
                                    generation, successStatus,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto keyBytes = keyJson.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          importFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   keyBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto errorCode = value.isEmpty()
          ? QJsonDocument::fromJson(json).object().value(QStringLiteral("error"))
                .toObject().value(QStringLiteral("code")).toString()
          : QString();
      const auto importedWorkspaceId =
          value.value(QStringLiteral("workspaceId")).toString();
      QVariantList summaries;
      QString summariesError;
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!value.isEmpty()) {
        summaries = workspaceSummariesFromRuntime(
            listFn, listPageFn, freeString, runtimeDirBytes, identityFileBytes,
            &summariesError);
        if (!importedWorkspaceId.isEmpty()) {
          const auto workspaceIdBytes = importedWorkspaceId.toUtf8();
          snapshotValue = latestRuntimeSnapshotValue(
              snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
              identityFileBytes, workspaceIdBytes, timelineLimit,
              &snapshotError);
        }
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, importedWorkspaceId, summaries, summariesError,
           snapshotValue, snapshotError, previousWorkspaceId,
           hadRuntimeWorkspace, generation, successStatus, errorCode]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            const auto importSucceeded =
                !value.isEmpty() && !importedWorkspaceId.isEmpty();
            const auto bootstrapRoutes =
                value.value(QStringLiteral("bootstrapRoutes")).toArray().toVariantList();
            QVariantMap profileReceipt;
            if (value.value(QStringLiteral("profileManagedByRuntime")).toBool()) {
              profileReceipt.insert(QStringLiteral("profileManagedByRuntime"), true);
              profileReceipt.insert(QStringLiteral("requestId"),
                                    value.value(QStringLiteral("requestId")).toString());
            }
            const auto importMessage = importSucceeded
                                           ? successStatus
                                           : (!error.isEmpty()
                                                  ? friendlyRuntimeStatusText(error)
                                                  : QStringLiteral(
                                                        "workspace import returned no workspace"));
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              if (!importedWorkspaceId.isEmpty()) {
                guard->queueWorkspaceSummariesRefresh();
                guard->queueRuntimeSnapshotRefreshIfCurrent(
                    true, importedWorkspaceId);
              }
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("access"), importedWorkspaceId,
                  importSucceeded, importMessage, bootstrapRoutes, errorCode, profileReceipt);
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("access"), importedWorkspaceId, false,
                  importMessage, {}, errorCode);
              return;
            }
            if (importedWorkspaceId.isEmpty()) {
              guard->setSyncStatus(
                  QStringLiteral("workspace import returned no workspace"));
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("access"), importedWorkspaceId, false,
                  importMessage);
              return;
            }

            guard->applyWorkspaceSummariesResult(summaries, summariesError);
            if (guard->m_workspaceId != previousWorkspaceId) {
              guard->setSyncStatus(successStatus +
                                   QStringLiteral(" after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("access"), importedWorkspaceId, true,
                  importMessage, bootstrapRoutes, {}, profileReceipt);
              return;
            }

            guard->m_workspaceId = importedWorkspaceId;
            guard->syncDefaultPeerEndpointForWorkspace(importedWorkspaceId);
            guard->persistDesktopConfig();
            guard->applyWorkspaceLoadingSnapshot(importedWorkspaceId);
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
                                                          importedWorkspaceId);
              Q_UNUSED(snapshotError);
            }
            guard->setSyncStatus(successStatus);
            emit guard->workspaceCredentialImportFinished(
                QStringLiteral("access"), importedWorkspaceId, true,
                importMessage, bootstrapRoutes, {}, profileReceipt);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelKeyImport(const QString &keyJson,
                           const QString &previousWorkspaceId,
                           bool hadRuntimeWorkspace, quint64 generation) {
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto importFn = m_importChannelKeyJson;
    const auto listFn = m_listWorkspacesJson;
    const auto listPageFn = m_listWorkspacePageJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, importFn, listFn, listPageFn, snapshotFn, snapshotLatestFn,
         freeString, runtimeDir, identityFile, keyJson, previousWorkspaceId,
         hadRuntimeWorkspace, generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto keyBytes = keyJson.toUtf8();
          QString error;
          const auto json =
              takeWorkerFfiString(importFn(runtimeDirBytes.constData(),
                                           identityFileBytes.isEmpty()
                                               ? nullptr
                                               : identityFileBytes.constData(),
                                           keyBytes.constData()),
                                  freeString, &error);
          const auto value = resultValueFromWorkerJson(json, &error);
          const auto importedWorkspaceId =
              value.value(QStringLiteral("workspaceId")).toString();
          const auto snapshotWorkspaceId =
              hadRuntimeWorkspace ? previousWorkspaceId : importedWorkspaceId;
          QVariantList summaries;
          QString summariesError;
          QJsonObject snapshotValue;
          QString snapshotError;
          if (!value.isEmpty()) {
            summaries = workspaceSummariesFromRuntime(
                listFn, listPageFn, freeString, runtimeDirBytes,
                identityFileBytes, &summariesError);
            if (!snapshotWorkspaceId.isEmpty()) {
              const auto workspaceIdBytes = snapshotWorkspaceId.toUtf8();
              snapshotValue = latestRuntimeSnapshotValue(
                  snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                  identityFileBytes, workspaceIdBytes, timelineLimit,
                  &snapshotError);
            }
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, value, error, importedWorkspaceId, snapshotWorkspaceId,
               summaries, summariesError, snapshotValue, snapshotError,
               previousWorkspaceId, hadRuntimeWorkspace, generation]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setKeyTransferInFlight(false);
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueWorkspaceSummariesRefresh();
                  guard->queueRuntimeSnapshotRefreshIfCurrent(
                      !snapshotWorkspaceId.isEmpty(), snapshotWorkspaceId);
                  return;
                }
                if (value.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (importedWorkspaceId.isEmpty()) {
                  guard->setSyncStatus(QStringLiteral(
                      "room access import returned no workspace"));
                  return;
                }

                guard->applyWorkspaceSummariesResult(summaries, summariesError);
                if (guard->m_workspaceId != previousWorkspaceId) {
                  guard->setSyncStatus(QStringLiteral(
                      "room access imported after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                if (!hadRuntimeWorkspace) {
                  guard->m_workspaceId = importedWorkspaceId;
                  guard->syncDefaultPeerEndpointForWorkspace(importedWorkspaceId);
                  guard->persistDesktopConfig();
                  guard->applyWorkspaceLoadingSnapshot(importedWorkspaceId);
                  emit guard->selectedWorkspaceChanged();
                  emit guard->runtimeWorkspaceChanged();
                }

                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                if (!snapshotValue.isEmpty() &&
                    guard->m_workspaceId == snapshotWorkspaceId) {
                  guard->applyRuntimeSnapshot(snapshotValue, false);
                } else {
                  guard->queueWorkspaceSummariesRefresh();
                  guard->queueRuntimeSnapshotRefreshIfCurrent(
                      true, guard->m_workspaceId);
                  Q_UNUSED(snapshotError);
                }
                guard->setSyncStatus(QStringLiteral("room access imported"));
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runRecoveryBundleImport(const QString &bundleJson,
                               const QString &passphrase,
                               const QString &previousWorkspaceId,
                               bool hadRuntimeWorkspace, quint64 generation) {
    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto importFn = m_importRecoveryBundleJson;
    const auto listFn = m_listWorkspacesJson;
    const auto listPageFn = m_listWorkspacePageJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, importFn, listFn, listPageFn,
                                    snapshotFn, snapshotLatestFn, freeString,
                                    runtimeDir, identityFile, bundleJson,
                                    passphrase, previousWorkspaceId,
                                    hadRuntimeWorkspace, generation,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto bundleBytes = bundleJson.toUtf8();
      const auto passphraseBytes = passphrase.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          importFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   bundleBytes.constData(), passphraseBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto importedWorkspaceId =
          value.value(QStringLiteral("workspaceId")).toString();
      const auto importedChannelCount =
          value.value(QStringLiteral("importedChannelCount")).toInt();
      QVariantList summaries;
      QString summariesError;
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!value.isEmpty()) {
        summaries = workspaceSummariesFromRuntime(
            listFn, listPageFn, freeString, runtimeDirBytes, identityFileBytes,
            &summariesError);
        if (!importedWorkspaceId.isEmpty()) {
          const auto workspaceIdBytes = importedWorkspaceId.toUtf8();
          snapshotValue = latestRuntimeSnapshotValue(
              snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
              identityFileBytes, workspaceIdBytes, timelineLimit,
              &snapshotError);
        }
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, importedWorkspaceId, summaries, summariesError,
           snapshotValue, snapshotError, previousWorkspaceId,
           hadRuntimeWorkspace, generation, importedChannelCount]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            const auto importSucceeded =
                !value.isEmpty() && !importedWorkspaceId.isEmpty();
            const auto importMessage = importSucceeded
                                           ? QStringLiteral(
                                                 "decryption key kit imported")
                                           : (!error.isEmpty()
                                                  ? friendlyRuntimeStatusText(error)
                                                  : QStringLiteral(
                                                        "recovery import returned no workspace"));
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              if (!importedWorkspaceId.isEmpty()) {
                guard->queueWorkspaceSummariesRefresh();
                guard->queueRuntimeSnapshotRefreshIfCurrent(
                    true, importedWorkspaceId);
              }
              guard->setLastRecoveryImportedChannelCount(
                  importSucceeded ? importedChannelCount : 0);
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("recovery"), importedWorkspaceId,
                  importSucceeded, importMessage);
              return;
            }
            if (value.isEmpty()) {
              guard->setLastRecoveryImportedChannelCount(0);
              guard->setSyncStatus(error);
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("recovery"), importedWorkspaceId, false,
                  importMessage);
              return;
            }
            if (importedWorkspaceId.isEmpty()) {
              guard->setLastRecoveryImportedChannelCount(0);
              guard->setSyncStatus(
                  QStringLiteral("recovery import returned no workspace"));
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("recovery"), importedWorkspaceId, false,
                  importMessage);
              return;
            }

            guard->applyWorkspaceSummariesResult(summaries, summariesError);
            if (guard->m_workspaceId != previousWorkspaceId) {
              guard->setLastRecoveryImportedChannelCount(importedChannelCount);
              guard->setSyncStatus(
                  QStringLiteral("decryption key kit imported after workspace "
                                 "switch"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              emit guard->workspaceCredentialImportFinished(
                  QStringLiteral("recovery"), importedWorkspaceId, true,
                  importMessage);
              return;
            }

            guard->m_workspaceId = importedWorkspaceId;
            guard->syncDefaultPeerEndpointForWorkspace(importedWorkspaceId);
            guard->persistDesktopConfig();
            guard->applyWorkspaceLoadingSnapshot(importedWorkspaceId);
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
                                                          importedWorkspaceId);
              Q_UNUSED(snapshotError);
            }
            guard->setLastRecoveryImportedChannelCount(importedChannelCount);
            guard->setSyncStatus(
                QStringLiteral("decryption key kit imported"));
            emit guard->workspaceCredentialImportFinished(
                QStringLiteral("recovery"), importedWorkspaceId, true,
                importMessage);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceSearchReindex() {
    setSearchReindexInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto reindexFn = m_reindexWorkspaceSearchJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, reindexFn, freeString, runtimeDir,
                                    identityFile, workspaceId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          reindexFn(runtimeDirBytes.constData(),
                    identityFileBytes.isEmpty() ? nullptr
                                                : identityFileBytes.constData(),
                    workspaceIdBytes.constData()),
          freeString, &error);
      const auto value = resultValueFromWorkerJson(json, &error);
      const auto status =
          value.isEmpty() ? error : reindexSearchSummaryText(value);

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, status, value, workspaceId]() {
            if (guard.isNull()) {
              return;
            }
            guard->setSearchReindexInFlight(false);
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(QStringLiteral(
                  "search refreshed after switching workspaces"));
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(status.isEmpty()
                                       ? QStringLiteral("search refresh failed")
                                       : status);
              return;
            }

            guard->setSyncStatus(status);
            guard->refreshActiveSearch();
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceOpenMlsAction(RuntimeOpenMlsWorkspaceActionResultJsonFn actionFn,
                            const QString &successStatus, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, actionFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, successStatus,
                                    generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          actionFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData()),
          freeString, &error);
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
                QStringLiteral("access refreshed after switching workspaces"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceOpenMlsValueAction(
      RuntimeOpenMlsWorkspaceValueResultJsonFn actionFn, const QString &value,
      bool allowEmptyValue, const QString &successStatus, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, actionFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, value,
                                    allowEmptyValue, successStatus, generation,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto valueBytes = value.toUtf8();
      const auto valuePtr = allowEmptyValue && valueBytes.isEmpty()
                                ? nullptr
                                : valueBytes.constData();
      QString error;
      const auto json = takeWorkerFfiString(
          actionFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), valuePtr),
          freeString, &error);
      const auto valueObject =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!valueObject.isEmpty()) {
        snapshotValue = latestRuntimeSnapshotValue(
            snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
            identityFileBytes, workspaceIdBytes, timelineLimit, &snapshotError);
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, valueObject, snapshotValue, error, snapshotError, workspaceId,
           successStatus, generation]() {
            if (guard.isNull()) {
              return;
            }
            guard->finishRuntimeWriteSnapshot(
                valueObject, snapshotValue, error, snapshotError, workspaceId,
                generation, successStatus,
                QStringLiteral("access refreshed after switching workspaces"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelOpenMlsAction(RuntimeOpenMlsChannelActionResultJsonFn actionFn,
                               const QString &channelId,
                               const QString &successStatus,
                               quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, actionFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId,
                                    successStatus, generation,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          actionFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), channelIdBytes.constData()),
          freeString, &error);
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
                QStringLiteral("access refreshed after switching workspaces"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelOpenMlsValueAction(
      RuntimeOpenMlsChannelValueResultJsonFn actionFn, const QString &channelId,
      const QString &value, bool allowEmptyValue, const QString &successStatus,
      quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, actionFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId, value,
                                    allowEmptyValue, successStatus, generation,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      const auto valueBytes = value.toUtf8();
      const auto valuePtr = allowEmptyValue && valueBytes.isEmpty()
                                ? nullptr
                                : valueBytes.constData();
      QString error;
      const auto json = takeWorkerFfiString(
          actionFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), channelIdBytes.constData(),
                   valuePtr),
          freeString, &error);
      const auto valueObject =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!valueObject.isEmpty()) {
        snapshotValue = latestRuntimeSnapshotValue(
            snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
            identityFileBytes, workspaceIdBytes, timelineLimit, &snapshotError);
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, valueObject, snapshotValue, error, snapshotError, workspaceId,
           successStatus, generation]() {
            if (guard.isNull()) {
              return;
            }
            guard->finishRuntimeWriteSnapshot(
                valueObject, snapshotValue, error, snapshotError, workspaceId,
                generation, successStatus,
                QStringLiteral("access refreshed after switching workspaces"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelReadMark(const QString &channelId, quint64 readGeneration,
                          quint64 writeGeneration) {
    const QPointer<ChaftController> guard(this);
    const auto markFn = m_markChannelReadJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    const auto readStartedAtMs = QDateTime::currentMSecsSinceEpoch();
    m_executor.submit([guard, markFn, snapshotFn, snapshotLatestFn,
                                    freeString, runtimeDir, identityFile,
                                    workspaceId, channelId, readGeneration,
                                    writeGeneration, timelineLimit, readStartedAtMs]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          markFn(runtimeDirBytes.constData(),
                 identityFileBytes.isEmpty() ? nullptr
                                             : identityFileBytes.constData(),
                 workspaceIdBytes.constData(), channelIdBytes.constData()),
          freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!value.isEmpty() &&
          !value.value(QStringLiteral("alreadyRead")).toBool()) {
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
           readGeneration, writeGeneration, channelId, runtimeDir, readStartedAtMs]() {
            if (guard.isNull()) {
              return;
            }
#ifdef Q_OS_MACOS
            if (!value.isEmpty() && guard->m_runtimeDir == runtimeDir) {
              guard->m_macNotifications->clearReadRoom(workspaceId, channelId, readStartedAtMs);
            }
#else
            Q_UNUSED(channelId);
            Q_UNUSED(runtimeDir);
            Q_UNUSED(readStartedAtMs);
#endif
            if (guard->m_workspaceId != workspaceId) {
              return;
            }
            if (guard->m_readMarkerGeneration != readGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(
                  !value.isEmpty() &&
                      !value.value(QStringLiteral("alreadyRead")).toBool(),
                  workspaceId);
              return;
            }
            if (writeGeneration < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(
                  !value.isEmpty() &&
                      !value.value(QStringLiteral("alreadyRead")).toBool(),
                  workspaceId);
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }
            if (value.value(QStringLiteral("alreadyRead")).toBool()) {
              return;
            }
            if (snapshotValue.isEmpty()) {
              guard->setSyncStatus(snapshotError);
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = writeGeneration;
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runDirectEventPublishWithTrustSnapshot(const QString &eventId,
                                              const QString &peerEndpoint) {
    const auto operationId = beginSyncOperation();
    const QPointer<ChaftController> guard(this);
    const auto freeString = m_freeString;
    const auto publishFn = m_publishEventWithTrustSnapshotJson;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, publishFn, freeString, runtimeDir,
                                    identityFile, workspaceId, eventId,
                                    peerEndpoint, operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto eventIdBytes = eventId.toUtf8();
      const auto endpointBytes = peerEndpoint.toUtf8();
      char *raw = publishFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), eventIdBytes.constData(),
          endpointBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto publishedCount =
          jsonCountOrArraySize(value, QStringLiteral("publishedEventCount"),
                               QStringLiteral("publishedEventIds"));
      const auto publishedBlobCount =
          jsonCountOrArraySize(value, QStringLiteral("publishedBlobCount"),
                               QStringLiteral("publishedBlobHashes"));
      const auto missingBlobCount =
          jsonCountOrArraySize(value, QStringLiteral("missingBlobCount"),
                               QStringLiteral("missingBlobHashes"));
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, publishedCount, publishedBlobCount, missingBlobCount,
           workspaceId, error, operationId]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, operationId]() {
                  if (!guard.isNull()) {
                    guard->finishSyncOperation(operationId);
                  }
                });
            guard->rememberSharedMessageEvents(workspaceId, value);
            if (guard->m_workspaceId != workspaceId) {
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            guard->setSyncStatus(
                QStringLiteral("shared message with a peer: %1 update(s), "
                               "%2 file(s), %3 file(s) to retry")
                    .arg(publishedCount)
                    .arg(publishedBlobCount)
                    .arg(missingBlobCount));
          },
          Qt::QueuedConnection);
    });
  }

} // namespace chaft::desktop
