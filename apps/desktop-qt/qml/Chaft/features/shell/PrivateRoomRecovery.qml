import QtQuick
import Chaft

QtObject {
    id: recovery
    required property var root

    property var attempt: null
    property var results: ({})
    property var addressDrafts: ({})
    readonly property string workspaceId: root.currentWorkspaceId()
    readonly property string channelId: root.selectedChannelKey
    readonly property string key: root.channelMuteKey(workspaceId, channelId)
    readonly property bool roomSelected: channelId.length > 0
        && root.selectedChannelPrivate && !root.selectedChannelDirectMessage
    readonly property var teammate: roomSelected ? findTeammate() : null
    readonly property string name: String((teammate && teammate.name) || "")
    readonly property string helper: name || "someone with this room’s history"
    readonly property string preferredAddress: String((teammate && teammate.endpoint) || "")
    readonly property string enteredAddress: String(addressDrafts[key] || "")
    readonly property string address: enteredAddress.trim() || preferredAddress
    readonly property bool keysMissing: root.selectedChannelKeyPending
        || root.selectedChannelLockedMessageCount > 0
    readonly property var result: results[key] || ({})
    readonly property string savedStep: String((chaftController.privateRoomHistoryRecovery || ({}))[key] || "")
    readonly property bool isCurrentAttempt: attempt !== null && attempt.key === key
    readonly property string state: {
        if (isCurrentAttempt) {
            return attempt.receivedAt > 0 ? "checking_keys" : "fetching"
        }
        if (result.state === "restored" && keysMissing) {
            return "blocked"
        }
        return result.state || savedStep || "blocked"
    }
    readonly property bool askingForAddress: state === "address_requested" || state === "retry_address"
    readonly property bool showInConversation: roomSelected && root.runtimeWorkReady
        && (keysMissing || state !== "blocked")
    readonly property bool showAction: showInConversation
    readonly property bool actionEnabled: showAction && (state === "restored"
        || (!root.workspaceOperationInFlight && !isCurrentAttempt && (address.length === 0
            ? !askingForAddress : chaftController.peerAddressAvailableForSync(address, false))))

    property Timer checkTimer: Timer {
        interval: 250
        repeat: true
        running: recovery.isCurrentAttempt && recovery.attempt.receivedAt > 0
        onTriggered: recovery.checkRoomContents()
    }

    function findTeammate() {
        var members = (root.selectedChannelAccessMembers || []).filter(function(member) {
            return member.deviceId !== chaftController.deviceId
        })
        var routes = root.syncTeammateOptions().filter(function(route) {
            return route.endpoint.length > 0 && members.some(function(member) { return member.deviceId === route.key })
        })
        var route = routes[0]
        if (route) {
            return { name: route.label === "Unnamed teammate" ? "" : route.label, endpoint: route.endpoint }
        }
        if (root.smokePrivateRoomRepairSavedAddressActive) {
            return { name: "", endpoint: root.preferredSyncPeerEndpoint() }
        }
        var member = members.find(function(candidate) {
            return String(candidate.supportLabel || "").length === 0
        }) || members[0]
        return member ? { name: member.supportLabel.length > 0 ? "" : member.displayLabel, endpoint: "" } : null
    }

    function title() {
        var room = "#" + root.selectedChannelDisplayName
        if (state === "fetching") return "Fetching history for " + room
        if (state === "checking_keys") return "Checking what opened in " + room
        if (state === "restored") return "History available in " + room
        if (state === "address_requested") return name ? "Waiting for " + name + "’s address" : "Waiting for a teammate’s address"
        if (state === "retry" || state === "retry_address") return "History still missing in " + room
        return keysMissing ? "Waiting for keys for " + room : "Earlier history in " + room
    }

    function detail() {
        if (state === "fetching") return "Checking this room’s history with " + helper + "."
        if (state === "checking_keys") return "Chaft reached the address and is checking which messages can open on this device."
        if (state === "restored") return "Previously unavailable messages or keys can now be used on this device."
        if (state === "retry_address") return "Check the address with " + helper + " and paste the latest one to try again."
        if (askingForAddress) return "Send the copied request to " + helper + ", then paste the address here for one fetch."
        if (state === "retry" && result.reason === "incomplete") return "The address answered. Ask " + helper + " to keep Chaft open, then try again."
        if (state === "retry") return "Ask " + helper + " to keep Chaft open before trying again."
        if (address.length > 0) return "Fetch earlier messages from " + helper + " while Chaft is open on their device."
        return "Ask " + helper + " to open Chaft and share an address for this room."
    }

    function actionLabel() {
        if (state === "restored") {
            return "Done"
        }
        if (isCurrentAttempt) {
            return "Checking…"
        }
        if ((state === "retry" || state === "retry_address") && address.length > 0) {
            return "Try again"
        }
        if (address.length > 0 || askingForAddress) {
            return name ? "Fetch from " + name : "Fetch history"
        }
        return "Copy address request"
    }

    function openFromRoomInfo() {
        var next = Object.assign({}, results)
        next[key] = { state: "ready" }
        results = next
    }

    function updateAddress(value) {
        var next = Object.assign({}, addressDrafts)
        next[key] = value
        addressDrafts = next
    }

    function setResult(operation, nextState, reason) {
        var next = Object.assign({}, results)
        next[operation.key] = {state: nextState, reason: reason || ""}
        results = next
        var savedPhase = nextState === "restored" ? ""
            : (nextState === "address_requested" || nextState === "retry_address" ? "address_requested" : "retry")
        chaftController.savePrivateRoomHistoryRecovery(operation.workspaceId, operation.channelId, savedPhase)
    }

    function runAction() {
        if (!actionEnabled) {
            return false
        }
        if (state === "restored") {
            var remaining = Object.assign({}, results)
            delete remaining[key]
            results = remaining
            updateAddress("")
            return true
        }
        var operation = { key: key, workspaceId: workspaceId, channelId: channelId }
        if (address.length === 0) {
            var greeting = name ? "Hi " + name + ", " : "Hi, "
            var note = greeting + "could you open Chaft and share an address so I can fetch history in #"
                + root.selectedChannelDisplayName + " in " + root.workspaceDisplayName(root.workspaceSnapshot) + "?"
            if (!root.copyTextToClipboard(note, "room history request")) {
                return false
            }
            setResult(operation, "address_requested")
            return true
        }
        operation.receivedAt = 0
        operation.lockedEventIds = root.channelTimeline.filter(function(item) {
            return item.kind === "encrypted_message" && item.bodyDecrypted !== true && item.deleted !== true
        }).map(function(item) { return item.eventId })
        operation.keyPendingBefore = root.selectedChannelKeyPending
        attempt = operation
        if (!chaftController.pullPrivateRoomHistory(workspaceId, channelId, address)) {
            attempt = null
            setResult(operation, askingForAddress ? "retry_address" : "retry", "connection")
            return false
        }
        chaftController.savePrivateRoomHistoryRecovery(workspaceId, channelId, "retry")
        return true
    }

    function finishFetch(receivedWorkspace, receivedChannel, outcome, receivedEventIds) {
        if (attempt === null || attempt.workspaceId !== receivedWorkspace || attempt.channelId !== receivedChannel) {
            return
        }
        if (outcome !== "checked") {
            var failed = attempt
            attempt = null
            setResult(failed, String(addressDrafts[failed.key] || "").length > 0 ? "retry_address" : "retry",
                outcome === "history_unavailable" ? "incomplete" : "connection")
            return
        }
        attempt = Object.assign({}, attempt, {
            receivedAt: Date.now(), readableEventIds: new Set(receivedEventIds.concat(attempt.lockedEventIds))
        })
        checkRoomContents()
    }

    function checkRoomContents() {
        if (!isCurrentAttempt || attempt.receivedAt === 0) {
            return
        }
        var readableChange = (attempt.keyPendingBefore && !root.selectedChannelKeyPending)
            || root.channelTimeline.some(function(item) {
                var readable = item.deleted !== true && (item.kind === "message"
                    || (item.kind === "encrypted_message" && item.bodyDecrypted === true))
                return readable && attempt.readableEventIds.has(item.eventId)
            })
        if (!keysMissing && readableChange && root.selectedChannelTimelineReady) {
            var restored = attempt
            attempt = null
            setResult(restored, "restored")
        } else if (Date.now() - attempt.receivedAt >= 8000) {
            var incomplete = attempt
            attempt = null
            setResult(incomplete, String(addressDrafts[incomplete.key] || "").length > 0 ? "retry_address" : "retry", "incomplete")
        }
    }
}
