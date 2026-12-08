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

bool ChaftController::callWorkspaceOpenMlsAction(RuntimeOpenMlsWorkspaceActionResultJsonFn function,
                             const QString &unavailableStatus,
                             const QString &successStatus) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }
    if (function == nullptr) {
      setSyncStatus(unavailableStatus);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("refreshing security..."));
    runWorkspaceOpenMlsAction(function, successStatus, generation);
    return true;
  }

bool ChaftController::callWorkspaceOpenMlsValueAction(
      RuntimeOpenMlsWorkspaceValueResultJsonFn function, const QString &value,
      bool allowEmptyValue, const QString &missingValueStatus,
      const QString &unavailableStatus, const QString &successStatus) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedValue = value.trimmed();
    if (!allowEmptyValue && normalizedValue.isEmpty()) {
      setSyncStatus(missingValueStatus);
      return false;
    }
    QString metadataError;
    if (!validateOpenMlsValueForWrite(normalizedValue, allowEmptyValue,
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (function == nullptr) {
      setSyncStatus(unavailableStatus);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("refreshing security..."));
    runWorkspaceOpenMlsValueAction(function, normalizedValue, allowEmptyValue,
                                   successStatus, generation);
    return true;
  }

bool ChaftController::callChannelOpenMlsAction(RuntimeOpenMlsChannelActionResultJsonFn function,
                           const QString &channelId,
                           const QString &unavailableStatus,
                           const QString &successStatus) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (function == nullptr) {
      setSyncStatus(unavailableStatus);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("refreshing security..."));
    runChannelOpenMlsAction(function, normalizedChannelId, successStatus,
                            generation);
    return true;
  }

bool ChaftController::callChannelOpenMlsValueAction(
      RuntimeOpenMlsChannelValueResultJsonFn function, const QString &channelId,
      const QString &value, bool allowEmptyValue,
      const QString &missingValueStatus, const QString &unavailableStatus,
      const QString &successStatus) {
    if (!ensureRuntimeWorkspace()) {
      return false;
    }

    const auto normalizedChannelId = channelId.trimmed();
    const auto normalizedValue = value.trimmed();
    if (normalizedChannelId.isEmpty()) {
      setSyncStatus(QStringLiteral("room required"));
      return false;
    }
    QString metadataError;
    if (!validateMetadataTextForWrite(normalizedChannelId, kMaxChannelIdBytes,
                                      QStringLiteral("room ID"),
                                      QStringLiteral("128 bytes"),
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (!allowEmptyValue && normalizedValue.isEmpty()) {
      setSyncStatus(missingValueStatus);
      return false;
    }
    if (!validateOpenMlsValueForWrite(normalizedValue, allowEmptyValue,
                                      &metadataError)) {
      setSyncStatus(metadataError);
      return false;
    }
    if (function == nullptr) {
      setSyncStatus(unavailableStatus);
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    setSyncStatus(QStringLiteral("refreshing security..."));
    runChannelOpenMlsValueAction(function, normalizedChannelId, normalizedValue,
                                 allowEmptyValue, successStatus, generation);
    return true;
  }

void ChaftController::applyRuntimeSnapshot(const QJsonObject &value, bool updateStatus) {
    ++m_channelPageGeneration;
    ++m_memberPageGeneration;
    ++m_timelinePageGeneration;
    setChannelPageInFlight(false);
    setMemberPageInFlight(false);
    m_workspaceSnapshot = snapshotWithPreservedResolvedChannels(value);
    pruneWorkspaceInviteArtifacts(m_workspaceSnapshot);
    emit workspaceSnapshotChanged();
    if (!m_rawEventStoreMode) {
      queueWorkspaceSummariesRefresh();
      queuePublishQueueRefresh();
      queueWorkspaceStorageHealthRefresh();
      refreshActiveSearch();
    }
    if (updateStatus) {
      setSyncStatus(QStringLiteral("messages ready"));
    }
  }

void ChaftController::finishRuntimeWriteSnapshot(
      const QJsonObject &value, const QJsonObject &snapshotValue,
      const QString &error, const QString &snapshotError,
      const QString &workspaceId, quint64 generation,
      const QString &successStatus, const QString &workspaceSwitchStatus) {
    if (generation < m_lastAppliedRuntimeWriteGeneration) {
      queueRuntimeSnapshotRefreshIfCurrent(!value.isEmpty(), workspaceId);
      return;
    }
    if (value.isEmpty()) {
      setSyncStatus(error);
      return;
    }
    if (snapshotValue.isEmpty()) {
      setSyncStatus(snapshotError);
      return;
    }
    if (m_workspaceId != workspaceId) {
      setSyncStatus(workspaceSwitchStatus);
      m_lastAppliedRuntimeWriteGeneration = generation;
      return;
    }

    applyRuntimeSnapshot(snapshotValue, false);
    m_lastAppliedRuntimeWriteGeneration = generation;
    setSyncStatus(successStatus);
  }

QVariantMap ChaftController::snapshotWithPreservedResolvedChannels(const QJsonObject &value) const {
    auto snapshot = value.toVariantMap();
    const auto snapshotWorkspaceId =
        snapshot.value(QStringLiteral("workspaceId")).toString();
    const auto currentWorkspaceId =
        m_workspaceSnapshot.value(QStringLiteral("workspaceId")).toString();
    if (!snapshotWorkspaceId.isEmpty() &&
        snapshotWorkspaceId == currentWorkspaceId) {
      const auto resolvedChannels =
          m_workspaceSnapshot.value(QStringLiteral("resolvedChannels"));
      if (resolvedChannels.isValid() && !resolvedChannels.toMap().isEmpty()) {
        snapshot.insert(QStringLiteral("resolvedChannels"), resolvedChannels);
      }
    }
    return snapshot;
  }

bool ChaftController::runtimeSnapshotMatchesCurrentView(const QJsonObject &value) const {
    const auto candidate = snapshotWithPreservedResolvedChannels(value);
    if (candidate == m_workspaceSnapshot) {
      return true;
    }

    auto comparableCurrent = m_workspaceSnapshot;
    const auto normalizeLoadedPrefix = [&candidate, &comparableCurrent](
                                           const QString &rowsKey,
                                           const QString &countKey) {
      if (candidate.value(countKey).toULongLong() !=
          comparableCurrent.value(countKey).toULongLong()) {
        return false;
      }
      const auto candidateRows = candidate.value(rowsKey).toList();
      const auto currentRows = comparableCurrent.value(rowsKey).toList();
      if (candidateRows.size() > currentRows.size()) {
        return false;
      }
      for (qsizetype index = 0; index < candidateRows.size(); ++index) {
        if (candidateRows.at(index) != currentRows.at(index)) {
          return false;
        }
      }
      comparableCurrent.insert(rowsKey, candidateRows);
      return true;
    };
    if (!normalizeLoadedPrefix(QStringLiteral("channels"),
                               QStringLiteral("channelCount")) ||
        !normalizeLoadedPrefix(QStringLiteral("members"),
                               QStringLiteral("memberCount"))) {
      return false;
    }

    const auto candidateChannelId =
        candidate.value(QStringLiteral("timelineChannelId")).toString();
    if (candidateChannelId !=
            m_workspaceSnapshot.value(QStringLiteral("timelineChannelId"))
                .toString()) {
      return false;
    }

    const auto candidateWindow =
        candidate.value(QStringLiteral("timelineWindow")).toMap();
    const auto currentWindow =
        m_workspaceSnapshot.value(QStringLiteral("timelineWindow")).toMap();
    const auto candidateTotal =
        candidateWindow.value(QStringLiteral("totalCount")).toULongLong();
    const auto currentTotal =
        currentWindow.value(QStringLiteral("totalCount")).toULongLong();
    if (candidateTotal != currentTotal) {
      return false;
    }

    const auto candidateTimeline =
        candidate.value(QStringLiteral("timeline")).toList();
    const auto currentTimeline =
        m_workspaceSnapshot.value(QStringLiteral("timeline")).toList();
    const auto candidateStart =
        candidateWindow.value(QStringLiteral("startIndex")).toULongLong();
    const auto currentStart =
        currentWindow.value(QStringLiteral("startIndex")).toULongLong();
    const auto candidateEnd =
        candidateStart + static_cast<qulonglong>(candidateTimeline.size());
    const auto currentEnd =
        currentStart + static_cast<qulonglong>(currentTimeline.size());
    if (candidateStart < currentStart || candidateEnd > currentEnd) {
      return false;
    }

    QVariantList comparableTimeline;
    comparableTimeline.reserve(candidateTimeline.size());
    const auto offset = static_cast<qsizetype>(candidateStart - currentStart);
    for (qsizetype index = 0; index < candidateTimeline.size(); ++index) {
      comparableTimeline.append(currentTimeline.at(offset + index));
    }

    comparableCurrent.insert(QStringLiteral("timeline"), comparableTimeline);
    comparableCurrent.insert(QStringLiteral("timelineWindow"), candidateWindow);
    return candidate == comparableCurrent;
  }

QString ChaftController::workspaceNameForId(const QString &workspaceId) const {
    for (const auto &summaryValue : m_workspaceSummaries) {
      const auto summary = summaryValue.toMap();
      if (summary.value(QStringLiteral("workspaceId")).toString() ==
          workspaceId) {
        const auto name = summary.value(QStringLiteral("name")).toString();
        if (!name.trimmed().isEmpty()) {
          return name;
        }
      }
    }
    return QStringLiteral("Chaft");
  }

QVariantMap ChaftController::loadingWorkspaceSnapshot(const QString &workspaceId) const {
    QVariantMap timelineWindow;
    timelineWindow.insert(QStringLiteral("startIndex"), 0);
    timelineWindow.insert(QStringLiteral("itemCount"), 0);
    timelineWindow.insert(QStringLiteral("totalCount"), 0);
    timelineWindow.insert(QStringLiteral("hasMoreBefore"), false);
    timelineWindow.insert(QStringLiteral("hasMoreAfter"), false);

    QVariantMap snapshot;
    snapshot.insert(QStringLiteral("workspaceId"), workspaceId);
    snapshot.insert(QStringLiteral("name"), workspaceNameForId(workspaceId));
    snapshot.insert(QStringLiteral("accessPolicy"), QStringLiteral("invite_only"));
    snapshot.insert(QStringLiteral("channels"), QVariantList{});
    snapshot.insert(QStringLiteral("channelCount"), 0);
    snapshot.insert(QStringLiteral("profiles"), QVariantList{});
    snapshot.insert(QStringLiteral("members"), QVariantList{});
    snapshot.insert(QStringLiteral("invites"), QVariantList{});
    snapshot.insert(QStringLiteral("inviteCount"), 0);
    snapshot.insert(QStringLiteral("joinRequests"), QVariantList{});
    snapshot.insert(QStringLiteral("joinRequestCount"), 0);
    snapshot.insert(QStringLiteral("keyPackages"), QVariantList{});
    snapshot.insert(QStringLiteral("timelineWindow"), timelineWindow);
    snapshot.insert(QStringLiteral("timeline"), QVariantList{});
    snapshot.insert(QStringLiteral("gapCount"), 0);
    snapshot.insert(QStringLiteral("gaps"), QVariantList{});
    snapshot.insert(QStringLiteral("invalidSignatureCount"), 0);
    snapshot.insert(QStringLiteral("invalidSignatures"), QVariantList{});
    return snapshot;
  }

void ChaftController::applyWorkspaceLoadingSnapshot(const QString &workspaceId) {
    ++m_channelPageGeneration;
    ++m_memberPageGeneration;
    ++m_timelinePageGeneration;
    setChannelPageInFlight(false);
    setMemberPageInFlight(false);
    m_workspaceSnapshot = loadingWorkspaceSnapshot(workspaceId);
    emit workspaceSnapshotChanged();
    clearPublishQueue();
  }

bool ChaftController::mergeTimelineWindow(const QVariantMap &pageSnapshot,
                                          bool append) {
    const auto pageTimeline =
        pageSnapshot.value(QStringLiteral("timeline")).toList();
    const auto currentTimeline =
        m_workspaceSnapshot.value(QStringLiteral("timeline")).toList();
    const auto pageWindow =
        pageSnapshot.value(QStringLiteral("timelineWindow")).toMap();
    const auto currentWindow =
        m_workspaceSnapshot.value(QStringLiteral("timelineWindow")).toMap();
    const auto pageStart = pageWindow.value(QStringLiteral("startIndex")).toULongLong();
    const auto currentStart = currentWindow.value(QStringLiteral("startIndex")).toULongLong();
    const auto startIndex = append ? currentStart : pageStart;
    QVariantList mergedTimeline;
    if (append) {
      // Forward pages overlap the last loaded event so that a recent insert
      // cannot silently shift the page offset past an unread message.
      if (currentTimeline.isEmpty() || pageTimeline.isEmpty()
          || pageStart + 1 != currentStart + static_cast<qulonglong>(currentTimeline.size())) {
        return false;
      }
      const auto event = currentTimeline.constLast().toMap().value(QStringLiteral("eventId")).toString();
      const auto overlap = pageTimeline.constFirst().toMap().value(QStringLiteral("eventId")).toString();
      if (event.isEmpty() || event != overlap) {
        return false;
      }
      mergedTimeline = currentTimeline;
      for (qsizetype index = 1; index < pageTimeline.size(); ++index) {
        mergedTimeline.append(pageTimeline.at(index));
      }
    } else {
      mergedTimeline = pageTimeline;
      mergedTimeline.append(currentTimeline);
    }
    auto totalCount =
        pageWindow.value(QStringLiteral("totalCount")).toULongLong();
    if (totalCount == 0) {
      totalCount =
          currentWindow.value(QStringLiteral("totalCount")).toULongLong();
    }
    if (totalCount == 0) {
      totalCount = static_cast<qulonglong>(mergedTimeline.size());
    }
    const auto endIndex =
        startIndex + static_cast<qulonglong>(mergedTimeline.size());

    QVariantMap mergedWindow;
    mergedWindow.insert(QStringLiteral("startIndex"), startIndex);
    mergedWindow.insert(QStringLiteral("itemCount"), mergedTimeline.size());
    mergedWindow.insert(QStringLiteral("totalCount"), totalCount);
    mergedWindow.insert(QStringLiteral("hasMoreBefore"), startIndex > 0);
    mergedWindow.insert(QStringLiteral("hasMoreAfter"), endIndex < totalCount);

    m_workspaceSnapshot.insert(QStringLiteral("timeline"), mergedTimeline);
    m_workspaceSnapshot.insert(QStringLiteral("timelineWindow"), mergedWindow);
    emit workspaceSnapshotChanged();
    return true;
  }

QVariantMap ChaftController::timelineItemForEvent(const QString &eventId) const {
    const auto timeline =
        m_workspaceSnapshot.value(QStringLiteral("timeline")).toList();
    for (const auto &itemValue : timeline) {
      const auto item = itemValue.toMap();
      if (item.value(QStringLiteral("eventId")).toString() == eventId) {
        return item;
      }
    }
    return {};
  }

bool ChaftController::mergeResolvedChannelsFromSearchHits(const QJsonArray &hits) {
    auto resolvedChannels =
        m_workspaceSnapshot.value(QStringLiteral("resolvedChannels")).toMap();
    bool changed = false;
    for (const auto &hitValue : hits) {
      const auto hit = hitValue.toObject();
      const auto channelId =
          hit.value(QStringLiteral("channelId")).toString().trimmed();
      if (channelId.isEmpty() || resolvedChannels.contains(channelId)) {
        continue;
      }

      QVariantMap row;
      row.insert(QStringLiteral("channelId"), channelId);
      const auto channelName =
          hit.value(QStringLiteral("channelName")).toString().trimmed();
      row.insert(QStringLiteral("name"), channelName.isEmpty()
                                             ? QStringLiteral("Loading")
                                             : channelName);
      row.insert(QStringLiteral("isPrivate"),
                 hit.value(QStringLiteral("channelIsPrivate")).toBool(false));
      row.insert(QStringLiteral("unreadCount"), 0);
      resolvedChannels.insert(channelId, row);
      changed = true;
    }

    if (changed) {
      m_workspaceSnapshot.insert(QStringLiteral("resolvedChannels"),
                                 resolvedChannels);
    }
    return changed;
  }

void ChaftController::applyWorkspaceSearchResults(const QString &query,
                                   const QJsonObject &value) {
    QVariantList rows;
    const auto hits = value.value(QStringLiteral("hits")).toArray();
    rows.reserve(hits.size());
    for (const auto &hitValue : hits) {
      const auto hit = hitValue.toObject();
      const auto eventId = hit.value(QStringLiteral("eventId")).toString();
      const auto physicalMs = hit.value(QStringLiteral("physicalMs"));
      auto row = timelineItemForEvent(eventId);
      if (row.isEmpty()) {
        row.insert(QStringLiteral("kind"), QStringLiteral("message"));
        row.insert(QStringLiteral("eventId"), eventId);
        row.insert(QStringLiteral("messageId"),
                   hit.value(QStringLiteral("messageId")).toString());
        row.insert(QStringLiteral("authorDeviceId"),
                   hit.value(QStringLiteral("authorDeviceId")).toString());
        row.insert(QStringLiteral("authorDisplayName"),
                   hit.value(QStringLiteral("authorDisplayName")).toVariant());
        row.insert(QStringLiteral("authorAvatarId"),
                   hit.value(QStringLiteral("authorAvatarId")).toString());
        row.insert(QStringLiteral("attachmentCount"), 0);
        row.insert(QStringLiteral("attachments"), QVariantList{});
        row.insert(QStringLiteral("reactionCount"), 0);
        row.insert(QStringLiteral("reactions"), QVariantMap{});
        row.insert(QStringLiteral("myReactions"), QVariantList{});
        row.insert(QStringLiteral("encrypted"), true);
        row.insert(QStringLiteral("deleted"), false);
        row.insert(QStringLiteral("missingParentIds"), QVariantList{});
      } else if (!row.contains(QStringLiteral("messageId"))) {
        row.insert(QStringLiteral("messageId"),
                   hit.value(QStringLiteral("messageId")).toString());
      }
      if (!physicalMs.isUndefined() && !physicalMs.isNull()) {
        row.insert(QStringLiteral("physicalMs"), physicalMs.toVariant());
      }
      if (row.value(QStringLiteral("authorDeviceId")).toString().isEmpty()) {
        row.insert(QStringLiteral("authorDeviceId"),
                   hit.value(QStringLiteral("authorDeviceId")).toString());
      }
      if (row.value(QStringLiteral("authorDisplayName")).toString().isEmpty() &&
          !hit.value(QStringLiteral("authorDisplayName")).isUndefined() &&
          !hit.value(QStringLiteral("authorDisplayName")).isNull()) {
        row.insert(QStringLiteral("authorDisplayName"),
                   hit.value(QStringLiteral("authorDisplayName")).toVariant());
      }
      if (row.value(QStringLiteral("authorAvatarId")).toString().isEmpty()) {
        row.insert(QStringLiteral("authorAvatarId"),
                   hit.value(QStringLiteral("authorAvatarId")).toString());
      }
      if (!row.contains(QStringLiteral("canEdit")) ||
          !row.contains(QStringLiteral("canDelete"))) {
        const auto authoredByCurrentDevice =
            !m_deviceId.isEmpty() &&
            row.value(QStringLiteral("authorDeviceId")).toString() == m_deviceId;
        row.insert(QStringLiteral("canEdit"), authoredByCurrentDevice);
        row.insert(QStringLiteral("canDelete"), authoredByCurrentDevice);
      }
      row.insert(QStringLiteral("channelId"),
                 hit.value(QStringLiteral("channelId")).toString());
      if (!hit.value(QStringLiteral("channelName")).isUndefined() &&
          !hit.value(QStringLiteral("channelName")).isNull()) {
        row.insert(QStringLiteral("channelName"),
                   hit.value(QStringLiteral("channelName")).toString());
      }
      if (!hit.value(QStringLiteral("channelIsPrivate")).isUndefined() &&
          !hit.value(QStringLiteral("channelIsPrivate")).isNull()) {
        row.insert(QStringLiteral("channelIsPrivate"),
                   hit.value(QStringLiteral("channelIsPrivate")).toBool());
      }
      const auto body = hit.value(QStringLiteral("body")).toString();
      row.insert(QStringLiteral("body"), body);
      row.insert(QStringLiteral("bodyCharCount"),
                 std::max(0, hit.value(QStringLiteral("bodyCharCount"))
                                 .toInt(body.size())));
      row.insert(QStringLiteral("bodyTruncated"),
                 hit.value(QStringLiteral("bodyTruncated")).toBool(false));
      row.insert(QStringLiteral("searchResult"), true);
      rows.append(row);
    }

    m_messageSearchQuery = query;
    m_messageSearchHits = rows;
    m_messageSearchHitCount =
        std::max(0, value.value(QStringLiteral("hitCount")).toInt(rows.size()));
    m_messageSearchHasMoreHits =
        value.value(QStringLiteral("hasMoreHits")).toBool(false);
    if (mergeResolvedChannelsFromSearchHits(hits)) {
      emit workspaceSnapshotChanged();
    }
    emit messageSearchChanged();
  }

void ChaftController::refreshActiveSearch() {
    if (!m_messageSearchQuery.trimmed().isEmpty()) {
      searchWorkspaceMessages(m_messageSearchQuery);
    }
    if (!m_channelSearchQuery.trimmed().isEmpty()) {
      searchWorkspaceChannels(m_channelSearchQuery);
    }
  }

void ChaftController::applyWorkspaceChannelSearchResults(const QString &query,
                                          const QJsonObject &value) {
    QVariantList rows;
    const auto channels = value.value(QStringLiteral("channels")).toArray();
    rows.reserve(channels.size());
    for (const auto &channelValue : channels) {
      rows.append(channelValue.toObject().toVariantMap());
    }

    const auto merged = mergeResolvedChannelRows(channels);
    m_channelSearchQuery = query;
    m_channelSearchResults = rows;
    if (merged > 0) {
      emit workspaceSnapshotChanged();
    }
    emit channelSearchChanged();
  }

qsizetype ChaftController::mergeResolvedChannelRows(const QJsonArray &pageRows) {
    auto resolvedChannels =
        m_workspaceSnapshot.value(QStringLiteral("resolvedChannels")).toMap();
    auto loadedChannels =
        m_workspaceSnapshot.value(QStringLiteral("channels")).toList();
    qsizetype merged = 0;

    for (const auto &rowValue : pageRows) {
      const auto row = rowValue.toObject().toVariantMap();
      const auto channelId = row.value(QStringLiteral("channelId")).toString();
      if (channelId.isEmpty()) {
        continue;
      }

      resolvedChannels.insert(channelId, row);
      ++merged;
      for (qsizetype index = 0; index < loadedChannels.size(); ++index) {
        const auto loaded = loadedChannels.at(index).toMap();
        if (loaded.value(QStringLiteral("channelId")).toString() == channelId) {
          loadedChannels[index] = row;
          break;
        }
      }
    }

    if (merged > 0) {
      m_workspaceSnapshot.insert(QStringLiteral("channels"), loadedChannels);
      m_workspaceSnapshot.insert(QStringLiteral("resolvedChannels"),
                                 resolvedChannels);
    }
    return merged;
  }

void ChaftController::queueRuntimeSnapshotRefresh(bool updateStatus) {
    if (!validateRuntimePathsForDispatch()) {
      return;
    }
    QString workspaceId;
    if (!selectedWorkspaceIdForDispatch(
            &workspaceId, false, QStringLiteral("workspace required"))) {
      return;
    }
    const auto generation = ++m_runtimeWriteGeneration;
    runRuntimeSnapshotRefresh(generation, updateStatus);
  }

void ChaftController::queueRuntimeSnapshotRefreshIfCurrent(bool shouldRefresh,
                                            const QString &workspaceId) {
    if (!shouldRefresh || m_workspaceId != workspaceId ||
        m_runtimeAccessSuspendedUntilUnlock || m_runtimeUnlockRequired) {
      return;
    }

    queueRuntimeSnapshotRefresh();
  }

void ChaftController::queueWorkspaceSummariesRefresh() {
    if (!m_ffiReady ||
        (m_listWorkspacesJson == nullptr &&
         m_listWorkspacePageJson == nullptr) ||
        m_freeString == nullptr) {
      return;
    }
    if (!validateRuntimePathsForDispatch()) {
      return;
    }

    const auto generation = ++m_workspaceSummariesGeneration;
    runWorkspaceSummariesRefresh(generation);
  }

void ChaftController::queuePublishQueueRefresh() {
    if (!hasRuntimeWorkspace() || m_workspacePublishQueueJson == nullptr ||
        m_freeString == nullptr) {
      clearPublishQueue();
      return;
    }

    QString workspaceId;
    if (!selectedWorkspaceIdForDispatch(
            &workspaceId, false, QStringLiteral("workspace required"))) {
      clearPublishQueue();
      return;
    }
    const auto generation = ++m_publishQueueGeneration;
    runPublishQueueRefresh(generation, workspaceId);
  }

void ChaftController::queueWorkspaceStorageHealthRefresh() {
    if (!hasRuntimeWorkspace() || m_workspaceStorageHealthJson == nullptr ||
        m_freeString == nullptr) {
      clearWorkspaceStorageHealth();
      return;
    }

    QString workspaceId;
    if (!selectedWorkspaceIdForDispatch(
            &workspaceId, false, QStringLiteral("workspace required"))) {
      clearWorkspaceStorageHealth();
      return;
    }
    const auto generation = ++m_workspaceStorageHealthGeneration;
    runWorkspaceStorageHealthRefresh(generation, workspaceId);
  }

void ChaftController::startRuntimeBackgroundServices() {
    if (m_runtimeBackgroundServicesStarted || m_rawEventStoreMode ||
        m_deviceId.trimmed().isEmpty()) {
      return;
    }
    m_runtimeBackgroundServicesStarted = true;
    queueJoinRequestOutboxDrain();
    queueJoinResponseInboxRefresh(false);
    queueJoinResponseOutboxDrain();
    scheduleJoinRequestOutboxPoll();
    scheduleJoinResponseInboxPoll();
    scheduleJoinResponseOutboxPoll();
    if (backgroundReachabilityEnabled()) {
      startBackgroundReachability();
    }
  }

bool ChaftController::queueRuntimeHydration(bool unlockAttempt) {
    if (!m_ffiReady || m_freeString == nullptr) {
      return false;
    }
    if (!validateRuntimePathsForDispatch()) {
      return false;
    }
    QString workspaceId;
    if (!selectedWorkspaceIdForDispatch(&workspaceId, true, QString())) {
      return false;
    }

    const auto generation = ++m_runtimeWriteGeneration;
    const auto summariesGeneration = ++m_workspaceSummariesGeneration;
    return runRuntimeHydration(generation, summariesGeneration, workspaceId, unlockAttempt);
  }

bool ChaftController::queueAccessEnvelopePullFromPeer(const QString &peerEndpoint,
                                       const QString &workspaceId,
                                       bool pullRequests, bool pullResponses,
                                       bool userInitiated,
                                       const QStringList &responseRequestIds) {
    if (!pullRequests && !pullResponses) {
      return false;
    }
    if (!m_ffiReady || m_freeString == nullptr ||
        m_runtimeDir.trimmed().isEmpty()) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("access checks unavailable"));
      }
      return false;
    }
    if ((pullRequests && m_pullJoinRequestsDirectJson == nullptr) ||
        (pullResponses &&
         m_pullJoinResponsesForRequestsDirectJson == nullptr)) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("direct access checks unavailable"));
      }
      return false;
    }
    if (m_accessEnvelopePullInFlight) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("already checking access updates"));
      }
      return false;
    }

    const auto normalizedPeerEndpoint = peerEndpoint.trimmed();
    const auto normalizedWorkspaceId = workspaceId.trimmed();
    if (normalizedPeerEndpoint.isEmpty()) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("admin sharing address required"));
      }
      return false;
    }
    if (normalizedWorkspaceId.isEmpty()) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("workspace ID required"));
      }
      return false;
    }

    QString metadataError;
    if (!validatePeerEndpointForUse(normalizedPeerEndpoint, &metadataError) ||
        !validateMetadataTextForWrite(
            normalizedWorkspaceId, kMaxWorkspaceIdBytes,
            QStringLiteral("workspace ID"), QStringLiteral("128 bytes"),
            &metadataError)) {
      if (userInitiated) {
        setSyncStatus(metadataError);
      }
      return false;
    }

    setAccessEnvelopePullInFlight(true);
    if (userInitiated) {
      setSyncStatus(QStringLiteral("checking access responses..."));
    }
    runAccessEnvelopePullFromPeer(normalizedPeerEndpoint, normalizedWorkspaceId,
                                  pullRequests, pullResponses, userInitiated,
                                  responseRequestIds);
    return true;
  }

void ChaftController::runAccessEnvelopePullFromPeer(const QString &peerEndpoint,
                                     const QString &workspaceId,
                                     bool pullRequests, bool pullResponses,
                                     bool userInitiated,
                                     const QStringList &responseRequestIds) {
    const QPointer<ChaftController> guard(this);
    const auto requestFn = m_pullJoinRequestsDirectJson;
    const auto responseFn = m_pullJoinResponsesForRequestsDirectJson;
    const auto freeString = m_freeString;
    const auto runtimeDir = m_runtimeDir;
    const auto pendingRequestIds = responseRequestIds.isEmpty()
                                       ? pendingJoinResponseRequestIds(
                                             workspaceId, peerEndpoint)
                                       : responseRequestIds;
    QList<QByteArray> pendingRequestIdBatches;
    for (int offset = 0; offset < pendingRequestIds.size();
         offset += kMaxAccessResponseRequestIdsPerPull) {
      pendingRequestIdBatches.append(joinResponseRequestIdsJson(
          pendingRequestIds.mid(offset, kMaxAccessResponseRequestIdsPerPull)));
    }
    m_executor.submit(
        [guard, requestFn, responseFn, freeString, runtimeDir, peerEndpoint,
         workspaceId, pendingRequestIdBatches, pullRequests, pullResponses,
         userInitiated]() {
          const auto runtimeDirBytes = runtimeDir.toUtf8();
          const auto peerEndpointBytes = peerEndpoint.toUtf8();
          const auto workspaceIdBytes = workspaceId.toUtf8();
          QString firstError;
          int requestCount = 0;
          int responseCount = 0;

          if (pullRequests && requestFn != nullptr) {
            QString requestError;
            const auto requestJson = takeWorkerFfiString(
                requestFn(runtimeDirBytes.constData(),
                          peerEndpointBytes.constData(),
                          workspaceIdBytes.constData(),
                          kMaxAccessEnvelopePullEntries),
                freeString, &requestError);
            const auto requestValue =
                requestError.isEmpty()
                    ? resultValueFromWorkerJson(requestJson, &requestError)
                    : QJsonObject();
            if (requestValue.isEmpty()) {
              if (firstError.isEmpty()) {
                firstError = requestError;
              }
            } else {
              requestCount = std::max(
                  0, requestValue.value(QStringLiteral("requestCount")).toInt());
            }
          }

          if (pullResponses && responseFn != nullptr) {
            if (pendingRequestIdBatches.isEmpty()) {
              if (userInitiated && firstError.isEmpty()) {
                firstError = QStringLiteral("no active access request");
              }
            } else {
              for (const auto &requestIdsJson : pendingRequestIdBatches) {
                QString responseError;
                const auto responseJson = takeWorkerFfiString(
                    responseFn(runtimeDirBytes.constData(),
                               peerEndpointBytes.constData(),
                               workspaceIdBytes.constData(),
                               requestIdsJson.constData(),
                               kMaxAccessResponseRequestIdsPerPull),
                    freeString, &responseError);
                const auto responseValue =
                    responseError.isEmpty()
                        ? resultValueFromWorkerJson(responseJson, &responseError)
                        : QJsonObject();
                if (responseValue.isEmpty()) {
                  if (firstError.isEmpty()) {
                    firstError = responseError;
                  }
                  continue;
                }
                responseCount += std::max(
                    0, responseValue.value(QStringLiteral("responseCount"))
                           .toInt());
              }
            }
          }

          if (guard.isNull()) {
            return;
          }
          QMetaObject::invokeMethod(
              guard.data(),
              [guard, userInitiated, firstError, requestCount,
               responseCount]() {
                if (guard.isNull()) {
                  return;
                }
                guard->setAccessEnvelopePullInFlight(false);
                if (requestCount > 0) {
                  guard->queueJoinRequestInboxRefresh(false);
                }
                if (responseCount > 0) {
                  guard->queueJoinResponseInboxRefresh(userInitiated);
                }
                if (!userInitiated) {
                  return;
                }
                if (!firstError.isEmpty() && requestCount + responseCount == 0) {
                  guard->setSyncStatus(firstError);
                  return;
                }
                if (requestCount + responseCount == 0) {
                  guard->setSyncStatus(
                      QStringLiteral("no access approvals found"));
                }
              },
              Qt::QueuedConnection);
        });
  }

bool ChaftController::queueJoinRequestInboxRefresh(bool userInitiated,
                                                     bool rotateHostedWorkspaces) {
    if (!hasRuntimeWorkspace()) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("open a workspace first"));
      }
      return false;
    }
    if (m_joinRequestInboxInFlight) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("already checking access requests"));
      }
      return false;
    }
    if (m_listJoinRequestInboxForWorkspaceJson == nullptr ||
        m_ackJoinRequestInboxEntryJson == nullptr ||
        m_recordWorkspaceJoinRequestJson == nullptr ||
        m_claimWorkspaceInviteJson == nullptr ||
        m_stageJoinResponseInboxJson == nullptr) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("direct access requests unavailable"));
      }
      return false;
    }

    QString workspaceId;
    if (!selectedWorkspaceIdForDispatch(
            &workspaceId, false, QStringLiteral("workspace required"))) {
      return false;
    }

    if (rotateHostedWorkspaces) {
      QStringList localWorkspaces{workspaceId};
      for (const auto &value : m_workspaceSummaries) {
        const auto localId = value.toMap().value(QStringLiteral("workspaceId")).toString();
        if (!localId.isEmpty() && !localWorkspaces.contains(localId)) {
          localWorkspaces.append(localId);
        }
      }
      const auto previous = localWorkspaces.indexOf(m_lastHostedJoinRequestWorkspace);
      workspaceId = localWorkspaces.at((previous + 1) % localWorkspaces.size());
      m_lastHostedJoinRequestWorkspace = workspaceId;
    }

    setJoinRequestInboxInFlight(true);
    if (userInitiated) {
      setSyncStatus(QStringLiteral("checking access requests..."));
    }
    const auto generation = ++m_joinRequestInboxGeneration;
    runJoinRequestInboxRefresh(workspaceId, generation, userInitiated);
    return true;
  }

void ChaftController::scheduleJoinRequestInboxPoll() {
    if (!peerHosting()) {
      return;
    }
    QTimer::singleShot(kJoinRequestInboxPollMs, this, [this]() {
      if (!peerHosting()) {
        return;
      }
      queueJoinRequestInboxRefresh(false, true);
      scheduleJoinRequestInboxPoll();
    });
  }

bool ChaftController::queueJoinRequestOutboxDrain() {
    if (!m_ffiReady || m_freeString == nullptr ||
        m_listDueJoinRequestOutboxJson == nullptr ||
        m_submitJoinRequestOutboxEntryDirectJson == nullptr ||
        m_runtimeDir.trimmed().isEmpty()) {
      return false;
    }
    if (m_joinRequestOutboxInFlight || m_joinRequestSubmitInFlight) {
      return false;
    }
    setJoinRequestOutboxInFlight(true);
    runJoinRequestOutboxDrain();
    return true;
  }

void ChaftController::scheduleJoinRequestOutboxPoll() {
    if (!m_ffiReady || m_rawEventStoreMode) {
      return;
    }
    QTimer::singleShot(kJoinRequestOutboxPollMs, this, [this]() {
      if (!m_ffiReady || m_rawEventStoreMode) {
        return;
      }
      queueJoinRequestOutboxDrain();
      scheduleJoinRequestOutboxPoll();
    });
  }

bool ChaftController::queueJoinResponseInboxRefresh(bool userInitiated) {
    if (!m_ffiReady || m_freeString == nullptr ||
        m_listJoinResponseInboxScopedJson == nullptr ||
        m_runtimeDir.trimmed().isEmpty()) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("access responses unavailable"));
      }
      return false;
    }
    if (m_joinResponseInboxInFlight) {
      if (userInitiated) {
        setSyncStatus(QStringLiteral("already checking access responses"));
      }
      return false;
    }
    setJoinResponseInboxInFlight(true);
    if (userInitiated) {
      setSyncStatus(QStringLiteral("checking access responses..."));
    }
    runJoinResponseInboxRefresh(userInitiated);
    return true;
  }

void ChaftController::scheduleJoinResponseInboxPoll() {
    if (!m_ffiReady || m_rawEventStoreMode) {
      return;
    }
    QTimer::singleShot(kJoinResponseInboxPollMs, this, [this]() {
      if (!m_ffiReady || m_rawEventStoreMode) {
        return;
      }
      queueJoinResponseInboxRefresh(false);
      scheduleJoinResponseInboxPoll();
    });
  }

} // namespace chaft::desktop
