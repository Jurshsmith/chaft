#include "controller/ChaftController.h"

#include "access/AccessPayloadHelpers.h"
#include "config/DesktopConfigStore.h"
#include "ffi/FfiJsonHelpers.h"
#include "ffi/FfiStringPtr.h"
#include "validation/PeerEndpointValidation.h"

#include <QBuffer>
#include <QClipboard>
#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QMetaObject>
#include <QPointer>
#include <QProcess>
#include <QSaveFile>
#include <QScopeGuard>
#include <QUrl>
#include <QUuid>

#include <algorithm>
#include <utility>

namespace chaft::desktop {

bool ChaftController::loadMessageReactions(const QString &workspaceId,
                                          const QString &channelId,
                                          const QString &messageId, int offset,
                                          int requestId) {
    if (!ensureRuntimeWorkspace() || m_workspaceMessageReactionsJson == nullptr ||
        workspaceId != m_workspaceId || channelId.isEmpty() ||
        messageId.isEmpty() || offset < 0) {
      return false;
    }
    const QPointer<ChaftController> guard(this);
    const auto readPage = m_workspaceMessageReactionsJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    return m_executor.submit([guard, readPage, freeString, runtimeDir, identityFile,
                              workspaceId, channelId, messageId, offset, requestId]() {
      QString error;
      const auto json = takeWorkerFfiString(
          readPage(runtimeDir.constData(), identityFile.isEmpty() ? nullptr
                                                                : identityFile.constData(),
                   workspaceId.toUtf8().constData(), channelId.toUtf8().constData(),
                   messageId.toUtf8().constData(), static_cast<size_t>(offset)),
          freeString, &error);
      const auto page = error.isEmpty() ? resultValueFromJson(json, &error)
                                        : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(guard.data(), [guard, workspaceId, requestId, page]() {
        if (!guard.isNull() && !guard->runtimeLocked() && guard->m_workspaceId == workspaceId) {
          emit guard->messageReactionPageFinished(requestId, page.toVariantMap());
        }
      }, Qt::QueuedConnection);
    });
  }

void ChaftController::runMessageSend(const QString &channelId, const QString &replyToMessageId,
                      const QString &text, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto sendFn = m_sendMessageJson;
    const auto sendReplyFn = m_sendMessageReplyJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto authorDeviceId = m_deviceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, sendFn, sendReplyFn, snapshotFn, snapshotLatestFn, freeString,
         runtimeDir, identityFile, workspaceId, channelId, replyToMessageId,
         authorDeviceId, text, generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto channelIdBytes = channelId.toUtf8();
          const auto replyToMessageIdBytes = replyToMessageId.toUtf8();
          const auto textBytes = text.toUtf8();
          char *raw = nullptr;
          if (!replyToMessageIdBytes.isEmpty() && sendReplyFn != nullptr) {
            raw = sendReplyFn(
                runtimeDirBytes.constData(),
                identityFileBytes.isEmpty() ? nullptr
                                            : identityFileBytes.constData(),
                workspaceIdBytes.constData(), channelIdBytes.constData(),
                replyToMessageIdBytes.constData(), textBytes.constData());
          } else {
            raw = sendFn(runtimeDirBytes.constData(),
                         identityFileBytes.isEmpty()
                             ? nullptr
                             : identityFileBytes.constData(),
                         workspaceIdBytes.constData(),
                         channelIdBytes.constData(), textBytes.constData());
          }

          QString error;
          const auto json = takeFfiString(raw, freeString, &error);
          const auto value = error.isEmpty() ? resultValueFromJson(json, &error)
                                             : QJsonObject();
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
               channelId, replyToMessageId, authorDeviceId, generation]() {
                if (guard.isNull()) {
                  return;
                }
                [[maybe_unused]] const auto operationCompletion =
                    qScopeGuard([guard]() {
                      if (!guard.isNull()) {
                        guard->finishLocalMutation();
                      }
                    });
                if (!value.isEmpty()) {
                  guard->rememberSavedMessageEvents(workspaceId, channelId, authorDeviceId, {value});
                  if (guard->m_workspaceId == workspaceId) {
                    guard->noteLocalWorkspaceMutationCommitted();
                  }
                }
                if (guard->m_workspaceId != workspaceId) {
                  emit guard->messageSendFinished(
                      workspaceId, channelId, replyToMessageId,
                      !value.isEmpty(), friendlyRuntimeStatusText(error));
                  return;
                }
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                              workspaceId);
                  const auto message =
                      value.isEmpty()
                          ? (error.trimmed().isEmpty()
                                 ? QStringLiteral("message was not saved")
                                 : friendlyRuntimeStatusText(error))
                          : QStringLiteral(
                                "message saved; refreshing the conversation");
                  emit guard->messageSendFinished(
                      workspaceId, channelId, replyToMessageId,
                      !value.isEmpty(), message);
                  return;
                }
                if (value.isEmpty()) {
                  const auto message =
                      error.trimmed().isEmpty()
                          ? QStringLiteral("message was not saved")
                          : friendlyRuntimeStatusText(error);
                  guard->setSyncStatus(message);
                  emit guard->messageSendFinished(
                      workspaceId, channelId, replyToMessageId, false, message);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  const auto message =
                      snapshotError.trimmed().isEmpty()
                          ? QStringLiteral(
                                "message saved, but the conversation could not "
                                "refresh yet")
                          : friendlyRuntimeStatusText(snapshotError);
                  guard->setSyncStatus(message);
                  emit guard->messageSendFinished(
                      workspaceId, channelId, replyToMessageId, true, message);
                  return;
                }
                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setSyncStatus(QStringLiteral("Message saved on this device."));
                emit guard->messageSendFinished(
                    workspaceId, channelId, replyToMessageId, true, QString());
              },
              Qt::QueuedConnection);
        });
  }

bool ChaftController::runMessageEdit(const QString &messageId, const QString &text,
                      quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto editFn = m_editMessageJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto authorDeviceId = m_deviceId;
    const auto timelineLimit = configuredTimelineLimit();
    return m_executor.submit([guard, editFn, snapshotFn, snapshotLatestFn,
                                    freeString, runtimeDir, identityFile,
                                    workspaceId, authorDeviceId, messageId, text, generation,
                                    timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto messageIdBytes = messageId.toUtf8();
      const auto textBytes = text.toUtf8();
      char *raw = editFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), messageIdBytes.constData(),
          textBytes.constData());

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
           runtimeDir, identityFile, authorDeviceId, messageId, generation]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard]() {
                  if (!guard.isNull()) {
                    guard->finishLocalMutation();
                  }
                });
            const auto channelId = value.value(QStringLiteral("channelId")).toString();
            if (guard->m_runtimeDir == runtimeDir && guard->m_identityFile == identityFile
                && !authorDeviceId.isEmpty() && !channelId.isEmpty()
                && value.value(QStringLiteral("workspaceId")).toString() == workspaceId
                && value.value(QStringLiteral("messageId")).toString() == messageId) {
              guard->rememberSavedMessageEvents(
                  workspaceId, channelId, authorDeviceId, {value}, true);
            }
            if (guard->m_workspaceId != workspaceId) {
              emit guard->messageEditFinished(workspaceId, messageId,
                  !value.isEmpty(), friendlyRuntimeStatusText(error));
              return;
            }
            if (!value.isEmpty()) {
              guard->noteLocalWorkspaceMutationCommitted();
            }
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(),
                                                          workspaceId);
              const auto message =
                  value.isEmpty()
                      ? (error.trimmed().isEmpty()
                             ? QStringLiteral("message was not updated")
                             : friendlyRuntimeStatusText(error))
                      : QStringLiteral(
                            "message updated; refreshing the conversation");
              emit guard->messageEditFinished(workspaceId, messageId,
                                              !value.isEmpty(), message);
              return;
            }
            if (value.isEmpty()) {
              const auto message =
                  error.trimmed().isEmpty()
                      ? QStringLiteral("message was not updated")
                      : friendlyRuntimeStatusText(error);
              guard->setSyncStatus(message);
              emit guard->messageEditFinished(workspaceId, messageId, false,
                                              message);
              return;
            }
            if (snapshotValue.isEmpty()) {
              const auto message =
                  snapshotError.trimmed().isEmpty()
                      ? QStringLiteral(
                            "message updated, but the conversation could not "
                            "refresh yet")
                      : friendlyRuntimeStatusText(snapshotError);
              guard->setSyncStatus(message);
              emit guard->messageEditFinished(workspaceId, messageId, true,
                                              message);
              return;
            }
            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("message edited"));
            emit guard->messageEditFinished(workspaceId, messageId, true,
                                            QString());
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runMessageDelete(const QString &workspaceId,
                                      const QString &messageId, quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto deleteFn = m_deleteMessageJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, deleteFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, messageId,
                                    generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto messageIdBytes = messageId.toUtf8();
      char *raw = deleteFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), messageIdBytes.constData());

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
           messageId, generation]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, saved = !value.isEmpty(), workspaceId,
                             messageId, error]() {
                  if (!guard.isNull()) {
                    guard->finishLocalMutation();
                    emit guard->messageDeleteFinished(
                        workspaceId, messageId, saved,
                        saved ? QString() : friendlyRuntimeStatusText(error));
                  }
                });
            if (!value.isEmpty()) {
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
                  QStringLiteral("message deleted after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("message deleted"));
          },
          Qt::QueuedConnection);
    });
  }

bool ChaftController::runReactionAdd(const QString &messageId, const QString &reaction,
                      quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto reactionFn = m_addReactionJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    return m_executor.submit([guard, reactionFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, messageId,
                                    reaction, generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto messageIdBytes = messageId.toUtf8();
      const auto reactionBytes = reaction.toUtf8();
      char *raw = reactionFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), messageIdBytes.constData(),
          reactionBytes.constData());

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
           messageId, reaction, generation]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, workspaceId, messageId, reaction,
                             success = !value.isEmpty()]() {
                  if (!guard.isNull()) {
                    guard->finishLocalMutation();
                    emit guard->messageReactionChangeFinished(
                        workspaceId, messageId, reaction, true, success);
                  }
                });
            if (!value.isEmpty()) {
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
              guard->setSyncStatus(snapshotError);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(
                  QStringLiteral("reaction added after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("reaction added"));
          },
          Qt::QueuedConnection);
    });
  }

bool ChaftController::runReactionRemove(const QString &messageId, const QString &reaction,
                         quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto reactionFn = m_removeReactionJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    return m_executor.submit([guard, reactionFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, messageId,
                                    reaction, generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto messageIdBytes = messageId.toUtf8();
      const auto reactionBytes = reaction.toUtf8();
      char *raw = reactionFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), messageIdBytes.constData(),
          reactionBytes.constData());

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
           messageId, reaction, generation]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, workspaceId, messageId, reaction,
                             success = !value.isEmpty()]() {
                  if (!guard.isNull()) {
                    guard->finishLocalMutation();
                    emit guard->messageReactionChangeFinished(
                        workspaceId, messageId, reaction, false, success);
                  }
                });
            if (!value.isEmpty()) {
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
              guard->setSyncStatus(snapshotError);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              guard->setSyncStatus(
                  QStringLiteral("reaction removed after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("reaction removed"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runTimelinePageLoad(qulonglong timelineStart, qulonglong timelineCount,
                           quint64 generation) {
    const auto operationId = beginTimelineLoad();
    const auto runtimeWriteGeneration = m_runtimeWriteGeneration;
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeSnapshotWindowJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, snapshotFn, freeString, runtimeDir,
                                    identityFile, workspaceId, timelineStart,
                                    timelineCount, generation,
                                    runtimeWriteGeneration, operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      char *raw = snapshotFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), static_cast<std::size_t>(timelineStart),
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

void ChaftController::runChannelTimelineLatestLoad(const QString &channelId,
                                    std::size_t timelineLimit,
                                    quint64 generation) {
    const auto operationId = beginTimelineLoad();
    const auto runtimeWriteGeneration = m_runtimeWriteGeneration;
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeChannelSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    if (!m_executor.submit([guard, snapshotFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId,
                                    timelineLimit, generation,
                                    runtimeWriteGeneration, operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      char *raw = snapshotFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), channelIdBytes.constData(),
          timelineLimit);

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, workspaceId, channelId, generation,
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
                  "room history loaded after switching workspaces"));
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              emit guard->latestRoomHistoryFailed(workspaceId, channelId);
              return;
            }
            if (value.value(QStringLiteral("timelineChannelId")).toString() !=
                channelId) {
              guard->setSyncStatus(
                  QStringLiteral("room history page was stale"));
              emit guard->latestRoomHistoryFailed(workspaceId, channelId);
              return;
            }

            guard->m_workspaceSnapshot =
                guard->snapshotWithPreservedResolvedChannels(value);
            emit guard->workspaceSnapshotChanged();
            const auto timelineCount =
                value.value(QStringLiteral("timeline")).toArray().size();
            guard->setSyncStatus(
                QStringLiteral("loaded %1 %2")
                    .arg(timelineCount)
                    .arg(timelineCount == 1 ? QStringLiteral("message")
                                            : QStringLiteral("messages")));
          },
          Qt::QueuedConnection);
    })) {
      finishTimelineLoad(operationId);
      emit latestRoomHistoryFailed(workspaceId, channelId);
    }
  }

void ChaftController::runChannelTimelinePageLoad(const QString &channelId,
                                  qulonglong timelineStart,
                                  qulonglong timelineCount,
                                  quint64 generation, bool newer) {
    const auto operationId = beginTimelineLoad();
    const auto runtimeWriteGeneration = m_runtimeWriteGeneration;
    const QPointer<ChaftController> guard(this);
    const auto snapshotFn = m_runtimeChannelSnapshotWindowJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, snapshotFn, freeString, runtimeDir,
                                    identityFile, workspaceId, channelId,
                                    timelineStart, timelineCount, generation,
                                    runtimeWriteGeneration, operationId, newer]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelIdBytes = channelId.toUtf8();
      char *raw = snapshotFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), channelIdBytes.constData(),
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
          [guard, value, error, workspaceId, channelId, generation,
           runtimeWriteGeneration, operationId, newer]() {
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
                  "room history loaded after switching workspaces"));
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              return;
            }
            if (value.value(QStringLiteral("timelineChannelId")).toString() !=
                channelId) {
              guard->setSyncStatus(
                  QStringLiteral("room history page was stale"));
              return;
            }

            if (!guard->mergeTimelineWindow(value.toVariantMap(), newer)) {
              guard->setSyncStatus(QStringLiteral("room history moved; open the message again"));
              return;
            }
            const auto timelineCount =
                value.value(QStringLiteral("timeline")).toArray().size() - (newer ? 1 : 0);
            guard->setSyncStatus(
                QStringLiteral("loaded %1 %2 %3")
                    .arg(timelineCount)
                    .arg(newer ? QStringLiteral("newer") : QStringLiteral("older"))
                    .arg(timelineCount == 1 ? QStringLiteral("message")
                                            : QStringLiteral("messages")));
          },
          Qt::QueuedConnection);
    });
  }

bool ChaftController::loadThreadReplyPage(const QString &channelId,
                                         const QString &parentMessageId,
                                         const QString &beforeMessageId,
                                         int requestId) {
    if (!ensureRuntimeWorkspace() || m_runtimeWorkspaceThreadPageJson == nullptr
        || channelId.isEmpty() || parentMessageId.isEmpty()) {
      return false;
    }
    const QPointer<ChaftController> guard(this);
    const auto readPage = m_runtimeWorkspaceThreadPageJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    const auto workspaceId = m_workspaceId;
    return m_executor.submit([guard, readPage, freeString, runtimeDir, identityFile,
                       workspaceId, channelId, parentMessageId, beforeMessageId,
                       requestId]() {
      QString error;
      const auto json = takeWorkerFfiString(
          readPage(runtimeDir.constData(), identityFile.isEmpty() ? nullptr
                                                                : identityFile.constData(),
                   workspaceId.toUtf8().constData(), channelId.toUtf8().constData(),
                   parentMessageId.toUtf8().constData(),
                   beforeMessageId.toUtf8().constData()),
          freeString, &error);
      const auto value = error.isEmpty() ? resultValueFromJson(json, &error)
                                         : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, workspaceId, channelId, parentMessageId, requestId, value]() {
            if (guard.isNull() || guard->m_workspaceId != workspaceId
                || guard->runtimeLocked()) {
              return;
            }
            emit guard->threadReplyPageFinished(workspaceId, channelId,
                                                 parentMessageId, requestId,
                                                 value.toVariantMap());
          },
          Qt::QueuedConnection);
    });
  }

bool ChaftController::loadTimelineMessageContext(const QString &channelId,
                                                 const QString &messageId,
                                                 int requestId) {
    if (!ensureRuntimeWorkspace() || m_runtimeWorkspaceMessageContextJson == nullptr
        || channelId.isEmpty() || messageId.isEmpty()) {
      return false;
    }
    m_timelineMessageContext = {};
    m_timelineMessageContextRequestId = requestId;
    m_timelineMessageContextWriteGeneration = m_runtimeWriteGeneration;
    const QPointer<ChaftController> guard(this);
    const auto contextFn = m_runtimeWorkspaceMessageContextJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    const auto workspaceId = m_workspaceId;
    const auto limit = configuredTimelineLimit();
    return m_executor.submit([guard, contextFn, freeString, runtimeDir,
                              identityFile, workspaceId, channelId, messageId,
                              limit, requestId]() {
      QString error;
      const auto json = takeWorkerFfiString(
          contextFn(runtimeDir.constData(),
                    identityFile.isEmpty() ? nullptr : identityFile.constData(),
                    workspaceId.toUtf8().constData(), channelId.toUtf8().constData(),
                    messageId.toUtf8().constData(), limit),
          freeString, &error);
      const auto value = error.isEmpty() ? resultValueFromJson(json, &error)
                                         : QJsonObject();
      const auto timeline = value.value(QStringLiteral("timeline")).toArray();
      const bool found = value.value(QStringLiteral("workspaceId")).toString() == workspaceId
          && value.value(QStringLiteral("timelineChannelId")).toString() == channelId
          && std::any_of(timeline.cbegin(), timeline.cend(), [&messageId](const auto &row) {
               return row.toObject().value(QStringLiteral("messageId")).toString() == messageId;
             });
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, found, workspaceId, requestId]() {
            if (guard.isNull() || guard->runtimeLocked()
                || guard->m_workspaceId != workspaceId
                || guard->m_timelineMessageContextRequestId != requestId) {
              return;
            }
            if (found) {
              guard->m_timelineMessageContext = value;
            }
            emit guard->timelineMessageContextFinished(requestId, found);
            guard->m_timelineMessageContext = {};
          },
          Qt::QueuedConnection);
    });
  }

bool ChaftController::applyTimelineMessageContext(int requestId) {
    if (runtimeLocked() || requestId != m_timelineMessageContextRequestId
        || m_timelineMessageContextWriteGeneration != m_runtimeWriteGeneration
        || m_timelineMessageContext.isEmpty()
        || m_timelineMessageContext.value(QStringLiteral("workspaceId")).toString()
           != m_workspaceId) {
      return false;
    }
    // A navigation request replaces the visible window. A previous "load older"
    // result must not prepend into the newly anchored window.
    ++m_timelinePageGeneration;
    m_workspaceSnapshot = snapshotWithPreservedResolvedChannels(m_timelineMessageContext);
    emit workspaceSnapshotChanged();
    return true;
  }

void ChaftController::runWorkspaceSearch(const QString &query, quint64 generation) {
    QString metadataError;
    if (!validateMetadataTextForWrite(
            query, kMaxSearchQueryBytes, QStringLiteral("search query"),
            QStringLiteral("512 bytes"), &metadataError)) {
      setSyncStatus(metadataError);
      return;
    }

    const QPointer<ChaftController> guard(this);
    const auto searchFn = m_searchWorkspaceJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    if (!m_executor.submit([guard, searchFn, freeString, runtimeDir,
                                    identityFile, workspaceId, query,
                                    generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto queryBytes = query.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          searchFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), queryBytes.constData()),
          freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, workspaceId, query, generation]() {
            if (guard.isNull()) {
              return;
            }
            if (guard->m_messageSearchGeneration != generation ||
                guard->m_workspaceId != workspaceId) {
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              emit guard->workspaceSearchFailed(workspaceId, query, false, error);
              return;
            }

            guard->applyWorkspaceSearchResults(query, value);
          },
          Qt::QueuedConnection);
    })) {
      emit workspaceSearchFailed(workspaceId, query, false, QString());
    }
  }

bool ChaftController::searchWorkspaceMembers(const QString &query, const QString &requestToken) {
    const auto queryBytes = query.trimmed().toUtf8();
    if (!ensureRuntimeWorkspace() || m_runtimeWorkspaceMemberSearchJson == nullptr
        || queryBytes.isEmpty() || queryBytes.size() > kMaxSearchQueryBytes
        || requestToken.isEmpty() || requestToken.size() > 80) {
      return false;
    }
    const QPointer<ChaftController> guard(this);
    const auto searchFn = m_runtimeWorkspaceMemberSearchJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    const auto workspaceId = m_workspaceId;
    return m_executor.submit([guard, searchFn, freeString, runtimeDir, identityFile,
                              workspaceId, queryBytes, requestToken]() {
      QString error;
      const auto json = takeWorkerFfiString(
          searchFn(runtimeDir.constData(),
                   identityFile.isEmpty() ? nullptr : identityFile.constData(),
                   workspaceId.toUtf8().constData(), queryBytes.constData(),
                   configuredMemberPageLimit()),
          freeString, &error);
      const auto page = error.isEmpty() ? resultValueFromJson(json, &error)
                                        : QJsonObject();
      if (!guard) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, workspaceId, requestToken, page]() {
            if (guard && !guard->runtimeLocked() && guard->m_workspaceId == workspaceId) {
              emit guard->workspaceMemberSearchFinished(workspaceId, requestToken, page.toVariantMap());
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceChannelSearch(const QString &query, quint64 generation) {
    QString metadataError;
    if (!validateMetadataTextForWrite(
            query, kMaxSearchQueryBytes, QStringLiteral("search query"),
            QStringLiteral("512 bytes"), &metadataError)) {
      setSyncStatus(metadataError);
      return;
    }

    const QPointer<ChaftController> guard(this);
    const auto searchFn = m_searchWorkspaceChannelsJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    if (!m_executor.submit([guard, searchFn, freeString, runtimeDir,
                                    identityFile, workspaceId, query,
                                    generation]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto queryBytes = query.toUtf8();
      QString error;
      const auto json = takeWorkerFfiString(
          searchFn(runtimeDirBytes.constData(),
                   identityFileBytes.isEmpty() ? nullptr
                                               : identityFileBytes.constData(),
                   workspaceIdBytes.constData(), queryBytes.constData(),
                   configuredChannelPageLimit()),
          freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, workspaceId, query, generation]() {
            if (guard.isNull()) {
              return;
            }
            if (guard->m_channelSearchGeneration != generation ||
                guard->m_workspaceId != workspaceId) {
              return;
            }
            if (value.isEmpty()) {
              guard->setSyncStatus(error);
              emit guard->workspaceSearchFailed(workspaceId, query, true, error);
              return;
            }

            guard->applyWorkspaceChannelSearchResults(query, value);
          },
          Qt::QueuedConnection);
    })) {
      emit workspaceSearchFailed(workspaceId, query, true, QString());
    }
  }

void ChaftController::setSyncInFlight(bool syncInFlight) {
    if (m_syncInFlight == syncInFlight) {
      return;
    }
    const auto workspaceOperationWasInFlight = workspaceOperationInFlight();
    m_syncInFlight = syncInFlight;
    emit syncInFlightChanged();
    if (workspaceOperationWasInFlight != workspaceOperationInFlight()) {
      emit workspaceOperationInFlightChanged();
    }
  }

namespace {

template <typename NotifyFn>
quint64 startTrackedOperation(quint64 &generation, QSet<quint64> &activeSet,
                              bool &inFlight, ChaftController *self,
                              NotifyFn notifyInFlightChanged) {
  const auto operationId = ++generation;
  const auto wasAny = self->workspaceOperationInFlight();
  activeSet.insert(operationId);
  if (!inFlight) {
    inFlight = true;
    notifyInFlightChanged();
    if (wasAny != self->workspaceOperationInFlight()) {
      emit self->workspaceOperationInFlightChanged();
    }
  }
  return operationId;
}

template <typename NotifyFn>
void finishTrackedOperation(quint64 operationId, QSet<quint64> &activeSet,
                            bool &inFlight, ChaftController *self,
                            NotifyFn notifyInFlightChanged) {
  if (!activeSet.remove(operationId) || !inFlight || !activeSet.isEmpty()) {
    return;
  }
  const auto wasAny = self->workspaceOperationInFlight();
  inFlight = false;
  notifyInFlightChanged();
  if (wasAny != self->workspaceOperationInFlight()) {
    emit self->workspaceOperationInFlightChanged();
  }
}

} // namespace

quint64 ChaftController::beginSyncOperation() {
    const auto operationId = ++m_syncOperationGeneration;
    m_activeSyncOperations.insert(operationId);
    setSyncInFlight(true);
    return operationId;
  }

void ChaftController::finishSyncOperation(quint64 operationId) {
    if (!m_activeSyncOperations.remove(operationId)) {
      return;
    }
    setSyncInFlight(!m_activeSyncOperations.isEmpty());
  }

quint64 ChaftController::beginDeviceProfileUpdate() {
    return startTrackedOperation(m_deviceProfileUpdateOperationGeneration,
                                 m_activeDeviceProfileUpdateOperations,
                                 m_deviceProfileUpdateInFlight, this, []() {});
  }

void ChaftController::finishDeviceProfileUpdate(quint64 operationId) {
    finishTrackedOperation(operationId, m_activeDeviceProfileUpdateOperations,
                           m_deviceProfileUpdateInFlight, this, []() {});
  }

quint64 ChaftController::beginTimelineLoad() {
    return startTrackedOperation(
        m_timelineLoadOperationGeneration, m_activeTimelineLoadOperations,
        m_timelineLoadInFlight, this,
        [this]() { emit timelineLoadInFlightChanged(); });
  }

void ChaftController::finishTimelineLoad(quint64 operationId) {
    finishTrackedOperation(
        operationId, m_activeTimelineLoadOperations, m_timelineLoadInFlight,
        this, [this]() { emit timelineLoadInFlightChanged(); });
  }

quint64 ChaftController::beginRuntimeSnapshotReconcile() {
    return startTrackedOperation(
        m_runtimeSnapshotReconcileOperationGeneration,
        m_activeRuntimeSnapshotReconcileOperations,
        m_runtimeSnapshotReconcileInFlight, this, []() {});
  }

void ChaftController::finishRuntimeSnapshotReconcile(quint64 operationId) {
    finishTrackedOperation(operationId,
                           m_activeRuntimeSnapshotReconcileOperations,
                           m_runtimeSnapshotReconcileInFlight, this, []() {});
  }

void ChaftController::setChannelPageInFlight(bool channelPageInFlight) {
    m_channelPageInFlight = channelPageInFlight;
  }

void ChaftController::setMemberPageInFlight(bool memberPageInFlight) {
    m_memberPageInFlight = memberPageInFlight;
  }

void ChaftController::setPeerHostingInFlight(bool peerHostingInFlight) {
    if (m_peerHostingInFlight == peerHostingInFlight) {
      return;
    }
    m_peerHostingInFlight = peerHostingInFlight;
    emit peerHostingInFlightChanged();
  }

void ChaftController::setKeyTransferInFlight(bool keyTransferInFlight) {
    if (m_keyTransferInFlight == keyTransferInFlight) {
      return;
    }
    const auto workspaceOperationWasInFlight = workspaceOperationInFlight();
    m_keyTransferInFlight = keyTransferInFlight;
    emit keyTransferInFlightChanged();
    if (workspaceOperationWasInFlight != workspaceOperationInFlight()) {
      emit workspaceOperationInFlightChanged();
    }
  }

void ChaftController::setSearchReindexInFlight(bool searchReindexInFlight) {
    if (m_searchReindexInFlight == searchReindexInFlight) {
      return;
    }
    m_searchReindexInFlight = searchReindexInFlight;
    emit searchReindexInFlightChanged();
  }

void ChaftController::setJoinRequestSubmitInFlight(bool joinRequestSubmitInFlight) {
    if (m_joinRequestSubmitInFlight == joinRequestSubmitInFlight) {
      return;
    }
    m_joinRequestSubmitInFlight = joinRequestSubmitInFlight;
    emit joinRequestSubmitInFlightChanged();
  }

void ChaftController::setJoinRequestOutboxInFlight(bool joinRequestOutboxInFlight) {
    m_joinRequestOutboxInFlight = joinRequestOutboxInFlight;
  }

void ChaftController::setJoinRequestInboxInFlight(bool joinRequestInboxInFlight) {
    if (m_joinRequestInboxInFlight == joinRequestInboxInFlight) {
      return;
    }
    m_joinRequestInboxInFlight = joinRequestInboxInFlight;
    emit joinRequestInboxInFlightChanged();
  }

void ChaftController::setJoinResponseOutboxInFlight(bool joinResponseOutboxInFlight) {
    m_joinResponseOutboxInFlight = joinResponseOutboxInFlight;
  }

void ChaftController::setJoinResponseInboxInFlight(bool joinResponseInboxInFlight) {
    m_joinResponseInboxInFlight = joinResponseInboxInFlight;
  }

void ChaftController::setAccessEnvelopePullInFlight(bool accessEnvelopePullInFlight) {
    if (m_accessEnvelopePullInFlight == accessEnvelopePullInFlight) {
      return;
    }
    m_accessEnvelopePullInFlight = accessEnvelopePullInFlight;
    emit accessEnvelopePullInFlightChanged();
  }

bool ChaftController::acknowledgeJoinResponseInboxEntry(const QString &entryId,
                                         bool clearCurrentHandoffSource) {
    const auto normalizedEntryId = entryId.trimmed();
    if (normalizedEntryId.isEmpty() || !m_ffiReady ||
        m_ackJoinResponseInboxEntryJson == nullptr || m_freeString == nullptr ||
        m_runtimeDir.trimmed().isEmpty()) {
      return false;
    }

    const QPointer<ChaftController> guard(this);
    const auto ackFn = m_ackJoinResponseInboxEntryJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    m_executor.submit(
        [guard, ackFn, freeString, runtimeDir, normalizedEntryId,
         clearCurrentHandoffSource]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto entryIdBytes = normalizedEntryId.toUtf8();
          QString error;
          const auto ackJson = takeWorkerFfiString(
              ackFn(runtimeDirBytes.constData(), entryIdBytes.constData()),
              freeString, &error);
          const auto ackValue =
              error.isEmpty() ? resultValueFromWorkerJson(ackJson, &error)
                              : QJsonObject();
          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, normalizedEntryId, clearCurrentHandoffSource, ackValue,
               error]() {
                if (guard.isNull()) {
                  return;
                }
                if (ackValue.isEmpty()) {
                  const auto message =
                      error.trimmed().isEmpty()
                          ? QStringLiteral(
                                "could not acknowledge the access response")
                          : error;
                  guard->setSyncStatus(message);
                  if (clearCurrentHandoffSource) {
                    emit guard->joinResponseInboxEntryAcknowledged(false,
                                                                    message);
                  }
                  return;
                }
                if (clearCurrentHandoffSource &&
                    guard->m_keyTransferJoinResponseInboxEntryId ==
                        normalizedEntryId) {
                  guard->m_keyTransferJoinResponseInboxEntryId.clear();
                  guard->m_keyTransferJson.clear();
                  emit guard->keyTransferJsonChanged();
                }
                if (clearCurrentHandoffSource) {
                  emit guard->joinResponseInboxEntryAcknowledged(true,
                                                                  QString());
                }
              },
              Qt::QueuedConnection);
        });
    return true;
  }

void ChaftController::setKeyTransferJsonFromJoinResponseInbox(const QString &keyTransferJson,
                                               const QString &entryId) {
    const auto normalizedEntryId = entryId.trimmed();
    const auto jsonChanged = m_keyTransferJson != keyTransferJson;
    const auto sourceChanged =
        m_keyTransferJoinResponseInboxEntryId != normalizedEntryId;
    m_keyTransferJson = keyTransferJson;
    m_keyTransferJoinResponseInboxEntryId = normalizedEntryId;
    if (jsonChanged || sourceChanged) {
      emit keyTransferJsonChanged();
    }
  }

void ChaftController::setKeyTransferJson(const QString &keyTransferJson) {
    const auto sourceChanged = !m_keyTransferJoinResponseInboxEntryId.isEmpty();
    m_keyTransferJoinResponseInboxEntryId.clear();
    if (m_keyTransferJson == keyTransferJson && !sourceChanged) {
      return;
    }
    m_keyTransferJson = keyTransferJson;
    emit keyTransferJsonChanged();
  }

void ChaftController::setRuntimeUnlockRequired(bool runtimeUnlockRequired) {
    if (m_runtimeUnlockRequired == runtimeUnlockRequired) {
      return;
    }
    m_runtimeUnlockRequired = runtimeUnlockRequired;
    emit runtimeUnlockChanged();
  }

void ChaftController::setSyncStatus(const QString &syncStatus) {
    handleRuntimeUnlockFailure(syncStatus);
    const auto userFacingStatus = friendlyRuntimeStatusText(syncStatus);
    if (m_syncStatus == userFacingStatus) {
      return;
    }
    m_syncStatus = userFacingStatus;
    emit syncStatusChanged();
  }

void ChaftController::setLastRecoveryImportedChannelCount(int count) {
    const auto boundedCount = count < 0 ? 0 : count;
    if (m_lastRecoveryImportedChannelCount == boundedCount) {
      return;
    }
    m_lastRecoveryImportedChannelCount = boundedCount;
    emit lastRecoveryImportedChannelCountChanged();
  }

void ChaftController::setPublishQueue(const QVariantMap &publishQueue) {
    if (m_publishQueue == publishQueue) {
      return;
    }
    m_publishQueue = publishQueue;
    emit publishQueueChanged();
  }

void ChaftController::setWorkspaceStorageHealth(const QVariantMap &workspaceStorageHealth) {
    if (m_workspaceStorageHealth == workspaceStorageHealth) {
      return;
    }
    m_workspaceStorageHealth = workspaceStorageHealth;
    emit workspaceStorageHealthChanged();
  }

void ChaftController::setLastCreatedChannelId(const QString &channelId) {
    if (m_lastCreatedChannelId == channelId) {
      return;
    }
    m_lastCreatedChannelId = channelId;
    emit lastCreatedChannelChanged();
  }

void ChaftController::clearPublishQueue() {
    ++m_publishQueueGeneration;
    setPublishQueue(QVariantMap{});
  }

void ChaftController::clearWorkspaceStorageHealth() {
    ++m_workspaceStorageHealthGeneration;
    setWorkspaceStorageHealth(QVariantMap{});
  }

} // namespace chaft::desktop
