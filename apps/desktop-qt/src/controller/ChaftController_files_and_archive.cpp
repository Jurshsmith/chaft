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

} // namespace chaft::desktop
