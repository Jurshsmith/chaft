import QtQuick
import QtQuick.Window
import Chaft

QtObject {
    id: statusLogicRoot
    required property var root
    property int composerDraftRevision: 0
    property Connections composerDraftSaveConnection: Connections {
        target: typeof chaftController !== "undefined" ? chaftController : null
        ignoreUnknownSignals: true
        function onComposerDraftSaveFinished(revision, success) {
            statusLogicRoot.finishComposerDraftSave(revision, success)
        }
    }
    readonly property bool hasRuntimeController: typeof chaftController !== "undefined"
    readonly property bool runtimeAccessReady: hasRuntimeController
        && !chaftController.runtimeLocked && !chaftController.runtimeUnlockRequired
        && !chaftController.rawEventStoreMode
    readonly property bool workspaceDeleted: hasRuntimeController && !root.demoTourActive
        && workspaceIsDeleted(chaftController.selectedWorkspaceId)
    readonly property bool workspaceTransportReady: runtimeAccessReady
        && chaftController.hasRuntimeWorkspace === true
    readonly property bool runtimeWorkReady: workspaceTransportReady && !workspaceDeleted
    readonly property bool hasWorkspaceContent: root.demoTourActive === true || (hasRuntimeController
        && ((chaftController.hasRuntimeWorkspace === true && !workspaceDeleted)
            || chaftController.rawEventStoreMode === true))
    property var pendingNotificationTarget: null
    property var directMessageAttempt: ({})
    property var roomMembershipAttempts: ({})
    property Connections roomMembershipConnection: Connections {
        target: statusLogicRoot.hasRuntimeController ? chaftController : null
        ignoreUnknownSignals: true
        function onDirectMessageOpenFinished(workspaceId, deviceId, channelId, outcome) {
            statusLogicRoot.finishDirectMessage(workspaceId, deviceId, channelId, outcome)
        }
        function onRoomMembershipChangeFinished(workspaceId, channelId, deviceId, adding, outcome) {
            statusLogicRoot.finishRoomMembership(workspaceId, channelId, deviceId, adding, outcome)
        }
    }
    readonly property var selectedRoomMembershipChanges: Object.values(roomMembershipAttempts).filter(function(change) {
        return change.workspaceId === root.currentWorkspaceId() && change.channelId === root.selectedChannelKey
    })
    readonly property bool roomMembershipApplying: selectedRoomMembershipChanges.some(function(change) {
        return change.outcome === "applying"
    })
    readonly property double demoTime: Date.now()
    readonly property var demoWorkspaceSnapshot: ({
        workspaceId: "demo-workspace",
        name: "Studio Workspace",
        accessPolicy: "invite_only",
        channels: [
            { channelId: "demo-launch", name: "launch", topic: "A shared space for the next release", unreadCount: 0, isPrivate: false },
            { channelId: "demo-design", name: "design", topic: "Notes from the design team", unreadCount: 0, isPrivate: false }
        ],
        timeline: [
            demoMessage("1", "demo-launch", "mira", "Mira Chen", 360, "The first build is ready for a quiet walkthrough. Leave any questions here."),
            demoMessage("2", "demo-launch", "joy", "Joy Okafor", 344, "I’ll check the welcome flow on my Mac and share what I find."),
            demoMessage("3", "demo-launch", "mira", "Mira Chen", 337, "Thank you. We can review it together before we send the invite."),
            demoMessage("4", "demo-design", "sam", "Sam Rivera", 290, "The updated room layout is ready for review. Take a look when you have a moment.")
        ]
    })
    property Timer notificationOpenTimer: Timer {
        interval: 300
        repeat: true
        running: statusLogicRoot.pendingNotificationTarget !== null
        onTriggered: statusLogicRoot.openPendingNotificationTarget()
    }

    function channelAccessHistoryToggleText(limit, expanded) {
        var rows = root.selectedChannelAccessHistory || []
        if (expanded) {
            return "Show less"
        }
        return "Show all " + String(rows.length)
    }

    function channelAccessHistoryActorText(row) {
        var actor = String((row || {}).actorDisplayName || "").trim()
        if (actor.length === 0) {
            var deviceId = String((row || {}).actorDeviceId || "").trim()
            actor = deviceId.length > 0 ? root.unnamedPersonLabel(deviceId) : "Unknown"
        }
        var time = root.physicalMsTimeLabel((row || {}).physicalMs)
        return time.length > 0 ? "By " + actor + " - " + time : "By " + actor
    }

    function privateChannelGrantCandidates() {
        if (!root.selectedChannelPrivate || root.selectedChannelDirectMessage) {
            return []
        }
        var rows = []
        var existing = root.selectedChannelMemberDeviceIds || []
        for (var i = 0; i < root.members.length; i += 1) {
            var member = root.members[i]
            var deviceId = String(member.deviceId || "").trim()
            if (deviceId.length > 0 && !root.deviceIdListContains(existing, deviceId)) {
                rows.push(root.memberAccessRow(member, deviceId))
            }
        }
        for (var j = 0; j < rows.length; j += 1) {
            if (String(rows[j].supportLabel || "").length > 0) {
                rows[j].grantDisplayLabel = "Unnamed teammate · " + rows[j].deviceId.slice(-8)
            }
        }
        return rows
    }

    function peopleCountLabel(count) {
        var parsed = Number(count || 0)
        var value = (!isNaN(parsed) && parsed >= 0) ? Math.floor(parsed) : 0
        return String(value) + " " + (value === 1 ? "person" : "people")
    }

    function humanList(labels) {
        var rows = labels || []
        if (rows.length === 0) {
            return ""
        }
        if (rows.length === 1) {
            return String(rows[0] || "")
        }
        if (rows.length === 2) {
            return String(rows[0] || "") + " and " + String(rows[1] || "")
        }
        return String(rows.slice(0, rows.length - 1).join(", "))
            + ", and "
            + String(rows[rows.length - 1] || "")
    }

    function privateRoomAccessMemberLabels(limit, includeLocal) {
        var rows = root.selectedChannelAccessMembers || []
        var labels = []
        var max = Number(limit || 0)
        var localDeviceId = String(chaftController.deviceId || "").trim()
        for (var i = 0; i < rows.length; i += 1) {
            var row = rows[i] || ({})
            var deviceId = String(row.deviceId || "").trim()
            if (!includeLocal && deviceId.length > 0 && deviceId === localDeviceId) {
                continue
            }
            var label = String(row.displayLabel || "").trim()
            if (label.length === 0 && deviceId.length > 0) {
                label = root.unnamedPersonLabel(deviceId)
            }
            if (label.length === 0) {
                continue
            }
            labels.push(label)
            if (max > 0 && labels.length >= max) {
                break
            }
        }
        return labels
    }

    function privateRoomAccessPeopleText() {
        var rows = root.selectedChannelAccessMembers || []
        var labels = []
        var localDeviceId = String(chaftController.deviceId || "").trim()
        for (var i = 0; i < rows.length; i += 1) {
            var row = rows[i] || ({})
            var deviceId = String(row.deviceId || "").trim()
            var label = String(row.displayLabel || "").trim()
            if (label.length === 0 && deviceId.length > 0) {
                label = root.unnamedPersonLabel(deviceId)
            }
            if (label.length === 0) {
                continue
            }
            if (deviceId.length > 0 && deviceId === localDeviceId) {
                label += " (you)"
            }
            var role = String(row.roleLabel || "").trim()
            if (role.length > 0) {
                label += " - " + role
            }
            labels.push(label)
        }
        return labels.length > 0
            ? labels.join(", ")
            : "No room members are listed in this snapshot."
    }

    function selectedChannelPeopleSummary() {
        var count = root.selectedChannelMemberCount
        if (root.selectedChannelDirectMessage) {
            return root.peopleCountLabel(count) + " in this conversation"
        }
        if (root.selectedChannelPrivate) {
            return root.peopleCountLabel(count) + " can read this private room"
        }
        if (count === 1) {
            return "1 person in the workspace can read this room"
        }
        return "All " + root.peopleCountLabel(count) + " in the workspace can read this room"
    }

    function selectedConversationNoun() {
        return root.selectedChannelDirectMessage ? "conversation" : "room"
    }

    function selectedMuteAccessibleName() {
        return (root.selectedChannelMuted ? "Unmute " : "Mute ")
            + root.selectedConversationNoun()
    }

    function selectedMuteTooltip() {
        if (root.selectedChannelMuted) {
            return "Let this " + root.selectedConversationNoun()
                + " count toward notifications again"
        }
        return root.selectedChannelDirectMessage
            ? "Keep unread in this conversation quiet"
            : "Keep unread here quiet"
    }

    function selectedTimelineEmptyText() {
        var name = String(root.selectedChannelDisplayName || "").trim()
        if (root.normalizedSearchQuery.length > 0) {
            return root.selectedChannelDirectMessage && name.length > 0
                ? "No matching messages with " + name
                : "No matching messages"
        }
        if (root.selectedChannelDirectMessage) {
            return name.length > 0
                ? "No messages with " + name + " yet"
                : "No messages in this conversation yet"
        }
        if (root.selectedChannelPrivate) {
            return "No messages in this private room yet"
        }
        if (root.selectedChannelArchived) {
            return "No messages in this archived room yet"
        }
        return "No messages in this room yet"
    }

    function privateRoomKeyRefreshText() {
        if (root.canManageWorkspaceAccess()) {
            return "Use after adding or removing access."
        }
        return "Admins can protect new messages after access changes."
    }

    function privateRoomKeyRefreshUnavailableReason() {
        if (!root.runtimeWorkReady) {
            return "Open a workspace to protect new messages."
        }
        if (!root.canManageWorkspaceAccess()) {
            return root.workspaceAccessUnavailableReason()
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current access change first."
        }
        if (root.selectedChannelKey.length === 0) {
            return "Choose a room first."
        }
        return "Protect new messages in this private room."
    }

    function confirmRefreshSelectedPrivateRoomKey() {
        if (!root.selectedChannelCanRefreshKey) {
            return false
        }
        var workspace = String(root.workspaceSnapshot.name || "this workspace")
        var roomLabel = "#" + root.selectedChannelDisplayName
        root.confirmDialog.ask(
            "Protect new messages in " + roomLabel + "?",
            "Refresh access for " + roomLabel + " in " + workspace
                + ". People with room access may need to sync this change before reading new messages.",
            "Refresh access",
            "rotate-channel-key:" + encodeURIComponent(root.currentWorkspaceId())
                + "::" + encodeURIComponent(root.selectedChannelKey),
            true)
        return true
    }

    function grantSelectedPrivateRoomAccess(comboBox) {
        if (!root.runtimeWorkReady || !root.canManageWorkspaceAccess()
                || root.selectedChannelKey.length === 0) {
            return false
        }
        var candidates = root.selectedChannelGrantCandidates || []
        var index = comboBox ? comboBox.currentIndex : 0
        if (index < 0 || index >= candidates.length) {
            return false
        }
        var candidate = candidates[index]
        var deviceId = String(candidate.deviceId || "").trim()
        if (deviceId.length > 0 && String(candidate.supportLabel || "").length > 0) {
            root.confirmDialog.ask(
                "Add an unnamed device?",
                "Device " + root.shortDeviceId(deviceId) + " will receive access to #"
                    + root.selectedChannelDisplayName + " in "
                    + String(root.workspaceSnapshot.name || "this workspace")
                    + ". Verify the full device code with your teammate before continuing.",
                "Add device",
                "grant-unnamed-channel-device:" + encodeURIComponent(root.currentWorkspaceId())
                    + "::" + encodeURIComponent(root.selectedChannelKey)
                    + "::" + encodeURIComponent(deviceId),
                false)
            return true
        }
        return submitRoomMembership(root.currentWorkspaceId(), root.selectedChannelKey, deviceId, true)
    }

    function roomMembershipKey(workspaceId, channelId, deviceId) {
        return JSON.stringify([workspaceId, channelId, deviceId])
    }

    function submitRoomMembership(workspaceId, channelId, deviceId, adding) {
        if (!root.runtimeWorkReady || workspaceId !== root.currentWorkspaceId()
                || channelId !== root.selectedChannelKey || !channelId || !deviceId) {
            root.toastHost.show("info", "Open the original room to change its access.")
            return false
        }
        if (roomMembershipApplying) return false
        var leaving = !adding && deviceId === chaftController.deviceId
        var eligible = leaving ? root.selectedChannelCanLeave
            : root.canManageWorkspaceAccess() && (adding
                ? root.selectedChannelGrantCandidates : root.selectedChannelAccessMembers).some(function(person) {
                    return person.deviceId === deviceId
                })
        if (!eligible) {
            root.toastHost.show("info", "This room access change is no longer available. Review the current access list.")
            return false
        }
        var people = adding ? root.selectedChannelGrantCandidates : root.selectedChannelAccessMembers
        var person = people.find(function(row) { return row.deviceId === deviceId }) || ({})
        var key = roomMembershipKey(workspaceId, channelId, deviceId)
        var next = Object.assign({}, roomMembershipAttempts)
        next[key] = {workspaceId: workspaceId, channelId: channelId, deviceId: deviceId, adding: adding,
            leaving: leaving, name: String(person.displayLabel || root.unnamedPersonLabel(deviceId)),
            roomName: root.selectedChannelDisplayName, outcome: "applying"}
        roomMembershipAttempts = next
        var started = adding ? chaftController.addChannelMember(channelId, deviceId)
            : chaftController.removeChannelMember(channelId, deviceId)
        if (!started) finishRoomMembership(workspaceId, channelId, deviceId, adding, "failed")
        return started
    }

    function finishRoomMembership(workspaceId, channelId, deviceId, adding, outcome) {
        var key = roomMembershipKey(workspaceId, channelId, deviceId)
        var change = roomMembershipAttempts[key]
        if (!change || change.adding !== adding || change.outcome === "failed") return
        var next = Object.assign({}, roomMembershipAttempts)
        if (outcome === "saved") {
            delete next[key]
            if (workspaceId === root.currentWorkspaceId()) {
                var text = adding ? "Secure access prepared for " + change.name + "."
                    : change.leaving ? "You left #" + change.roomName + "."
                    : "Removed " + change.name + " from #" + change.roomName + "."
                root.toastHost.show("info", text)
            }
        } else {
            next[key] = Object.assign({}, change, {outcome: outcome})
        }
        roomMembershipAttempts = next
    }

    function roomMembershipMessage(change) {
        if (change.leaving) return change.outcome === "applying" ? "Leaving this room…" : "Couldn’t leave this room."
        if (change.outcome === "applying") return (change.adding ? "Adding " : "Removing ") + change.name + "…"
        if (change.outcome === "provisioning_failed") return change.name
            + " was added. Chaft couldn’t prepare secure message access. Ask them to open Chaft, then check for updates."
        if (change.outcome === "pending") return change.name
            + " was added. Secure message access is preparing. Ask them to keep Chaft open."
        return change.adding ? "Couldn’t add " + change.name + " to this room."
            : "Couldn’t remove " + change.name + " from this room."
    }

    function confirmedRoomMembership(payload, adding) {
        var ids = payload.split("::").map(decodeURIComponent)
        if (ids.length === (adding === null ? 2 : 3)) {
            return submitRoomMembership(ids[0], ids[1], adding === null ? chaftController.deviceId : ids[2], adding === true)
        }
        return false
    }

    function confirmRevokeSelectedChannelMember(deviceId, displayLabel) {
        var normalizedDeviceId = String(deviceId || "").trim()
        if (normalizedDeviceId.length === 0 || root.selectedChannelKey.length === 0) {
            return false
        }
        var label = String(displayLabel || "").trim()
        if (label.length === 0) {
            label = "this person"
        }
        root.confirmDialog.ask(
            "Remove private-room access",
            "Remove " + label + " from this private room? New messages here will be protected from them after the access refresh completes.",
            "Remove",
            "revoke-channel-member:" + encodeURIComponent(root.currentWorkspaceId())
                + "::" + encodeURIComponent(root.selectedChannelKey) + "::" + encodeURIComponent(normalizedDeviceId),
            true)
        return true
    }

    function toggleSelectedChannelMuted() {
        if (!root.runtimeWorkReady || root.selectedChannelKey.length === 0) {
            return false
        }
        return chaftController.setChannelMuted(
            root.currentWorkspaceId(),
            root.selectedChannelKey,
            !root.selectedChannelMuted)
    }

    function toggleSelectedChannelArchived() {
        if (!root.selectedChannelCanArchive) {
            return false
        }
        var archive = !root.selectedChannelArchived
        var room = "#" + root.selectedChannelDisplayName
        root.confirmDialog.ask(
            (archive ? "Archive " : "Restore ") + room + "?",
            archive ? "This moves " + room + " to Archived for workspace members. You can read its history and restore it from there."
                : "This returns " + room + " to Rooms for workspace members.",
            archive ? "Archive room" : "Restore room",
            "archive-room:" + encodeURIComponent(root.currentWorkspaceId()) + "::"
                + encodeURIComponent(root.selectedChannelKey) + "::" + String(archive),
            archive)
        return true
    }

    function confirmLeaveSelectedPrivateRoom() {
        if (!root.selectedChannelCanLeave) {
            return false
        }
        root.confirmDialog.ask(
            "Leave room",
            "Leave this private room? It will disappear from your sidebar on this device. Ask an admin to add you again if you need access later.",
            "Leave",
            "leave-private-room:" + encodeURIComponent(root.currentWorkspaceId())
                + "::" + encodeURIComponent(root.selectedChannelKey),
            true)
        return true
    }

    function composerDraftKey(workspaceId, channelId) {
        var normalizedWorkspaceId = String(workspaceId || "")
        var normalizedChannelId = String(channelId || "")
        return normalizedWorkspaceId.length > 0 && normalizedChannelId.length > 0
            ? normalizedWorkspaceId + "::" + normalizedChannelId
            : ""
    }

    function selectedComposerDraftKey() {
        return root.composerDraftKey(root.currentWorkspaceId(), root.selectedChannel.channelId)
    }

    function draftTextForChannel(channelId) {
        var key = root.composerDraftKey(root.currentWorkspaceId(), channelId)
        return key.length > 0 ? String(root.composerDrafts[key] || "") : ""
    }

    function draftPreviewForChannel(channelId) {
        var draft = root.draftTextForChannel(channelId).replace(/\s+/g, " ").trim()
        if (draft.length === 0) {
            return ""
        }
        return "Draft: " + (draft.length > 46 ? draft.slice(0, 43) + "..." : draft)
    }

    function channelSidebarLabel(channel) {
        var draft = root.draftPreviewForChannel(channel.channelId)
        return draft.length > 0 ? draft : root.channelActivityLabel(channel)
    }

    function channelIsDirectMessage(channel) {
        var row = channel || {}
        return row.isPrivate === true && (row.directMessage === true || row.personalNotes === true)
    }

    function channelDisplayName(channel) {
        var row = channel || {}
        var name = String(row.name || "").trim()
        if (!root.channelIsDirectMessage(row)) {
            return name.length > 0 ? name : "general"
        }
        var participantLabel = root.directMessageParticipantLabel(row)
        if (participantLabel.length > 0) {
            return participantLabel
        }
        if (name.toLowerCase().indexOf("dm-") !== 0) {
            if (name.length > 0) {
                return name
            }
            var fallbackDeviceLabel = root.directMessageParticipantDeviceLabel(row)
            return fallbackDeviceLabel.length > 0 ? fallbackDeviceLabel : "Direct message"
        }
        var label = name.slice(3).replace(/-/g, " ").trim()
        if (label.length > 0) {
            return root.titleCaseLabel(label)
        }
        var deviceLabel = root.directMessageParticipantDeviceLabel(row)
        return deviceLabel.length > 0 ? deviceLabel : "Direct message"
    }

    function directMessageParticipantLabel(channel) {
        var ids = root.channelDirectMessageParticipantDeviceIds(channel)
        var localDeviceId = String(chaftController.deviceId || "").trim()
        var fallbackDeviceId = ""
        for (var i = 0; i < ids.length; i += 1) {
            var deviceId = String(ids[i] || "").trim()
            if (deviceId.length === 0) {
                continue
            }
            if (deviceId !== localDeviceId) {
                var member = root.memberByDeviceId(deviceId)
                if (member !== null) {
                    var displayName = String(member.displayName || "").trim()
                    if (displayName.length > 0) {
                        var sameName = root.members.some(function(other) {
                            return String(other.deviceId || "") !== deviceId
                                && String(other.displayName || "").trim().toLowerCase() === displayName.toLowerCase()
                        })
                        return sameName ? displayName + " · " + deviceId.slice(-8) : displayName
                    }
                }
                return ""
            }
            fallbackDeviceId = deviceId
        }
        if (ids.length === 1 && fallbackDeviceId.length > 0) {
            return "You"
        }
        return ""
    }

    function directMessageParticipantDeviceLabel(channel) {
        var ids = root.channelDirectMessageParticipantDeviceIds(channel)
        var localDeviceId = String(chaftController.deviceId || "").trim()
        for (var i = 0; i < ids.length; i += 1) {
            var deviceId = String(ids[i] || "").trim()
            if (deviceId.length > 0 && deviceId !== localDeviceId) {
                return root.unnamedPersonLabel(deviceId)
            }
        }
        return ""
    }

    function startDirectMessage(deviceId, displayLabel, source) {
        var normalizedDeviceId = String(deviceId || "").trim()
        var localDeviceId = String(chaftController.deviceId || "").trim()
        var normalizedDisplayLabel = normalizedDeviceId.length > 0
                && normalizedDeviceId === localDeviceId
            ? "You"
            : displayLabel
        var existing = root.existingDirectMessageChannel(normalizedDeviceId)
        if (String(existing.channelId || "").length > 0) {
            return root.selectChannelId(existing.channelId, true)
        }
        if (directMessageAttempt.outcome === "opening") return false
        var workspaceId = root.currentWorkspaceId()
        directMessageAttempt = {workspaceId: workspaceId, deviceId: normalizedDeviceId,
            label: normalizedDisplayLabel, source: source || "", outcome: "opening"}
        if (root.runtimeWorkReady && !root.workspaceOperationInFlight
                && chaftController.createDirectMessage(normalizedDeviceId, normalizedDisplayLabel)) {
            return true
        }
        finishDirectMessage(workspaceId, normalizedDeviceId, "", "failed")
        return false
    }

    function finishDirectMessage(workspaceId, deviceId, channelId, outcome) {
        var attempt = directMessageAttempt
        if (attempt.outcome !== "opening" || workspaceId !== attempt.workspaceId || deviceId !== attempt.deviceId) return
        if (outcome === "saved" && workspaceId === root.currentWorkspaceId() && root.runtimeWorkReady
                && (attempt.source === "" || (attempt.source === "people" && root.peopleAccessDestination)
                    || (attempt.source === "palette" && root.commandPalette.visible
                        && root.commandPalette.directMessageTarget.deviceId === deviceId))
                && root.selectChannelId(channelId, true)) {
            directMessageAttempt = Object.assign({}, attempt, {outcome: "opened"})
        } else {
            directMessageAttempt = Object.assign({}, attempt, {outcome: outcome, channelId: channelId})
        }
    }

    function retryDirectMessage(attempt) {
        if (attempt.workspaceId !== root.currentWorkspaceId()) return false
        return attempt.outcome === "saved" ? root.selectChannelId(attempt.channelId, true)
            : root.startDirectMessage(attempt.deviceId, attempt.label, attempt.source)
    }

    function titleCaseLabel(label) {
        return String(label || "").split(/\s+/).filter(function(part) {
            return part.length > 0
        }).map(function(part) {
            return part.slice(0, 1).toUpperCase() + part.slice(1)
        }).join(" ")
    }

    function existingDirectMessageChannel(deviceId) {
        var localDeviceId = String(chaftController.deviceId || "").trim()
        var targetDeviceId = String(deviceId || "").trim()
        if (localDeviceId.length === 0 || targetDeviceId.length === 0) {
            return ({})
        }
        var source = root.channels || []
        for (var i = 0; i < source.length; i += 1) {
            var channel = source[i] || {}
            if (!root.channelIsDirectMessage(channel)) {
                continue
            }
            var participantIds = root.channelDirectMessageParticipantDeviceIds(channel)
            var memberIds = root.channelMemberDeviceIds(channel)
            var selfChat = targetDeviceId === localDeviceId
            var expectedCount = selfChat ? 1 : 2
            if ((selfChat ? channel.personalNotes === true : channel.directMessage === true)
                    && participantIds.length === expectedCount
                    && memberIds.length === expectedCount
                    && participantIds.indexOf(localDeviceId) !== -1
                    && participantIds.indexOf(targetDeviceId) !== -1
                    && memberIds.indexOf(localDeviceId) !== -1
                    && memberIds.indexOf(targetDeviceId) !== -1) {
                return channel
            }
        }
        return ({})
    }

    function syncStatusColor(status) {
        var normalized = String(status || "").toLowerCase()
        if (normalized.indexOf("failed") !== -1 || normalized.indexOf("error") !== -1
                || normalized.indexOf("rejected") !== -1 || normalized.indexOf("suspect") !== -1
                || normalized.indexOf("invalid") !== -1) {
            return Tokens.warningText
        }
        if (normalized.indexOf("synced") !== -1 || normalized.indexOf("published") !== -1
                || normalized.indexOf("backed up") !== -1 || normalized.indexOf("complete") !== -1
                || normalized.indexOf("verified") !== -1 || normalized.indexOf("fetched") !== -1
                || normalized.indexOf("up to date") !== -1
                || normalized.indexOf("shared ") === 0) {
            return Tokens.success
        }
        return Tokens.textMuted
    }

    function positiveUnreadCount(value) {
        var count = Number(value || 0)
        return isFinite(count) && count > 0 ? count : 0
    }

    function unreadCountFromRows(rows, workspaceId) {
        var total = 0
        var source = rows || []
        var sourceWorkspaceId = String(workspaceId || root.currentWorkspaceId())
        for (var i = 0; i < source.length; i += 1) {
            var row = source[i] || {}
            if (root.channelIdMuted(sourceWorkspaceId, row.channelId)
                    || root.channelArchived(row)) {
                continue
            }
            total += root.positiveUnreadCount(row.unreadCount)
        }
        return total
    }

    function workspaceSummaryUnreadCount(summary) {
        var row = summary || {}
        var workspaceId = String(row.workspaceId || "")
        var unreadChannels = row.unreadChannels || []
        if (unreadChannels.length > 0 && workspaceId.length > 0) {
            return root.unreadCountFromRows(unreadChannels, workspaceId)
        }
        return root.positiveUnreadCount(row.unreadCount)
    }

    function workspaceRailUnreadCount(workspace) {
        var row = workspace || {}
        var workspaceId = String(row.workspaceId || "")
        var selectedWorkspaceId = String(chaftController.selectedWorkspaceId
            || root.workspaceSnapshot.workspaceId
            || "")
        if (workspaceId.length > 0 && workspaceId === selectedWorkspaceId) {
            return root.unreadCountFromRows(root.channels, selectedWorkspaceId)
        }
        return root.workspaceSummaryUnreadCount(row)
    }

    function workspaceIsDeleted(workspaceId) {
        var id = String(workspaceId || "")
        if (id.length === 0) {
            return false
        }
        return (String(root.workspaceSnapshot.workspaceId || "") === id
                && root.workspaceSnapshot.deleted === true)
            || (chaftController.workspaceSummaries || []).some(function (summary) {
                return String(summary.workspaceId || "") === id && summary.deleted === true
            })
    }

    function windowUnreadCount() {
        var selectedWorkspaceId = String(chaftController.selectedWorkspaceId
            || root.workspaceSnapshot.workspaceId
            || "")
        var total = root.workspaceDeleted ? 0 : root.unreadCountFromRows(root.channels, selectedWorkspaceId)
        var summaries = chaftController.workspaceSummaries || []
        for (var i = 0; i < summaries.length; i += 1) {
            var summary = summaries[i] || {}
            var summaryId = String(summary.workspaceId || "")
            if (summary.deleted === true || (summaryId.length > 0 && summaryId === selectedWorkspaceId)) {
                continue
            }
            total += root.workspaceSummaryUnreadCount(summary)
        }
        return total
    }

    function unreadCountTitleLabel(count) {
        var value = root.positiveUnreadCount(count)
        return value > 99 ? "99+" : String(value)
    }

    function notificationWorkspaceScopeLabel() {
        var count = (chaftController.workspaceSummaries || []).filter(function (summary) {
            return !statusLogicRoot.workspaceIsDeleted(summary.workspaceId)
        }).length
        if (count > 1) {
            return "all " + String(count) + " workspaces"
        }
        return "this workspace"
    }

    function notificationScopeText() {
        if (!chaftController.notificationsEnabled) {
            return "Notifications are off. Chaft still catches up when opened."
        }
        return "Alerts cover unmuted rooms in "
            + root.notificationWorkspaceScopeLabel()
            + " while Chaft is open."
    }

    function notificationQuietRoomsText() {
        return "Muted and archived rooms stay quiet. Add Chaft to startup for live alerts after sign-in."
    }

    function unreadNotificationSnapshot() {
        var selectedId = root.currentWorkspaceId()
        var sources = ({})
        var summaries = chaftController.workspaceSummaries || []
        for (var summary of summaries) {
            var workspaceId = String(summary.workspaceId || "")
            if (workspaceId.length > 0 && !statusLogicRoot.workspaceIsDeleted(workspaceId)) {
                statusLogicRoot.addNotificationSources(sources, workspaceId, summary.unreadChannels || [], false)
            }
        }
        if (!root.workspaceDeleted && String(root.workspaceSnapshot.workspaceId || "") === selectedId) {
            statusLogicRoot.addNotificationSources(sources, selectedId, root.channels || [], true)
        }
        return { workspaceId: selectedId, sources: sources }
    }

    function addNotificationSources(sources, workspaceId, channels, selected) {
        for (var channel of channels) {
            var channelId = String(channel.channelId || "")
            if (channelId.length === 0) {
                continue
            }
            var key = JSON.stringify([workspaceId, channelId])
            var isQuiet = root.mutedChannels[root.channelMuteKey(workspaceId, channelId)] === true
                || channel.archived === true
            sources[key] = { workspaceId: workspaceId, channelId: channelId,
                name: selected ? root.channelDisplayName(channel) : String(channel.name || ""),
                privateRoom: channel.isPrivate === true,
                quiet: isQuiet, events: channel.unreadNotificationEvents || [] }
        }
    }

    function updateUnreadNotificationBaseline() {
        root.lastNotificationUnreadSnapshot = root.notificationUnreadSnapshot
    }

    function handleUnreadNotificationCountChanged() {
        var current = root.notificationUnreadSnapshot
        var previous = root.lastNotificationUnreadSnapshot
        root.lastNotificationUnreadSnapshot = current
        if (!root.unreadNotificationsReady || current.workspaceId !== previous.workspaceId
                || !root.runtimeWorkReady || !chaftController.notificationsEnabled) {
            return
        }
        for (var key of Object.keys(current.sources)) {
            var source = current.sources[key]
            if (source.quiet || (root.active && root.visible && root.conversationDestination
                    && !root.searchHasTerms && source.workspaceId === root.currentWorkspaceId()
                    && source.channelId === root.selectedChannelId && root.selectedChannelTimelineReady
                    && !root.timelineWindow.hasMoreAfter && root.timelineView.isNearLatest())) {
                continue
            }
            var before = previous.sources[key]
            var seenIds = new Set((before ? before.events : []).map(function(event) { return event.eventId }))
            var arrivals = source.events.filter(function(event) {
                return String(event.eventId || "").length > 0 && String(event.messageId || "").length > 0
                    && !seenIds.has(event.eventId)
                    && (before || Number(event.physicalMs || 0) >= root.notificationSessionStartedAt)
            })
            if (arrivals.length > 0) {
                statusLogicRoot.alertForConversation(source, arrivals)
            }
        }
    }

    function alertForConversation(source, arrivals) {
        var newest = arrivals[arrivals.length - 1]
        var message = arrivals.length === 1 ? "New message" : "New messages"
        if (chaftController.notificationPreviewEnabled && !source.privateRoom && source.name.length > 0) {
            var author = String(newest.authorDisplayName || "").trim()
            message = arrivals.length === 1 && author.length > 0
                ? "New message from " + author + " in " + source.name
                : message + " in " + source.name
        }
        chaftController.showDesktopNotification("Chaft", message,
            chaftController.notificationSoundEnabled, source.workspaceId, source.channelId,
            newest.messageId, newest.eventId)
    }

    function openNotificationTarget(workspaceId, channelId, messageId) {
        if (!workspaceId || !channelId || !messageId) {
            return
        }
        if (root.visibility === Window.Minimized) {
            root.showNormal()
        } else if (!root.visible) {
            root.show()
        }
        root.raise()
        root.requestActivate()
        statusLogicRoot.pendingNotificationTarget = {
            workspaceId: workspaceId, channelId: channelId, messageId: messageId,
            expiresAt: Date.now() + 20000
        }
        statusLogicRoot.openPendingNotificationTarget()
    }

    function openPendingNotificationTarget() {
        var target = statusLogicRoot.pendingNotificationTarget
        if (target === null) {
            return
        }
        if (Date.now() >= target.expiresAt) {
            statusLogicRoot.pendingNotificationTarget = null
            root.toastHost.show("info", "Open the conversation from the workspace to see this message.")
            return
        }
        if (statusLogicRoot.workspaceIsDeleted(target.workspaceId)) {
            statusLogicRoot.pendingNotificationTarget = null
            root.toastHost.show("info", "This workspace has been deleted.")
            return
        }
        if (!root.runtimeWorkReady || !root.canOpenNotificationTarget()) {
            return
        }
        if (target.workspaceId !== root.currentWorkspaceId()) {
            if (!(chaftController.workspaceSummaries || []).some(function(item) {
                    return item.workspaceId === target.workspaceId
                })
                    || !root.selectWorkspaceId(target.workspaceId)) {
                statusLogicRoot.pendingNotificationTarget = null
                root.toastHost.show("info", "This workspace is unavailable.")
            }
            return
        }
        if (target.workspaceId !== String(root.workspaceSnapshot.workspaceId || "")
                || root.channels.length === 0) {
            return
        }
        if (!root.hasChannelId(target.channelId)) {
            if (root.channelCount > root.channels.length && root.selectChannelId(target.channelId, false)) {
                return
            }
            statusLogicRoot.pendingNotificationTarget = null
            root.toastHost.show("info", "This conversation is unavailable.")
            return
        }
        if (root.selectedChannelKey !== target.channelId || !root.conversationDestination || root.searchHasTerms) {
            root.selectChannelId(target.channelId, false)
            return
        }
        if (!root.selectedChannelTimelineReady || root.workspaceOperationInFlight) {
            return
        }
        statusLogicRoot.pendingNotificationTarget = null
        root.openTimelineMessageById(target.messageId)
    }

    function screenAvailableWidthLimit() {
        var available = root.Screen && root.Screen.desktopAvailableWidth > 0
            ? Number(root.Screen.desktopAvailableWidth)
            : 1440
        return Math.max(root.minimumWidth, Math.round(available))
    }

    function screenAvailableHeightLimit() {
        var available = root.Screen && root.Screen.desktopAvailableHeight > 0
            ? Number(root.Screen.desktopAvailableHeight)
            : 820
        return Math.max(root.minimumHeight, Math.round(available))
    }

    function restoredWindowDimension(key, fallback, minimum, maximum) {
        var boundedFallback = Math.max(minimum, Math.min(maximum, Math.round(fallback)))
        var geometry = chaftController.windowGeometry || {}
        var rawValue = geometry[key]
        if (rawValue === undefined || rawValue === null) {
            return boundedFallback
        }
        var value = Number(rawValue)
        if (!isFinite(value) || value <= 0) {
            return boundedFallback
        }
        return Math.max(minimum, Math.min(maximum, Math.round(value)))
    }

    function restoredWindowWidth() {
        var screenMax = Math.min(7680, root.screenAvailableWidthLimit())
        return root.restoredWindowDimension("width", Math.min(1440, screenMax), root.minimumWidth, screenMax)
    }

    function restoredWindowHeight() {
        var screenMax = Math.min(4320, root.screenAvailableHeightLimit())
        return root.restoredWindowDimension("height", Math.min(820, screenMax), root.minimumHeight, screenMax)
    }

    function hasRestoredWindowPosition() {
        var geometry = chaftController.windowGeometry || {}
        var rawX = geometry.x
        var rawY = geometry.y
        return rawX !== undefined && rawX !== null
            && rawY !== undefined && rawY !== null
            && isFinite(Number(rawX)) && isFinite(Number(rawY))
    }

    function restoredWindowCoordinate(key) {
        var geometry = chaftController.windowGeometry || {}
        var value = Number(geometry[key])
        return isFinite(value) ? Math.round(value) : 0
    }

    function restoredWindowX() {
        return statusLogicRoot.restoredWindowCoordinate("x")
    }

    function restoredWindowY() {
        return statusLogicRoot.restoredWindowCoordinate("y")
    }

    function persistWindowGeometry() {
        if (root.width < root.minimumWidth || root.height < root.minimumHeight) {
            return
        }
        if (root.visibility === Window.Maximized || root.visibility === Window.FullScreen) {
            return
        }
        chaftController.windowGeometry = ({
            width: Math.round(root.width),
            height: Math.round(root.height),
            x: Math.round(root.x),
            y: Math.round(root.y)
        })
    }

    function scheduleWindowGeometryPersist() {
        root.windowGeometryPersistTimer.restart()
    }

    function loadPersistedComposerDrafts() {
        if (!root.runtimeAccessReady) {
            root.clearComposerDraftView()
            return
        }
        if (!chaftController.composerDraftStoreChecked || root.composerDraftsDirty) {
            return
        }
        var drafts = chaftController.composerDrafts || ({})
        root.composerDrafts = drafts.text || ({})
        root.composerReplyDrafts = drafts.replies || ({})
        root.composerThreadDrafts = drafts.threads || ({})
        root.composerEditDrafts = drafts.edits || ({})
        root.suppressComposerDraftSave = true
        root.composer.restoreAttachmentDrafts(drafts.files || ({}))
        root.suppressComposerDraftSave = false
        root.restoreSelectedDraft(false)
    }

    function currentComposerDrafts() {
        return {
            text: root.composerDrafts,
            replies: root.composerReplyDrafts,
            threads: root.composerThreadDrafts,
            edits: root.composerEditDrafts,
            files: root.composer.attachmentDraftUrls()
        }
    }

    function finishComposerDraftSave(revision, saved) {
        if (revision !== composerDraftRevision || !root.composerDraftsDirty) {
            return
        }
        root.composerDraftSaveFailed = !saved
        root.composerDraftsDirty = !saved
    }

    function queueComposerDraftSave() {
        if (root.composerDraftsDirty && (!root.runtimeAccessReady
                || !chaftController.queueComposerDraftSave(currentComposerDrafts(), composerDraftRevision))) {
            finishComposerDraftSave(composerDraftRevision, false)
        }
    }

    function persistComposerDrafts() {
        if (!root.composerDraftsDirty) {
            return true
        }
        root.composerDraftPersistTimer.stop()
        const saved = root.runtimeAccessReady && chaftController.saveComposerDrafts(currentComposerDrafts())
        finishComposerDraftSave(composerDraftRevision, saved)
        return saved
    }

    function scheduleComposerDraftPersist() {
        if (root.suppressComposerDraftSave || !root.runtimeAccessReady
                || !chaftController.composerDraftStoreChecked) {
            return
        }
        composerDraftRevision += 1
        root.composerDraftsDirty = true
        root.composerDraftPersistTimer.restart()
    }

    function clearComposerDraftView() {
        root.composerDraftPersistTimer.stop()
        composerDraftRevision += 1
        root.suppressComposerDraftSave = true
        root.composerDrafts = ({})
        root.composerReplyDrafts = ({})
        root.composerThreadDrafts = ({})
        root.composerEditDrafts = ({})
        root.composer.restoreAttachmentDrafts({})
        root.composerDraftsDirty = false
        root.composerDraftSaveFailed = false
        root.suppressComposerDraftSave = false
    }

    function startDemoTour() {
        if (chaftController.hasRuntimeWorkspace || chaftController.rawEventStoreMode) {
            return
        }
        root.demoTourActive = true
        root.ensureSelectedChannelInSnapshot()
    }

    function exitDemoTour() {
        root.searchField.clear()
        root.searchQuery = ""
        root.demoTourActive = false
    }

    function demoMessage(id, channel, author, name, minutesAgo, body) {
        return { kind: "message", messageId: "demo-message-" + id, eventId: "demo-event-" + id,
            channelId: channel, authorDeviceId: "demo-" + author, authorDisplayName: name,
            physicalMs: demoTime - minutesAgo * 60 * 1000, body: body,
            encrypted: true, attachmentCount: 0, canEdit: false, canDelete: false }
    }

    function applyThemeChoice(themeId) {
        var id = String(themeId || "")
        if (id.length === 0) {
            return
        }
        if (root.systemThemeMode) {
            if (Themes.themeById(id).dark) {
                chaftController.darkThemeId = id
            } else {
                chaftController.lightThemeId = id
            }
        } else {
            chaftController.themeId = id
        }
    }

    function applyPendingSmokeArchivedChannelSelection() {
        if (!root.pendingSmokeArchivedChannelSelection) {
            return
        }
        var rows = root.channels || []
        for (var i = 0; i < rows.length; i += 1) {
            if (String(rows[i].name || "") === "design"
                    && rows[i].archived === true) {
                root.pendingSmokeArchivedChannelSelection = false
                root.selectChannelId(rows[i].channelId, true)
                Qt.callLater(function() {
                    if (root.selectedChannelArchived) {
                        root.channelDetailsPopup.open()
                    }
                })
                return
            }
        }
    }

    function applyPendingSmokePrivateChannelDetailsSelection() {
        if (!root.pendingSmokePrivateChannelDetailsSelection
                && !root.pendingSmokePrivateChannelRepairFailedSelection) {
            return
        }
        var repairFailed = root.pendingSmokePrivateChannelRepairFailedSelection
        var savedAddress = root.pendingSmokePrivateChannelRepairFailedSavedAddress
        var rows = root.channels || []
        for (var i = 0; i < rows.length; i += 1) {
            if (String(rows[i].name || "") === "vault"
                    && rows[i].isPrivate === true) {
                root.pendingSmokePrivateChannelDetailsSelection = false
                root.pendingSmokePrivateChannelRepairFailedSelection = false
                root.pendingSmokePrivateChannelRepairFailedSavedAddress = false
                if (repairFailed) {
                }
                root.selectChannelId(rows[i].channelId, true)
                Qt.callLater(function() {
                    if (root.selectedChannelPrivate) {
                        root.channelDetailsPopup.open()
                    }
                })
                return
            }
        }
    }

    function applyPendingSmokeSetupRoomAccessSelection() {
        if (!root.pendingSmokeSetupRoomAccessSelection) {
            return
        }
        var rows = root.channels || []
        for (var i = 0; i < rows.length; i += 1) {
            if (String(rows[i].name || "") === "vault"
                    && rows[i].isPrivate === true) {
                root.pendingSmokeSetupRoomAccessSelection = false
                root.selectChannelId(rows[i].channelId, true)
                Qt.callLater(function() {
                    if (root.selectedChannelPrivate) {
                        root.channelDetailsPopup.open()
                    }
                })
                return
            }
        }
    }

    function applyPendingSmokePrivateChannelInspectorSelection() {
        if (!root.pendingSmokePrivateChannelInspectorSelection) {
            return
        }
        var rows = root.channels || []
        for (var i = 0; i < rows.length; i += 1) {
            if (String(rows[i].name || "") === "vault"
                    && rows[i].isPrivate === true) {
                root.pendingSmokePrivateChannelInspectorSelection = false
                root.syncDrawerOpen = false
                root.inspectorSmokeScrollOffsetY = 0
                root.selectChannelId(rows[i].channelId, false)
                if (!root.inspectorVisible) {
                    root.toggleConversationInspector()
                }
                return
            }
        }
    }

    function syncDrawerSummaryText() {
        if (chaftController.syncInFlight) {
            return "Exchanging workspace updates…"
        }
        if (root.preferredSyncPeerEndpoint().length === 0) {
            return "Messages stay on this device until a teammate can connect."
        }
        if (chaftController.peerUpdateState === "failed") {
            return "The last check didn’t finish. Messages are still saved on this device."
        }
        if (root.autoSyncEnabled) {
            return "Messages sync automatically when a teammate’s device is reachable."
        }
        return "Automatic exchange is paused. You can check for new messages here."
    }

    readonly property bool macosShortcuts: Qt.platform.os === "osx"
    readonly property string primaryKeyLabel: macosShortcuts ? "⌘" : "Ctrl+"
    readonly property string altKeyLabel: macosShortcuts ? "⌥" : "Alt+"
    readonly property string shiftKeyLabel: macosShortcuts ? "⇧" : "Shift+"

    // Single source for the command palette entries. Each entry:
    // { id, label, shortcut, enabled(), run() }. The palette evaluates
    // enabled() while building rows, so state stays live while it is open.
    readonly property var paletteActions: [
        {
            id: "drafts-sharing",
            label: "Drafts & sharing",
            keywords: "outbox resume saved sent",
            shortcut: "",
            enabled: function () { return root.draftsSharingDialog && root.draftsSharingDialog.available },
            run: function () { root.draftsSharingDialog.open() }
        },
        {
            id: "new-channel",
            label: "New room",
            keywords: "channel create add",
            shortcut: "",
            enabled: function () { return root.runtimeWorkReady },
            run: function () { root.newChannelPopup.open() }
        },
        {
            id: "new-dm",
            label: "Message a teammate",
            keywords: "dm direct message person",
            shortcut: "",
            enabled: function () { return chaftController.hasRuntimeWorkspace },
            run: function () { root.commandPalette.openForPeople() }
        },
        {
            id: "invite-people",
            label: "Invite people",
            keywords: "member invite add access",
            shortcut: "",
            enabled: function () {
                return root.runtimeWorkReady && root.canManageWorkspaceAccess()
            },
            run: function () { root.openPeopleAccess(true) }
        },
        {
            id: "toggle-inspector",
            label: "Toggle details panel",
            keywords: "inspector info thread files room",
            shortcut: "",
            enabled: function () {
                return root.conversationDestination && root.hasWorkspaceContent
                    && !root.searchHasTerms
            },
            run: function () { root.toggleConversationInspector() }
        },
        {
            id: "toggle-mute-room",
            label: root.selectedChannelMuted ? "Unmute current conversation" : "Mute current conversation",
            keywords: "mute silence notifications room",
            shortcut: "",
            enabled: function () {
                return root.runtimeWorkReady && root.selectedChannelKey.length > 0
            },
            run: function () { root.toggleSelectedChannelMuted() }
        },
        {
            id: "switch-workspace",
            label: "Switch or add workspace",
            keywords: "workspace create join switch",
            shortcut: "",
            enabled: function () { return true },
            run: function () {
                if (!root.composerContextChangeBlocked()) {
                    root.addWorkspacePopup.open()
                }
            }
        },
        {
            id: "focus-composer",
            label: "Focus message box",
            keywords: "compose type reply",
            shortcut: statusLogicRoot.primaryKeyLabel + statusLogicRoot.shiftKeyLabel + "M",
            enabled: function () { return root.runtimeWorkReady },
            run: function () { root.focusComposer() }
        },
        {
            id: "attach-file",
            label: "Attach file to draft",
            keywords: "file upload attachment",
            shortcut: statusLogicRoot.primaryKeyLabel + "O",
            enabled: function () {
                return root.runtimeWorkReady && root.editingMessageId.length === 0
            },
            run: function () { root.composer.attachDraft() }
        },
        {
            id: "focus-search",
            label: "Search messages and rooms",
            keywords: "find filter jump",
            shortcut: statusLogicRoot.primaryKeyLabel + "F",
            enabled: function () { return root.hasWorkspaceContent },
            run: function () { root.focusSearch() }
        },
        {
            id: "next-unread",
            label: "Next unread conversation",
            keywords: "unread messages",
            shortcut: statusLogicRoot.primaryKeyLabel + statusLogicRoot.shiftKeyLabel + "U",
            enabled: function () {
                return root.runtimeWorkReady && root.unreadConversations.length > 0
            },
            run: function () { root.openNextUnreadConversation() }
        },
        {
            id: "jump-latest",
            label: "Jump to latest messages",
            keywords: "bottom scroll newest",
            shortcut: statusLogicRoot.altKeyLabel + "End",
            enabled: function () { return root.hasWorkspaceContent },
            run: function () { root.timelineView.scrollToLatest() }
        },
        {
            id: "jump-oldest",
            label: "Jump to oldest messages",
            keywords: "top scroll beginning",
            shortcut: statusLogicRoot.altKeyLabel + "Home",
            enabled: function () { return root.hasWorkspaceContent },
            run: function () { root.timelineView.scrollToOldest() }
        },
        {
            id: "toggle-setup",
            label: "Open settings",
            keywords: "preferences profile account",
            shortcut: "",
            enabled: function () { return true },
            run: function () { root.openSettings(root.settingsCategory) }
        },
        {
            id: "switch-theme",
            label: "Change theme & appearance",
            keywords: "dark light theme colors appearance",
            shortcut: "",
            enabled: function () { return true },
            run: function () { root.openSettings("preferences") }
        },
        {
            id: "join-workspace",
            label: "Join workspace",
            keywords: "invite link restore",
            shortcut: "",
            enabled: function () { return root.runtimeAccessReady },
            run: function () { root.openWorkspaceEntry("join") }
        },
        {
            id: "create-workspace",
            label: "Create workspace",
            keywords: "new workspace start",
            shortcut: "",
            enabled: function () { return root.runtimeAccessReady },
            run: function () { root.openWorkspaceEntry("create") }
        },
        {
            id: "lock-runtime",
            label: "Lock workspace",
            keywords: "security passphrase lock",
            shortcut: "",
            enabled: function () {
                return chaftController.hasRuntimeWorkspace
                    && chaftController.runtimeUnlocked
                    && chaftController.runtimeUnlockClearable
                    && !chaftController.keyTransferInFlight
                    && !root.workspaceOperationInFlight
                    && !root.composerContextBusy
            },
            run: function () { root.lockWorkspace() }
        },
        {
            id: "shortcut-overlay",
            label: "Keyboard shortcuts",
            keywords: "help keys hotkeys",
            shortcut: statusLogicRoot.primaryKeyLabel + "/",
            enabled: function () { return true },
            run: function () { root.shortcutOverlay.open() }
        },
        {
            id: "toggle-sync-drawer",
            label: "Toggle sync and backup panel",
            keywords: "updates peer address",
            shortcut: "",
            enabled: function () { return chaftController.hasRuntimeWorkspace },
            run: function () { root.syncDrawerOpen = !root.syncDrawerOpen }
        },
        {
            id: "toggle-live-sync",
            label: "Toggle automatic sync",
            keywords: "sync auto peer",
            shortcut: "",
            enabled: function () { return root.runtimeWorkReady },
            run: function () {
                if (!chaftController.setAutomaticSyncEnabled(!root.autoSyncEnabled)) {
                    root.toastHost.show("warning", "Could not save the automatic sync setting.", "", "", 5000)
                }
            }
        },
        {
            id: "sync-now",
            label: "Sync with teammate now",
            keywords: "update refresh peer",
            shortcut: "",
            enabled: function () {
                return root.runtimeWorkReady
                    && !root.workspaceOperationInFlight
                    && root.preferredSyncPeerEndpoint().length > 0
            },
            run: function () { root.syncWorkspaceFromPreferredPeer() }
        },
        {
            id: "backup-now",
            label: "Back up to saved address",
            keywords: "sync backup peer",
            shortcut: "",
            enabled: function () {
                return root.runtimeWorkReady
                    && !root.workspaceOperationInFlight
                    && root.preferredManualBackupPeerEndpoint().length > 0
            },
            run: function () { root.backupWorkspaceToPreferredPeer() }
        },
        {
            id: "pull-peer",
            label: "Fetch from teammate",
            keywords: "pull sync peer",
            shortcut: "",
            enabled: function () {
                return root.runtimeWorkReady
                    && !root.workspaceOperationInFlight
                    && root.preferredSyncPeerEndpoint().length > 0
            },
            run: function () { root.pullWorkspaceFromPreferredPeer() }
        },
        {
            id: "push-peer",
            label: "Share with teammate",
            keywords: "push sync peer",
            shortcut: "",
            enabled: function () {
                return root.runtimeWorkReady
                    && !root.workspaceOperationInFlight
                    && root.preferredSyncPeerEndpoint().length > 0
            },
            run: function () { root.publishWorkspaceToPreferredPeer() }
        },
        {
            id: "reindex-search",
            label: "Refresh search index",
            keywords: "rebuild index search",
            shortcut: "",
            enabled: function () {
                return root.runtimeWorkReady && !chaftController.searchReindexInFlight
            },
            run: function () { chaftController.reindexWorkspaceSearch() }
        }
    ]

    // Single registry behind the Ctrl/Cmd+/ overlay. Keep in sync with the
    // Shortcut elements below and the paletteActions shortcut labels.
    readonly property var shortcutRows: [
        { label: "Open command palette", keys: statusLogicRoot.primaryKeyLabel + "K" },
        { label: "Focus search", keys: statusLogicRoot.primaryKeyLabel + "F" },
        {
            label: "Next unread conversation",
            keys: statusLogicRoot.primaryKeyLabel + statusLogicRoot.shiftKeyLabel + "U"
        },
        {
            label: "Focus composer",
            keys: statusLogicRoot.primaryKeyLabel + statusLogicRoot.shiftKeyLabel + "M"
        },
        { label: "Attach file to draft", keys: statusLogicRoot.primaryKeyLabel + "O" },
        {
            label: "Copy selected message text",
            keys: statusLogicRoot.primaryKeyLabel + statusLogicRoot.shiftKeyLabel + "C"
        },
        {
            label: "Previous or next conversation",
            keys: statusLogicRoot.primaryKeyLabel + statusLogicRoot.altKeyLabel + "↑ "
                + statusLogicRoot.primaryKeyLabel + statusLogicRoot.altKeyLabel + "↓"
        },
        {
            label: "Previous or next workspace",
            keys: statusLogicRoot.primaryKeyLabel + statusLogicRoot.shiftKeyLabel + "[ "
                + statusLogicRoot.primaryKeyLabel + statusLogicRoot.shiftKeyLabel + "]"
        },
        { label: "Jump to oldest messages", keys: statusLogicRoot.altKeyLabel + "Home" },
        { label: "Jump to latest messages", keys: statusLogicRoot.altKeyLabel + "End" },
        { label: "Keyboard shortcuts overlay", keys: statusLogicRoot.primaryKeyLabel + "/" },
        { label: "Close, cancel edit or reply, clear search", keys: "Esc" }
    ]
}
