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
    const auto timelineLimit = configuredTimelineLimit();
    return m_executor.submit([guard, editFn, snapshotFn, snapshotLatestFn,
                                    freeString, runtimeDir, identityFile,
                                    workspaceId, messageId, text, generation,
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
           messageId, generation]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard]() {
                  if (!guard.isNull()) {
                    guard->finishLocalMutation();
                  }
                });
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

void ChaftController::runReactionAdd(const QString &messageId, const QString &reaction,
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
    m_executor.submit([guard, reactionFn, snapshotFn,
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
           generation]() {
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

void ChaftController::runReactionRemove(const QString &messageId, const QString &reaction,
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
    m_executor.submit([guard, reactionFn, snapshotFn,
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
           generation]() {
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

void ChaftController::runAttachmentSend(const QString &channelId,
                         const QString &replyToMessageId, const QString &text,
                         const QStringList &filePaths, quint64 generation) {
    const auto operationId = beginSyncOperation();
    const QPointer<ChaftController> guard(this);
    const auto sendFn = m_sendAttachmentJson;
    const auto sendReplyFn = m_sendAttachmentReplyJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, sendFn, sendReplyFn, snapshotFn, snapshotLatestFn, freeString,
         runtimeDir, identityFile, workspaceId, channelId, replyToMessageId,
         authorDeviceId = m_deviceId, text, filePaths, generation, timelineLimit, operationId]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto channelIdBytes = channelId.toUtf8();
          const auto replyToMessageIdBytes = replyToMessageId.toUtf8();
          const auto textBytes = text.toUtf8();
          const auto *identityPath =
              identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData();

          QStringList sentPaths;
          QList<QJsonObject> savedMessages;
          QString failure;
          // Each file is its own message under the existing file-send API.
          // The caption is committed with the first file, and the reply
          // target stays the same for the entire batch.
          for (const auto &filePath : filePaths) {
            const auto filePathBytes = filePath.toUtf8();
            const auto *caption = sentPaths.isEmpty() ? textBytes.constData() : "";
            char *raw = replyToMessageIdBytes.isEmpty()
                ? sendFn(runtimeDirBytes.constData(), identityPath,
                         workspaceIdBytes.constData(), channelIdBytes.constData(),
                         caption, filePathBytes.constData(), "")
                : sendReplyFn(runtimeDirBytes.constData(), identityPath,
                              workspaceIdBytes.constData(), channelIdBytes.constData(),
                              replyToMessageIdBytes.constData(), caption,
                              filePathBytes.constData(), "");

            QString error;
            const auto json = takeFfiString(raw, freeString, &error);
            const auto value = error.isEmpty() ? resultValueFromJson(json, &error)
                                               : QJsonObject();
            if (value.isEmpty()) {
              failure = error.trimmed().isEmpty()
                  ? QStringLiteral("File was not sent.")
                  : friendlyRuntimeStatusText(error);
              break;
            }
            sentPaths.append(filePath);
            savedMessages.append(value);
          }

          QJsonObject snapshotValue;
          QString snapshotError;
          if (!sentPaths.isEmpty()) {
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
              [guard, snapshotValue, snapshotError, workspaceId, channelId,
               replyToMessageId, authorDeviceId, sentPaths, savedMessages, failure, generation, operationId]() {
                if (guard.isNull()) {
                  return;
                }
                [[maybe_unused]] const auto operationCompletion =
                    qScopeGuard([guard, operationId]() {
                      if (!guard.isNull()) {
                        guard->finishSyncOperation(operationId);
                      }
                    });
                if (!sentPaths.isEmpty()) {
                  guard->rememberSavedMessageEvents(workspaceId, channelId, authorDeviceId, savedMessages);
                  if (guard->m_workspaceId == workspaceId) {
                    guard->noteLocalWorkspaceMutationCommitted();
                  }
                }
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(!sentPaths.isEmpty(),
                                                              workspaceId);
                } else if (guard->m_workspaceId == workspaceId) {
                  if (!snapshotValue.isEmpty()) {
                    guard->applyRuntimeSnapshot(snapshotValue, false);
                    guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  } else if (!sentPaths.isEmpty()) {
                    guard->queueRuntimeSnapshotRefreshIfCurrent(true, workspaceId);
                  }
                  if (!failure.isEmpty()) {
                    guard->setSyncStatus(failure);
                  } else if (snapshotValue.isEmpty() && !snapshotError.isEmpty()) {
                    guard->setSyncStatus(friendlyRuntimeStatusText(snapshotError));
                  } else {
                    guard->setSyncStatus(QStringLiteral("files saved on this device"));
                  }
                }
                emit guard->attachmentSendFinished(
                    workspaceId, channelId, replyToMessageId, sentPaths, failure);
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runAttachmentSave(const QString &messageId,
                         const QString &attachmentSelector,
                         const QString &outputPath) {
    ++m_attachmentSaveInFlightCount;
    const QPointer<ChaftController> guard(this);
    const auto saveFn = m_saveAttachmentJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const bool submitted = m_executor.submit([guard, saveFn, freeString, runtimeDir,
                                    identityFile, workspaceId, messageId,
                                    attachmentSelector, outputPath]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto messageIdBytes = messageId.toUtf8();
      const auto attachmentSelectorBytes = attachmentSelector.toUtf8();
      const auto outputPathBytes = outputPath.toUtf8();
      char *raw = saveFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), messageIdBytes.constData(),
          attachmentSelectorBytes.constData(), outputPathBytes.constData());

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, value, error, outputPath]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard]() {
                  if (!guard.isNull() &&
                      guard->m_attachmentSaveInFlightCount > 0) {
                    --guard->m_attachmentSaveInFlightCount;
                  }
                });
            if (value.isEmpty()) {
              const auto message = error.isEmpty()
                  ? QStringLiteral("Could not save the file. Try again.")
                  : friendlyRuntimeStatusText(error);
              guard->setSyncStatus(message);
              emit guard->attachmentSaveFinished(outputPath, false, message);
              return;
            }

            guard->setSyncStatus(QStringLiteral("attachment saved"));
            emit guard->attachmentSaveFinished(
                value.value(QStringLiteral("outputPath")).toString(outputPath),
                true, QString());
          },
          Qt::QueuedConnection);
    });
    if (!submitted) {
      --m_attachmentSaveInFlightCount;
      const auto message = QStringLiteral("Could not start saving the file.");
      setSyncStatus(message);
      emit attachmentSaveFinished(outputPath, false, message);
    }
  }

static QVariantMap renderLocalAttachmentPreview(const QJsonObject &value,
                                                QString *error) {
    const auto mime = value.value(QStringLiteral("mediaType")).toString();
    const auto content = value.value(QStringLiteral("content")).toString();
    QVariantMap preview{
        {QStringLiteral("displayName"), value.value(QStringLiteral("displayName")).toString()}};
    if (mime == QStringLiteral("text/plain") || mime == QStringLiteral("text/markdown") ||
        mime == QStringLiteral("text/csv") || mime == QStringLiteral("application/json")) {
      preview.insert(QStringLiteral("text"), content);
      return preview;
    }

    const auto invalid =
        QStringLiteral("Could not preview this image. Save a copy to open it.");
    if (mime != QStringLiteral("image/png") && mime != QStringLiteral("image/jpeg")) {
      *error = invalid;
      return {};
    }
    auto compressed = QByteArray::fromBase64(content.toLatin1(),
                                            QByteArray::AbortOnBase64DecodingErrors);
    const bool png = mime == QStringLiteral("image/png");
    if (!compressed.startsWith(QByteArray::fromHex(png ? "89504e470d0a1a0a" : "ffd8ff"))) {
      *error = invalid;
      return {};
    }
    QBuffer input(&compressed);
    if (!input.open(QIODevice::ReadOnly)) {
      *error = invalid;
      return {};
    }
    QImageReader reader(&input, png ? QByteArrayLiteral("png") : QByteArrayLiteral("jpeg"));
    reader.setAutoTransform(true);
    const auto size = reader.size();
    constexpr qint64 pixelLimit = 16 * 1024 * 1024;
    if (!size.isValid() || size.isEmpty() || qint64(size.width()) * size.height() > pixelLimit) {
      *error = invalid;
      return {};
    }
    auto image = reader.read();
    if (image.width() > 1200 || image.height() > 1200) {
      image = image.scaled(1200, 1200, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    QByteArray thumbnail;
    QBuffer output(&thumbnail);
    if (image.isNull() || !output.open(QIODevice::WriteOnly) || !image.save(&output, "PNG")) {
      *error = invalid;
      return {};
    }
    preview.insert(QStringLiteral("image"),
                   QStringLiteral("data:image/png;base64,") + QString::fromLatin1(thumbnail.toBase64()));
    return preview;
  }

bool ChaftController::previewAttachment(const QString &messageId,
                                       const QString &attachmentSelector,
                                       int requestId) {
    QString error;
    if (!ensureRuntimeWorkspace() || runtimeLocked() ||
        m_attachmentPreviewJson == nullptr || m_freeString == nullptr ||
        !validateMetadataTextForWrite(messageId, kMaxMessageIdBytes,
                                      QStringLiteral("message"), QStringLiteral("128 bytes"),
                                      &error) ||
        !validateMetadataTextForWrite(attachmentSelector, kMaxAttachmentSelectorBytes,
                                      QStringLiteral("attachment"), QStringLiteral("256 bytes"),
                                      &error)) {
      return false;
    }
    const auto openPreview = m_attachmentPreviewJson;
    const auto freeString = m_freeString;
    const auto runtime = m_runtimeDir;
    const auto identity = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const QPointer<ChaftController> guard(this);
    return m_executor.submit([guard, openPreview, freeString, runtime, identity,
                              workspaceId, messageId, attachmentSelector, requestId]() {
      const auto identityBytes = identity.toUtf8();
      QString error;
      const auto json = takeFfiString(
          openPreview(runtime.toUtf8().constData(), nullableUtf8(identityBytes),
                      workspaceId.toUtf8().constData(), messageId.toUtf8().constData(),
                      attachmentSelector.toUtf8().constData()),
          freeString, &error);
      const auto value = error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto preview = value.isEmpty() ? QVariantMap() : renderLocalAttachmentPreview(value, &error);
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(guard.data(), [guard, workspaceId, requestId, preview, error]() {
        if (!guard.isNull() && !guard->runtimeLocked() && guard->m_workspaceId == workspaceId) {
          emit guard->attachmentPreviewFinished(workspaceId, requestId, preview, error);
        }
      }, Qt::QueuedConnection);
    });
  }

bool ChaftController::loadRoomFiles(const QString &channelId, const QString &query,
                                   const QVariantMap &cursor, int requestId) {
    if (!ensureRuntimeWorkspace() || runtimeLocked() || channelId.isEmpty() ||
        m_roomFilesJson == nullptr || m_freeString == nullptr) {
      return false;
    }
    const auto listFiles = m_roomFilesJson;
    const auto freeString = m_freeString;
    const auto runtime = m_runtimeDir;
    const auto identity = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto cursorBytes = cursor.isEmpty()
        ? QByteArray()
        : QJsonDocument(QJsonObject::fromVariantMap(cursor)).toJson(QJsonDocument::Compact);
    const QPointer<ChaftController> guard(this);
    return m_executor.submit([guard, listFiles, freeString, runtime, identity,
                              workspaceId, channelId, query, cursorBytes, requestId]() {
      const auto identityBytes = identity.toUtf8();
      QString error;
      const auto json = takeFfiString(
          listFiles(runtime.toUtf8().constData(), nullableUtf8(identityBytes),
                    workspaceId.toUtf8().constData(), channelId.toUtf8().constData(),
                    query.toUtf8().constData(), nullableUtf8(cursorBytes)),
          freeString, &error);
      const auto page = error.isEmpty() ? resultValueFromJson(json, &error).toVariantMap()
                                        : QVariantMap();
      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(guard.data(), [guard, workspaceId, requestId, page, error]() {
        if (!guard.isNull() && !guard->runtimeLocked() && guard->m_workspaceId == workspaceId) {
          emit guard->roomFilesFinished(requestId, page, error);
        }
      }, Qt::QueuedConnection);
    });
  }

bool ChaftController::revealSavedAttachment(const QString &filePath) {
    const QFileInfo item(filePath);
    if (!desktopPathWithinLimit(filePath) || !item.isAbsolute() || !item.isFile()) {
      setSyncStatus(QStringLiteral("The saved file is no longer at that location."));
      return false;
    }
#if defined(Q_OS_MACOS)
    if (!QProcess::startDetached(QStringLiteral("/usr/bin/open"),
                                 {QStringLiteral("-R"), item.absoluteFilePath()})) {
      setSyncStatus(QStringLiteral("Could not show the saved file in Finder."));
      return false;
    }
    return true;
#else
    return openContainingFolder(item.absoluteFilePath());
#endif
  }

bool ChaftController::runWorkspaceArchiveExport(const QString &outputPath,
                                                const QString &workspaceName,
                                                bool includeDirectMessages,
                                                bool includeAttachments) {
    const QPointer<ChaftController> guard(this);
    const auto exportFn = m_exportScopedWorkspaceArchiveJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    return m_executor.submit(
        [guard, exportFn, freeString, runtimeDir, identityFile, workspaceId,
         workspaceName, outputPath, includeDirectMessages,
         includeAttachments]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const QFileInfo targetInfo(outputPath);
          const bool existingTarget =
              targetInfo.exists() || targetInfo.isSymLink();
          const auto shortSuffix =
              QUuid::createUuid().toString(QUuid::Id128).left(8);
          const auto stagedPath =
              existingTarget
                  ? targetInfo.dir().filePath(
                        QStringLiteral(".chaft-export-%1.tmp")
                            .arg(shortSuffix))
                  : QString();
          const auto exportPath = stagedPath.isEmpty() ? outputPath : stagedPath;
          const auto exportPathBytes = exportPath.toUtf8();

          QString error;
          const auto json = takeWorkerFfiString(
              exportFn(runtimeDirBytes.constData(),
                       identityFileBytes.isEmpty()
                           ? nullptr
                           : identityFileBytes.constData(),
                       workspaceIdBytes.constData(),
                       exportPathBytes.constData(), includeDirectMessages,
                       includeAttachments),
              freeString, &error);
          auto value =
              error.isEmpty() ? resultValueFromJson(json, &error)
                              : QJsonObject();
          if (value.isEmpty() && !stagedPath.isEmpty()) {
            QFile::remove(stagedPath);
          } else if (!value.isEmpty() && !stagedPath.isEmpty() &&
                     !replaceTargetWithStagedFile(stagedPath, outputPath,
                                                  shortSuffix, &error)) {
            value = QJsonObject();
          }
          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, value, error, workspaceId, workspaceName, outputPath,
               includeDirectMessages, includeAttachments]() {
                if (guard.isNull()) {
                  return;
                }

                const auto finishedAtMs = QDateTime::currentMSecsSinceEpoch();
                if (value.isEmpty()) {
                  const auto message = friendlyRuntimeStatusText(
                      error.isEmpty()
                          ? QStringLiteral("workspace export failed")
                          : error);
                  guard->setWorkspaceExportJob(QVariantMap{
                      {QStringLiteral("state"), QStringLiteral("failed")},
                      {QStringLiteral("workspaceId"), workspaceId},
                      {QStringLiteral("workspaceName"), workspaceName},
                      {QStringLiteral("outputPath"), outputPath},
                      {QStringLiteral("includesDirectMessages"),
                       includeDirectMessages},
                      {QStringLiteral("includesAttachments"),
                       includeAttachments},
                      {QStringLiteral("error"), message},
                      {QStringLiteral("finishedAtMs"), finishedAtMs}});
                  guard->setSyncStatus(message);
                  emit guard->workspaceExportFinished(false, outputPath,
                                                       message);
                  return;
                }

                auto job = value.toVariantMap();
                job.insert(QStringLiteral("state"),
                           QStringLiteral("succeeded"));
                job.insert(QStringLiteral("workspaceId"), workspaceId);
                job.insert(QStringLiteral("workspaceName"), workspaceName);
                job.insert(QStringLiteral("outputPath"), outputPath);
                job.insert(QStringLiteral("includesDirectMessages"),
                           includeDirectMessages);
                job.insert(QStringLiteral("includesAttachments"),
                           includeAttachments);
                job.insert(QStringLiteral("finishedAtMs"), finishedAtMs);
                guard->setWorkspaceExportJob(std::move(job));

                const auto warningCount =
                    std::max(0, value.value(QStringLiteral("warningCount"))
                                    .toInt(0));
                const auto status = warningCount > 0
                                        ? QStringLiteral(
                                              "workspace export saved; %1 "
                                              "item%2 may be missing")
                                              .arg(warningCount)
                                              .arg(warningCount == 1
                                                       ? QString()
                                                       : QStringLiteral("s"))
                                        : QStringLiteral(
                                              "workspace export saved");
                const auto notification = warningCount > 0
                                              ? QStringLiteral(
                                                    "Workspace export saved; "
                                                    "%1 item%2 may be missing")
                                                    .arg(warningCount)
                                                    .arg(warningCount == 1
                                                             ? QString()
                                                             : QStringLiteral(
                                                                   "s"))
                                              : QStringLiteral(
                                                    "Workspace export saved");
                guard->setSyncStatus(status);
                emit guard->workspaceExportFinished(true, outputPath,
                                                     notification);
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
            guard->prependTimelineWindow(value.toVariantMap());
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
    m_executor.submit([guard, snapshotFn, freeString, runtimeDir,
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
              return;
            }
            if (value.value(QStringLiteral("timelineChannelId")).toString() !=
                channelId) {
              guard->setSyncStatus(
                  QStringLiteral("room history page was stale"));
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
    });
  }

void ChaftController::runChannelTimelinePageLoad(const QString &channelId,
                                  qulonglong timelineStart,
                                  qulonglong timelineCount,
                                  quint64 generation) {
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
                                    runtimeWriteGeneration, operationId]() {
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
                  "older room history loaded after switching workspaces"));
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

            const auto timelineCount =
                value.value(QStringLiteral("timeline")).toArray().size();
            guard->prependTimelineWindow(value.toVariantMap());
            guard->setSyncStatus(
                QStringLiteral("loaded %1 older %2")
                    .arg(timelineCount)
                    .arg(timelineCount == 1 ? QStringLiteral("message")
                                            : QStringLiteral("messages")));
          },
          Qt::QueuedConnection);
    });
  }

bool ChaftController::loadOlderThreadReplies(const QString &channelId,
                                             const QString &parentMessageId,
                                             const QString &beforeMessageId,
                                             int requestId) {
    if (!ensureRuntimeWorkspace() || m_runtimeWorkspaceThreadPageJson == nullptr
        || channelId.isEmpty() || parentMessageId.isEmpty()
        || beforeMessageId.isEmpty()) {
      return false;
    }
    const QPointer<ChaftController> guard(this);
    const auto readPage = m_runtimeWorkspaceThreadPageJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir.toUtf8();
    const auto identityFile = m_identityFile.toUtf8();
    const auto workspaceId = m_workspaceId;
    m_executor.submit([guard, readPage, freeString, runtimeDir, identityFile,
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
    return true;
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
    m_executor.submit([guard, searchFn, freeString, runtimeDir,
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
              return;
            }

            guard->applyWorkspaceSearchResults(query, value);
          },
          Qt::QueuedConnection);
    });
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
    m_executor.submit([guard, searchFn, freeString, runtimeDir,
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
              return;
            }

            guard->applyWorkspaceChannelSearchResults(query, value);
          },
          Qt::QueuedConnection);
    });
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
