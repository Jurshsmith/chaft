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

bool ChaftController::queueJoinResponseOutboxDrain() {
    if (!m_ffiReady || m_freeString == nullptr ||
        m_listDueJoinResponseOutboxJson == nullptr ||
        m_submitJoinResponseOutboxEntryDirectJson == nullptr ||
        m_runtimeDir.trimmed().isEmpty()) {
      return false;
    }
    if (m_joinResponseOutboxInFlight) {
      return false;
    }
    setJoinResponseOutboxInFlight(true);
    runJoinResponseOutboxDrain();
    return true;
  }

void ChaftController::scheduleJoinResponseOutboxPoll() {
    if (!m_ffiReady || m_rawEventStoreMode) {
      return;
    }
    QTimer::singleShot(kJoinResponseOutboxPollMs, this, [this]() {
      if (!m_ffiReady || m_rawEventStoreMode) {
        return;
      }
      queueJoinResponseOutboxDrain();
      scheduleJoinResponseOutboxPoll();
    });
  }

void ChaftController::queueStoreSnapshotHydration() {
    if (!m_ffiReady || m_freeString == nullptr) {
      return;
    }
    if (!validateRawEventStorePathForDispatch()) {
      return;
    }
    QString workspaceId;
    if (!selectedWorkspaceIdForDispatch(
            &workspaceId, false, QStringLiteral("workspace required"))) {
      return;
    }
    if (m_storeSnapshotJson == nullptr &&
        m_storeSnapshotLatestJson == nullptr) {
      setSyncStatus(QStringLiteral("local history preview unavailable"));
      return;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    runStoreSnapshotHydration(generation, workspaceId);
  }

bool ChaftController::persistDesktopConfig() {
    return saveDesktopConfig(
        m_runtimeDir, m_workspaceId, m_defaultPeerEndpoint,
        m_defaultPeerEndpointsByWorkspace, m_backupPeerEndpoints,
        m_backupPeerStatuses, m_autoBackupEnabled, m_themeId, m_themeMode,
        m_darkThemeId, m_lightThemeId, m_inspectorPinned,
        m_reducedMotionEnabled, m_notificationsEnabled,
        m_notificationSoundEnabled, m_notificationPreviewEnabled,
        m_externalLinkConfirmationEnabled, m_mutedChannels, m_composerDrafts,
        m_keyKitReminders, m_pendingJoinRequests, m_windowGeometry,
        m_pendingFirstHistory, m_automaticSyncEnabled,
        m_incomingPeerConnectionsAllowed, m_recentMessageSharing);
  }

bool ChaftController::rememberFirstHistory(const QString &workspaceId,
                                           const QString &source,
                                           int privateRoomCount) {
    const auto target = normalizedSelectedWorkspaceId(workspaceId);
    if (target.isEmpty() || (source != QStringLiteral("access") &&
                             source != QStringLiteral("recovery"))) {
      return false;
    }
    QVariantMap row{{QStringLiteral("source"), source}};
    if (source == QStringLiteral("recovery") && privateRoomCount >= 0) {
      row.insert(QStringLiteral("privateRoomCount"), privateRoomCount);
    }
    m_pendingFirstHistory.insert(target, row);
    const auto persisted = persistDesktopConfig();
    emit pendingFirstHistoryChanged();
    return persisted;
  }

bool ChaftController::dismissFirstHistory(const QString &workspaceId) {
    if (m_pendingFirstHistory.remove(workspaceId) == 0) {
      return true;
    }
    const auto persisted = persistDesktopConfig();
    emit pendingFirstHistoryChanged();
    return persisted;
  }

void ChaftController::rememberSavedMessageEvents(const QString &workspaceId,
                                                const QStringList &eventIds) {
    const auto savedAt = QDateTime::currentMSecsSinceEpoch();
    auto messages = m_recentMessageSharing;
    for (const auto &eventId : eventIds) {
      if (!isCanonicalEventId(eventId) || messages.contains(eventId)) {
        continue;
      }
      messages.insert(eventId,
                      QVariantMap{{QStringLiteral("workspaceId"), workspaceId},
                                  {QStringLiteral("savedAtMs"), savedAt}});
    }
    messages = sanitizedRecentMessageSharing(messages);
    if (messages != m_recentMessageSharing) {
      m_recentMessageSharing = messages;
      persistDesktopConfig();
      emit recentMessageSharingChanged();
    }
  }

void ChaftController::rememberSharedMessageEvents(const QString &workspaceId,
                                                 const QJsonObject &published) {
    if (published.value(QStringLiteral("workspaceId")).toString() != workspaceId) {
      return;
    }
    auto messages = m_recentMessageSharing;
    for (const auto &eventId : published.value(QStringLiteral("publishedEventIds")).toArray()) {
      const auto key = eventId.toString();
      auto row = messages.value(key).toMap();
      if (row.value(QStringLiteral("workspaceId")).toString() == workspaceId) {
        row.insert(QStringLiteral("sharedWithPeer"), true);
        messages.insert(key, row);
      }
    }
    if (messages != m_recentMessageSharing) {
      m_recentMessageSharing = messages;
      persistDesktopConfig();
      emit recentMessageSharingChanged();
    }
  }

bool ChaftController::backupPeerInCooldown(const QString &peerEndpoint,
                            const QDateTime &now) const {
    const auto status = m_backupPeerStatuses.value(peerEndpoint).toMap();
    return backupPeerStatusInCooldown(status, now);
  }

void ChaftController::recordBackupAttempt(const QString &peerEndpoint) {
    if (!m_backupPeerEndpoints.contains(peerEndpoint)) {
      return;
    }

    auto status = m_backupPeerStatuses.value(peerEndpoint).toMap();
    status.insert(QStringLiteral("lastAttemptAt"), currentUtcTimestamp());
    status.remove(QStringLiteral("nextAttemptAfter"));
    setBackupPeerStatus(peerEndpoint, status);
  }

void ChaftController::recordBackupResult(const QString &peerEndpoint, bool success,
                          const QString &message, int missingBlobCount,
                          int skippedGapCount, bool suspectPeer) {
    if (!m_backupPeerEndpoints.contains(peerEndpoint)) {
      return;
    }

    auto status = m_backupPeerStatuses.value(peerEndpoint).toMap();
    const auto now = QDateTime::currentDateTimeUtc();
    const auto nowTimestamp = now.toString(Qt::ISODateWithMs);
    status.insert(QStringLiteral("lastMessage"),
                  friendlyRuntimeStatusText(message));
    if (success) {
      const auto remainingSuspectScore =
          qMax(0, backupPeerSuspectScore(status) - 1);
      status.insert(QStringLiteral("failureCount"), 0);
      status.insert(QStringLiteral("lastSuccessAt"), nowTimestamp);
      status.insert(QStringLiteral("lastPartial"),
                    missingBlobCount > 0 || skippedGapCount > 0);
      if (remainingSuspectScore > 0) {
        status.insert(QStringLiteral("suspectScore"), remainingSuspectScore);
        status.insert(QStringLiteral("lastSuspectPeer"), true);
      } else {
        status.remove(QStringLiteral("suspectScore"));
        status.remove(QStringLiteral("lastSuspectPeer"));
        status.remove(QStringLiteral("lastSuspectAt"));
      }
      if (missingBlobCount > 0) {
        status.insert(QStringLiteral("lastMissingBlobCount"), missingBlobCount);
      } else {
        status.remove(QStringLiteral("lastMissingBlobCount"));
      }
      if (skippedGapCount > 0) {
        status.insert(QStringLiteral("lastSkippedGapCount"), skippedGapCount);
      } else {
        status.remove(QStringLiteral("lastSkippedGapCount"));
      }
      status.remove(QStringLiteral("nextAttemptAfter"));
    } else {
      const auto failureCount =
          status.value(QStringLiteral("failureCount")).toInt(0) + 1;
      status.insert(QStringLiteral("failureCount"), failureCount);
      status.insert(QStringLiteral("lastFailureAt"), nowTimestamp);
      status.insert(QStringLiteral("lastPartial"), false);
      status.remove(QStringLiteral("lastMissingBlobCount"));
      status.remove(QStringLiteral("lastSkippedGapCount"));
      if (suspectPeer) {
        status.insert(QStringLiteral("suspectScore"),
                      qMin(8, backupPeerSuspectScore(status) + 1));
        status.insert(QStringLiteral("lastSuspectPeer"), true);
        status.insert(QStringLiteral("lastSuspectAt"), nowTimestamp);
      }
      status.insert(QStringLiteral("nextAttemptAfter"),
                    now.addSecs(backupPeerCooldownSeconds(failureCount))
                        .toString(Qt::ISODateWithMs));
    }
    setBackupPeerStatus(peerEndpoint, status);
  }

void ChaftController::reconcileBackupPeerPartialStateFromRetry(const QJsonObject &value) {
    auto statuses = m_backupPeerStatuses;
    QStringList seenBlobPeerPairs;
    auto changed = false;
    const auto repairedAt = currentUtcTimestamp();
    const auto attempts =
        value.value(QStringLiteral("blobTransferAttempts")).toArray();

    for (const auto &attemptValue : attempts) {
      const auto attempt = attemptValue.toObject();
      if (attempt.value(QStringLiteral("status")).toString() !=
          QStringLiteral("succeeded")) {
        continue;
      }

      const auto peerEndpoint =
          attempt.value(QStringLiteral("peerEndpoint")).toString();
      if (!m_backupPeerEndpoints.contains(peerEndpoint)) {
        continue;
      }

      const auto blobHash =
          attempt.value(QStringLiteral("blobHash")).toString();
      if (blobHash.isEmpty()) {
        continue;
      }

      const auto seenKey = peerEndpoint + QLatin1Char('\n') + blobHash;
      if (seenBlobPeerPairs.contains(seenKey)) {
        continue;
      }
      seenBlobPeerPairs.append(seenKey);

      auto status = statuses.value(peerEndpoint).toMap();
      if (!variantBoolValue(status.value(QStringLiteral("lastPartial")))) {
        continue;
      }

      auto remaining = qMax(
          1, status.value(QStringLiteral("lastMissingBlobCount")).toInt(0));
      const auto skippedGapCount =
          status.value(QStringLiteral("lastSkippedGapCount")).toInt(0);
      remaining = qMax(0, remaining - 1);
      if (remaining == 0) {
        status.remove(QStringLiteral("lastMissingBlobCount"));
        status.insert(QStringLiteral("lastRepairAt"), repairedAt);
        if (skippedGapCount > 0) {
          status.insert(QStringLiteral("lastPartial"), true);
          status.insert(QStringLiteral("lastMessage"),
                        QStringLiteral(
                            "backup partial, %1 history item(s) to fetch")
                            .arg(skippedGapCount));
        } else {
          status.insert(QStringLiteral("lastPartial"), false);
          status.insert(QStringLiteral("lastMessage"),
                        QStringLiteral("backup files repaired"));
        }
      } else {
        status.insert(QStringLiteral("lastMissingBlobCount"), remaining);
        const auto message =
            skippedGapCount > 0
                ? QStringLiteral(
                      "backup partial, %1 file(s) to retry, %2 history "
                      "item(s) to fetch")
                      .arg(remaining)
                      .arg(skippedGapCount)
                : QStringLiteral("backup partial, %1 file(s) to retry")
                      .arg(remaining);
        status.insert(QStringLiteral("lastMessage"), message);
      }
      statuses.insert(peerEndpoint, status);
      changed = true;
    }

    if (!changed) {
      return;
    }

    m_backupPeerStatuses =
        pruneBackupPeerStatuses(statuses, m_backupPeerEndpoints);
    persistDesktopConfig();
    emit backupPeerStatusesChanged();
  }

void ChaftController::recordBackupPeerErrorsFromRetry(const QJsonObject &value) {
    QVariantMap peerFailures;
    const auto peerErrors = value.value(QStringLiteral("peerErrors")).toArray();
    for (const auto &peerErrorValue : peerErrors) {
      const auto peerError = peerErrorValue.toObject();
      const auto peerEndpoint =
          peerError.value(QStringLiteral("peerEndpoint")).toString();
      if (!m_backupPeerEndpoints.contains(peerEndpoint)) {
        continue;
      }

      auto failure = peerFailures.value(peerEndpoint).toMap();
      const auto existingSuspect =
          variantBoolValue(
              failure.value(QStringLiteral("suspectProtocolError")));
      failure.insert(QStringLiteral("suspectProtocolError"),
                     existingSuspect ||
                         peerError.value(QStringLiteral("suspectProtocolError"))
                             .toBool(false));
      if (!failure.contains(QStringLiteral("message"))) {
        const auto message = peerError.value(QStringLiteral("message"))
                                 .toString(QStringLiteral("file retry failed"));
        failure.insert(QStringLiteral("message"), message);
      }
      peerFailures.insert(peerEndpoint, failure);
    }

    for (auto it = peerFailures.cbegin(); it != peerFailures.cend(); ++it) {
      const auto failure = it.value().toMap();
      recordBackupResult(
          it.key(), false,
          variantStringValue(failure.value(QStringLiteral("message")),
                             QStringLiteral("file retry failed")),
          0, 0,
          variantBoolValue(
              failure.value(QStringLiteral("suspectProtocolError"))));
    }
  }

void ChaftController::setBackupPeerStatus(const QString &peerEndpoint,
                           const QVariantMap &status) {
    m_backupPeerStatuses.insert(peerEndpoint, status);
    m_backupPeerStatuses =
        pruneBackupPeerStatuses(m_backupPeerStatuses, m_backupPeerEndpoints);
    persistDesktopConfig();
    emit backupPeerStatusesChanged();
  }

bool ChaftController::startBackupWorkspace(const QString &peerEndpoint) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (workspaceOperationInFlight()) {
      setSyncStatus(QStringLiteral("workspace operation already running"));
      return false;
    }
    if (m_backupWorkspaceJson == nullptr) {
      setSyncStatus(QStringLiteral("backup unavailable"));
      return false;
    }
    const auto endpoint = peerEndpoint.trimmed();
    if (endpoint.isEmpty()) {
      setSyncStatus(QStringLiteral("backup address required"));
      return false;
    }
    QString metadataError;
    if (!validatePeerEndpointForUse(endpoint, &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }

    recordBackupAttempt(endpoint);
    setSyncStatus(QStringLiteral("backing up..."));
    runDirectSync(m_backupWorkspaceJson, endpoint, DirectSyncMode::Backup);
    return true;
  }

void ChaftController::runDirectSync(RuntimeDirectSyncResultJsonFn syncFn,
                     const QString &peerEndpoint, DirectSyncMode mode) {
    if (mode != DirectSyncMode::Backup) {
      setPeerUpdateState(
          QStringLiteral("updating"),
          mode == DirectSyncMode::Publish
              ? QStringLiteral("Sharing changes with a teammate...")
              : (mode == DirectSyncMode::Pull
                     ? QStringLiteral("Checking for earlier messages...")
                     : QStringLiteral("Sharing changes and checking for updates...")),
          false);
    }
    const auto operationId = beginSyncOperation();
    const auto updatesRuntime =
        mode == DirectSyncMode::Pull || mode == DirectSyncMode::Sync;
    const auto generation = updatesRuntime ? ++m_runtimeWriteGeneration
                                           : m_runtimeWriteGeneration;
    const QPointer<ChaftController> guard(this);
    const auto freeString = m_freeString;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto channelSnapshotLatestFn = m_runtimeChannelSnapshotLatestJson;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto savedEndpoint = m_defaultPeerEndpoint;
    const auto timelineChannelId =
        m_workspaceSnapshot.value(QStringLiteral("timelineChannelId"))
            .toString()
            .trimmed();
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, syncFn, freeString, snapshotFn,
                                    snapshotLatestFn, channelSnapshotLatestFn,
                                    runtimeDir, identityFile, workspaceId,
                                    timelineChannelId, peerEndpoint, savedEndpoint, mode,
                                    generation, timelineLimit, updatesRuntime,
                                    operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto timelineChannelIdBytes = timelineChannelId.toUtf8();
      const auto endpointBytes = peerEndpoint.toUtf8();
      char *raw = syncFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), endpointBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto errorCode = error.isEmpty() ? resultErrorCodeFromJson(json)
                                             : QStringLiteral("ffi_error");
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto publishedValue =
          mode == DirectSyncMode::Sync
              ? value.value(QStringLiteral("published")).toObject()
              : value;
      const auto pulledValue =
          mode == DirectSyncMode::Sync
              ? value.value(QStringLiteral("pulled")).toObject()
              : value;
      const auto publishedCount = jsonCountOrArraySize(
          publishedValue, QStringLiteral("publishedEventCount"),
          QStringLiteral("publishedEventIds"));
      const auto publishedBlobCount = jsonCountOrArraySize(
          publishedValue, QStringLiteral("publishedBlobCount"),
          QStringLiteral("publishedBlobHashes"));
      const auto publishedMissingBlobCount = jsonCountOrArraySize(
          publishedValue, QStringLiteral("missingBlobCount"),
          QStringLiteral("missingBlobHashes"));
      const auto publishedSkippedGapCount = jsonCountOrArraySize(
          publishedValue, QStringLiteral("skippedGapCount"),
          QStringLiteral("skippedGaps"));
      const auto fetchedBlobCount =
          jsonCountOrArraySize(pulledValue, QStringLiteral("fetchedBlobCount"),
                               QStringLiteral("fetchedBlobHashes"));
      const auto pulledMissingBlobCount =
          jsonCountOrArraySize(pulledValue, QStringLiteral("missingBlobCount"),
                               QStringLiteral("missingBlobHashes"));
      const auto compromiseResponse =
          pulledValue.value(QStringLiteral("compromiseResponse"));
      const auto compromiseSummary =
          compromiseResponseSummaryText(compromiseResponse);
      QJsonObject snapshotValue;
      QString snapshotError;
      if (!value.isEmpty() && updatesRuntime) {
        snapshotValue = latestRuntimeSnapshotValuePreservingTimeline(
            snapshotFn, snapshotLatestFn, channelSnapshotLatestFn, freeString,
            runtimeDirBytes, identityFileBytes, workspaceIdBytes,
            timelineChannelIdBytes, timelineLimit, &snapshotError);
      }
      const auto history = workspaceHistoryCheckFromJson(
          pulledValue, snapshotValue, workspaceId);
      const auto pendingHistoryCount = history.pendingEventCount;
      const auto fetchedCount = history.receivedEventCount;
      const auto historyOutcome = history.outcome;
      const auto pendingItemCount =
          static_cast<qint64>(std::max(pendingHistoryCount, publishedSkippedGapCount)) +
          (mode == DirectSyncMode::Sync || mode == DirectSyncMode::Publish
               ? publishedMissingBlobCount : 0) +
          (updatesRuntime ? pulledMissingBlobCount : 0);
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, publishedValue, snapshotValue, publishedCount, publishedBlobCount,
           publishedMissingBlobCount, publishedSkippedGapCount, fetchedCount,
           fetchedBlobCount, pulledMissingBlobCount, pendingHistoryCount,
           pendingItemCount, historyOutcome, compromiseSummary, error, errorCode, snapshotError,
           mode, peerEndpoint, savedEndpoint, workspaceId, generation, updatesRuntime,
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
            [[maybe_unused]] const auto historyCompletion =
                qScopeGuard([guard, updatesRuntime, workspaceId,
                             historyOutcome]() {
                  if (guard.isNull() || !updatesRuntime) {
                    return;
                  }
                  if (historyOutcome == QStringLiteral("checked") &&
                      !guard->dismissFirstHistory(workspaceId)) {
                    qWarning("Could not save first-history progress");
                  }
                  emit guard->workspaceHistoryCheckFinished(workspaceId,
                                                            historyOutcome);
                });
            if (mode == DirectSyncMode::Publish || mode == DirectSyncMode::Sync) {
              guard->rememberSharedMessageEvents(workspaceId, publishedValue);
            }
            if (guard->m_workspaceId != workspaceId) {
              return;
            }
            if (mode != DirectSyncMode::Backup &&
                guard->m_defaultPeerEndpoint != savedEndpoint) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(updatesRuntime,
                                                            workspaceId);
              return;
            }
            if (value.isEmpty()) {
              if (mode == DirectSyncMode::Backup) {
                guard->recordBackupResult(peerEndpoint, false, error, 0, 0,
                                          isPeerProtocolFailureCode(errorCode));
              }
              guard->queueRuntimeSnapshotRefreshIfCurrent(updatesRuntime,
                                                          workspaceId);
              guard->setSyncStatus(error);
              if (mode != DirectSyncMode::Backup) {
                guard->setPeerUpdateState(
                    QStringLiteral("failed"),
                    error.trimmed().isEmpty()
                        ? QStringLiteral(
                              "Could not reach the teammate address. Changes "
                              "remain saved on this device and will retry.")
                        : error,
                    true);
              }
              return;
            }

            if (!updatesRuntime) {
              guard->queuePublishQueueRefresh();
            }
            if (updatesRuntime) {
              if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
              } else if (snapshotValue.isEmpty()) {
                guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
                guard->setSyncStatus(snapshotError);
                guard->setPeerUpdateState(
                    QStringLiteral("catching_up"),
                    QStringLiteral(
                        "Updates were exchanged. The conversation view will "
                        "refresh again shortly."),
                    true);
                return;
              } else {
                if (!guard->runtimeSnapshotMatchesCurrentView(snapshotValue)) {
                  guard->applyRuntimeSnapshot(snapshotValue, false);
                } else {
                  guard->queuePublishQueueRefresh();
                }
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
              }
            }
            const auto countPhrase = [](std::size_t count, const QString &singular,
                                        const QString &plural) {
              return QStringLiteral("%1 %2").arg(count).arg(
                  count == 1 ? singular : plural);
            };
            const auto appendPositive = [](QStringList &parts, std::size_t count,
                                           const QString &text) {
              if (count > 0) {
                parts.append(text);
              }
            };
            if (mode == DirectSyncMode::Publish) {
              QStringList parts;
              appendPositive(
                  parts, publishedCount,
                  countPhrase(publishedCount, QStringLiteral("update"),
                              QStringLiteral("updates")));
              appendPositive(parts, publishedBlobCount,
                             countPhrase(publishedBlobCount,
                                         QStringLiteral("file"),
                                         QStringLiteral("files")));
              appendPositive(parts, publishedMissingBlobCount,
                             QStringLiteral("%1 retrying")
                                 .arg(publishedMissingBlobCount));
              appendPositive(parts, publishedSkippedGapCount,
                             QStringLiteral("%1 history item%2 pending")
                                 .arg(publishedSkippedGapCount)
                                 .arg(publishedSkippedGapCount == 1
                                          ? QString()
                                          : QStringLiteral("s")));
              guard->setSyncStatus(
                  parts.isEmpty()
                      ? QStringLiteral("Everything is already shared")
                      : QStringLiteral("Shared %1").arg(
                            parts.join(QStringLiteral(" · "))));
            } else if (mode == DirectSyncMode::Backup) {
              QStringList parts;
              appendPositive(
                  parts, publishedCount,
                  countPhrase(publishedCount, QStringLiteral("update"),
                              QStringLiteral("updates")));
              appendPositive(parts, publishedBlobCount,
                             countPhrase(publishedBlobCount,
                                         QStringLiteral("file"),
                                         QStringLiteral("files")));
              appendPositive(parts, publishedMissingBlobCount,
                             QStringLiteral("%1 retrying")
                                 .arg(publishedMissingBlobCount));
              appendPositive(parts, publishedSkippedGapCount,
                             QStringLiteral("%1 history item%2 pending")
                                 .arg(publishedSkippedGapCount)
                                 .arg(publishedSkippedGapCount == 1
                                          ? QString()
                                          : QStringLiteral("s")));
              const auto message =
                  parts.isEmpty()
                      ? QStringLiteral("Backup is up to date")
                      : QStringLiteral("Backed up %1").arg(
                            parts.join(QStringLiteral(" · ")));
              guard->recordBackupResult(
                  peerEndpoint, true, message,
                  static_cast<int>(publishedMissingBlobCount),
                  static_cast<int>(publishedSkippedGapCount));
              guard->setSyncStatus(message);
            } else if (mode == DirectSyncMode::Pull) {
              QStringList parts;
              appendPositive(
                  parts, fetchedCount,
                  countPhrase(fetchedCount, QStringLiteral("update"),
                              QStringLiteral("updates")));
              appendPositive(parts, fetchedBlobCount,
                             countPhrase(fetchedBlobCount,
                                         QStringLiteral("file"),
                                         QStringLiteral("files")));
              appendPositive(parts, pulledMissingBlobCount,
                             QStringLiteral("%1 file%2 retrying")
                                 .arg(pulledMissingBlobCount)
                                 .arg(pulledMissingBlobCount == 1
                                          ? QString()
                                          : QStringLiteral("s")));
              appendPositive(parts, pendingHistoryCount,
                             QStringLiteral("%1 history item%2 pending")
                                 .arg(pendingHistoryCount)
                                 .arg(pendingHistoryCount == 1
                                          ? QString()
                                          : QStringLiteral("s")));
              auto message =
                  parts.isEmpty()
                      ? (historyOutcome == QStringLiteral("checked")
                             ? QStringLiteral("Up to date")
                             : QStringLiteral("No workspace history available"))
                      : QStringLiteral("Fetched %1").arg(
                            parts.join(QStringLiteral(" · ")));
              if (!compromiseSummary.isEmpty()) {
                message += QStringLiteral(" · ") +
                           friendlyRuntimeStatusText(compromiseSummary);
              }
              guard->setSyncStatus(message);
            } else {
              QStringList parts;
              appendPositive(
                  parts, publishedCount,
                  QStringLiteral("shared %1")
                      .arg(countPhrase(publishedCount, QStringLiteral("update"),
                                       QStringLiteral("updates"))));
              appendPositive(
                  parts, fetchedCount,
                  QStringLiteral("received %1")
                      .arg(countPhrase(fetchedCount, QStringLiteral("update"),
                                       QStringLiteral("updates"))));
              const auto totalFiles = publishedBlobCount + fetchedBlobCount;
              appendPositive(
                  parts, totalFiles,
                  countPhrase(totalFiles, QStringLiteral("file"),
                              QStringLiteral("files")));
              appendPositive(
                  parts, pendingItemCount,
                  QStringLiteral("%1 still catching up").arg(pendingItemCount));
              auto message =
                  parts.isEmpty()
                      ? (historyOutcome == QStringLiteral("checked")
                             ? QStringLiteral("Up to date")
                             : QStringLiteral("No workspace history available"))
                      : QStringLiteral("Synced — %1").arg(
                            parts.join(QStringLiteral(" · ")));
              if (!compromiseSummary.isEmpty()) {
                message += QStringLiteral(" · ") +
                           friendlyRuntimeStatusText(compromiseSummary);
              }
              guard->setSyncStatus(message);
            }
            if (updatesRuntime) {
              guard->queueAccessEnvelopePullFromPeer(peerEndpoint, workspaceId,
                                                     false, true, false);
            }
            if (pendingItemCount > 0 && mode != DirectSyncMode::Backup) {
              guard->setPeerUpdateState(
                  QStringLiteral("catching_up"),
                  QStringLiteral("%1 still catching up with this teammate.")
                      .arg(countPhrase(pendingItemCount, QStringLiteral("item"),
                                       QStringLiteral("items"))),
                  true);
            } else if (mode == DirectSyncMode::Publish) {
              guard->setPeerUpdateState(
                  QStringLiteral("shared"),
                  QStringLiteral("Changes were shared with the teammate address."),
                  true);
            } else if (mode == DirectSyncMode::Pull ||
                       mode == DirectSyncMode::Sync) {
              const auto historyAvailable = historyOutcome == QStringLiteral("checked");
              guard->setPeerUpdateState(
                  historyAvailable ? QStringLiteral("up_to_date")
                                   : QStringLiteral("history_unavailable"),
                  historyAvailable
                      ? QStringLiteral("History checked with this teammate.")
                      : QStringLiteral("No workspace history was available at this address."),
                  true);
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runBlobTransferRetry(const QStringList &peerEndpoints) {
    const auto operationId = beginSyncOperation();
    const QPointer<ChaftController> guard(this);
    const auto freeString = m_freeString;
    const auto retryFn = m_retryBlobTransfersJson;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto peerEndpointsText = joinedPeerEndpoints(peerEndpoints);
    m_executor.submit([guard, retryFn, freeString, runtimeDir,
                                    identityFile, workspaceId,
                                    peerEndpointsText, operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto peerEndpointsBytes = peerEndpointsText.toUtf8();
      char *raw = retryFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), peerEndpointsBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto pendingCount =
          jsonCountOrArraySize(value, QStringLiteral("pendingAttemptCount"),
                               QStringLiteral("pendingAttemptIds"));
      const auto retriedCount =
          jsonCountOrArraySize(value, QStringLiteral("retriedBlobCount"),
                               QStringLiteral("retriedBlobHashes"));
      const auto reconciledCount =
          jsonCountOrArraySize(value, QStringLiteral("reconciledBlobCount"),
                               QStringLiteral("reconciledBlobHashes"));
      const auto missingCount =
          jsonCountOrArraySize(value, QStringLiteral("missingBlobCount"),
                               QStringLiteral("missingBlobHashes"));
      const auto peerErrorCount =
          jsonCountOrArraySize(value, QStringLiteral("peerErrorCount"),
                               QStringLiteral("peerErrors"));
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, pendingCount, retriedCount, reconciledCount,
           missingCount, peerErrorCount, error, operationId]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, operationId]() {
                  if (!guard.isNull()) {
                    guard->finishSyncOperation(operationId);
                  }
                });
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            if (pendingCount == 0) {
              guard->setSyncStatus(QStringLiteral("no pending file transfers"));
              return;
            }

            guard->recordBackupPeerErrorsFromRetry(value);
            guard->reconcileBackupPeerPartialStateFromRetry(value);
            guard->setSyncStatus(
                QStringLiteral("retried %1 file(s), repaired %2, missing %3, "
                               "%4 device error(s)")
                    .arg(retriedCount)
                    .arg(reconciledCount)
                    .arg(missingCount)
                    .arg(peerErrorCount));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runBlobPrune() {
    const auto operationId = beginSyncOperation();
    const QPointer<ChaftController> guard(this);
    const auto pruneFn = m_pruneBlobsJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    m_executor.submit([guard, pruneFn, freeString, runtimeDir,
                                    identityFile, operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      char *raw =
          pruneFn(runtimeDirBytes.constData(),
                  identityFileBytes.isEmpty() ? nullptr
                                              : identityFileBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto removedCount =
          jsonCountOrArraySize(value, QStringLiteral("removedBlobCount"),
                               QStringLiteral("removedBlobHashes")) +
          jsonCountOrArraySize(value, QStringLiteral("removedManifestCount"),
                               QStringLiteral("removedManifestHashes")) +
          jsonCountOrArraySize(value, QStringLiteral("removedChunkCount"),
                               QStringLiteral("removedChunkHashes")) +
          jsonCountOrArraySize(value, QStringLiteral("removedTempFileCount"),
                               QStringLiteral("removedTempFilePaths"));
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, removedCount, error, operationId]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, operationId]() {
                  if (!guard.isNull()) {
                    guard->finishSyncOperation(operationId);
                  }
                });
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            guard->setSyncStatus(
                QStringLiteral("cleaned up %1 file object(s)").arg(removedCount));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceSummariesRefresh(quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto listFn = m_listWorkspacesJson;
    const auto listPageFn = m_listWorkspacePageJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    m_executor.submit([guard, listFn, listPageFn, freeString,
                                    runtimeDir, identityFile, generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      QString error;
      const auto value = workspaceSummariesFromRuntime(
          listFn, listPageFn, freeString, runtimeDirBytes, identityFileBytes,
          &error);
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, generation]() {
            if (guard.isNull() ||
                guard->m_workspaceSummariesGeneration != generation) {
              return;
            }
            if (!error.isEmpty()) {
              if (guard->m_workspaceSummaries.isEmpty()) {
                guard->setSyncStatus(error);
              }
              return;
            }
            if (value != guard->m_workspaceSummaries) {
              guard->m_workspaceSummaries = value;
              emit guard->workspaceSummariesChanged();
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceChannelPageLoad(std::size_t startIndex, std::size_t limit,
                                   const QString &workspaceId,
                                   quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto pageFn = m_listWorkspaceChannelPageJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    m_executor.submit([guard, pageFn, freeString, runtimeDir,
                                    identityFile, workspaceId, startIndex,
                                    limit, generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = pageFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), startIndex, limit);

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
            if (guard.isNull() ||
                guard->m_channelPageGeneration != generation) {
              return;
            }

            guard->setChannelPageInFlight(false);
            if (guard->m_workspaceId != workspaceId) {
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            const auto rowsValue = value.value(QStringLiteral("channels"));
            if (!rowsValue.isArray()) {
              guard->setSyncStatus(
                  QStringLiteral("room list did not contain rooms"));
              return;
            }

            const auto pageRows = rowsValue.toArray();
            const auto pageStart = value.value(QStringLiteral("startIndex"))
                                       .toVariant()
                                       .toULongLong();
            auto channels =
                guard->m_workspaceSnapshot.value(QStringLiteral("channels"))
                    .toList();
            if (pageStart > static_cast<qulonglong>(channels.size())) {
              guard->setSyncStatus(QStringLiteral("room list is stale"));
              return;
            }

            const auto overlap = static_cast<qsizetype>(channels.size()) -
                                 static_cast<qsizetype>(pageStart);
            qsizetype appended = 0;
            for (qsizetype index = std::max<qsizetype>(0, overlap);
                 index < pageRows.size(); ++index) {
              channels.push_back(pageRows.at(index).toVariant());
              ++appended;
            }

            guard->m_workspaceSnapshot.insert(QStringLiteral("channels"),
                                              channels);
            guard->m_workspaceSnapshot.insert(
                QStringLiteral("channelCount"),
                value.value(QStringLiteral("totalCount")).toVariant());
            emit guard->workspaceSnapshotChanged();

            if (appended > 0) {
              guard->setSyncStatus(
                  QStringLiteral("loaded %1 room(s)").arg(appended));
            } else {
              guard->setSyncStatus(QStringLiteral("all rooms loaded"));
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceChannelPageContainingLoad(const QString &channelId,
                                             std::size_t limit,
                                             const QString &workspaceId,
                                             quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto pageFn = m_listWorkspaceChannelPageContainingJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    m_executor.submit([guard, pageFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId, limit,
                                    generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      char *raw = pageFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), channelIdBytes.constData(), limit);

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, workspaceId, channelId, generation]() {
            if (guard.isNull() ||
                guard->m_channelPageGeneration != generation) {
              return;
            }

            guard->setChannelPageInFlight(false);
            if (guard->m_workspaceId != workspaceId) {
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            const auto rowsValue = value.value(QStringLiteral("channels"));
            if (!rowsValue.isArray()) {
              guard->setSyncStatus(
                  QStringLiteral("room lookup did not contain rows"));
              return;
            }

            const auto pageRows = rowsValue.toArray();
            const auto merged = guard->mergeResolvedChannelRows(pageRows);
            guard->m_workspaceSnapshot.insert(
                QStringLiteral("channelCount"),
                value.value(QStringLiteral("totalCount")).toVariant());
            emit guard->workspaceSnapshotChanged();

            if (merged > 0) {
              guard->setSyncStatus(
                  QStringLiteral("loaded room %1").arg(channelId));
            } else {
              guard->setSyncStatus(QStringLiteral("room lookup was empty"));
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceMemberPageLoad(std::size_t startIndex, std::size_t limit,
                                  const QString &workspaceId,
                                  quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto pageFn = m_listWorkspaceMemberPageJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    m_executor.submit([guard, pageFn, freeString, runtimeDir,
                                    identityFile, workspaceId, startIndex,
                                    limit, generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = pageFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), startIndex, limit);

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
            if (guard.isNull() || guard->m_memberPageGeneration != generation) {
              return;
            }

            guard->setMemberPageInFlight(false);
            if (guard->m_workspaceId != workspaceId) {
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }

            const auto rowsValue = value.value(QStringLiteral("members"));
            if (!rowsValue.isArray()) {
              guard->setSyncStatus(
                  QStringLiteral("member page did not contain member rows"));
              return;
            }

            const auto pageRows = rowsValue.toArray();
            const auto pageStart = value.value(QStringLiteral("startIndex"))
                                       .toVariant()
                                       .toULongLong();
            auto members =
                guard->m_workspaceSnapshot.value(QStringLiteral("members"))
                    .toList();
            if (pageStart > static_cast<qulonglong>(members.size())) {
              guard->setSyncStatus(QStringLiteral("member page is stale"));
              return;
            }

            const auto overlap = static_cast<qsizetype>(members.size()) -
                                 static_cast<qsizetype>(pageStart);
            qsizetype appended = 0;
            for (qsizetype index = std::max<qsizetype>(0, overlap);
                 index < pageRows.size(); ++index) {
              members.push_back(pageRows.at(index).toVariant());
              ++appended;
            }

            guard->m_workspaceSnapshot.insert(QStringLiteral("members"),
                                              members);
            guard->m_workspaceSnapshot.insert(
                QStringLiteral("memberCount"),
                value.value(QStringLiteral("totalCount")).toVariant());
            emit guard->workspaceSnapshotChanged();

            if (appended > 0) {
              guard->setSyncStatus(
                  QStringLiteral("loaded %1 member(s)").arg(appended));
            } else {
              guard->setSyncStatus(QStringLiteral("all members loaded"));
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runRuntimeHydration(quint64 generation, quint64 summariesGeneration,
                           const QString &requestedWorkspaceId) {
    const QPointer<ChaftController> guard(this);
    const auto deviceFn = m_deviceIdJson;
    const auto listFn = m_listWorkspacesJson;
    const auto listPageFn = m_listWorkspacePageJson;
    const auto respondCompromiseFn = m_respondCompromiseJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, deviceFn, listFn, listPageFn,
                                    respondCompromiseFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, requestedWorkspaceId,
                                    generation, summariesGeneration,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();

      QJsonObject deviceValue;
      QString deviceError;
      if (deviceFn != nullptr) {
        char *raw = deviceFn(runtimeDirBytes.constData(),
                             identityFileBytes.isEmpty()
                                 ? nullptr
                                 : identityFileBytes.constData());
        const auto json = takeFfiString(raw, freeString, &deviceError);
        if (deviceError.isEmpty()) {
          deviceValue = resultValueFromJson(json, &deviceError);
        }
      }

      QVariantList summaries;
      QString summariesError;
      summaries = workspaceSummariesFromRuntime(
          listFn, listPageFn, freeString, runtimeDirBytes, identityFileBytes,
          &summariesError);

      auto selectedWorkspaceId = requestedWorkspaceId;
      if (selectedWorkspaceId.isEmpty() && !summaries.isEmpty()) {
        selectedWorkspaceId = summaries.first()
                                  .toMap()
                                  .value(QStringLiteral("workspaceId"))
                                  .toString();
      }

      QJsonObject snapshotValue;
      QString snapshotError;
      QString compromiseSummary;
      QString compromiseError;
      if (!selectedWorkspaceId.isEmpty()) {
        const auto workspaceIdBytes = selectedWorkspaceId.toUtf8();
        if (respondCompromiseFn != nullptr) {
          char *raw = respondCompromiseFn(runtimeDirBytes.constData(),
                                          identityFileBytes.isEmpty()
                                              ? nullptr
                                              : identityFileBytes.constData(),
                                          workspaceIdBytes.constData());
          const auto json = takeFfiString(raw, freeString, &compromiseError);
          const auto compromiseValue =
              compromiseError.isEmpty()
                  ? resultValueFromJson(json, &compromiseError)
                  : QJsonObject();
          compromiseSummary = compromiseResponseSummaryText(compromiseValue);
        }
        snapshotValue = latestRuntimeSnapshotValue(
            snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
            identityFileBytes, workspaceIdBytes, timelineLimit, &snapshotError);
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, deviceValue, deviceError, summaries, summariesError,
           selectedWorkspaceId, snapshotValue, snapshotError, compromiseSummary,
           compromiseError, requestedWorkspaceId, generation,
           summariesGeneration]() {
            if (guard.isNull()) {
              return;
            }
            if (!deviceValue.isEmpty()) {
              const auto deviceId =
                  deviceValue.value(QStringLiteral("deviceId")).toString();
              if (deviceId != guard->m_deviceId) {
                guard->m_deviceId = deviceId;
                emit guard->deviceIdChanged();
              }
            }
            guard->startRuntimeBackgroundServices();

            const auto hydrationStillCurrent =
                guard->m_workspaceId == requestedWorkspaceId &&
                generation >= guard->m_lastAppliedRuntimeWriteGeneration;

            if (guard->m_workspaceSummariesGeneration == summariesGeneration) {
              if (!summariesError.isEmpty()) {
                if (hydrationStillCurrent) {
                  guard->setSyncStatus(summariesError);
                }
              } else if (summaries != guard->m_workspaceSummaries) {
                guard->m_workspaceSummaries = summaries;
                emit guard->workspaceSummariesChanged();
              }
            }

            if (!hydrationStillCurrent) {
              return;
            }

            if (guard->m_workspaceId.isEmpty() &&
                !selectedWorkspaceId.isEmpty()) {
              guard->m_workspaceId = selectedWorkspaceId;
              guard->persistDesktopConfig();
              emit guard->selectedWorkspaceChanged();
              emit guard->runtimeWorkspaceChanged();
              guard->syncDefaultPeerEndpointForWorkspace(selectedWorkspaceId);
            }

            if (!snapshotValue.isEmpty()) {
              guard->applyRuntimeSnapshot(snapshotValue, true);
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              if (!compromiseSummary.isEmpty()) {
                guard->setSyncStatus(QStringLiteral("messages ready, ") +
                                     friendlyRuntimeStatusText(compromiseSummary));
              } else if (!compromiseError.isEmpty()) {
                guard->setSyncStatus(
                    QStringLiteral("Security check issue: ") +
                    friendlyRuntimeStatusText(compromiseError));
              }
              guard->queueJoinRequestInboxRefresh(false);
              return;
            }

            if (!snapshotError.isEmpty()) {
              guard->setSyncStatus(snapshotError);
            } else if (!deviceError.isEmpty()) {
              guard->setSyncStatus(deviceError);
            } else if (guard->m_workspaceId.isEmpty()) {
              guard->setSyncStatus(QStringLiteral("create a workspace first"));
            } else {
              guard->setSyncStatus(QStringLiteral("workspace ready"));
            }
            guard->queueJoinRequestInboxRefresh(false);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runPublishQueueRefresh(quint64 generation, const QString &workspaceId) {
    const QPointer<ChaftController> guard(this);
    const auto queueFn = m_workspacePublishQueueJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    m_executor.submit([guard, queueFn, freeString, runtimeDir,
                                    identityFile, workspaceId, generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = queueFn(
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
            if (generation != guard->m_publishQueueGeneration ||
                guard->m_workspaceId != workspaceId) {
              return;
            }

            if (value.isEmpty()) {
              guard->handleRuntimeUnlockFailure(error);
              QVariantMap queue;
              queue.insert(QStringLiteral("workspaceId"), workspaceId);
              if (!error.isEmpty()) {
                queue.insert(QStringLiteral("error"),
                             friendlyRuntimeStatusText(error));
              }
              guard->setPublishQueue(queue);
              return;
            }

            guard->setPublishQueue(value.toVariantMap());
          },
          Qt::QueuedConnection);
    });
  }

} // namespace chaft::desktop
