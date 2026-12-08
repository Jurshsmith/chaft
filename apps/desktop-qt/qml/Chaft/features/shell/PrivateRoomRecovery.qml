import QtQuick
import Chaft

QtObject {
    id: recovery
    required property var root

    property var attempt: null
    property var results: ({})
    property var addressDrafts: ({})
    property var routeSelections: ({})
    readonly property string workspaceId: root.currentWorkspaceId()
    readonly property string channelId: root.selectedChannelKey
    readonly property string key: root.channelMuteKey(workspaceId, channelId)
    readonly property bool roomSelected: channelId.length > 0
        && root.selectedChannelPrivate && !root.selectedChannelDirectMessage
    readonly property var routes: roomSelected ? availableRoutes() : []
    readonly property var teammate: roomSelected ? (routes.find(function(route) {
        return route.endpoint === routeSelections[key]
    }) || routes[0] || findTeammateWithoutRoute()) : null
    readonly property string name: String((teammate && teammate.name) || "")
    readonly property string helper: name || "someone with this room’s history"
    readonly property string preferredAddress: String((teammate && teammate.endpoint) || "")
    readonly property string enteredAddress: String(addressDrafts[key] || "")
    readonly property string address: askingForAddress ? enteredAddress.trim() : preferredAddress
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
        || state === "new_address"
    readonly property bool choosingRoute: showAction && !root.workspaceOperationInFlight && !isCurrentAttempt
        && (state === "retry" || state === "retry_address" || state === "new_address" || state === "ready")
    readonly property bool canChooseTeammate: choosingRoute && routes.some(function(route) {
        return askingForAddress || route.endpoint !== preferredAddress
    })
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

    function roomTeammates() {
        return (root.selectedChannelAccessMembers || []).filter(function(member) {
            return member.deviceId !== chaftController.deviceId
        })
    }

    function availableRoutes() {
        var members = roomTeammates()
        var seen = new Set()
        return root.syncTeammateOptions().filter(function(route) {
            if (seen.has(route.endpoint) || !chaftController.peerAddressAvailableForSync(route.endpoint, false)
                    || !members.some(function(member) { return member.deviceId === route.key })) return false
            seen.add(route.endpoint)
            return true
        }).map(function(route) {
            return { name: route.label === "Unnamed teammate" ? "" : route.label, endpoint: route.endpoint }
        })
    }

    function findTeammateWithoutRoute() {
        if (root.smokePrivateRoomRepairSavedAddressActive) {
            return { name: "", endpoint: root.preferredSyncPeerEndpoint() }
        }
        var members = roomTeammates()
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
        if (state === "fetching") return attempt.manual ? "Checking this room’s history at the address you entered."
            : "Checking this room’s history with " + helper + "."
        if (state === "checking_keys") return "Chaft reached the address and is checking which messages can open on this device."
        if (state === "restored") return "Previously unavailable messages or keys can now be used on this device."
        if (state === "new_address") return "Ask a teammate with this room’s history for a Chaft address, then paste it here."
        if (state === "retry_address") return result.reason === "incomplete"
            ? "That teammate answered without the history this device needs. Try an address from another teammate."
            : "Couldn’t reach that address. Ask for an updated address or try another teammate."
        if (askingForAddress) return "Send the copied request to " + helper + ", then paste the address here for one fetch."
        if (state === "retry" && result.reason === "incomplete") return helper.charAt(0).toUpperCase() + helper.slice(1)
            + " answered without the history this device needs. Try another teammate if available."
        if (state === "retry") return "Couldn’t fetch history from " + helper + ". Ask them to keep Chaft open, or use another address."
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
            return name && !askingForAddress ? "Fetch from " + name : "Fetch history"
        }
        return "Copy address request"
    }

    function chooseTeammate() {
        if (!canChooseTeammate) return
        var index = askingForAddress ? -1 : routes.findIndex(function(route) { return route.endpoint === preferredAddress })
        var next = Object.assign({}, routeSelections)
        next[key] = routes[(index + 1) % routes.length].endpoint
        routeSelections = next
        openFromRoomInfo()
    }

    function chooseAddress() {
        if (!choosingRoute) return
        var next = Object.assign({}, results)
        next[key] = {state: "new_address"}
        results = next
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
        var operation = {key: key, workspaceId: workspaceId, channelId: channelId,
            manual: askingForAddress, endpoint: address}
        if (operation.endpoint.length === 0) {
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
        if (!chaftController.pullPrivateRoomHistory(operation.workspaceId, operation.channelId, operation.endpoint)) {
            attempt = null
            setResult(operation, operation.manual ? "retry_address" : "retry", "connection")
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
            setResult(failed, failed.manual ? "retry_address" : "retry",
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
            setResult(incomplete, incomplete.manual ? "retry_address" : "retry", "incomplete")
        }
    }
}
