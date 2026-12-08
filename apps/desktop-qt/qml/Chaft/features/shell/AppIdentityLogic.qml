import QtQuick
import Chaft

QtObject {
    required property var root

    function reactionKeyCount(reactions) {
        var count = 0
        var source = reactions || {}
        for (var key in source) {
            if (Object.prototype.hasOwnProperty.call(source, key)) {
                count += 1
            }
        }
        return count
    }

    function reactionDistinctCountForItem(item) {
        var visible = root.reactionKeyCount((item && item.reactions) || {})
        var count = Number((item && item.reactionCount) === undefined
            ? visible
            : item.reactionCount)
        if (!isFinite(count)) {
            count = visible
        }
        return Math.max(visible, Math.max(0, count))
    }

    function itemAuthorLabel(item) {
        var displayName = String(item.authorDisplayName || "").trim()
        if (displayName.length > 0) {
            return displayName
        }
        var deviceId = String(item.authorDeviceId || "")
        return deviceId.length > 0 ? root.unnamedPersonLabel(deviceId) : ""
    }

    function timelineKindLabel(item) {
        if (!item || !item.kind) {
            return ""
        }
        if (item.kind === "missing_history_gap") {
            return "Needs earlier history"
        }
        if (item.kind === "invalid_signature") {
            return "Message could not be verified"
        }
        if (Boolean(item.deleted)) {
            return "Deleted"
        }
        if (Boolean(item.bodyTruncated)) {
            return Boolean(item.encrypted) ? "Encrypted preview" : "Preview"
        }
        return Boolean(item.encrypted) ? "Encrypted" : "Plain"
    }

    function timelineItemInSelectedChannel(item) {
        if (!item) {
            return false
        }
        if (item.kind === "missing_history_gap") {
            return true
        }
        if (item.kind === "invalid_signature") {
            var channelId = String(item.channelId || "")
            return channelId.length === 0 || channelId === root.selectedChannel.channelId
        }
        return item.channelId === root.selectedChannel.channelId
    }

    function timelineItemMatchesSearch(item) {
        if (root.normalizedSearchQuery.length === 0) {
            return true
        }

        if (!root.timelineItemInSelectedChannel(item)) {
            return false
        }

        var haystack = [
            item.body || "",
            item.authorDisplayName || "",
            item.authorDeviceId || "",
            item.eventId || "",
            item.channelId || "",
            (item.missingParentIds || []).join(" ")
        ].join(" ").toLowerCase()
        return haystack.indexOf(root.normalizedSearchQuery) !== -1
    }

    function channelMatchesSearch(channel) {
        return String(channel.name || "").toLowerCase().indexOf(root.normalizedSearchQuery) !== -1
            || String(channel.topic || "").toLowerCase().indexOf(root.normalizedSearchQuery) !== -1
    }

    function filteredChannelRows() {
        if (root.normalizedSearchQuery.length === 0) {
            return root.channels
        }

        var rows = []
        var seen = ({})
        for (var i = 0; i < root.channels.length; i += 1) {
            var localChannel = root.channels[i]
            var localChannelId = String(localChannel.channelId || "")
            if (localChannelId.length > 0 && root.channelMatchesSearch(localChannel)) {
                seen[localChannelId] = true
                rows.push(localChannel)
            }
        }

        if (root.channelSearchReady) {
            var results = chaftController.channelSearchResults || []
            for (var j = 0; j < results.length; j += 1) {
                var result = results[j]
                var resultChannelId = String(result.channelId || "")
                if (resultChannelId.length > 0 && !seen[resultChannelId]) {
                    seen[resultChannelId] = true
                    rows.push(result)
                }
            }
        }
        return rows
    }

    function loadedChannelById(channelId) {
        var normalizedChannelId = String(channelId || "")
        for (var i = 0; i < root.channels.length; i += 1) {
            if (String(root.channels[i].channelId || "") === normalizedChannelId) {
                return root.channels[i]
            }
        }
        return ({})
    }

    function resolvedChannelById(channelId) {
        var normalizedChannelId = String(channelId || "")
        if (normalizedChannelId.length === 0) {
            return ({})
        }
        var resolved = root.resolvedChannels[normalizedChannelId] || ({})
        return String(resolved.channelId || "") === normalizedChannelId ? resolved : ({})
    }

    function searchChannelById(channelId) {
        var normalizedChannelId = String(channelId || "")
        var hits = chaftController.messageSearchHits || []
        for (var i = 0; i < hits.length; i += 1) {
            var hit = hits[i]
            if (String(hit.channelId || "") === normalizedChannelId) {
                var name = String(hit.channelName || "").trim()
                return ({
                    channelId: normalizedChannelId,
                    name: name.length > 0 ? name : "Loading",
                    isPrivate: Boolean(hit.channelIsPrivate),
                    unreadCount: 0
                })
            }
        }
        return ({})
    }

    function channelSearchResultById(channelId) {
        var normalizedChannelId = String(channelId || "")
        if (!root.channelSearchReady) {
            return ({})
        }
        var results = chaftController.channelSearchResults || []
        for (var i = 0; i < results.length; i += 1) {
            if (String(results[i].channelId || "") === normalizedChannelId) {
                return results[i]
            }
        }
        return ({})
    }

    function channelById(channelId) {
        var normalizedChannelId = String(channelId || "")
        var loaded = root.loadedChannelById(normalizedChannelId)
        if (String(loaded.channelId || "") === normalizedChannelId) {
            return loaded
        }
        var resolved = root.resolvedChannelById(normalizedChannelId)
        if (String(resolved.channelId || "") === normalizedChannelId) {
            return resolved
        }
        var searchChannel = root.searchChannelById(normalizedChannelId)
        if (String(searchChannel.channelId || "") === normalizedChannelId) {
            return searchChannel
        }
        var channelSearchResult = root.channelSearchResultById(normalizedChannelId)
        if (String(channelSearchResult.channelId || "") === normalizedChannelId) {
            return channelSearchResult
        }
        if (normalizedChannelId.length > 0 && root.channelCount > root.channels.length) {
            return ({ channelId: normalizedChannelId, name: "Loading", isPrivate: false, unreadCount: 0 })
        }
        return root.channels.length > 0
            ? root.channels[0]
            : ({ channelId: "", name: "general", isPrivate: false, unreadCount: 0 })
    }

    function loadedChannelId(channelId) {
        var normalizedChannelId = String(channelId || "")
        return String(root.loadedChannelById(normalizedChannelId).channelId || "") === normalizedChannelId
    }

    function hasChannelId(channelId) {
        var normalizedChannelId = String(channelId || "")
        return normalizedChannelId.length > 0
            && (root.loadedChannelId(normalizedChannelId)
                || String(root.resolvedChannelById(normalizedChannelId).channelId || "") === normalizedChannelId
                || String(root.searchChannelById(normalizedChannelId).channelId || "") === normalizedChannelId
                || String(root.channelSearchResultById(normalizedChannelId).channelId || "") === normalizedChannelId)
    }

    function requestChannelPageForId(channelId) {
        var normalizedChannelId = String(channelId || "")
        if (normalizedChannelId.length === 0
                || root.loadedChannelId(normalizedChannelId)
                || !root.runtimeWorkReady) {
            return false
        }
        if (chaftController.loadChannelPageContaining(normalizedChannelId)) {
            return true
        }
        return chaftController.loadMoreChannels()
    }

    function requestChannelTimelineForId(channelId) {
        var normalizedChannelId = String(channelId || "")
        if (normalizedChannelId.length === 0
                || !root.runtimeWorkReady
                || root.workspaceOperationInFlight
                || root.normalizedSearchQuery.length > 0
                || root.timelineChannelId === normalizedChannelId) {
            return false
        }
        if (chaftController.timelineLoadInFlight) {
            root.controllerIdleWorkPending = true
            return false
        }
        return chaftController.loadChannelTimelineLatest(normalizedChannelId)
    }

    function requestSelectedChannelTimelineIfNeeded() {
        var channelId = String(root.selectedChannel.channelId || root.selectedChannelId || "")
        return root.requestChannelTimelineForId(channelId)
    }

    function scheduleControllerIdleWork() {
        root.controllerIdleWorkPending = true
        if (root.controllerIdleWorkScheduled) {
            return
        }
        root.controllerIdleWorkScheduled = true
        Qt.callLater(function() {
            root.controllerIdleWorkScheduled = false
            if (!root.controllerIdleWorkPending || !root.runtimeWorkReady) {
                return
            }
            if (String(root.pendingEntryDisplayName || "").trim().length > 0
                    && root.localDeviceMembershipReady()) {
                if (root.pendingEntryDisplayNameUpdateInFlight
                        || root.workspaceOperationInFlight) {
                    return
                }
                if (root.applyPendingEntryDisplayName()) {
                    return
                }
            }
            if (root.pendingJoinPeerEndpointTargetsCurrentWorkspace()) {
                if (root.workspaceOperationInFlight) {
                    return
                }
                root.controllerIdleWorkPending = false
                if (!root.pullPendingJoinPeerIfReady()
                        && root.pendingJoinPeerEndpointTargetsCurrentWorkspace()) {
                    root.controllerIdleWorkPending = true
                }
                return
            }
            if (root.workspaceOperationInFlight) {
                return
            }
            root.controllerIdleWorkPending = false
            root.requestSelectedChannelTimelineIfNeeded()
        })
    }

    function ensureSelectedChannelInSnapshot() {
        if (root.channels.length === 0 || root.hasChannelId(root.selectedChannelId)) {
            return false
        }
        if (String(root.selectedChannelId || "").length > 0
                && root.channelCount > root.channels.length
                && root.runtimeWorkReady) {
            root.requestChannelPageForId(root.selectedChannelId)
            return false
        }
        root.selectedChannelId = String(root.channels[0].channelId || "")
        return root.selectedChannelId.length > 0
    }

    function channelNameForId(channelId) {
        var normalizedChannelId = String(channelId || "")
        var loaded = root.loadedChannelById(normalizedChannelId)
        if (String(loaded.channelId || "") === normalizedChannelId) {
            return String(loaded.name || "")
        }
        var resolved = root.resolvedChannelById(normalizedChannelId)
        if (String(resolved.channelId || "") === normalizedChannelId) {
            return String(resolved.name || "")
        }
        var searchChannel = root.searchChannelById(normalizedChannelId)
        if (String(searchChannel.channelId || "") === normalizedChannelId) {
            return String(searchChannel.name || "")
        }
        var channelSearchResult = root.channelSearchResultById(normalizedChannelId)
        if (String(channelSearchResult.channelId || "") === normalizedChannelId) {
            return String(channelSearchResult.name || "")
        }
        return ""
    }

    function searchTimelineItemWithChannelName(item) {
        var row = {}
        var source = item || {}
        for (var key in source) {
            if (Object.prototype.hasOwnProperty.call(source, key)) {
                row[key] = source[key]
            }
        }

        var channelName = root.channelNameForId(row.channelId)
        if (channelName.length > 0) {
            row.channelName = channelName
        }
        return row
    }

    function messageSearchHitCountLabel() {
        var count = Number(chaftController.messageSearchHitCount || 0)
        if (count <= 0) {
            count = root.runtimeSearchTimeline.length
        }
        var suffix = count > 0 && Boolean(chaftController.messageSearchHasMoreHits) ? "+" : ""
        return String(count) + suffix
    }

    function searchStatusText() {
        if (!root.searchHasTerms) {
            return ""
        }
        if (!root.runtimeWorkReady) {
            return root.demoTourActive || chaftController.rawEventStoreMode
                ? "Searching loaded messages and conversations."
                : "Unlock the workspace to search its history."
        }
        if (root.searchResultsPane.searchFailureText.length > 0) {
            return root.searchResultsPane.searchFailureText
        }
        if (!root.indexedSearchHasTerms) {
            return "Showing loaded matches in this room. Workspace search needs letters or numbers."
        }
        if (root.searchResultsLoading) {
            return "Searching local workspace history…"
        }
        var messageCount = root.messageSearchHitCountLabel()
        var conversationCount = root.filteredChannels.length
        return messageCount
            + (messageCount === "1" ? " message" : " messages")
            + " · " + String(conversationCount)
            + (conversationCount === 1 ? " conversation" : " conversations")
    }

    function localDeviceDisplayName() {
        for (var i = 0; i < root.profiles.length; i += 1) {
            if (root.profiles[i].deviceId === chaftController.deviceId) {
                return String(root.profiles[i].displayName || "")
            }
        }
        return ""
    }

    function localDeviceAvatarId() {
        for (var i = 0; i < root.profiles.length; i += 1) {
            if (root.profiles[i].deviceId === chaftController.deviceId) {
                return String(root.profiles[i].avatarId || "")
            }
        }
        return ""
    }

    function localLinkedPersonDisplayName() {
        var localDeviceId = String(chaftController.deviceId || "").trim()
        if (localDeviceId.length === 0) {
            return ""
        }
        var linkedPersonId = ""
        for (var linkIndex = 0;
                linkIndex < root.personDeviceLinks.length;
                linkIndex += 1) {
            var link = root.personDeviceLinks[linkIndex] || ({})
            if (String(link.deviceId || "").trim() !== localDeviceId) {
                continue
            }
            var linkedDisplayName = String(
                link.personDisplayName || "").trim()
            if (linkedDisplayName.length > 0) {
                return linkedDisplayName
            }
            linkedPersonId = String(link.personId || "").trim()
            break
        }
        if (linkedPersonId.length === 0) {
            return ""
        }
        for (var profileIndex = 0;
                profileIndex < root.personProfiles.length;
                profileIndex += 1) {
            var profile = root.personProfiles[profileIndex] || ({})
            if (String(profile.personId || "").trim() === linkedPersonId) {
                return String(profile.displayName || "")
            }
        }
        return ""
    }

    function localLinkedPersonAvatarId() {
        var localDeviceId = String(chaftController.deviceId || "").trim()
        if (localDeviceId.length === 0) {
            return ""
        }
        var linkedPersonId = ""
        for (var linkIndex = 0;
                linkIndex < root.personDeviceLinks.length;
                linkIndex += 1) {
            var link = root.personDeviceLinks[linkIndex] || ({})
            if (String(link.deviceId || "").trim() !== localDeviceId) {
                continue
            }
            var linkedAvatarId = String(
                link.personAvatarId || "").trim()
            if (linkedAvatarId.length > 0) {
                return linkedAvatarId
            }
            linkedPersonId = String(link.personId || "").trim()
            break
        }
        if (linkedPersonId.length === 0) {
            return ""
        }
        for (var profileIndex = 0;
                profileIndex < root.personProfiles.length;
                profileIndex += 1) {
            var profile = root.personProfiles[profileIndex] || ({})
            if (String(profile.personId || "").trim() === linkedPersonId) {
                return String(profile.avatarId || "")
            }
        }
        return ""
    }

    function localDeviceMembershipReady() {
        var localDeviceId = String(chaftController.deviceId || "").trim()
        if (localDeviceId.length === 0) {
            return false
        }
        for (var i = 0; i < root.members.length; i += 1) {
            if (String(root.members[i].deviceId || "").trim() === localDeviceId) {
                return true
            }
        }
        return false
    }

    function pendingEntryDisplayNameConfirmed() {
        var displayName = String(root.pendingEntryDisplayName || "").trim()
        var avatarId = String(root.pendingEntryAvatarId || "").trim()
        if (displayName.length === 0) {
            return false
        }
        var targetWorkspaceId = String(
            root.pendingEntryDisplayNameWorkspaceId || "").trim()
        return (targetWorkspaceId.length === 0
                || root.currentWorkspaceId() === targetWorkspaceId)
            && root.localDeviceDisplayName().trim() === displayName
            && root.localLinkedPersonDisplayName().trim() === displayName
            && (avatarId.length === 0
                || (root.localDeviceAvatarId().trim() === avatarId
                    && root.localLinkedPersonAvatarId().trim() === avatarId))
    }

    function pendingEntryDisplayNameRequestForCurrentWorkspace() {
        var workspaceId = root.currentWorkspaceId()
        if (workspaceId.length === 0) {
            return ({})
        }

        var candidates = []
        var persistedRequests = chaftController.pendingJoinRequests || ({})
        for (var key in persistedRequests) {
            if (!Object.prototype.hasOwnProperty.call(
                    persistedRequests, key)) {
                continue
            }
            var persistedRequest = persistedRequests[key] || ({})
            var requestId = String(
                persistedRequest.requestId || "").trim()
            var displayName = String(
                persistedRequest.displayName || "").trim()
            var avatarId = String(
                persistedRequest.avatarId || "").trim()
            var status = String(
                persistedRequest.status || "").trim()
            if (String(persistedRequest.workspaceId || "").trim()
                        !== workspaceId
                    || (status !== "profile_pending"
                        && status !== "profile_written")
                    || displayName.length === 0
                    || chaftController.deviceDisplayNameValidationError(
                        displayName).length > 0
                    || (avatarId.length > 0
                        && chaftController.avatarIdValidationError(
                            avatarId).length > 0)) {
                continue
            }
            candidates.push({
                key: key,
                requestId: requestId,
                displayName: displayName,
                avatarId: avatarId,
                createdAt: String(persistedRequest.createdAt || ""),
                writeSucceeded: status === "profile_written"
            })
        }
        if (candidates.length === 0) {
            return ({})
        }
        candidates.sort(function(left, right) {
            return String(right.createdAt || "").localeCompare(
                String(left.createdAt || ""))
        })
        var selectedName = candidates[0].displayName
        var selectedAvatarId = candidates[0].avatarId
        for (var candidateIndex = 1;
                candidateIndex < candidates.length;
                candidateIndex += 1) {
            // Concurrent approvals with different identities are ambiguous.
            // Wait for an explicit in-memory import correlation instead of
            // guessing which persisted request should name this device.
            if (candidates[candidateIndex].displayName !== selectedName
                    || candidates[candidateIndex].avatarId
                        !== selectedAvatarId) {
                return ({})
            }
        }
        candidates.sort(function(left, right) {
            if (left.writeSucceeded !== right.writeSucceeded) {
                return left.writeSucceeded ? -1 : 1
            }
            return String(right.createdAt || "").localeCompare(
                String(left.createdAt || ""))
        })
        return candidates[0]
    }

    function persistPendingEntryDisplayNameState(status) {
        var workspaceId = String(
            root.pendingEntryDisplayNameWorkspaceId || "").trim()
        var displayName = String(
            root.pendingEntryDisplayName || "").trim()
        var avatarId = String(
            root.pendingEntryAvatarId || "").trim()
        var requestId = String(
            root.pendingEntryDisplayNameRequestId || "").trim()
        if (workspaceId.length === 0 || displayName.length === 0) {
            return false
        }

        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        var key = String(
            root.pendingEntryDisplayNameRequestKey || "").trim()
        if (key.length === 0 && requestId.length > 0) {
            for (var candidateKey in next) {
                if (Object.prototype.hasOwnProperty.call(next, candidateKey)
                        && String((next[candidateKey] || {}).requestId || "")
                            .trim() === requestId) {
                    key = candidateKey
                    break
                }
            }
        }
        if (key.length === 0) {
            key = requestId.length > 0
                ? requestId
                : "profile:" + workspaceId
        }

        var row = root.copyMap(
            Object.prototype.hasOwnProperty.call(next, key)
                ? next[key]
                : ({}))
        row.workspaceId = workspaceId
        if (root.currentWorkspaceId() === workspaceId) {
            row.workspaceName = String(
                root.workspaceSnapshot.name || row.workspaceName || "").trim()
        }
        row.displayName = displayName
        if (avatarId.length > 0) {
            row.avatarId = avatarId
        } else {
            delete row.avatarId
        }
        row.status = String(status || "profile_pending").trim()
        row.createdAt = String(row.createdAt || (new Date()).toISOString())
        delete row.error
        if (requestId.length > 0) {
            row.requestId = requestId
        } else {
            delete row.requestId
            row.sourceType = "profile_finalization"
        }
        if (String(row.artifact || "").trim().length === 0) {
            row.sourceType = "profile_finalization"
            // The sanitizer requires a non-empty artifact. Persist only a
            // secret-free lifecycle marker; never retain imported credentials
            // or a workspace encryption key for this UI recovery state.
            row.artifact = JSON.stringify({
                kind: "chaft.pending-profile.v1",
                schemaVersion: 1,
                workspaceId: workspaceId
            })
        }
        next[key] = row
        root.pendingEntryDisplayNameRequestKey = key
        return chaftController.storePendingJoinRequests(next)
    }

    function clearPendingEntryDisplayNamePersistence(key, requestId) {
        var normalizedKey = String(key || "").trim()
        var normalizedRequestId = String(requestId || "").trim()
        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        if (normalizedKey.length > 0
                && Object.prototype.hasOwnProperty.call(next, normalizedKey)) {
            delete next[normalizedKey]
            return chaftController.storePendingJoinRequests(next)
        }
        if (normalizedRequestId.length > 0) {
            return root.clearPendingAccessRequestForRequestId(
                normalizedRequestId)
        }
        return false
    }

    function restorePendingEntryDisplayNameFromRequests() {
        var currentWorkspaceId = root.currentWorkspaceId()
        if (!root.runtimeWorkReady || currentWorkspaceId.length === 0) {
            return false
        }
        var pendingWorkspaceId = String(
            root.pendingEntryDisplayNameWorkspaceId || "").trim()
        if (String(root.pendingEntryDisplayName || "").trim().length > 0) {
            if (pendingWorkspaceId !== currentWorkspaceId) {
                if (root.pendingEntryDisplayNameUpdateInFlight
                        || root.pendingEntryDisplayNameRequestKey.length === 0) {
                    return false
                }
                // The old workspace's marker remains durable. Release only
                // its in-memory state so the current workspace can recover its
                // own pending identity; switching back will restore this one.
                root.clearPendingEntryDisplayName()
            } else {
                if (root.pendingEntryDisplayNameRequestKey.length === 0) {
                    var matchingRequest =
                        root.pendingEntryDisplayNameRequestForCurrentWorkspace()
                    if (String(matchingRequest.displayName || "").trim()
                            === String(root.pendingEntryDisplayName || "").trim()
                            && String(matchingRequest.avatarId || "").trim()
                            === String(root.pendingEntryAvatarId || "").trim()) {
                        root.pendingEntryDisplayNameRequestId = String(
                            matchingRequest.requestId || "").trim()
                        root.pendingEntryDisplayNameRequestKey = String(
                            matchingRequest.key || "").trim()
                        root.pendingEntryDisplayNameWriteSucceeded = Boolean(
                            matchingRequest.writeSucceeded)
                    }
                }
                return true
            }
        }

        var request = root.pendingEntryDisplayNameRequestForCurrentWorkspace()
        var displayName = String(request.displayName || "").trim()
        var avatarId = String(request.avatarId || "").trim()
        var requestId = String(request.requestId || "").trim()
        if (displayName.length === 0
                || String(request.key || "").trim().length === 0) {
            return false
        }
        root.pendingEntryDisplayName = displayName
        root.pendingEntryAvatarId = avatarId
        root.pendingEntryDisplayNameWorkspaceId = currentWorkspaceId
        root.pendingEntryDisplayNameRequestId = requestId
        root.pendingEntryDisplayNameRequestKey = String(
            request.key || "").trim()
        root.pendingEntryDisplayNameWriteSucceeded = Boolean(
            request.writeSucceeded)
        root.pendingEntryDisplayNameRetryAttempt = 0
        root.pendingEntryDisplayNameReconcileAttempt = 0
        return true
    }

    function schedulePendingEntryDisplayNameRetry() {
        if (String(root.pendingEntryDisplayName || "").trim().length === 0
                || root.pendingEntryDisplayNameUpdateInFlight
                || root.pendingEntryDisplayNameWriteSucceeded
                || root.pendingEntryDisplayNameRetryAttempt
                    >= root.pendingEntryDisplayNameRetryLimit) {
            return false
        }
        root.pendingEntryDisplayNameRetryAttempt += 1
        root.pendingEntryDisplayNameRetryTimer.interval = Math.min(
            8000,
            500 * Math.pow(2, root.pendingEntryDisplayNameRetryAttempt))
        root.pendingEntryDisplayNameRetryTimer.restart()
        return true
    }

    function schedulePendingEntryDisplayNameReconciliation() {
        if (String(root.pendingEntryDisplayName || "").trim().length === 0
                || !root.pendingEntryDisplayNameWriteSucceeded) {
            return false
        }
        root.pendingEntryDisplayNameReconcileAttempt = Math.min(
            root.pendingEntryDisplayNameReconcileAttempt + 1, 5)
        root.pendingEntryDisplayNameRetryTimer.interval = Math.min(
            8000,
            500 * Math.pow(2,
                root.pendingEntryDisplayNameReconcileAttempt))
        root.pendingEntryDisplayNameRetryTimer.restart()
        return true
    }

    function reconcilePendingEntryDisplayName() {
        if (!root.pendingEntryDisplayNameWriteSucceeded) {
            return root.applyPendingEntryDisplayName()
        }
        if (root.pendingEntryDisplayNameConfirmed()) {
            return root.completePendingEntryDisplayName()
        }
        var targetWorkspaceId = String(
            root.pendingEntryDisplayNameWorkspaceId || "").trim()
        if (!root.runtimeWorkReady
                || targetWorkspaceId.length === 0
                || root.currentWorkspaceId() !== targetWorkspaceId
                || root.workspaceOperationInFlight
                || root.pendingEntryDisplayNameUpdateInFlight) {
            return root.schedulePendingEntryDisplayNameReconciliation()
        }
        if (chaftController.reconcileRuntimeSnapshotIfIdle()) {
            return true
        }
        return root.schedulePendingEntryDisplayNameReconciliation()
    }

    function applyPendingEntryDisplayName() {
        var displayName = String(root.pendingEntryDisplayName || "").trim()
        var avatarId = String(root.pendingEntryAvatarId || "").trim()
        if (displayName.length === 0) {
            return false
        }
        if (!root.runtimeWorkReady || root.currentWorkspaceId().length === 0) {
            return false
        }
        var targetWorkspaceId = String(
            root.pendingEntryDisplayNameWorkspaceId || "").trim()
        if (targetWorkspaceId.length > 0
                && root.currentWorkspaceId() !== targetWorkspaceId) {
            return false
        }
        if (root.pendingEntryDisplayNameConfirmed()) {
            return root.completePendingEntryDisplayName()
        }
        if (root.pendingEntryDisplayNameWriteSucceeded) {
            return root.schedulePendingEntryDisplayNameReconciliation()
        }
        if (!root.localDeviceMembershipReady()
                || root.workspaceOperationInFlight
                || root.pendingEntryDisplayNameUpdateInFlight
                || root.pendingEntryDisplayNameRetryAttempt
                    >= root.pendingEntryDisplayNameRetryLimit) {
            return false
        }

        root.pendingEntryDisplayNameRetryTimer.stop()
        root.pendingEntryDisplayNameUpdateName = displayName
        root.pendingEntryDisplayNameUpdateAvatarId = avatarId
        root.pendingEntryDisplayNameUpdateWorkspaceId =
            root.currentWorkspaceId()
        root.pendingEntryDisplayNameUpdateInFlight = true
        var accepted = avatarId.length > 0
            ? chaftController.updateDeviceProfileWithAvatar(
                displayName, avatarId)
            : chaftController.updateDeviceProfile(displayName)
        if (accepted) {
            return true
        }
        root.pendingEntryDisplayNameUpdateInFlight = false
        root.pendingEntryDisplayNameUpdateName = ""
        root.pendingEntryDisplayNameUpdateAvatarId = ""
        root.pendingEntryDisplayNameUpdateWorkspaceId = ""
        root.schedulePendingEntryDisplayNameRetry()
        return false
    }

    function handleDeviceProfileUpdateFinished(workspaceId, displayName,
                                               success, message) {
        var completedWorkspaceId = String(workspaceId || "").trim()
        var completedDisplayName = String(displayName || "").trim()
        if (!root.pendingEntryDisplayNameUpdateInFlight
                || completedWorkspaceId
                    !== root.pendingEntryDisplayNameUpdateWorkspaceId
                || completedDisplayName
                    !== root.pendingEntryDisplayNameUpdateName) {
            return
        }

        root.pendingEntryDisplayNameUpdateInFlight = false
        root.pendingEntryDisplayNameUpdateName = ""
        root.pendingEntryDisplayNameUpdateAvatarId = ""
        root.pendingEntryDisplayNameUpdateWorkspaceId = ""
        if (String(root.pendingEntryDisplayName || "").trim().length === 0) {
            root.scheduleControllerIdleWork()
            return
        }
        if (root.pendingEntryDisplayNameConfirmed()) {
            var confirmedRequestId = String(
                root.pendingEntryDisplayNameRequestId || "").trim()
            var confirmedRequestKey = String(
                root.pendingEntryDisplayNameRequestKey || "").trim()
            root.clearPendingEntryDisplayName()
            root.clearPendingEntryDisplayNamePersistence(
                confirmedRequestKey, confirmedRequestId)
            root.scheduleControllerIdleWork()
            return
        }
        if (success) {
            // The signed event was appended. From this point onward, only
            // reconcile snapshots; repeating updateDeviceProfile would append
            // duplicate profile events when UI refresh is merely delayed.
            root.pendingEntryDisplayNameWriteSucceeded = true
            root.pendingEntryDisplayNameRetryAttempt = 0
            root.pendingEntryDisplayNameReconcileAttempt = 0
            root.persistPendingEntryDisplayNameState("profile_written")
            root.schedulePendingEntryDisplayNameReconciliation()
        } else {
            root.schedulePendingEntryDisplayNameRetry()
        }
    }

    function completePendingEntryDisplayName() {
        if (!root.pendingEntryDisplayNameConfirmed()) {
            return false
        }
        var requestId = String(
            root.pendingEntryDisplayNameRequestId || "").trim()
        var requestKey = String(
            root.pendingEntryDisplayNameRequestKey || "").trim()
        root.clearPendingEntryDisplayName()
        root.clearPendingEntryDisplayNamePersistence(requestKey, requestId)
        return true
    }

    function clearPendingEntryDisplayName() {
        root.pendingEntryDisplayName = ""
        root.pendingEntryAvatarId = ""
        root.pendingEntryDisplayNameWorkspaceId = ""
        root.pendingEntryDisplayNameRequestId = ""
        root.pendingEntryDisplayNameRequestKey = ""
        root.pendingEntryDisplayNameUpdateInFlight = false
        root.pendingEntryDisplayNameUpdateName = ""
        root.pendingEntryDisplayNameUpdateAvatarId = ""
        root.pendingEntryDisplayNameUpdateWorkspaceId = ""
        root.pendingEntryDisplayNameWriteSucceeded = false
        root.pendingEntryDisplayNameRetryAttempt = 0
        root.pendingEntryDisplayNameReconcileAttempt = 0
        root.pendingEntryDisplayNameRetryTimer.stop()
    }

    function memberLabel(member) {
        var displayName = String(member.displayName || "").trim()
        if (displayName.length > 0) {
            return displayName
        }
        var deviceId = String(member.deviceId || "")
        return root.unnamedPersonLabel(deviceId)
    }

    function unnamedPersonLabel(deviceId) {
        return "Unnamed teammate"
    }

    function memberInitial(member) {
        var label = root.memberLabel(member)
        return label.length > 0 ? label.slice(0, 1).toUpperCase() : "?"
    }

    function normalizedRole(role) {
        return String(role || "").trim().toLowerCase()
    }

    function normalizedWorkspaceAccessPolicy(policy) {
        var normalized = String(policy || "").trim().toLowerCase()
        if (normalized === "request_access" || normalized === "discoverable") {
            return normalized
        }
        return "invite_only"
    }

    function workspaceAccessPolicyLabel(policy) {
        switch (root.normalizedWorkspaceAccessPolicy(policy)) {
        case "request_access":
            return "People can request access"
        case "discoverable":
            return "Discoverable not live"
        case "invite_only":
        default:
            return "Invite only"
        }
    }

    function workspaceAccessPolicyDescription(policy) {
        switch (root.normalizedWorkspaceAccessPolicy(policy)) {
        case "request_access":
            return "New people can send a request for an owner or admin to approve."
        case "discoverable":
            return "Discovery is not live yet. Use request links or direct invites for now."
        case "invite_only":
        default:
            return "Only people with an invite from an owner or admin can join."
        }
    }

    function workspaceAccessPolicyAllowsRequests(policy) {
        var normalized = root.normalizedWorkspaceAccessPolicy(policy)
        return normalized === "request_access" || normalized === "discoverable"
    }

    function roleLabel(role) {
        switch (root.normalizedRole(role)) {
        case "owner":
            return "Owner"
        case "admin":
            return "Admin"
        case "guest":
            return "Guest"
        case "member":
        default:
            return "Member"
        }
    }

    function roleDescription(role) {
        switch (root.normalizedRole(role)) {
        case "owner":
            return "Owners can manage the workspace, invites, access, and security-critical settings."
        case "admin":
            return "Admins can invite people, manage access, and help keep the workspace reachable."
        case "guest":
            return "Guests can read and send messages only in spaces they are allowed to access."
        case "member":
        default:
            return "Members can join conversations and create regular rooms, but cannot manage workspace access."
        }
    }

    function localMember() {
        var localDeviceId = String(chaftController.deviceId || "")
        if (localDeviceId.length === 0) {
            return null
        }
        for (var i = 0; i < root.members.length; i += 1) {
            if (String(root.members[i].deviceId || "") === localDeviceId) {
                return root.members[i]
            }
        }
        return null
    }

    function localRole() {
        var member = root.localMember()
        return member === null ? "" : root.normalizedRole(member.role)
    }

    function canManageWorkspaceAccess() {
        var role = root.localRole()
        return role === "owner" || role === "admin"
    }

    function canManageWorkspaceOwners() {
        return root.localRole() === "owner"
    }

    function workspaceAccessUnavailableReason() {
        if (!root.runtimeWorkReady) {
            return "Open a workspace before changing access."
        }
        var role = root.localRole()
        if (role.length === 0) {
            return "Your role is still loading."
        }
        return "Only owners and admins can invite people or change workspace access."
    }

    function memberRoleOptions(member) {
        var options = []
        var role = root.normalizedRole(member ? member.role : "")
        if (root.canManageWorkspaceOwners()) {
            if (role === "owner") {
                options.push({ label: "Owner", role: "owner" })
            }
            options.push({ label: "Admin", role: "admin" })
        }
        if (role !== "owner" && (role !== "admin" || root.canManageWorkspaceOwners())) {
            options.push({ label: "Member", role: "member" })
            options.push({ label: "Guest", role: "guest" })
        }
        return options
    }

    function canChangeMemberRole(member) {
        if (!root.runtimeWorkReady || !root.canManageWorkspaceAccess() || member === null) {
            return false
        }
        var deviceId = String(member.deviceId || "")
        if (deviceId.length === 0 || deviceId === String(chaftController.deviceId || "")) {
            return false
        }
        var role = root.normalizedRole(member.role)
        return (role !== "owner" && role !== "admin") || root.canManageWorkspaceOwners()
    }

    function memberRoleUnavailableReason(member) {
        if (!root.runtimeWorkReady) {
            return "Open a workspace before changing roles."
        }
        if (!root.canManageWorkspaceAccess()) {
            return root.workspaceAccessUnavailableReason()
        }
        if (member !== null
                && String(member.deviceId || "") === String(chaftController.deviceId || "")) {
            return "You cannot change your own role here."
        }
        if (member !== null) {
            var role = root.normalizedRole(member.role)
            if ((role === "owner" || role === "admin")
                    && !root.canManageWorkspaceOwners()) {
                return "Only an owner can change admin or owner roles."
            }
        }
        return "Choose a different role first."
    }

    function canRemoveMember(member) {
        if (!root.runtimeWorkReady || !root.canManageWorkspaceAccess() || member === null) {
            return false
        }
        var deviceId = String(member.deviceId || "")
        if (deviceId.length === 0 || deviceId === String(chaftController.deviceId || "")) {
            return false
        }
        var role = root.normalizedRole(member.role)
        return (role !== "owner" && role !== "admin") || root.canManageWorkspaceOwners()
    }

    function memberRemovalUnavailableReason(member) {
        if (!root.runtimeWorkReady) {
            return "Open a workspace before removing a device."
        }
        if (!root.canManageWorkspaceAccess()) {
            return root.workspaceAccessUnavailableReason()
        }
        if (member !== null
                && String(member.deviceId || "") === String(chaftController.deviceId || "")) {
            return "You cannot remove this device here."
        }
        if (member !== null) {
            var role = root.normalizedRole(member.role)
            if ((role === "owner" || role === "admin")
                    && !root.canManageWorkspaceOwners()) {
                return "Only an owner can remove devices with admin or owner access."
            }
        }
        return "This device cannot be removed right now."
    }

    function confirmMemberRemoval(deviceId, displayLabel, directoryMember, expectedMembershipEventId) {
        var normalizedDeviceId = String(deviceId || "").trim()
        var workspaceId = root.currentWorkspaceId()
        var member = root.members.find(function(row) {
            return String(row.deviceId || "") === normalizedDeviceId
        })
        if (!member && directoryMember && directoryMember.deviceId === normalizedDeviceId) {
            member = directoryMember
        }
        if (workspaceId.length === 0 || !member || !root.canRemoveMember(member)
                || (expectedMembershipEventId && member.membershipEventId !== expectedMembershipEventId)) {
            return false
        }
        var label = String(displayLabel || "").trim() || "Unnamed teammate"
        var workspace = String(root.workspaceSnapshot.name || "this workspace").trim()
        root.confirmDialog.ask(
            "Remove device from " + workspace + "?",
            label + " · Device " + root.shortDeviceId(normalizedDeviceId)
                + "\n\nAccess is managed separately for each device. "
                + "New messages are protected from this device after the access refresh completes.",
            "Remove device",
            "remove-member:" + encodeURIComponent(workspaceId)
                + "::" + encodeURIComponent(normalizedDeviceId)
                + (expectedMembershipEventId ? "::" + encodeURIComponent(expectedMembershipEventId) : ""),
            true)
        return true
    }
}
