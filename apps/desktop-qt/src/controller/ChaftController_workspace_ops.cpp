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

bool ChaftController::runChannelCreate(const QString &channelName, bool isPrivate,
                                      const QStringList &initialMembers,
                                      quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto createFn = m_createChannelJson;
    const auto addMemberFn = m_addChannelMemberJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    return m_executor.submit([guard, createFn, addMemberFn, snapshotFn,
                              snapshotLatestFn, freeString, runtimeDir,
                              identityFile, workspaceId, channelName, isPrivate,
                              initialMembers, generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto channelNameBytes = channelName.toUtf8();
      char *raw = createFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
          workspaceIdBytes.constData(), channelNameBytes.constData(),
          isPrivate);

      QString error;
      const auto json = takeFfiString(raw, freeString, &error);
      const auto value =
          error.isEmpty() ? resultValueFromJson(json, &error) : QJsonObject();
      const auto provisioningState =
          value.value(QStringLiteral("provisioningState")).toString().trimmed();
      const auto provisioningError =
          value.value(QStringLiteral("provisioningError")).toString().trimmed();
      const auto createdChannelId = value.value(QStringLiteral("channelId")).toString();
      QString accessNotice;
      if (!createdChannelId.isEmpty() && !initialMembers.isEmpty()) {
        const auto channelIdBytes = createdChannelId.toUtf8();
        int membershipFailed = 0;
        int keysPending = 0;
        int keysFailed = 0;
        for (const auto &deviceId : initialMembers) {
          const auto deviceIdBytes = deviceId.toUtf8();
          QString memberError;
          const auto memberJson = takeFfiString(
              addMemberFn(runtimeDirBytes.constData(),
                          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
                          workspaceIdBytes.constData(), channelIdBytes.constData(),
                          deviceIdBytes.constData()),
              freeString, &memberError);
          const auto member = memberError.isEmpty()
                                  ? resultValueFromJson(memberJson, &memberError)
                                  : QJsonObject();
          if (member.isEmpty()) {
            ++membershipFailed;
            continue;
          }
          const auto keyState = member.value(QStringLiteral("provisioningState")).toString();
          if (keyState == QStringLiteral("failed")) {
            ++keysFailed;
          } else if (!keyState.isEmpty() && keyState != QStringLiteral("ready") &&
                     keyState != QStringLiteral("mls_welcome_published")) {
            ++keysPending;
          }
        }
        if (membershipFailed > 0) {
          accessNotice = QStringLiteral(
              "Room created. Some selected devices could not be added. Review room access to try again.");
        } else if (keysFailed > 0) {
          accessNotice = QStringLiteral(
              "Room created and devices added. Some message keys could not be prepared. Review room access.");
        } else if (keysPending > 0) {
          accessNotice = QStringLiteral(
              "Room created and devices added. Some devices still need to sync their message keys.");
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
           createdChannelId, accessNotice, provisioningState, provisioningError,
           isPrivate, generation]() {
            if (guard.isNull()) {
              return;
            }
            const bool saved = !createdChannelId.isEmpty();
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, saved, workspaceId, createdChannelId, accessNotice,
                             error]() {
                  if (!guard.isNull()) {
                    guard->finishLocalMutation();
                    emit guard->channelWriteFinished(
                        QStringLiteral("create"), workspaceId, createdChannelId, saved,
                        saved ? accessNotice : friendlyRuntimeStatusText(error));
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
                  QStringLiteral("room created after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setLastCreatedChannelId(createdChannelId);
            if (!accessNotice.isEmpty()) {
              guard->setSyncStatus(accessNotice);
            } else if (!isPrivate || provisioningState.isEmpty() ||
                provisioningState == QStringLiteral("ready") ||
                provisioningState == QStringLiteral("mls_welcome_published")) {
              guard->setSyncStatus(isPrivate
                                       ? QStringLiteral("private room ready")
                                       : QStringLiteral("room created"));
            } else if (provisioningState == QStringLiteral("failed")) {
              if (!provisioningError.isEmpty()) {
                qWarning("Chaft private-room provisioning failed: %s",
                         qPrintable(provisioningError));
              }
              guard->setSyncStatus(QStringLiteral(
                  "Private room created, but secure message access could not "
                  "be prepared. Keep Chaft open, check for updates, and try "
                  "again."));
            } else {
              guard->setSyncStatus(QStringLiteral(
                  "Private room created; waiting for its message key. Keep "
                  "Chaft open while access finishes."));
            }
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runChannelDetailsUpdate(const QString &channelId,
                               const QString &channelName,
                               const QString &channelTopic,
                               quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto updateFn = m_updateChannelDetailsJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, updateFn, snapshotFn, snapshotLatestFn, freeString, runtimeDir,
         identityFile, workspaceId, channelId, channelName, channelTopic,
         generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto channelIdBytes = channelId.toUtf8();
          const auto channelNameBytes = channelName.toUtf8();
          const auto channelTopicBytes = channelTopic.toUtf8();

          QString error;
          const auto json = takeFfiString(
              updateFn(runtimeDirBytes.constData(),
                       identityFileBytes.isEmpty()
                           ? nullptr
                           : identityFileBytes.constData(),
                       workspaceIdBytes.constData(), channelIdBytes.constData(),
                       channelNameBytes.constData(),
                       channelTopicBytes.constData()),
              freeString, &error);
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
              [guard, value, snapshotValue, error, snapshotError, workspaceId, channelId,
               generation]() {
                if (guard.isNull()) {
                  return;
                }

                const bool saved = !value.isEmpty();
                [[maybe_unused]] const auto operationCompletion =
                    qScopeGuard([guard, saved, workspaceId, channelId, error]() {
                      if (!guard.isNull()) {
                        guard->finishLocalMutation();
                        emit guard->channelWriteFinished(
                            QStringLiteral("details"), workspaceId, channelId, saved,
                            saved ? QString() : friendlyRuntimeStatusText(error));
                      }
                    });
                if (saved) {
                  guard->noteLocalWorkspaceMutationCommitted();
                }
                if (workspaceId != guard->m_workspaceId ||
                    generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(saved, workspaceId);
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

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setSyncStatus(QStringLiteral("room details saved"));
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runChannelArchiveUpdate(const QString &channelId, bool archived,
                               quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto updateFn = m_updateChannelArchiveJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, updateFn, snapshotFn, snapshotLatestFn, freeString, runtimeDir,
         identityFile, workspaceId, channelId, archived, generation,
         timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto channelIdBytes = channelId.toUtf8();

          QString error;
          const auto json = takeFfiString(
              updateFn(runtimeDirBytes.constData(),
                       identityFileBytes.isEmpty()
                           ? nullptr
                           : identityFileBytes.constData(),
                       workspaceIdBytes.constData(), channelIdBytes.constData(),
                       archived),
              freeString, &error);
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
               channelId, archived, generation]() {
                if (guard.isNull()) {
                  return;
                }

                const bool saved = !value.isEmpty();
                [[maybe_unused]] const auto operationCompletion = qScopeGuard(
                    [guard, workspaceId, channelId, archived, saved, error]() {
                      if (!guard.isNull()) {
                        guard->finishLocalMutation();
                        emit guard->channelWriteFinished(
                            archived ? QStringLiteral("archive") : QStringLiteral("restore"),
                            workspaceId, channelId, saved,
                            saved ? QString() : friendlyRuntimeStatusText(error));
                      }
                    });
                if (saved) {
                  guard->noteLocalWorkspaceMutationCommitted();
                }
                if (workspaceId != guard->m_workspaceId ||
                    generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(saved, workspaceId);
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

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setSyncStatus(archived
                                         ? QStringLiteral("room archived")
                                         : QStringLiteral("room restored"));
              },
              Qt::QueuedConnection);
        });
  }

void ChaftController::runDirectMessageCreate(const QString &channelName,
                              const QString &memberDeviceId,
                              quint64 generation) {
    const auto operationId = beginSyncOperation();
    const QPointer<ChaftController> guard(this);
    const auto createFn = m_createDirectMessageChannelJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    const bool submitted = m_executor.submit(
        [guard, createFn, snapshotFn, snapshotLatestFn, freeString,
         runtimeDir, identityFile, workspaceId, channelName, memberDeviceId,
         generation, timelineLimit, operationId]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto channelNameBytes = channelName.toUtf8();
          const auto memberDeviceIdBytes = memberDeviceId.toUtf8();

          QString error;
          const auto createJson = takeFfiString(
              createFn(runtimeDirBytes.constData(),
                       identityFileBytes.isEmpty()
                           ? nullptr
                           : identityFileBytes.constData(),
                       workspaceIdBytes.constData(),
                       channelNameBytes.constData(),
                       memberDeviceIdBytes.constData()),
              freeString, &error);
          const auto createdValue = error.isEmpty()
                                        ? resultValueFromJson(createJson, &error)
                                        : QJsonObject();
          const auto channelId =
              createdValue.value(QStringLiteral("channelId")).toString();
          const auto provisioningState =
              createdValue.value(QStringLiteral("provisioningState"))
                  .toString()
                  .trimmed();
          const auto provisioningError =
              createdValue.value(QStringLiteral("provisioningError"))
                  .toString()
                  .trimmed();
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
              [guard, error, snapshotValue, snapshotError, workspaceId, memberDeviceId,
               channelId, provisioningState, provisioningError, generation,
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
                const bool created = error.isEmpty() && !channelId.isEmpty();
                [[maybe_unused]] const auto openCompletion =
                    qScopeGuard([guard, workspaceId, memberDeviceId, channelId, created]() {
                      if (!guard.isNull()) {
                        emit guard->directMessageOpenFinished(
                            workspaceId, memberDeviceId, created ? channelId : QString(),
                            created ? QStringLiteral("saved") : QStringLiteral("failed"));
                      }
                    });
                if (created) {
                  guard->noteLocalWorkspaceMutationCommitted();
                }
                if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(
                      error.isEmpty(), workspaceId);
                  return;
                }
                if (!error.isEmpty()) {
                  guard->setSyncStatus(error);
                  return;
                }
                if (snapshotValue.isEmpty()) {
                  guard->queueRuntimeSnapshotRefreshIfCurrent(created, workspaceId);
                  guard->setSyncStatus(snapshotError);
                  return;
                }
                if (guard->m_workspaceId != workspaceId) {
                  guard->setSyncStatus(QStringLiteral(
                      "direct message created after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                if (provisioningState.isEmpty() ||
                    provisioningState == QStringLiteral("ready")) {
                  guard->setSyncStatus(
                      QStringLiteral("direct message ready"));
                } else if (provisioningState ==
                           QStringLiteral("mls_welcome_published")) {
                  guard->setSyncStatus(QStringLiteral(
                      "Direct message created; secure access is prepared for "
                      "your teammate."));
                } else if (provisioningState == QStringLiteral("failed")) {
                  if (!provisioningError.isEmpty()) {
                    qWarning("Chaft direct-message provisioning failed: %s",
                             qPrintable(provisioningError));
                  }
                  guard->setSyncStatus(QStringLiteral(
                      "Direct message created, but secure message access "
                      "could not be prepared. Keep Chaft open, check for "
                      "updates, and try again."));
                } else {
                  guard->setSyncStatus(QStringLiteral(
                      "Direct message created; secure access is still "
                      "preparing. Keep Chaft open while it finishes."));
                }
              },
              Qt::QueuedConnection);
        });
    if (!submitted) {
      finishSyncOperation(operationId);
      setSyncStatus(QStringLiteral("could not start direct message"));
      emit directMessageOpenFinished(workspaceId, memberDeviceId, QString(), QStringLiteral("failed"));
    }
  }

void ChaftController::runDeviceProfileUpdate(const QString &displayName,
                              const QString &avatarId, quint64 generation,
                              quint64 operationId) {
    const QPointer<ChaftController> guard(this);
    const auto updateFn = m_updateDeviceProfileJson;
    const auto personUpdateFn = m_updateLocalPersonProfileJson;
    const auto updateWithAvatarFn = m_updateDeviceProfileWithAvatarJson;
    const auto personUpdateWithAvatarFn =
        m_updateLocalPersonProfileWithAvatarJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto deviceId = m_deviceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, updateFn, personUpdateFn, updateWithAvatarFn,
         personUpdateWithAvatarFn, snapshotFn, snapshotLatestFn, freeString,
         runtimeDir, identityFile, workspaceId, displayName, avatarId, deviceId,
         generation, timelineLimit, operationId]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto displayNameBytes = displayName.toUtf8();
      const auto avatarIdBytes = avatarId.toUtf8();
      const auto writesAvatar = !avatarId.isEmpty();
      QString error;
      auto snapshotValue = latestRuntimeSnapshotValue(
          snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
          identityFileBytes, workspaceIdBytes, timelineLimit, &error);
      auto workspaceStateMayHaveChanged = false;
      if (!snapshotValue.isEmpty()) {
        const auto deviceProfileAlreadyCurrent =
            runtimeSnapshotDeviceDisplayName(snapshotValue, deviceId) ==
                displayName &&
            (!writesAvatar ||
             runtimeSnapshotDeviceAvatarId(snapshotValue, deviceId) ==
                 avatarId);
        const auto personProfileAlreadyCurrent =
            runtimeSnapshotLinkedPersonDisplayName(snapshotValue, deviceId) ==
                displayName &&
            (!writesAvatar ||
             runtimeSnapshotLinkedPersonAvatarId(snapshotValue, deviceId) ==
                 avatarId);

        if (!deviceProfileAlreadyCurrent) {
          workspaceStateMayHaveChanged = true;
          QString deviceError;
          char *rawDeviceJson = nullptr;
          if (writesAvatar) {
            rawDeviceJson = updateWithAvatarFn(
                runtimeDirBytes.constData(),
                identityFileBytes.isEmpty() ? nullptr
                                            : identityFileBytes.constData(),
                workspaceIdBytes.constData(), displayNameBytes.constData(),
                avatarIdBytes.constData());
          } else {
            rawDeviceJson = updateFn(
                runtimeDirBytes.constData(),
                identityFileBytes.isEmpty() ? nullptr
                                            : identityFileBytes.constData(),
                workspaceIdBytes.constData(), displayNameBytes.constData());
          }
          const auto deviceJson =
              takeFfiString(rawDeviceJson, freeString, &deviceError);
          const auto deviceValue =
              deviceError.isEmpty()
                  ? resultValueFromJson(deviceJson, &deviceError)
                  : QJsonObject();
          if (deviceValue.isEmpty() && error.isEmpty()) {
            error = deviceError.isEmpty()
                        ? QStringLiteral("device name could not be saved")
                        : deviceError;
          }
        }

        if (!personProfileAlreadyCurrent) {
          workspaceStateMayHaveChanged = true;
          QString personError;
          char *rawPersonJson = nullptr;
          if (writesAvatar) {
            rawPersonJson = personUpdateWithAvatarFn(
                runtimeDirBytes.constData(),
                identityFileBytes.isEmpty() ? nullptr
                                            : identityFileBytes.constData(),
                workspaceIdBytes.constData(), displayNameBytes.constData(),
                avatarIdBytes.constData());
          } else {
            rawPersonJson = personUpdateFn(
                runtimeDirBytes.constData(),
                identityFileBytes.isEmpty() ? nullptr
                                            : identityFileBytes.constData(),
                workspaceIdBytes.constData(), displayNameBytes.constData());
          }
          const auto personJson =
              takeFfiString(rawPersonJson, freeString, &personError);
          const auto personValue =
              personError.isEmpty()
                  ? resultValueFromJson(personJson, &personError)
                  : QJsonObject();
          if (personValue.isEmpty() && error.isEmpty()) {
            error = personError.isEmpty()
                        ? QStringLiteral("linked profile could not be saved")
                        : personError;
          }
        }

        if (workspaceStateMayHaveChanged) {
          QString finalSnapshotError;
          snapshotValue = latestRuntimeSnapshotValue(
              snapshotFn, snapshotLatestFn, freeString, runtimeDirBytes,
              identityFileBytes, workspaceIdBytes, timelineLimit,
              &finalSnapshotError);
          if (snapshotValue.isEmpty()) {
            error = finalSnapshotError.isEmpty()
                        ? QStringLiteral(
                              "profile saved; confirmation pending")
                        : finalSnapshotError;
          }
        }
      }
      const auto profileComplete =
          avatarId.isEmpty()
              ? runtimeSnapshotHasDisplayNamePair(snapshotValue, deviceId,
                                                  displayName)
              : runtimeSnapshotHasProfilePair(snapshotValue, deviceId,
                                              displayName, avatarId);
      if (!profileComplete && error.isEmpty()) {
        error = QStringLiteral("profile is not complete yet");
      }

      if (guard.isNull()) {
        return;
      }
      QMetaObject::invokeMethod(
          guard.data(),
          [guard, snapshotValue, profileComplete, workspaceStateMayHaveChanged,
           error, workspaceId, displayName, avatarId, generation,
           operationId]() {
            if (guard.isNull()) {
              return;
            }
            [[maybe_unused]] const auto operationCompletion =
                qScopeGuard([guard, operationId]() {
                  if (!guard.isNull()) {
                    guard->finishDeviceProfileUpdate(operationId);
                  }
                });
            if (generation < guard->m_lastAppliedRuntimeWriteGeneration) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(
                  workspaceStateMayHaveChanged, workspaceId);
              const auto friendlyError = friendlyRuntimeStatusText(error);
              emit guard->deviceProfileUpdateFinished(
                  workspaceId, displayName, profileComplete,
                  profileComplete
                      ? (avatarId.isEmpty() ? QStringLiteral("name saved")
                                            : QStringLiteral("profile saved"))
                      : friendlyError);
              return;
            }
            if (snapshotValue.isEmpty()) {
              guard->queueRuntimeSnapshotRefreshIfCurrent(
                  workspaceStateMayHaveChanged, workspaceId);
              const auto friendlyError = friendlyRuntimeStatusText(error);
              guard->setSyncStatus(error);
              emit guard->deviceProfileUpdateFinished(
                  workspaceId, displayName, false, friendlyError);
              return;
            }
            if (guard->m_workspaceId != workspaceId) {
              const auto friendlyError = friendlyRuntimeStatusText(error);
              const auto status = profileComplete
                                      ? (avatarId.isEmpty()
                                             ? QStringLiteral(
                                                   "name saved after switching "
                                                   "workspaces")
                                             : QStringLiteral(
                                                   "profile saved after "
                                                   "switching workspaces"))
                                      : friendlyError;
              guard->setSyncStatus(status);
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              emit guard->deviceProfileUpdateFinished(
                  workspaceId, displayName, profileComplete, status);
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            const auto friendlyError = friendlyRuntimeStatusText(error);
            const auto status =
                profileComplete
                    ? (avatarId.isEmpty() ? QStringLiteral("name saved")
                                          : QStringLiteral("profile saved"))
                    : friendlyError;
            guard->setSyncStatus(status);
            emit guard->deviceProfileUpdateFinished(
                workspaceId, displayName, profileComplete, status);
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runMemberInvite(const QString &deviceId, const QString &role,
                       quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto inviteFn = m_inviteMemberJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit([guard, inviteFn, snapshotFn,
                                    snapshotLatestFn, freeString, runtimeDir,
                                    identityFile, workspaceId, deviceId, role,
                                    generation, timelineLimit]() {
      const auto runtimeDirBytes = runtimeDir.toUtf8();
      const auto identityFileBytes = identityFile.toUtf8();
      const auto workspaceIdBytes = workspaceId.toUtf8();
      const auto deviceIdBytes = deviceId.toUtf8();
      const auto roleBytes = role.toUtf8();
      char *raw = inviteFn(
          runtimeDirBytes.constData(),
          identityFileBytes.isEmpty() ? nullptr : identityFileBytes.constData(),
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
                  QStringLiteral("invite recorded after switching workspaces"));
              guard->m_lastAppliedRuntimeWriteGeneration = generation;
              return;
            }

            guard->applyRuntimeSnapshot(snapshotValue, false);
            guard->m_lastAppliedRuntimeWriteGeneration = generation;
            guard->setSyncStatus(QStringLiteral("invite recorded"));
          },
          Qt::QueuedConnection);
    });
  }

void ChaftController::runWorkspaceJoinRequestRecord(const QString &requestId,
                                     const QString &deviceId,
                                     const QString &displayName,
                                     const QString &note,
                                     const QString &sourceType,
                                     const QString &sourceInviteId,
                                     const QString &sourceDisplayName,
                                     const QString &sourceApprovalPolicy,
                                     const QString &responsePeerEndpoint,
                                     quint64 generation) {
    const QPointer<ChaftController> guard(this);
    const auto recordFn = m_recordWorkspaceJoinRequestJson;
    const auto recordWithResponseRouteFn =
        m_recordWorkspaceJoinRequestWithResponseRouteJson;
    const auto snapshotFn = m_runtimeSnapshotJson;
    const auto snapshotLatestFn = m_runtimeSnapshotLatestJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto identityFile = m_identityFile;
    const auto workspaceId = m_workspaceId;
    const auto timelineLimit = configuredTimelineLimit();
    m_executor.submit(
        [guard, recordFn, recordWithResponseRouteFn, snapshotFn,
         snapshotLatestFn, freeString, runtimeDir, identityFile, workspaceId,
         requestId, deviceId, displayName, note, sourceType, sourceInviteId,
         sourceDisplayName, sourceApprovalPolicy, responsePeerEndpoint,
         generation, timelineLimit]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto identityFileBytes = identityFile.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          const auto requestIdBytes = requestId.toUtf8();
          const auto deviceIdBytes = deviceId.toUtf8();
          const auto displayNameBytes = displayName.toUtf8();
          const auto noteBytes = note.toUtf8();
          const auto sourceTypeBytes = sourceType.toUtf8();
          const auto sourceInviteIdBytes = sourceInviteId.toUtf8();
          const auto sourceDisplayNameBytes = sourceDisplayName.toUtf8();
          const auto sourceApprovalPolicyBytes = sourceApprovalPolicy.toUtf8();
          const auto responsePeerEndpointBytes = responsePeerEndpoint.toUtf8();
          char *raw = recordWithResponseRouteFn != nullptr
                          ? recordWithResponseRouteFn(
                                runtimeDirBytes.constData(),
                                identityFileBytes.isEmpty()
                                    ? nullptr
                                    : identityFileBytes.constData(),
                                workspaceIdBytes.constData(),
                                requestIdBytes.constData(),
                                deviceIdBytes.constData(),
                                displayNameBytes.constData(),
                                noteBytes.constData(), sourceTypeBytes.constData(),
                                sourceInviteIdBytes.constData(),
                                sourceDisplayNameBytes.constData(),
                                sourceApprovalPolicyBytes.constData(),
                                responsePeerEndpointBytes.isEmpty()
                                    ? nullptr
                                    : responsePeerEndpointBytes.constData())
                          : recordFn(
                                runtimeDirBytes.constData(),
                                identityFileBytes.isEmpty()
                                    ? nullptr
                                    : identityFileBytes.constData(),
                                workspaceIdBytes.constData(),
                                requestIdBytes.constData(),
                                deviceIdBytes.constData(),
                                displayNameBytes.constData(),
                                noteBytes.constData(), sourceTypeBytes.constData(),
                                sourceInviteIdBytes.constData(),
                                sourceDisplayNameBytes.constData(),
                                sourceApprovalPolicyBytes.constData());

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
                      "access request recorded after switching workspaces"));
                  guard->m_lastAppliedRuntimeWriteGeneration = generation;
                  return;
                }

                guard->applyRuntimeSnapshot(snapshotValue, false);
                guard->m_lastAppliedRuntimeWriteGeneration = generation;
                guard->setSyncStatus(QStringLiteral("access request recorded"));
              },
              Qt::QueuedConnection);
        });
  }

} // namespace chaft::desktop
