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
#include <QPointer>
#include <QSaveFile>
#include <QScopeGuard>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <utility>

namespace chaft::desktop {

void ChaftController::runWorkspaceJoinRequestResolve(const QString &requestId,
                                      const QString &resolution,
                                      const QString &responseDeliveryPeerEndpoint,
                                      quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto resolveFn = m_resolveWorkspaceJoinRequestJson;
    const auto queueResponseOutboxFn = m_queueJoinResponseOutboxJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto responderDeviceId = m_deviceId.trimmed();
    const auto responderDisplayName =
        profileDisplayNameForDevice(m_workspaceSnapshot, responderDeviceId);
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, resolveFn, snapshotFn, snapshotLatestFn, freeString,
         runtimeDir, identityFile, workspaceId, requestId, resolution,
         responseDeliveryPeerEndpoint, responderDeviceId, responderDisplayName,
         queueResponseOutboxFn, generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto requestIdBytes = requestId.toUtf8();
          const auto resolutionBytes = resolution.toUtf8();
          char *raw = resolveFn(
              runtimeDirBytes.constData(),
              identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
              workspaceIdBytes.constData(), requestIdBytes.constData(),
              resolutionBytes.constData());

          QString error;
          const auto json = takeFfiString(raw, freeString, &error);
          const auto value =
              error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();

          bool queuedResponseDelivery = false;
          QString responseDeliveryError;
          if (!value.isEmpty() && queueResponseOutboxFn != nullptr &&
              !responseDeliveryPeerEndpoint.isEmpty() &&
              (resolution == QStringLiteral("declined") ||
               resolution == QStringLiteral("revoked"))) {
            const auto responseBytes = workspaceJoinResponseJson(
                workspaceId, requestId, resolution, responderDeviceId,
                responderDisplayName);
            if (responseBytes.size() > kMaxKeyTransferJsonBytes) {
              responseDeliveryError =
                  QStringLiteral("access response is too large");
            } else {
              const auto responseDeliveryPeerEndpointBytes =
                  responseDeliveryPeerEndpoint.toUtf8();
              QString queueError;
              const auto queuedJson = takeWorkerFfiString(
                  queueResponseOutboxFn(runtimeDirBytes.constData(),
                                        responseDeliveryPeerEndpointBytes
                                            .constData(),
                                        workspaceIdBytes.constData(),
                                        responseBytes.constData()),
                  freeString, &queueError);
              const auto queuedValue =
                  queueError.isEmpty()
                      ? resultValueFromWorkerJson(queuedJson, &queueError)
                      : QJsonObject();
              queuedResponseDelivery = !queuedValue.isEmpty();
              if (!queuedResponseDelivery) {
                responseDeliveryError = queueError;
              }
            }
          }
          QJsonObject snapshotValue;
          QString snapshotError;
          if (!value.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, value, snapshotValue, error, snapshotError, workspaceId,
               queuedResponseDelivery, responseDeliveryError, generation]() {
                if (guard.isNull()) {
                  return;
                }
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                              workspaceId);
                  return;
                }
                if (value.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  guard->setSyncStatus(snapshotError);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(QStringLiteral(
                      "access request updated after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                if (queuedResponseDelivery) {
                  guard->setSyncStatus(
                      QStringLiteral("access request updated; response queued"));
                  guard->queueJoinResponseOutboxDrain();
                } else if (!responseDeliveryError.isEmpty()) {
                  guard->setSyncStatus(QStringLiteral(
                      "access request updated; response not queued"));
                } else {
                  guard->setSyncStatus(
                      QStringLiteral("access request updated"));
                }
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runWorkspaceInviteResolve(const QString &inviteId,
                                 const QString &resolution,
                                 quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto resolveFn = m_resolveWorkspaceInviteJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, resolveFn, snapshotFn, snapshotLatestFn, freeString,
         runtimeDir, identityFile, workspaceId, inviteId, resolution,
         generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto inviteIdBytes = inviteId.toUtf8();
          const auto resolutionBytes = resolution.toUtf8();
          char *raw = resolveFn(
              runtimeDirBytes.constData(),
              identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
              workspaceIdBytes.constData(), inviteIdBytes.constData(),
              resolutionBytes.constData());

          QString error;
          const auto json = takeFfiString(raw, freeString, &error);
          const auto value =
              error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
          QJsonObject snapshotValue;
          QString snapshotError;
          if (!value.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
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
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                              workspaceId);
                  return;
                }
                if (value.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  guard->setSyncStatus(snapshotError);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(
                      QStringLiteral("invite updated after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setSyncStatus(QStringLiteral("invite updated"));
              },
              Qt::QueuedConnection);
        });
  }

bool ChaftController::workspaceIsDeleted(const QString &workspaceId) const {
    const auto matchesDeleted = [&workspaceId](const QVariantMap &summary) {
      return summary.value(QStringLiteral("workspaceId")).toString() == workspaceId &&
             summary.value(QStringLiteral("deleted")).toBool();
    };
    return matchesDeleted(m_workspaceSnapshot) ||
           std::any_of(m_workspaceSummaries.cbegin(), m_workspaceSummaries.cend(),
                       [&matchesDeleted](const QVariant &summary) {
                         return matchesDeleted(summary.toMap());
                       });
  }

bool ChaftController::workspaceDeletionAvailable() const {
    return m_ffiReady && m_deleteWorkspaceJson != nullptr;
  }

bool ChaftController::deleteWorkspace(const QString &workspaceId,
                                      const QStringList &closureRoutes) {
    if (!ensureRuntimeWorkspace() || workspaceId != m_workspaceId ||
        workspaceOperationInFlight() || workspaceIsDeleted(workspaceId)) {
      return false;
    }
    if (!workspaceDeletionAvailable()) {
      setSyncStatus(QStringLiteral("workspace deletion is unavailable in this version"));
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto deleteFn = m_deleteWorkspaceJson;
    const auto freeString = m_freeString;
    const QPointer<ChaftController> guard(this);
    beginLocalMutation();
    setSyncStatus(QStringLiteral("deleting workspace…"));
    const auto accepted = m_executor.submit([guard, runtimeDir, identityFile, deleteFn,
                                             freeString, workspaceId, closureRoutes, generation] {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          deleteFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
                   workspaceIdBytes.constData()),
          freeString, &error);
      const auto value = error.isEmpty() ? resultValueFromWorkerJson(json, &error) : QJsonObject();
      const bool success = value.value(QStringLiteral("deleted")).toBool() &&
          value.value(QStringLiteral("workspaceId")).toString() == workspaceId &&
          isCanonicalEventId(value.value(QStringLiteral("eventId")).toString());
      if (!success && error.isEmpty()) {
        error = QStringLiteral("workspace deletion could not be confirmed");
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(guard.data(), [guard, runtimeDir, identityFile, workspaceId,
                                               closureRoutes, generation, success, error] {
        if (guard.isNull()) {
          return;
        }
        const auto finishMutation = qScopeGuard([&guard] { guard->finishLocalMutation(); });
        if (guard->m_runtimeDir != runtimeDir || guard->m_identityFile != identityFile) {
          return;
        }
        if (!success) {
          guard->setSyncStatus(error);
          emit guard->workspaceDeletionFinished(workspaceId, false, friendlyRuntimeStatusText(error));
          return;
        }

        guard->m_lastAppliedRuntimeWriteGeneration =
            std::max(guard->m_lastAppliedRuntimeWriteGeneration, generation);
        ++guard->m_workspaceSummariesGeneration;
        if (guard->m_workspaceId == workspaceId) {
          auto snapshot = guard->m_workspaceSnapshot;
          snapshot.insert(QStringLiteral("deleted"), true);
          guard->m_workspaceSnapshot = snapshot;
          emit guard->workspaceSnapshotChanged();
        }
        for (auto &entry : guard->m_workspaceSummaries) {
          auto summary = entry.toMap();
          if (summary.value(QStringLiteral("workspaceId")).toString() == workspaceId) {
            summary.insert(QStringLiteral("deleted"), true);
            entry = summary;
            emit guard->workspaceSummariesChanged();
            break;
          }
        }
        guard->queueWorkspaceSummariesRefresh();
        guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
        guard->setSyncStatus(QStringLiteral("workspace deletion saved on this device"));
        guard->queueWorkspaceClosureDelivery(workspaceId, closureRoutes);
        emit guard->workspaceDeletionFinished(workspaceId, true, QString());
      }, Qt::QueuedConnection);
    });
    if (!accepted) {
      finishLocalMutation();
    }
    return accepted;
  }

void ChaftController::queueWorkspaceClosureDelivery(const QString &workspaceId,
                                                   const QStringList &closureRoutes) {
    if (m_publishWorkspaceJson == nullptr || m_freeString == nullptr) {
      emit workspaceClosureDeliveryFinished(workspaceId, 0, 0);
      return;
    }
    struct DeliveryAttempt {
      int submitted = 0;
      int remaining = 0;
      int contacted = 0;
    };
    const auto attempt = std::make_shared<DeliveryAttempt>();
    const QPointer<ChaftController> guard(this);
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    const auto workspaceIdBytes = workspaceId.toUtf8();
    const auto publishFn = m_publishWorkspaceJson;
    const auto freeString = m_freeString;
    const auto alive = m_executor.aliveToken();

    QStringList queuedRoutes;
    for (const auto &route : closureRoutes) {
      if (queuedRoutes.size() >= kMaxDirectPeerEndpointListSize) {
        break;
      }
      const auto endpoint = route.trimmed();
      if (queuedRoutes.contains(endpoint) || !peerAddressAvailableForSync(endpoint, false)) {
        continue;
      }
      const auto endpointBytes = endpoint.toUtf8();
      // Keep each attempt attached to the same workspace and profile even when
      // the owner switches workspaces before the peer responds.
      const bool accepted = m_executor.submit(
          [guard, alive, attempt, runtimeDir, identityFile, workspaceId,
           workspaceIdBytes, endpointBytes, publishFn, freeString] {
            if (!alive->load(std::memory_order_acquire)) {
              return;
            }
            QString error;
            const auto response = takeWorkerFfiString(
                publishFn(runtimeDir.constData(),
                          identityFile.isEmpty() ? nullptr : identityFile.constData(),
                          workspaceIdBytes.constData(), endpointBytes.constData()),
                freeString, &error);
            const auto value = resultValueFromWorkerJson(response, &error);
            const bool contacted = value.value(QStringLiteral("workspaceId")).toString() == workspaceId;
            if (guard.isNull()) {
              return;
            }
            QMetaObject::invokeMethod(guard.data(), [guard, attempt, workspaceId, contacted] {
              if (guard.isNull()) {
                return;
              }
              if (contacted) {
                ++attempt->contacted;
              }
              if (--attempt->remaining == 0) {
                guard->m_workspaceClosureDeliveriesInFlight.remove(workspaceId);
                emit guard->workspaceClosureDeliveryFinished(
                    workspaceId, attempt->submitted, attempt->contacted);
              }
            }, Qt::QueuedConnection);
          });
      if (accepted) {
        queuedRoutes.append(endpoint);
        ++attempt->submitted;
        ++attempt->remaining;
      }
    }
    if (attempt->submitted > 0) {
      m_workspaceClosureDeliveriesInFlight.insert(workspaceId);
      emit workspaceClosureDeliveryStarted(workspaceId);
    } else {
      emit workspaceClosureDeliveryFinished(workspaceId, 0, 0);
    }
  }

bool ChaftController::runWorkspaceOwnership(const QString &workspaceId,
                                            const QString &requestId,
                                            const QVariantMap &command) {
    if (workspaceId != m_workspaceId || m_workspaceOwnershipJson == nullptr ||
        !ensureRuntimeWorkspace()) {
      return false;
    }
    const auto commandJson = QJsonDocument::fromVariant(command).toJson(QJsonDocument::Compact);
    if (commandJson.isEmpty() || commandJson.size() > 8192) {
      return false;
    }

    const QPointer<ChaftController> guard(this);
    const auto ownershipFn = m_workspaceOwnershipJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    m_executor.submit([guard, ownershipFn, freeString, runtimeDir, identityFile,
                       workspaceId, requestId, commandJson]() {
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = ownershipFn(
          runtimeDir.constData(),
          identityFile.isEmpty() ? nullptr : identityFile.constData(),
          workspaceIdBytes.constData(), commandJson.constData());
      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, workspaceId, requestId, value, error]() {
            if (guard.isNull()) {
              return;
            }
            emit guard->workspaceOwnershipFinished(workspaceId, requestId,
                                                   value.toVariantMap(), error);
            const auto action = value.value(QStringLiteral("action")).toString();
            guard->queueRuntimeSnapshotRefreshIfCurrent(
                action == QStringLiteral("grant") ||
                    action == QStringLiteral("proposePrimaryTransfer") ||
                    action == QStringLiteral("finalizePrimaryTransfer"),
                workspaceId);
          },
          Qt::QueuedConnection);
    });
    return true;
}

void ChaftController::runMemberRoleUpdate(const QString &deviceId, const QString &role,
                           quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto updateFn = m_updateMemberRoleJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, updateFn, snapshotFn, snapshotLatestFn,
                         freeString, runtimeDir, identityFile, workspaceId,
                         deviceId, role, generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto deviceIdBytes = deviceId.toUtf8();
          const auto roleBytes = role.toUtf8();
          char *raw = updateFn(
              runtimeDirBytes.constData(),
              identityFileBytes.isEmpty() ? nullptr
                                          : identityFileBytes.constData(),
              workspaceIdBytes.constData(), deviceIdBytes.constData(),
              roleBytes.constData());

          QString error;
          const auto json = takeFfiString(raw, freeString, &error);
          const auto value =
              error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
          QJsonObject snapshotValue;
          QString snapshotError;
          if (!value.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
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
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                              workspaceId);
                  return;
                }
                if (value.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  guard->setSyncStatus(snapshotError);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(
                      QStringLiteral("role updated after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setSyncStatus(QStringLiteral("role updated"));
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runWorkspaceInvitePackage(const QString &deviceId, const QString &role,
                                 const QString &peerEndpoint,
                                 const QString &inviteeDisplayName,
                                 const QString &expiresAt,
                                 const QString &approvalPolicy,
                                 const QString &requestId,
                                 const QString &responseDeliveryPeerEndpoint,
                                 quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto inviteFn = m_inviteMemberJson;
    const auto recordInviteFn = m_recordWorkspaceInviteJson;
    const auto exportFn = m_exportWorkspaceKeyJson;
    const auto queueResponseOutboxFn = m_queueJoinResponseOutboxJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto workspaceName =
        m_workspaceSnapshot.value(QStringLiteral("name")).toString();
    const auto inviterDeviceId = m_deviceId.trimmed();
    const auto inviterDisplayName =
        profileDisplayNameForDevice(m_workspaceSnapshot, inviterDeviceId);
    const auto inviteId = generatedInviteId();
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, inviteFn, exportFn, snapshotFn, snapshotLatestFn, freeString,
         runtimeDir, identityFile, workspaceId, workspaceName, deviceId, role,
         peerEndpoint, inviteeDisplayName, expiresAt, approvalPolicy, requestId,
         responseDeliveryPeerEndpoint, inviterDeviceId, inviterDisplayName,
         inviteId, recordInviteFn, queueResponseOutboxFn, generation,
         timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto deviceIdBytes = deviceId.toUtf8();
          const auto roleBytes = role.toUtf8();
          const auto inviteIdBytes = inviteId.toUtf8();
          const auto inviteeDisplayNameBytes = inviteeDisplayName.toUtf8();
          const auto expiresAtBytes = expiresAt.toUtf8();
          const auto approvalPolicyBytes = approvalPolicy.toUtf8();
          const auto requestIdBytes = requestId.toUtf8();
          const auto syncExpectationBytes =
              inviteSyncExpectation(peerEndpoint, approvalPolicy).toUtf8();

          QString error;
          const auto inviteJson = takeWorkerFfiString(
              inviteFn(runtimeDirBytes.constData(),
                       identityFileBytes.isEmpty()
                           ? nullptr
                           : identityFileBytes.constData(),
                       workspaceIdBytes.constData(), deviceIdBytes.constData(),
                       roleBytes.constData()),
              freeString, &error);
          const auto inviteValue =
              error.isEmpty() ? resultValueFromWorkerJson(inviteJson, &error)
                              : QJsonObject();

          if (!inviteValue.isEmpty()) {
            const auto recordInviteJson = takeWorkerFfiString(
                recordInviteFn(runtimeDirBytes.constData(),
                               identityFileBytes.isEmpty()
                                   ? nullptr
                                   : identityFileBytes.constData(),
                               workspaceIdBytes.constData(),
                               inviteIdBytes.constData(), deviceIdBytes.constData(),
                               inviteeDisplayNameBytes.constData(),
                               roleBytes.constData(),
                               requestIdBytes.isEmpty()
                                   ? nullptr
                                   : requestIdBytes.constData(),
                               expiresAtBytes.constData(),
                               approvalPolicyBytes.constData(),
                               syncExpectationBytes.constData()),
                freeString, &error);
            if (error.isEmpty()) {
              resultValueFromWorkerJson(recordInviteJson, &error);
            }
          }

          QJsonObject workspaceKey;
          if (!inviteValue.isEmpty()) {
            const auto exportJson = takeWorkerFfiString(
                exportFn(runtimeDirBytes.constData(),
                         identityFileBytes.isEmpty()
                             ? nullptr
                             : identityFileBytes.constData(),
                         workspaceIdBytes.constData()),
                freeString, &error);
            workspaceKey = error.isEmpty()
                               ? resultValueFromWorkerJson(exportJson, &error)
                               : QJsonObject();
            if (error.isEmpty() && !exportedWorkspaceKeyLooksValid(workspaceKey)) {
              error = QStringLiteral("workspace access export required");
            }
          }

          QString packageJson;
          bool queuedResponseDelivery = false;
          if (error.isEmpty()) {
            const auto packageBytes = workspaceInvitePackageJson(
                workspaceId, workspaceName, inviteId, requestId, deviceId, inviteeDisplayName,
                role, peerEndpoint, inviterDeviceId, inviterDisplayName,
                expiresAt, approvalPolicy,
                workspaceKey);
            if (packageBytes.size() > kMaxKeyTransferJsonBytes) {
              error = QStringLiteral("invite package is too large");
            } else {
              packageJson = QString::fromUtf8(packageBytes);
            }
          }
          if (error.isEmpty() && queueResponseOutboxFn != nullptr &&
              !requestId.isEmpty() && !responseDeliveryPeerEndpoint.isEmpty()) {
            const auto responseDeliveryPeerEndpointBytes =
                responseDeliveryPeerEndpoint.toUtf8();
            const auto packageJsonBytes = packageJson.toUtf8();
            QString queueError;
            const auto queuedJson = takeWorkerFfiString(
                queueResponseOutboxFn(runtimeDirBytes.constData(),
                                      responseDeliveryPeerEndpointBytes.constData(),
                                      workspaceIdBytes.constData(),
                                      packageJsonBytes.constData()),
                freeString, &queueError);
            const auto queuedValue =
                queueError.isEmpty()
                    ? resultValueFromWorkerJson(queuedJson, &queueError)
                    : QJsonObject();
            queuedResponseDelivery = !queuedValue.isEmpty();
          }

          QJsonObject snapshotValue;
          QString snapshotError;
          if (error.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, packageJson, error, snapshotValue, snapshotError,
               workspaceId, generation, queuedResponseDelivery]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setKeyTransferInFlight(false);
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(error.isEmpty(),
                                                              workspaceId);
                  return;
                }
                if (!error.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  guard->setSyncStatus(snapshotError);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(
                      QStringLiteral("invite created after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setKeyTransferJson(packageJson);
                guard->setSyncStatus(
                    queuedResponseDelivery
                        ? QStringLiteral("invite ready; delivery queued")
                        : QStringLiteral("invite ready to share"));
                if (queuedResponseDelivery) {
                  guard->queueJoinResponseOutboxDrain();
                }
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runClaimableWorkspaceInvite(const QString &inviteLabel,
                                   const QString &role,
                                   const QString &peerEndpoint,
                                   const QString &expiresAt,
                                   std::uint32_t maxClaims, bool peerShareable,
                                   quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto createFn = m_createWorkspaceInviteWithMaxClaimsJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    const auto syncExpectation = peerShareable
        ? QStringLiteral("peer_shareable")
        : (peerEndpoint.isEmpty() ? QStringLiteral("history_after_claim")
                                  : QStringLiteral("history_from_inviter"));
    m_executor.submit(
        [guard, createFn, snapshotFn, snapshotLatestFn, freeString, runtimeDir,
         identityFile, workspaceId, inviteLabel, role, peerEndpoint, expiresAt,
         maxClaims, syncExpectation, peerShareable, generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto inviteLabelBytes = inviteLabel.toUtf8();
          const auto roleBytes = role.toUtf8();
          const auto expiresAtBytes = expiresAt.toUtf8();
          const auto peerEndpointBytes = peerEndpoint.toUtf8();
          const auto syncExpectationBytes = syncExpectation.toUtf8();

          QString error;
          const auto json = takeWorkerFfiString(
              createFn(runtimeDirBytes.constData(),
                       identityFileBytes.isEmpty()
                           ? nullptr
                           : identityFileBytes.constData(),
                       workspaceIdBytes.constData(), inviteLabelBytes.constData(),
                       roleBytes.constData(), maxClaims,
                       expiresAtBytes.constData(),
                       peerEndpointBytes.constData(),
                       syncExpectationBytes.constData()),
              freeString, &error);
          const auto value =
              error.isEmpty() ? resultValueFromWorkerJson(json, &error)
                              : QJsonObject();
          const auto artifact = value.value(QStringLiteral("artifact")).toObject();
          QString artifactJson;
          if (peerShareable && !artifact.isEmpty()
              && !artifact.value(QStringLiteral("peerSharing")).isObject()) {
            error = QStringLiteral("Update Chaft before creating a peer-shareable invite.");
          } else if (!artifact.isEmpty()) {
            artifactJson = QString::fromUtf8(
                QJsonDocument(artifact).toJson(QJsonDocument::Compact));
          }

          QJsonObject snapshotValue;
          QString snapshotError;
          if (!value.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, value, artifactJson, error, snapshotValue, workspaceId,
               generation]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setKeyTransferInFlight(false);
                if (value.isEmpty() || artifactJson.isEmpty()) {
                  guard->setSyncStatus(
                      error.isEmpty() ? QStringLiteral("secure invite unavailable")
                                      : error);
                  return;
                }
                // Runtime success activates the capability. Persist it before
                // relying on the follow-up snapshot so refresh failure cannot
                // leave an active invite with no shareable artifact.
                const auto artifactRemembered =
                    guard->rememberWorkspaceInviteArtifact(artifactJson);
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(
                      artifactRemembered
                          ? QStringLiteral(
                                "secure invite created and saved after switching workspaces")
                          : QStringLiteral(
                                "secure invite created after switching workspaces; return and save it before quitting"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setKeyTransferJson(artifactJson);
                if (snapshotValue.isEmpty()) {
                  guard->setSyncStatus(
                      artifactRemembered
                          ? QStringLiteral(
                                "secure invite ready; workspace refresh will retry")
                          : QStringLiteral(
                                "secure invite ready; copy or save it before creating another"));
                  guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
                  return;
                }
                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->setSyncStatus(
                    artifactRemembered
                        ? QStringLiteral("secure invite ready to share")
                        : QStringLiteral(
                              "secure invite ready; copy or save it before creating another"));
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runWorkspaceInviteClaim(const QString &claimJson, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto claimFn = m_claimWorkspaceInviteJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, claimFn, snapshotFn, snapshotLatestFn, freeString, runtimeDir,
         identityFile, workspaceId, claimJson, generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto claimBytes = claimJson.toUtf8();

          QString error;
          const auto resultJson = takeWorkerFfiString(
              claimFn(runtimeDirBytes.constData(),
                      identityFileBytes.isEmpty()
                          ? nullptr
                          : identityFileBytes.constData(),
                      claimBytes.constData()),
              freeString, &error);
          const auto value =
              error.isEmpty() ? resultValueFromWorkerJson(resultJson, &error)
                              : QJsonObject();
          const auto response = value.value(QStringLiteral("response")).toObject();
          const auto responseBytes =
              response.isEmpty()
                  ? QByteArray()
                  : QJsonDocument(response).toJson(QJsonDocument::Indented);
          if (error.isEmpty() &&
              responseBytes.size() > kMaxKeyTransferJsonBytes) {
            error = QStringLiteral("secure access response is too large");
          }

          QJsonObject snapshotValue;
          QString snapshotError;
          if (error.isEmpty() && !responseBytes.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, workspaceId, generation, error, responseBytes,
               snapshotValue, snapshotError]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setKeyTransferInFlight(false);
                if (!error.isEmpty() || responseBytes.isEmpty()) {
                  const auto message =
                      error.isEmpty()
                          ? QStringLiteral(
                                "invite join request could not be approved")
                          : error;
                  guard->setSyncStatus(message);
                  emit guard->workspaceInviteClaimFinished(false, message);
                  return;
                }

                if (guard->m_workspaceId == workspaceId &&
                    generation >= guard->m_lastAppliedRuntimeWriteGeneration) {
                  if (!snapshotValue.isEmpty()) {
                    guard->applyRuntimeSnapshot(snapshotValue, false);
                    guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  } else {
                    guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
                  }
                }
                guard->setKeyTransferJson(QString::fromUtf8(responseBytes));
                const auto message = snapshotValue.isEmpty() &&
                                             !snapshotError.isEmpty()
                                         ? QStringLiteral(
                                               "secure access ready; workspace refresh will retry")
                                         : QStringLiteral(
                                               "secure access ready to return");
                guard->setSyncStatus(message);
                emit guard->workspaceInviteClaimFinished(true, message);
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runWorkspaceApprovalInvitePackage(const QString &deviceId,
                                         const QString &role,
                                         const QString &peerEndpoint,
                                         const QString &inviteeDisplayName,
                                         const QString &expiresAt,
                                         quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto recordInviteFn = m_recordWorkspaceInviteJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto workspaceName =
        m_workspaceSnapshot.value(QStringLiteral("name")).toString();
    const auto inviterDeviceId = m_deviceId.trimmed();
    const auto inviterDisplayName =
        profileDisplayNameForDevice(m_workspaceSnapshot, inviterDeviceId);
    const auto inviteId = generatedInviteId();
    const auto approvalPolicy = QStringLiteral("admin_required");
    const auto syncExpectation = inviteSyncExpectation(peerEndpoint, approvalPolicy);
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, snapshotFn, snapshotLatestFn, freeString, runtimeDir,
         identityFile, workspaceId, workspaceName, deviceId, role, peerEndpoint,
         inviteeDisplayName, expiresAt, inviterDeviceId, inviterDisplayName,
         inviteId, recordInviteFn, approvalPolicy, syncExpectation, generation,
         timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto deviceIdBytes = deviceId.toUtf8();
          const auto roleBytes = role.toUtf8();
          const auto inviteIdBytes = inviteId.toUtf8();
          const auto inviteeDisplayNameBytes = inviteeDisplayName.toUtf8();
          const auto expiresAtBytes = expiresAt.toUtf8();
          const auto approvalPolicyBytes = approvalPolicy.toUtf8();
          const auto syncExpectationBytes = syncExpectation.toUtf8();

          QString error;
          const auto recordInviteJson = takeWorkerFfiString(
              recordInviteFn(runtimeDirBytes.constData(),
                             identityFileBytes.isEmpty()
                                 ? nullptr
                                 : identityFileBytes.constData(),
                             workspaceIdBytes.constData(),
                             inviteIdBytes.constData(), deviceIdBytes.constData(),
                             inviteeDisplayNameBytes.constData(),
                             roleBytes.constData(), nullptr,
                             expiresAtBytes.constData(),
                             approvalPolicyBytes.constData(),
                             syncExpectationBytes.constData()),
              freeString, &error);
          if (error.isEmpty()) {
            resultValueFromWorkerJson(recordInviteJson, &error);
          }

          QString packageJson;
          if (error.isEmpty()) {
            const auto packageBytes = workspaceInvitePackageJson(
                workspaceId, workspaceName, inviteId, QString(), deviceId,
                inviteeDisplayName, role, peerEndpoint, inviterDeviceId,
                inviterDisplayName, expiresAt, approvalPolicy, QJsonObject());
            if (packageBytes.size() > kMaxKeyTransferJsonBytes) {
              error = QStringLiteral("invite package is too large");
            } else {
              packageJson = QString::fromUtf8(packageBytes);
            }
          }

          QJsonObject snapshotValue;
          QString snapshotError;
          if (error.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, packageJson, error, snapshotValue, snapshotError,
               workspaceId, generation]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setKeyTransferInFlight(false);
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(error.isEmpty(),
                                                              workspaceId);
                  return;
                }
                if (!error.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  guard->setSyncStatus(snapshotError);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(
                      QStringLiteral("approval invite created after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setKeyTransferJson(packageJson);
                guard->setSyncStatus(QStringLiteral("approval invite ready to share"));
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runWorkspaceAccessPolicyUpdate(const QString &accessPolicy,
                                      quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto updateFn = m_updateWorkspaceAccessPolicyJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, updateFn, snapshotFn, snapshotLatestFn,
                         freeString, runtimeDir, identityFile, workspaceId,
                         accessPolicy, generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto accessPolicyBytes = accessPolicy.toUtf8();
          char *raw = updateFn(
              runtimeDirBytes.constData(),
              identityFileBytes.isEmpty() ? nullptr
                                          : identityFileBytes.constData(),
              workspaceIdBytes.constData(), accessPolicyBytes.constData());

          QString error;
          const auto json = takeFfiString(raw, freeString, &error);
          const auto value =
              error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
          QJsonObject snapshotValue;
          QString snapshotError;
          if (!value.isEmpty()) {
            snapshotValue = latestRuntimeSnapshotValue(
                snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
                identityFileBytes, workspaceIdBytes, timelineLimit,
                &snapshotError);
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
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                              workspaceId);
                  return;
                }
                if (value.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  guard->setSyncStatus(snapshotError);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(QStringLiteral(
                      "workspace access refreshed after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setSyncStatus(QStringLiteral("workspace access refreshed"));
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runMemberRemove(const QString &deviceId, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto openMlsFn = m_removeMemberWithOpenMlsJson;
    const auto rotationFn = m_removeMemberWithKeyRotationJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, openMlsFn, rotationFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, deviceId,
                                    generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto deviceIdBytes = deviceId.toUtf8();

      QJsonObject value;
      QString error;
      QString openMlsError;
      QString successStatus;
      if (openMlsFn != nullptr) {
        char *raw = openMlsFn(
            runtimeDirBytes.constData(),
            identityFileBytes.isEmpty() ? nullptr
                                        : identityFileBytes.constData(),
            workspaceIdBytes.constData(), deviceIdBytes.constData());
        const auto json = takeFfiString(raw, freeString, &openMlsError);
        if (openMlsError.isEmpty()) {
          value = resultValueFromJson(json, &openMlsError);
        }
        if (!value.isEmpty()) {
          successStatus = QStringLiteral("workspace member removed");
        } else if (!shouldFallbackFromOpenMlsRemovalError(openMlsError)) {
          error = openMlsError;
        }
      }

      if (value.isEmpty() && error.isEmpty()) {
        if (rotationFn == nullptr) {
          error = openMlsError.isEmpty()
                      ? QStringLiteral("member removal unavailable")
                      : openMlsError;
        } else {
          QString rotationError;
          char *raw = rotationFn(
              runtimeDirBytes.constData(),
              identityFileBytes.isEmpty() ? nullptr
                                          : identityFileBytes.constData(),
              workspaceIdBytes.constData(), deviceIdBytes.constData());
          const auto json = takeFfiString(raw, freeString, &rotationError);
          if (rotationError.isEmpty()) {
            value = resultValueFromJson(json, &rotationError);
          }
          if (value.isEmpty()) {
            error = rotationError.isEmpty() ? openMlsError : rotationError;
          } else {
            successStatus =
                QStringLiteral("workspace member removed and workspace access refreshed");
          }
        }
      }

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
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                          workspaceId);
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }
            if (snapshotValue.isEmpty()) {
              guard->setSyncStatus(snapshotError);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(
                  QStringLiteral("workspace member removed after workspace "
                                 "switch"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(successStatus);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelMemberAdd(const QString &channelId, const QString &deviceId,
                           quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto addFn = m_addChannelMemberJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    const bool submitted = m_executor.submit([guard, addFn, snapshotFn, snapshotLatestFn,
                                    freeString, runtimeDir, identityFile,
                                    workspaceId, channelId, deviceId,
                                    generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      const auto deviceIdBytes = deviceId.toUtf8();
      char *raw = addFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), channelIdBytes.constData(),
          deviceIdBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto provisioningState =
          value.value(QStringLiteral("provisioningState")).toString().trimmed();
      const auto provisioningError =
          value.value(QStringLiteral("provisioningError")).toString().trimmed();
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
          [guard, value, snapshotValue, error, snapshotError, workspaceId, channelId, deviceId,
           provisioningState, provisioningError, generation]() {
            if (guard.isNull()) {
              return;
            }
            const auto outcome = value.isEmpty() ? QStringLiteral("failed")
                : provisioningState.isEmpty() || provisioningState == QStringLiteral("ready")
                    || provisioningState == QStringLiteral("mls_welcome_published")
                    ? QStringLiteral("saved")
                    : provisioningState == QStringLiteral("failed")
                        ? QStringLiteral("provisioning_failed") : QStringLiteral("pending");
            emit guard->roomMembershipChangeFinished(workspaceId, channelId, deviceId, true, outcome);
            if (!value.isEmpty() && guard->m_workspaceId == workspaceId) {
              guard->noteLocalWorkspaceMutationCommitted();
            }
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                          workspaceId);
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }
            if (snapshotValue.isEmpty()) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
              guard->setSyncStatus(snapshotError);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(QStringLiteral(
                  "room access granted after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            if (provisioningState.isEmpty() ||
                provisioningState == QStringLiteral("ready") ||
                provisioningState == QStringLiteral("mls_welcome_published")) {
              guard->setSyncStatus(
                  QStringLiteral("room access prepared for this teammate"));
            } else if (provisioningState == QStringLiteral("failed")) {
              if (!provisioningError.isEmpty()) {
                qWarning("Chaft room-membership provisioning failed: %s",
                         qPrintable(provisioningError));
              }
              guard->setSyncStatus(QStringLiteral(
                  "Room membership was saved, but secure access could not be "
                  "prepared. Ask the teammate to keep Chaft open, then check "
                  "for updates."));
            } else {
              guard->setSyncStatus(QStringLiteral(
                  "Room membership saved; secure access is still preparing. "
                  "Keep Chaft open while it finishes."));
            }
          },
          Qt::QueuedConnection);
    });
    if (!submitted) {
      setSyncStatus(QStringLiteral("could not start room access change"));
      emit roomMembershipChangeFinished(workspaceId, channelId, deviceId, true, QStringLiteral("failed"));
    }
  }

void ChaftController::runChannelMemberRemove(const QString &channelId, const QString &deviceId,
                              quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto openMlsFn = m_removeChannelMemberWithOpenMlsJson;
    const auto rotationFn = m_removeChannelMemberWithKeyRotationJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    const bool submitted = m_executor.submit([guard, openMlsFn, rotationFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId,
                                    deviceId, generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      const auto deviceIdBytes = deviceId.toUtf8();

      QJsonObject value;
      QString error;
      QString openMlsError;
      QString successStatus;
      if (openMlsFn != nullptr) {
        char *raw = openMlsFn(
            runtimeDirBytes.constData(),
            identityFileBytes.isEmpty() ? nullptr
                                        : identityFileBytes.constData(),
            workspaceIdBytes.constData(), channelIdBytes.constData(),
            deviceIdBytes.constData());
        const auto json = takeFfiString(raw, freeString, &openMlsError);
        if (openMlsError.isEmpty()) {
          value = resultValueFromJson(json, &openMlsError);
        }
        if (!value.isEmpty()) {
          successStatus = QStringLiteral("room access removed");
        } else if (!shouldFallbackFromOpenMlsRemovalError(openMlsError)) {
          error = openMlsError;
        }
      }

      if (value.isEmpty() && error.isEmpty()) {
        if (rotationFn == nullptr) {
          error = openMlsError.isEmpty()
                      ? QStringLiteral("room access removal unavailable")
                      : openMlsError;
        } else {
          QString rotationError;
          char *raw = rotationFn(
              runtimeDirBytes.constData(),
              identityFileBytes.isEmpty() ? nullptr
                                          : identityFileBytes.constData(),
              workspaceIdBytes.constData(), channelIdBytes.constData(),
              deviceIdBytes.constData());
          const auto json = takeFfiString(raw, freeString, &rotationError);
          if (rotationError.isEmpty()) {
            value = resultValueFromJson(json, &rotationError);
          }
          if (value.isEmpty()) {
            error = rotationError.isEmpty() ? openMlsError : rotationError;
          } else {
            successStatus =
                QStringLiteral("room access removed and refreshed");
          }
        }
      }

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
          [guard, value, snapshotValue, error, snapshotError, workspaceId, channelId, deviceId,
           successStatus, generation]() {
            if (guard.isNull()) {
              return;
            }
            const auto outcome = value.isEmpty() ? QStringLiteral("failed") : QStringLiteral("saved");
            emit guard->roomMembershipChangeFinished(workspaceId, channelId, deviceId, false, outcome);
            if (!value.isEmpty() && guard->m_workspaceId == workspaceId) {
              guard->noteLocalWorkspaceMutationCommitted();
            }
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                          workspaceId);
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }
            if (snapshotValue.isEmpty()) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
              guard->setSyncStatus(snapshotError);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(
                  QStringLiteral("room access removed after workspace "
                                 "switch"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(successStatus);
          },
          Qt::QueuedConnection);
    });
    if (!submitted) {
      setSyncStatus(QStringLiteral("could not start room access change"));
      emit roomMembershipChangeFinished(workspaceId, channelId, deviceId, false, QStringLiteral("failed"));
    }
  }

} // namespace chaft::desktop
