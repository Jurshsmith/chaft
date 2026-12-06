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
namespace {

const auto kInviteDenialKind = QStringLiteral("chaft.workspace-invite-denial.v1");

QJsonObject verifiedDenialUpdate(RuntimeWorkspaceInviteEnvelopeResultJsonFn verifyFn,
                                 FreeStringFn freeString, const QByteArray &runtimeDir,
                                 const QByteArray &identityFile, const QJsonObject &response) {
  if (verifyFn == nullptr || response.value(QStringLiteral("kind")).toString() != kInviteDenialKind) {
    return {};
  }
  const auto bytes = QJsonDocument(response).toJson(QJsonDocument::Compact);
  QString error;
  const auto result = takeFfiString(
      verifyFn(runtimeDir.constData(), identityFile.isEmpty() ? nullptr : identityFile.constData(),
               bytes.constData()), freeString, &error, kMaxKeyTransferJsonBytes);
  auto verified = error.isEmpty() ? resultValueFromJson(result, &error) : QJsonObject{};
  if (verified.isEmpty()) {
    return {};
  }
  for (const auto &field : {QStringLiteral("workspaceId"), QStringLiteral("inviteId"),
                            QStringLiteral("requestId")}) {
    const auto value = verified.value(field).toString();
    if (value.isEmpty() || value != response.value(field).toString()) {
      return {};
    }
  }
  const auto status = verifiedInviteDenialStatus(verified.value(QStringLiteral("reason")).toString());
  if (status.isEmpty()) {
    return {};
  }
  verified.insert(QStringLiteral("status"), status);
  verified.insert(QStringLiteral("resolvedAt"), response.value(QStringLiteral("createdAt")));
  return verified;
}

} // namespace

void ChaftController::runJoinRequestInboxRefresh(const QString &workspaceId,
                                  quint64 generation, bool userInitiated) {
    const QPointer<ChaftController> guard(this);
    const auto listFn = m_listJoinRequestInboxForWorkspaceJson;
    const auto ackFn = m_ackJoinRequestInboxEntryJson;
    const auto recordFn = m_recordWorkspaceJoinRequestJson;
    const auto recordWithResponseRouteFn =
        m_recordWorkspaceJoinRequestWithResponseRouteJson;
    const auto claimInviteFn = m_claimWorkspaceInviteJson;
    const auto stageResponseFn = m_stageJoinResponseInboxJson;
    const auto queueResponseOutboxFn = m_queueJoinResponseOutboxJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto timelineLimit = configuredTimelineLimit();
    const auto canManageAccess =
        workspaceMemberCanManageAccess(m_workspaceSnapshot, workspaceId, m_deviceId);
    m_executor.submit(
        [guard, listFn, ackFn, recordFn, recordWithResponseRouteFn,
         claimInviteFn, stageResponseFn, queueResponseOutboxFn, snapshotFn,
         snapshotLatestFn, freeString, runtimeDir, identityFile, workspaceId,
         generation, userInitiated, timelineLimit, canManageAccess]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();

          QString error;
          const auto listJson = takeFfiString(
              listFn(runtimeDirBytes.constData(), workspaceIdBytes.constData(),
                     kMaxJoinRequestInboxEntries),
              freeString, &error);
          const auto inboxValue =
              error.isEmpty() ? resultValueFromJson(listJson, &error)
                              : QJsonObject();
          int recordedCount = 0;
          int claimedCount = 0;
          int deniedCount = 0;
          int queuedClaimResponseCount = 0;
          int skippedCount = 0;
          QString firstRecordError;

          if (!inboxValue.isEmpty()) {
            const auto entries =
                inboxValue.value(QStringLiteral("entries")).toArray();
            for (const auto &entryValue : entries) {
              const auto entry = entryValue.toObject();
              const auto entryId =
                  entry.value(QStringLiteral("entryId")).toString().trimmed();
              const auto entryWorkspaceId =
                  entry.value(QStringLiteral("workspaceId")).toString().trimmed();
              const auto requestText =
                  entry.value(QStringLiteral("requestText")).toString().trimmed();
              if (entryId.isEmpty() || requestText.isEmpty()) {
                ++skippedCount;
                continue;
              }

              QJsonParseError parseError;
              const auto requestDocument =
                  QJsonDocument::fromJson(requestText.toUtf8(), &parseError);
              if (parseError.error != QJsonParseError::NoError ||
                  !requestDocument.isObject()) {
                ++skippedCount;
                continue;
              }
              const auto request = requestDocument.object();
              const auto requestKind =
                  request.value(QStringLiteral("kind")).toString().trimmed();
              if (requestKind != QStringLiteral("chaft.workspace-join-request.v1") &&
                  requestKind !=
                      QStringLiteral("chaft.workspace-invite-claim.v1")) {
                ++skippedCount;
                continue;
              }

              auto targetWorkspaceId =
                  request.value(QStringLiteral("workspaceId"))
                      .toString()
                      .trimmed();
              if (targetWorkspaceId.isEmpty()) {
                targetWorkspaceId = entryWorkspaceId;
              }
              if (!targetWorkspaceId.isEmpty() &&
                  targetWorkspaceId != workspaceId) {
                continue;
              }

              const bool coordinatedClaim = workspaceInviteClaimRunsOnMember(request);
              if (!canManageAccess && !coordinatedClaim) {
                continue;
              }

              if (requestKind ==
                  QStringLiteral("chaft.workspace-invite-claim.v1")) {
                const auto requestTextBytes = requestText.toUtf8();
                QString claimError;
                const auto claimJson = takeFfiString(
                    claimInviteFn(
                        runtimeDirBytes.constData(),
                        identityFileBytes.isEmpty()
                            ? nullptr
                            : identityFileBytes.constData(),
                        requestTextBytes.constData()),
                    freeString, &claimError);
                const auto claimValue =
                    claimError.isEmpty()
                        ? resultValueFromJson(claimJson, &claimError)
                        : QJsonObject();
                const auto denial = claimValue.value(QStringLiteral("denial")).toObject();
                const bool denied = coordinatedClaim &&
                    denial.value(QStringLiteral("kind")).toString() == kInviteDenialKind;
                const auto response = denied
                    ? denial : claimValue.value(QStringLiteral("response")).toObject();
                if (claimValue.isEmpty() || response.isEmpty()) {
                  if (firstRecordError.isEmpty()) {
                    firstRecordError = claimError;
                  }
                  if (!coordinatedClaim && workspaceInviteClaimErrorIsTerminal(claimError)) {
                    const auto entryIdBytes = entryId.toUtf8();
                    QString ackError;
                    const auto ackJson = takeFfiString(
                        ackFn(runtimeDirBytes.constData(),
                              entryIdBytes.constData()),
                        freeString, &ackError);
                    const auto ackValue =
                        ackError.isEmpty()
                            ? resultValueFromJson(ackJson, &ackError)
                            : QJsonObject();
                    if (!ackValue.isEmpty()) {
                      ++skippedCount;
                    } else if (firstRecordError.isEmpty()) {
                      firstRecordError = ackError;
                    }
                  }
                  continue;
                }
                const auto responseBytes =
                    QJsonDocument(response).toJson(QJsonDocument::Compact);
                const auto responsePeerEndpoint =
                    request.value(QStringLiteral("responsePeerEndpoint"))
                        .toString()
                        .trimmed();
                // Persist the host's pull fallback before attempting the
                // invitee's advertised route. A queued direct delivery only
                // proves that a retry record exists; the endpoint may be stale.
                // The inbox copy keeps the response recoverable by its exact
                // request ID without exposing other workspace responses.
                QString responseStageError;
                const auto stageJson = takeFfiString(
                    stageResponseFn(runtimeDirBytes.constData(),
                                    workspaceIdBytes.constData(),
                                    responseBytes.constData()),
                    freeString, &responseStageError);
                const auto stageValue =
                    responseStageError.isEmpty()
                        ? resultValueFromJson(stageJson, &responseStageError)
                        : QJsonObject();
                if (stageValue.isEmpty()) {
                  if (firstRecordError.isEmpty()) {
                    firstRecordError = responseStageError;
                  }
                  continue;
                }

                if (queueResponseOutboxFn != nullptr &&
                    !responsePeerEndpoint.isEmpty()) {
                  const auto responsePeerEndpointBytes =
                      responsePeerEndpoint.toUtf8();
                  QString queueError;
                  const auto queuedJson = takeFfiString(
                      queueResponseOutboxFn(
                          runtimeDirBytes.constData(),
                          responsePeerEndpointBytes.constData(),
                          workspaceIdBytes.constData(), responseBytes.constData()),
                      freeString, &queueError);
                  const auto queuedValue =
                      queueError.isEmpty()
                          ? resultValueFromJson(queuedJson, &queueError)
                          : QJsonObject();
                  if (!queuedValue.isEmpty()) {
                    ++queuedClaimResponseCount;
                  }
                }

                const auto entryIdBytes = entryId.toUtf8();
                QString ackError;
                const auto ackJson = takeFfiString(
                    ackFn(runtimeDirBytes.constData(), entryIdBytes.constData()),
                    freeString, &ackError);
                const auto ackValue =
                    ackError.isEmpty()
                        ? resultValueFromJson(ackJson, &ackError)
                        : QJsonObject();
                if (ackValue.isEmpty()) {
                  if (firstRecordError.isEmpty()) {
                    firstRecordError = ackError;
                  }
                  continue;
                }
                if (denied) {
                  ++deniedCount;
                } else {
                  ++recordedCount;
                  ++claimedCount;
                }
                continue;
              }

              auto requestId =
                  request.value(QStringLiteral("requestId")).toString().trimmed();
              if (requestId.isEmpty()) {
                requestId = entryId;
              }
              const auto deviceId =
                  request.value(QStringLiteral("deviceId")).toString().trimmed();
              if (deviceId.isEmpty()) {
                ++skippedCount;
                continue;
              }
              const auto displayName =
                  request.value(QStringLiteral("displayName"))
                      .toString()
                      .trimmed();
              const auto note =
                  request.value(QStringLiteral("note")).toString().trimmed();
              auto sourceType =
                  request.value(QStringLiteral("sourceType"))
                      .toString()
                      .trimmed();
              if (sourceType.isEmpty()) {
                sourceType = QStringLiteral("direct_peer");
              }
              const auto sourceInviteId =
                  request.value(QStringLiteral("sourceInviteId"))
                      .toString()
                      .trimmed();
              const auto sourceDisplayName =
                  request.value(QStringLiteral("sourceDisplayName"))
                      .toString()
                      .trimmed();
              const auto sourceApprovalPolicy =
                  request.value(QStringLiteral("sourceApprovalPolicy"))
                      .toString()
                      .trimmed();
              const auto responsePeerEndpoint =
                  request.value(QStringLiteral("responsePeerEndpoint"))
                      .toString()
                      .trimmed();

              const auto requestIdBytes = requestId.toUtf8();
              const auto deviceIdBytes = deviceId.toUtf8();
              const auto displayNameBytes = displayName.toUtf8();
              const auto noteBytes = note.toUtf8();
              const auto sourceTypeBytes = sourceType.toUtf8();
              const auto sourceInviteIdBytes = sourceInviteId.toUtf8();
              const auto sourceDisplayNameBytes = sourceDisplayName.toUtf8();
              const auto sourceApprovalPolicyBytes =
                  sourceApprovalPolicy.toUtf8();
              const auto responsePeerEndpointBytes =
                  responsePeerEndpoint.toUtf8();
              QString recordError;
              const auto recordJson = takeFfiString(
                  recordWithResponseRouteFn != nullptr
                      ? recordWithResponseRouteFn(
                            runtimeDirBytes.constData(),
                            identityFileBytes.isEmpty()
                                ? nullptr
                                : identityFileBytes.constData(),
                            workspaceIdBytes.constData(),
                            requestIdBytes.constData(), deviceIdBytes.constData(),
                            displayNameBytes.constData(), noteBytes.constData(),
                            sourceTypeBytes.constData(),
                            sourceInviteIdBytes.constData(),
                            sourceDisplayNameBytes.constData(),
                            sourceApprovalPolicyBytes.constData(),
                            responsePeerEndpointBytes.isEmpty()
                                ? nullptr
                                : responsePeerEndpointBytes.constData())
                      : recordFn(runtimeDirBytes.constData(),
                                 identityFileBytes.isEmpty()
                                     ? nullptr
                                     : identityFileBytes.constData(),
                                 workspaceIdBytes.constData(),
                                 requestIdBytes.constData(),
                                 deviceIdBytes.constData(),
                                 displayNameBytes.constData(),
                                 noteBytes.constData(),
                                 sourceTypeBytes.constData(),
                                 sourceInviteIdBytes.constData(),
                                 sourceDisplayNameBytes.constData(),
                                 sourceApprovalPolicyBytes.constData()),
                  freeString, &recordError);
              const auto recordValue =
                  recordError.isEmpty()
                      ? resultValueFromJson(recordJson, &recordError)
                      : QJsonObject();
              if (recordValue.isEmpty()) {
                if (firstRecordError.isEmpty()) {
                  firstRecordError = recordError;
                }
                continue;
              }

              const auto entryIdBytes = entryId.toUtf8();
              QString ackError;
              const auto ackJson = takeFfiString(
                  ackFn(runtimeDirBytes.constData(), entryIdBytes.constData()),
                  freeString, &ackError);
              const auto ackValue =
                  ackError.isEmpty() ? resultValueFromJson(ackJson, &ackError)
                                     : QJsonObject();
              if (ackValue.isEmpty()) {
                if (firstRecordError.isEmpty()) {
                  firstRecordError = ackError;
                }
                continue;
              }

              ++recordedCount;
            }
          }

          QJsonObject snapshotValue;
          QString snapshotError;
          if (recordedCount > 0) {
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
              [guard, workspaceId, generation, userInitiated, inboxValue, error,
               firstRecordError, snapshotValue, snapshotError, recordedCount,
               skippedCount, claimedCount, deniedCount, queuedClaimResponseCount]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setJoinRequestInboxInFlight(false);
                if (queuedClaimResponseCount > 0) {
                  guard->queueJoinResponseOutboxDrain();
                }
                if (generation != guard->m_joinRequestInboxGeneration ||
                    guard->m_workspaceId != workspaceId) {
                  return;
                }

                if (inboxValue.isEmpty()) {
                  if (userInitiated) {
                    guard->setSyncStatus(error);
                  }
                  return;
                }
                if (recordedCount > 0) {
                  if (snapshotValue.isEmpty()) {
                    guard->setSyncStatus(snapshotError);
                    return;
                  }
                  guard->applyRuntimeSnapshot(snapshotValue, false);
                  const auto status =
                      claimedCount > 0
                          ? (claimedCount == 1
                                 ? QStringLiteral("1 invite join request approved")
                                 : QStringLiteral(
                                       "%1 invite join requests approved")
                                       .arg(claimedCount))
                          : (recordedCount == 1
                                 ? QStringLiteral("1 access request received")
                                 : QStringLiteral("%1 access requests received")
                                       .arg(recordedCount));
                  guard->setSyncStatus(status);
                  return;
                }
                if (userInitiated && deniedCount > 0) {
                  guard->setSyncStatus(QStringLiteral("signed invite denial ready for the requester"));
                  return;
                }
                if (userInitiated && !firstRecordError.isEmpty()) {
                  guard->setSyncStatus(firstRecordError);
                  return;
                }
                if (userInitiated && skippedCount > 0) {
                  guard->setSyncStatus(
                      QStringLiteral("some access requests need review"));
                  return;
                }
                if (userInitiated) {
                  guard->setSyncStatus(QStringLiteral("no new access requests"));
                }
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runWorkspaceJoinRequestDirectSubmit(const QStringList &peerEndpoints,
                                           const QString &workspaceId,
                                           const QString &requestJson,
                                           const QString &requestId) {
    setJoinRequestSubmitInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto submitFn = m_submitJoinRequestDirectJson;
    const auto queueOutboxFn = m_queueJoinRequestOutboxJson;
    const auto submitOutboxFn = m_submitJoinRequestOutboxEntryDirectJson;
    const auto ackOutboxFn = m_ackJoinRequestOutboxEntryJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    m_executor.submit(
        [guard, submitFn, queueOutboxFn, submitOutboxFn, ackOutboxFn,
         freeString, runtimeDir, peerEndpoints, workspaceId, requestJson,
         requestId]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto requestJsonBytes = requestJson.toUtf8();
          QString error;
          QJsonObject value;
          const auto artifact = QJsonDocument::fromJson(requestJsonBytes).object();
          const auto isEligible = [&artifact](const QString &endpoint) {
            return workspaceInviteHandoffEndpoints(
                       artifact, endpoint, QDateTime::currentMSecsSinceEpoch())
                .contains(endpoint);
          };
          if (queueOutboxFn != nullptr && submitOutboxFn != nullptr &&
              !runtimeDirBytes.isEmpty()) {
            const auto first = std::find_if(peerEndpoints.cbegin(), peerEndpoints.cend(), isEligible);
            if (first == peerEndpoints.cend()) {
              error = QStringLiteral("teammate addresses expired");
            } else {
              const auto peerEndpointBytes = first->toUtf8();
              const auto queuedJson = takeWorkerFfiString(
                  queueOutboxFn(runtimeDirBytes.constData(),
                                peerEndpointBytes.constData(),
                                workspaceIdBytes.isEmpty()
                                    ? nullptr
                                    : workspaceIdBytes.constData(),
                                requestJsonBytes.constData()),
                  freeString, &error);
              const auto queuedValue =
                  error.isEmpty() ? resultValueFromWorkerJson(queuedJson, &error)
                                  : QJsonObject();
              const auto entry = queuedValue.value(QStringLiteral("entry")).toObject();
              const auto entryId =
                  entry.value(QStringLiteral("entryId")).toString().trimmed();
              if (error.isEmpty() && entryId.isEmpty()) {
                error = QStringLiteral("queued access request is missing an ID");
              }
              if (error.isEmpty()) {
                const auto entryIdBytes = entryId.toUtf8();
                const auto submittedJson = takeWorkerFfiString(
                    submitOutboxFn(runtimeDirBytes.constData(),
                                   entryIdBytes.constData()),
                    freeString, &error);
                value = error.isEmpty()
                            ? resultValueFromWorkerJson(submittedJson, &error)
                            : QJsonObject();
                if (!value.isEmpty() && ackOutboxFn != nullptr) {
                  QString ackError;
                  const auto ackJson = takeWorkerFfiString(
                      ackOutboxFn(runtimeDirBytes.constData(),
                                  entryIdBytes.constData()),
                      freeString, &ackError);
                  if (ackError.isEmpty()) {
                    (void)resultValueFromWorkerJson(ackJson, &ackError);
                  }
                }
              }
            }
          } else {
            error = QStringLiteral("teammate addresses expired");
            for (const auto &peerEndpoint : peerEndpoints) {
              if (!isEligible(peerEndpoint)) {
                continue;
              }
              const auto peerEndpointBytes = peerEndpoint.toUtf8();
              error.clear();
              const auto json = takeWorkerFfiString(
                  submitFn(peerEndpointBytes.constData(),
                           workspaceIdBytes.isEmpty()
                               ? nullptr
                               : workspaceIdBytes.constData(),
                           requestJsonBytes.constData()),
                  freeString, &error);
              value =
                  error.isEmpty() ? resultValueFromWorkerJson(json, &error)
                                  : QJsonObject();
              if (!value.isEmpty()) {
                break;
              }
            }
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, value, error, requestId]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setJoinRequestSubmitInFlight(false);
                if (value.isEmpty()) {
                  guard->setSyncStatus(error);
                  emit guard->joinRequestDirectSubmitFinished(false, error);
                  emit guard->joinRequestDirectSubmitCompleted(requestId, false,
                                                               error);
                  return;
                }
                const auto status = QStringLiteral("access request delivered");
                guard->setSyncStatus(status);
                emit guard->joinRequestDirectSubmitFinished(true, status);
                emit guard->joinRequestDirectSubmitCompleted(requestId, true,
                                                             status);
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runJoinRequestOutboxDrain() {
    const QPointer<ChaftController> guard(this);
    const auto listFn = m_listDueJoinRequestOutboxJson;
    const auto submitFn = m_submitJoinRequestOutboxEntryDirectJson;
    const auto ackFn = m_ackJoinRequestOutboxEntryJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    m_executor.submit(
        [guard, listFn, submitFn, ackFn, freeString, runtimeDir]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          QString error;
          const auto listJson = takeWorkerFfiString(
              listFn(runtimeDirBytes.constData(), kMaxJoinRequestOutboxEntries),
              freeString, &error);
          const auto listValue =
              error.isEmpty() ? resultValueFromWorkerJson(listJson, &error)
                              : QJsonObject();
          int deliveredCount = 0;
          int attemptedCount = 0;
          if (!listValue.isEmpty()) {
            const auto entries =
                listValue.value(QStringLiteral("entries")).toArray();
            for (const auto &entryValue : entries) {
              if (attemptedCount >= kMaxJoinRequestOutboxDrainBatch) {
                break;
              }
              const auto entry = entryValue.toObject();
              const auto entryId =
                  entry.value(QStringLiteral("entryId")).toString().trimmed();
              const auto peerEndpoint =
                  entry.value(QStringLiteral("peerEndpoint")).toString().trimmed();
              if (entryId.isEmpty() || peerEndpoint.isEmpty()) {
                continue;
              }
              ++attemptedCount;
              const auto entryIdBytes = entryId.toUtf8();
              QString submitError;
              const auto submittedJson = takeWorkerFfiString(
                  submitFn(runtimeDirBytes.constData(), entryIdBytes.constData()),
                  freeString, &submitError);
              const auto submittedValue =
                  submitError.isEmpty()
                      ? resultValueFromWorkerJson(submittedJson, &submitError)
                      : QJsonObject();
              if (!submittedValue.isEmpty()) {
                ++deliveredCount;
                if (ackFn != nullptr) {
                  QString ackError;
                  const auto ackJson = takeWorkerFfiString(
                      ackFn(runtimeDirBytes.constData(),
                            entryIdBytes.constData()),
                      freeString, &ackError);
                  if (ackError.isEmpty()) {
                    (void)resultValueFromWorkerJson(ackJson, &ackError);
                  }
                }
              }
            }
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, deliveredCount]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setJoinRequestOutboxInFlight(false);
                if (deliveredCount > 0 && !guard->hasRuntimeWorkspace()) {
                  guard->setSyncStatus(QStringLiteral("access request delivered"));
                }
              },
              Qt::QueuedConnection);
        });
  }

QStringList ChaftController::pendingJoinResponseRequestIds(
      const QString &workspaceId, const QString &peerEndpoint) const {
    const auto workspaceFilter = workspaceId.trimmed();
    const auto peerFilter = peerEndpoint.trimmed();
    QStringList requestIds;
    const auto rememberRequestId = [&requestIds](const QString &requestId) {
      const auto normalized = requestId.trimmed();
      const auto bytes = normalized.toUtf8();
      const auto valid = !bytes.isEmpty() &&
                         bytes.size() <= kMaxJoinRequestIdBytes &&
                         std::all_of(bytes.cbegin(), bytes.cend(), [](char byte) {
                           return (byte >= 'a' && byte <= 'z') ||
                                  (byte >= 'A' && byte <= 'Z') ||
                                  (byte >= '0' && byte <= '9') || byte == '_' ||
                                  byte == '-';
                         });
      if (valid && !requestIds.contains(normalized)) {
        requestIds.append(normalized);
      }
    };
    const auto requestArtifactObject = [](const QString &artifactText) {
      QJsonParseError parseError;
      const auto document = QJsonDocument::fromJson(
          artifactText.trimmed().toUtf8(), &parseError);
      if (parseError.error != QJsonParseError::NoError ||
          !document.isObject()) {
        return QJsonObject();
      }
      auto artifact = document.object();
      if (artifact.value(QStringLiteral("kind")).toString() ==
              QStringLiteral("chaft.join-request-file.v1") &&
          artifact.value(QStringLiteral("request")).isObject()) {
        artifact = artifact.value(QStringLiteral("request")).toObject();
      }
      const auto kind =
          artifact.value(QStringLiteral("kind")).toString().trimmed();
      if (kind != QStringLiteral("chaft.workspace-join-request.v1") &&
          kind != QStringLiteral("chaft.workspace-invite-claim.v1")) {
        return QJsonObject();
      }
      return artifact;
    };
    const auto matchesScope = [&workspaceFilter, &peerFilter](
                                  const QString &candidateWorkspaceId,
                                  const QString &candidatePeerEndpoint) {
      return (workspaceFilter.isEmpty() ||
              candidateWorkspaceId.trimmed() == workspaceFilter) &&
             (peerFilter.isEmpty() ||
              candidatePeerEndpoint.trimmed() == peerFilter);
    };
    for (auto it = m_pendingJoinRequests.constBegin();
         it != m_pendingJoinRequests.constEnd(); ++it) {
      const auto row = it.value().toMap();
      const auto status =
          row.value(QStringLiteral("status")).toString().trimmed().toLower();
      if (status == QStringLiteral("approved") ||
          status == QStringLiteral("declined") ||
          status == QStringLiteral("closed") ||
          status == QStringLiteral("profile_pending") ||
          status == QStringLiteral("profile_written") ||
          isVerifiedInviteDenialStatus(status)) {
        continue;
      }
      const auto rowWorkspaceId =
          row.value(QStringLiteral("workspaceId")).toString().trimmed();
      const auto rowPeerEndpoint =
          row.value(QStringLiteral("deliveryPeerEndpoint"))
              .toString()
              .trimmed();
      if (!matchesScope(rowWorkspaceId, rowPeerEndpoint)) {
        continue;
      }
      auto requestId =
          row.value(QStringLiteral("requestId")).toString().trimmed();
      if (requestId.isEmpty()) {
        const auto artifact = requestArtifactObject(
            row.value(QStringLiteral("artifact")).toString());
        requestId =
            artifact.value(QStringLiteral("requestId")).toString().trimmed();
      }
      if (requestId.isEmpty() && it.key().trimmed() != rowWorkspaceId) {
        requestId = it.key();
      }
      rememberRequestId(requestId);
    }
    const auto currentArtifact = requestArtifactObject(m_keyTransferJson);
    if (!currentArtifact.isEmpty() &&
        matchesScope(
            currentArtifact.value(QStringLiteral("workspaceId")).toString(),
            currentArtifact.value(QStringLiteral("deliveryPeerEndpoint"))
                .toString())) {
      rememberRequestId(
          currentArtifact.value(QStringLiteral("requestId")).toString());
    }
    return requestIds;
  }

QByteArray ChaftController::joinResponseRequestIdsJson(const QStringList &requestIds) {
    QJsonArray values;
    for (const auto &requestId : requestIds) {
      values.append(requestId);
    }
    return QJsonDocument(values).toJson(QJsonDocument::Compact);
  }

void ChaftController::runJoinResponseInboxRefresh(bool userInitiated) {
    const QPointer<ChaftController> guard(this);
    const auto listFn = m_listJoinResponseInboxScopedJson;
    const auto verifyDenialFn = m_verifyWorkspaceInviteDenialJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto localDeviceId = m_deviceId.trimmed();
    const auto pendingRequestIdsJson =
        joinResponseRequestIdsJson(pendingJoinResponseRequestIds());
    m_executor.submit(
        [guard, listFn, verifyDenialFn, freeString, runtimeDir, identityFile, localDeviceId,
         pendingRequestIdsJson, userInitiated]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto localDeviceIdBytes = localDeviceId.toUtf8();
      QString error;
      const auto listJson = takeWorkerFfiString(
          listFn(runtimeDirBytes.constData(), localDeviceIdBytes.constData(),
                 pendingRequestIdsJson.constData(),
                 kMaxJoinResponseInboxEntries),
          freeString, &error);
      const auto listValue =
          error.isEmpty() ? resultValueFromWorkerJson(listJson, &error)
                          : QJsonObject();

      QJsonArray inviteCandidates;
      QJsonArray responseUpdates;
      int responseCount = 0;
      bool unverifiedDenial = false;
      if (!listValue.isEmpty()) {
        const auto entries = listValue.value(QStringLiteral("entries")).toArray();
        for (const auto &entryValue : entries) {
          const auto entry = entryValue.toObject();
          const auto entryId =
              entry.value(QStringLiteral("entryId")).toString().trimmed();
          const auto entryWorkspaceId =
              entry.value(QStringLiteral("workspaceId")).toString().trimmed();
          const auto responseText =
              entry.value(QStringLiteral("responseText")).toString().trimmed();
          if (responseText.isEmpty()) {
            continue;
          }
          QJsonParseError parseError;
          const auto responseDocument =
              QJsonDocument::fromJson(responseText.toUtf8(), &parseError);
          if (parseError.error != QJsonParseError::NoError ||
              !responseDocument.isObject()) {
            continue;
          }
          const auto response = responseDocument.object();
          const auto kind =
              response.value(QStringLiteral("kind")).toString().trimmed();
          const auto requestId =
              response.value(QStringLiteral("requestId")).toString().trimmed();
          const auto responseWorkspaceId =
              response.value(QStringLiteral("workspaceId"))
                  .toString()
                  .trimmed();
          const auto workspaceId =
              responseWorkspaceId.isEmpty() ? entryWorkspaceId
                                            : responseWorkspaceId;
          const auto createdAt =
              response.value(QStringLiteral("createdAt")).toString().trimmed();
          if (kind == kInviteDenialKind) {
            auto update = verifiedDenialUpdate(verifyDenialFn, freeString, runtimeDirBytes,
                                               identityFileBytes, response);
            if (update.isEmpty() || workspaceId != update.value(QStringLiteral("workspaceId")).toString()
                || (!entryWorkspaceId.isEmpty() && entryWorkspaceId != workspaceId)) {
              unverifiedDenial = true;
              continue;
            }
            update.insert(QStringLiteral("entryId"), entryId);
            responseUpdates.append(update);
            ++responseCount;
            continue;
          }
          if (kind == QStringLiteral("chaft.workspace-invite.v1") ||
              kind == QStringLiteral("chaft.workspace-invite-response.v1")) {
            const auto inviteeDeviceId =
                response.value(QStringLiteral("inviteeDeviceId"))
                    .toString()
                    .trimmed();
            if (requestId.isEmpty() || workspaceId.isEmpty() ||
                inviteeDeviceId.isEmpty() ||
                inviteeDeviceId != localDeviceId) {
              // This can be a pull-based fallback staged by the workspace
              // admin for another device. Keep it available to that peer.
              continue;
            }
            ++responseCount;
            QJsonObject candidate;
            candidate.insert(QStringLiteral("entryId"), entryId);
            candidate.insert(QStringLiteral("responseText"), responseText);
            candidate.insert(QStringLiteral("requestId"), requestId);
            candidate.insert(QStringLiteral("workspaceId"), workspaceId);
            inviteCandidates.append(candidate);
            continue;
          }
          if (kind != QStringLiteral("chaft.workspace-join-response.v1") ||
              requestId.isEmpty()) {
            continue;
          }
          const auto resolution =
              response.value(QStringLiteral("resolution")).toString().trimmed();
          QString status;
          QString responseMessage;
          if (resolution == QStringLiteral("declined")) {
            status = QStringLiteral("unverified_response");
            responseMessage = QStringLiteral(
                "An unsigned decline notice was received. Confirm it with a "
                "workspace admin before resending this request.");
          } else if (resolution == QStringLiteral("revoked")) {
            status = QStringLiteral("unverified_response");
            responseMessage = QStringLiteral(
                "An unsigned closure notice was received. Confirm it with a "
                "workspace admin before resending this request.");
          } else {
            continue;
          }
          ++responseCount;
          QJsonObject update;
          update.insert(QStringLiteral("entryId"), entryId);
          update.insert(QStringLiteral("requestId"), requestId);
          update.insert(QStringLiteral("workspaceId"), workspaceId);
          update.insert(QStringLiteral("status"), status);
          update.insert(QStringLiteral("message"), responseMessage);
          update.insert(QStringLiteral("resolvedAt"), createdAt);
          responseUpdates.append(update);
        }
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, listValue, error, userInitiated, inviteCandidates,
           responseUpdates, responseCount, unverifiedDenial]() {
            if (guard.isNull()) {
              return;
            }
            guard->setJoinResponseInboxInFlight(false);
            if (listValue.isEmpty()) {
              if (userInitiated) {
                guard->setSyncStatus(error);
              }
              return;
            }
            int appliedResponseCount = 0;
            QString lastAppliedStatus;
            for (const auto &updateValue : responseUpdates) {
              const auto update = updateValue.toObject();
              const auto status =
                  update.value(QStringLiteral("status")).toString().trimmed();
              if (status.isEmpty()) {
                continue;
              }
              if (guard->applyPendingJoinRequestResponse(
                      update.value(QStringLiteral("requestId"))
                          .toString()
                          .trimmed(),
                      update.value(QStringLiteral("workspaceId"))
                          .toString()
                          .trimmed(),
                      status,
                      update.value(QStringLiteral("message"))
                          .toString()
                          .trimmed(),
                      update.value(QStringLiteral("resolvedAt"))
                          .toString()
                          .trimmed(),
                      update.value(QStringLiteral("inviteId")).toString())) {
                ++appliedResponseCount;
                lastAppliedStatus = status;
                const auto entryId =
                    update.value(QStringLiteral("entryId"))
                        .toString()
                        .trimmed();
                if (!entryId.isEmpty()) {
                  guard->acknowledgeJoinResponseInboxEntry(entryId, false);
                }
              }
            }
            QString selectedInviteText;
            QString selectedInviteEntryId;
            bool deferredInviteCandidate = false;
            for (const auto &candidateValue : inviteCandidates) {
              const auto candidate = candidateValue.toObject();
              const auto responseText =
                  candidate.value(QStringLiteral("responseText"))
                      .toString()
                      .trimmed();
              const auto entryId =
                  candidate.value(QStringLiteral("entryId"))
                      .toString()
                      .trimmed();
              const auto rejected = std::any_of(
                  guard->m_pendingJoinRequests.cbegin(), guard->m_pendingJoinRequests.cend(),
                  [&candidate](const QVariant &pending) {
                    const auto row = pending.toMap();
                    return isVerifiedInviteDenialStatus(row.value(QStringLiteral("status")).toString()) &&
                        row.value(QStringLiteral("requestId")).toString() ==
                            candidate.value(QStringLiteral("requestId")).toString() &&
                        row.value(QStringLiteral("workspaceId")).toString() ==
                            candidate.value(QStringLiteral("workspaceId")).toString();
                  });
              if (rejected) {
                continue;
              }
              const auto currentHandoff = guard->m_keyTransferJson.trimmed();
              const auto matchesCurrentHandoff =
                  accessApprovalMatchesCurrentHandoff(currentHandoff,
                                                      responseText);
              if (!currentHandoff.isEmpty() && !matchesCurrentHandoff) {
                deferredInviteCandidate = true;
                continue;
              }

              bool matchesPendingHandoff = matchesCurrentHandoff;
              if (currentHandoff.isEmpty() && !matchesPendingHandoff) {
                for (auto it = guard->m_pendingJoinRequests.constBegin();
                     it != guard->m_pendingJoinRequests.constEnd(); ++it) {
                  const auto artifact =
                      it.value()
                          .toMap()
                          .value(QStringLiteral("artifact"))
                          .toString();
                  if (accessApprovalMatchesCurrentHandoff(artifact,
                                                          responseText)) {
                    matchesPendingHandoff = true;
                    break;
                  }
                }
              }

              if (matchesPendingHandoff && selectedInviteText.isEmpty()) {
                selectedInviteText = responseText;
                selectedInviteEntryId = entryId;
              }
            }
            if (!selectedInviteText.isEmpty()) {
              guard->setKeyTransferJsonFromJoinResponseInbox(
                  selectedInviteText, selectedInviteEntryId);
              guard->setSyncStatus(QStringLiteral("access approval received"));
              return;
            }
            if (appliedResponseCount > 0) {
              if (lastAppliedStatus == QStringLiteral("unverified_response")) {
                guard->setSyncStatus(
                    QStringLiteral("unverified access response received"));
              } else if (isVerifiedInviteDenialStatus(lastAppliedStatus)) {
                guard->setSyncStatus(QStringLiteral("signed invite denial verified"));
              } else if (lastAppliedStatus == QStringLiteral("declined")) {
                guard->setSyncStatus(QStringLiteral("access request declined"));
              } else if (lastAppliedStatus == QStringLiteral("closed")) {
                guard->setSyncStatus(QStringLiteral("access request closed"));
              } else {
                guard->setSyncStatus(QStringLiteral("access request updated"));
              }
              return;
            }
            if (userInitiated && deferredInviteCandidate) {
              guard->setSyncStatus(QStringLiteral(
                  "access received; finish or save the current handoff before opening it"));
              return;
            }
            if (userInitiated && !inviteCandidates.isEmpty()) {
              guard->setSyncStatus(QStringLiteral(
                  "no approval matched an active access request"));
              return;
            }
            if (userInitiated && unverifiedDenial) {
              guard->setSyncStatus(QStringLiteral("could not verify the invite response; the request is still pending"));
            } else if (userInitiated && responseCount == 0) {
              guard->setSyncStatus(QStringLiteral("no access approvals found"));
            }
          },
          Qt::QueuedConnection);
        });
  }

bool ChaftController::verifyWorkspaceInviteDenial(const QString &denialJson) {
    if (!ensureFfiReady() || m_verifyWorkspaceInviteDenialJson == nullptr) {
      setSyncStatus(QStringLiteral("invite response verification is unavailable"));
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("access handoff already running"));
      return false;
    }
    const auto text = denialJson.trimmed();
    QString error;
    if (!validateJsonTextForImport(text, kMaxKeyTransferJsonBytes,
                                   QStringLiteral("invite response"), QStringLiteral("256 KB"), &error)) {
      setSyncStatus(error);
      return false;
    }
    const auto response = QJsonDocument::fromJson(text.toUtf8()).object();
    const auto requestId = response.value(QStringLiteral("requestId")).toString();
    if (response.value(QStringLiteral("kind")).toString() != kInviteDenialKind || requestId.isEmpty()) {
      setSyncStatus(QStringLiteral("invalid invite response"));
      return false;
    }

    setKeyTransferInFlight(true);
    const QPointer<ChaftController> guard(this);
    const auto verifyFn = m_verifyWorkspaceInviteDenialJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    const auto submitted = m_executor.submit(
        [guard, verifyFn, freeString, runtimeDir, identityFile, response, requestId]() {
          const auto verified = verifiedDenialUpdate(verifyFn, freeString, runtimeDir, identityFile, response);
          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(guard.data(), [guard, verified, requestId]() {
            if (guard.isNull()) {
              return;
            }
            guard->setKeyTransferInFlight(false);
            QString message;
            if (verified.isEmpty()) {
              message = QStringLiteral("Couldn’t verify this response. The request is still pending.");
            } else if (!guard->applyPendingJoinRequestResponse(
                           requestId, verified.value(QStringLiteral("workspaceId")).toString(),
                           verified.value(QStringLiteral("status")).toString(), {},
                           verified.value(QStringLiteral("resolvedAt")).toString(),
                           verified.value(QStringLiteral("inviteId")).toString())) {
              message = QStringLiteral("Couldn’t update the matching pending request. Check Pending access and try again.");
            }
            guard->setSyncStatus(message.isEmpty() ? QStringLiteral("signed invite denial verified") : message);
            emit guard->workspaceInviteDenialFinished(requestId, message.isEmpty(), message);
          }, Qt::QueuedConnection);
        });
    if (!submitted) {
      setKeyTransferInFlight(false);
      setSyncStatus(QStringLiteral("could not start invite response verification"));
    }
    return submitted;
  }

void ChaftController::runJoinResponseOutboxDrain() {
    const QPointer<ChaftController> guard(this);
    const auto listFn = m_listDueJoinResponseOutboxJson;
    const auto submitFn = m_submitJoinResponseOutboxEntryDirectJson;
    const auto ackFn = m_ackJoinResponseOutboxEntryJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    m_executor.submit([guard, listFn, submitFn, ackFn, freeString,
                                    runtimeDir]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      QString error;
      const auto listJson = takeWorkerFfiString(
          listFn(runtimeDirBytes.constData(), kMaxJoinResponseOutboxEntries),
          freeString, &error);
      const auto listValue =
          error.isEmpty() ? resultValueFromWorkerJson(listJson, &error)
                          : QJsonObject();
      int deliveredCount = 0;
      int attemptedCount = 0;
      if (!listValue.isEmpty()) {
        const auto entries = listValue.value(QStringLiteral("entries")).toArray();
        for (const auto &entryValue : entries) {
          if (attemptedCount >= kMaxJoinResponseOutboxDrainBatch) {
            break;
          }
          const auto entry = entryValue.toObject();
          const auto entryId =
              entry.value(QStringLiteral("entryId")).toString().trimmed();
          const auto peerEndpoint =
              entry.value(QStringLiteral("peerEndpoint")).toString().trimmed();
          if (entryId.isEmpty() || peerEndpoint.isEmpty()) {
            continue;
          }
          ++attemptedCount;
          const auto entryIdBytes = entryId.toUtf8();
          QString submitError;
          const auto submittedJson = takeWorkerFfiString(
              submitFn(runtimeDirBytes.constData(), entryIdBytes.constData()),
              freeString, &submitError);
          const auto submittedValue =
              submitError.isEmpty()
                  ? resultValueFromWorkerJson(submittedJson, &submitError)
                  : QJsonObject();
          if (!submittedValue.isEmpty()) {
            ++deliveredCount;
            if (ackFn != nullptr) {
              QString ackError;
              const auto ackJson = takeWorkerFfiString(
                  ackFn(runtimeDirBytes.constData(), entryIdBytes.constData()),
                  freeString, &ackError);
              if (ackError.isEmpty()) {
                (void)resultValueFromWorkerJson(ackJson, &ackError);
              }
            }
          }
        }
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, deliveredCount]() {
            if (guard.isNull()) {
              return;
            }
            guard->setJoinResponseOutboxInFlight(false);
            if (deliveredCount > 0) {
              guard->setSyncStatus(QStringLiteral("access response delivered"));
            }
          },
          Qt::QueuedConnection);
    });
  }

} // namespace chaft::desktop
