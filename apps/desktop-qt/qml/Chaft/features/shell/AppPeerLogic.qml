import QtQuick
import Chaft

QtObject {
    id: peerLogicRoot
    required property var root

    function countOrLength(value, rows) {
        var parsed = Number(value)
        return isNaN(parsed) ? (rows || []).length : parsed
    }

    function joinRequestStatusCount(rows, status) {
        var count = 0
        var normalizedStatus = String(status || "").trim()
        var source = rows || []
        for (var i = 0; i < source.length; i += 1) {
            if (String(source[i].status || "").trim() === normalizedStatus) {
                count += 1
            }
        }
        return count
    }

    function accessRequestCountLabel(count) {
        return Number(count) === 1 ? "1 request" : String(count) + " requests"
    }

    function accessRequestBadgeLabel(count) {
        return String(Number(count || 0)) + " req"
    }

    function normalizedSettingsCategory(categoryId) {
        var value = String(categoryId || "").trim()
        var noWorkspaceIdentity = chaftController.deviceId.length === 0
            && !chaftController.hasRuntimeWorkspace
        if (value.length === 0) {
            value = noWorkspaceIdentity ? "preferences" : "profile"
        }
        if (value === "preferences" || value === "backup") {
            return value
        }
        if (value === "profile") {
            return noWorkspaceIdentity ? "preferences" : "profile"
        }
        if (chaftController.hasRuntimeWorkspace
                && (value === "workspace"
                    || value === "devices"
                    || value === "data"
                    || value === "advanced")) {
            return value
        }
        return noWorkspaceIdentity ? "preferences" : "profile"
    }

    function openSettings(categoryId) {
        var requestedCategory = String(categoryId || "").trim()
        var noWorkspaceIdentity = chaftController.deviceId.length === 0
            && !chaftController.hasRuntimeWorkspace
        if (noWorkspaceIdentity
                && requestedCategory.length > 0
                && requestedCategory !== "preferences"
                && requestedCategory !== "backup"
                && requestedCategory !== "profile") {
            return false
        }
        if (root.conversationDestination
                && root.composerContextChangeBlocked()) {
            return false
        }
        if (root.conversationDestination) {
            root.mainDestinationEntryFocus = root.activeFocusItem
        }
        var enteringSettings = !root.settingsDestination
        root.saveCurrentDraft()
        root.settingsCategory = root.normalizedSettingsCategory(
            requestedCategory.length > 0 ? requestedCategory : root.settingsCategory)
        root.mainDestination = "settings"
        if (enteringSettings) {
            Qt.callLater(function() {
                if (root.settingsDestination) {
                    root.setupPanel.focusHeading()
                }
            })
        }
        return true
    }

    function openPeopleAccess(focusInvite) {
        if (!chaftController.hasRuntimeWorkspace) {
            return false
        }
        if (root.conversationDestination
                && root.composerContextChangeBlocked()) {
            return false
        }
        if (root.conversationDestination) {
            root.mainDestinationEntryFocus = root.activeFocusItem
        }
        root.saveCurrentDraft()
        root.mainDestination = "peopleAccess"
        Qt.callLater(function() {
            if (focusInvite) {
                root.setupPanel.focusInviteForm()
            } else {
                root.setupPanel.openPeopleAccessSection()
            }
        })
        return true
    }

    function closeMainDestination(focusComposerAfterClose) {
        if (root.conversationDestination) {
            return false
        }
        var previousFocus = root.mainDestinationEntryFocus
        root.mainDestinationEntryFocus = null
        root.mainDestination = "conversation"
        Qt.callLater(function() {
            if (!root.conversationDestination) {
                return
            }
            if (previousFocus && previousFocus.visible && previousFocus.enabled) {
                previousFocus.forceActiveFocus()
            } else if (focusComposerAfterClose && root.hasWorkspaceContent) {
                root.composer.focusDraft()
            }
        })
        return true
    }

    function resetAccessRequestNotificationBaseline() {
        root.accessRequestNotificationWorkspaceId = root.currentWorkspaceId()
        root.accessRequestNotificationBaseline = root.waitingAccessRequestCount
        root.accessRequestNotificationsReady = false
    }

    function handleAccessRequestNotification() {
        var workspaceId = root.currentWorkspaceId()
        var count = Number(root.waitingAccessRequestCount || 0)
        if (!root.runtimeWorkReady
                || workspaceId.length === 0
                || !root.canManageWorkspaceAccess()) {
            root.accessRequestNotificationWorkspaceId = workspaceId
            root.accessRequestNotificationBaseline = count
            root.accessRequestNotificationsReady = false
            return false
        }
        if (root.accessRequestNotificationWorkspaceId !== workspaceId
                || !root.accessRequestNotificationsReady) {
            root.accessRequestNotificationWorkspaceId = workspaceId
            root.accessRequestNotificationBaseline = count
            root.accessRequestNotificationsReady = true
            return false
        }
        if (count > root.accessRequestNotificationBaseline) {
            var added = count - root.accessRequestNotificationBaseline
            if (!root.peopleAccessDestination) {
                root.toastHost.show(
                    "info",
                    added === 1
                        ? "New access request waiting."
                        : String(added) + " new access requests waiting.",
                    "Open",
                    "open-access-requests",
                    7000)
            }
        }
        root.accessRequestNotificationBaseline = count
        return true
    }

    function openAccessRequestsPanel() {
        if (!root.openPeopleAccess(false)) {
            return false
        }
        Qt.callLater(function() {
            root.setupPanel.openAccessRequestsSection()
        })
        return true
    }

    function backupPeerTimeLabel(timestamp) {
        var value = String(timestamp || "")
        if (value.length === 0) {
            return ""
        }
        var date = new Date(value)
        if (isNaN(date.getTime())) {
            return ""
        }
        return Qt.formatDateTime(date, "MMM d HH:mm")
    }

    function physicalMsTimeLabel(physicalMs) {
        var value = Number(physicalMs)
        if (isNaN(value) || value <= 0) {
            return ""
        }
        return Qt.formatDateTime(new Date(value), "MMM d HH:mm")
    }

    function pendingAccessRequestReceiptLabel(row) {
        var status = String((row && row.status) || "").trim()
        var sentAt = root.backupPeerTimeLabel((row && row.sentAt) || "")
        var lastAttemptAt = root.backupPeerTimeLabel((row && row.lastAttemptAt) || "")
        var resolvedAt = root.backupPeerTimeLabel((row && row.resolvedAt) || "")
        var createdAt = root.backupPeerTimeLabel((row && row.createdAt) || "")
        if (status === "approved" && resolvedAt.length > 0) {
            return "Approved " + resolvedAt
        }
        if (status === "declined" && resolvedAt.length > 0) {
            return "Declined " + resolvedAt
        }
        if (status === "closed" && resolvedAt.length > 0) {
            return "Closed " + resolvedAt
        }
        if (status === "unverified_response" && resolvedAt.length > 0) {
            return "Notice received " + resolvedAt
        }
        if (status === "sent" && sentAt.length > 0) {
            return "Sent " + sentAt
        }
        if (status === "sent_unpersisted") {
            return "Sent · storage retry needed"
        }
        if (status === "send_failed" && lastAttemptAt.length > 0) {
            return "Last tried " + lastAttemptAt
        }
        if (status === "sending" && lastAttemptAt.length > 0) {
            return "Trying again since " + lastAttemptAt
        }
        if (status === "copied" && createdAt.length > 0) {
            return "Copied " + createdAt
        }
        if (status === "file_ready" && createdAt.length > 0) {
            return "File ready " + createdAt
        }
        if (createdAt.length > 0) {
            return "Created " + createdAt
        }
        return ""
    }

    function pendingAccessRequestStatusMessage(row) {
        var status = String((row && row.status) || "").trim()
        var label = String((row && row.deliveryLabel) || "an owner or admin")
        var secureClaim = String((row && row.sourceType) || "").trim()
            === "invite_claim"
        var manualRecipient = row.peerShareableHandoff ? "the device that created the invite" : label
        if (status === "approved") {
            if (row.peerShareableHandoff) {
                return "Open the reply to verify it and finish joining."
            }
            return secureClaim
                ? "Encrypted workspace access is ready. Open it here to finish joining."
                : "An admin approved this request. Open the received invite here to finish joining."
        }
        if (status === "unverified_response") {
            var notice = String((row && row.error) || "").trim()
            return notice.length > 0
                ? notice
                : "An unsigned response was received. Confirm it with a workspace admin before resending this request."
        }
        if (status === "sent_unpersisted") {
            return "The request was sent, but Chaft could not save that status. Restore disk access; response checks will keep running."
        }
        if (status === "declined") {
            return "An admin declined this request. Ask for a fresh invite or send a new request if this changed."
        }
        if (status === "closed") {
            return "An admin closed this request. Send a new request if you still need access."
        }
        if (status === "sent") {
            if (row.peerShareableHandoff) {
                return row.deliveryHasAddress
                    ? "Chaft checks with listed teammates while it’s open and resumes after you reopen it."
                    : "The listed addresses are no longer usable. Ask for a fresh invite or send the request to the device that created it."
            }
            if (secureClaim) {
                return "Join request delivered to " + label
                    + ". Keep Chaft open while it checks for encrypted workspace access."
            }
            return row.canSendDirect
                ? "Sent to " + label
                    + ". Check after they approve, open the invite here when it arrives, or resend if they did not receive it."
                : "Sent to " + label + ". Check after they approve, then open the invite here."
        }
        if (status === "sending") {
            return secureClaim
                ? "Sending the join request to " + label + "."
                : "Sending to " + label + "."
        }
        if (status === "send_failed") {
            if (row.peerShareableHandoff && row.autoJoin && row.deliveryHasAddress) {
                return "No listed teammate answered. Chaft retries while it’s open. You can also send the request to the device that created the invite."
            }
            if (secureClaim) {
                return "Could not reach " + label
                    + ". Copy or save the join request, or try again when their Chaft device is reachable."
            }
            return "Could not reach " + label
                + ". Copy the request link or save the file, then send it to them. Check after they approve, then open the invite here."
        }
        if (status === "copied") {
            return secureClaim
                ? "Send the copied join request to " + manualRecipient
                    + ", then open the encrypted access response here."
                : "Send the copied request link to " + label
                    + ". Check after they approve, then open the invite here."
        }
        if (status === "file_ready") {
            return secureClaim
                ? "Send the saved join request to " + manualRecipient
                    + ", then open the encrypted access response here."
                : "Save or send the request file to " + label
                    + ". Check after they approve, then open the invite here."
        }
        if (secureClaim) {
            if (row.peerShareableHandoff && !row.deliveryHasAddress) {
                return "This link has no usable teammate address. Send the join request to your inviter or ask for a fresh invite."
            }
            return row.canSendDirect
                ? "Send the join request now, or copy or save it for " + manualRecipient
                    + ". Open the encrypted access response here when it arrives."
                : "Copy or save the join request, then send it to " + manualRecipient
                    + ". Open the encrypted access response here when it arrives."
        }
        return row.canSendDirect
            ? "Send it now, or share the request link or file with "
                + label + ". Open the invite here when it arrives."
            : "Copy the request link or save the file, then send it to "
                + label + ". Open the invite here when it arrives."
    }

    function backupPeerSuspectScore(status) {
        var score = Number((status || {}).suspectScore || 0)
        if (!isNaN(score) && score > 0) {
            return score
        }
        return Boolean((status || {}).lastSuspectPeer) ? 1 : 0
    }

    function backupPeerWorkspaceEvidence(peerEndpoint) {
        var statuses = chaftController.backupPeerStatuses || {}
        var status = statuses[peerEndpoint] || {}
        return (status.workspaceEvidence || {})[root.currentWorkspaceId()] || {}
    }

    function backupPeerIsChecking(peerEndpoint) {
        var operation = chaftController.backupOperation || {}
        return operation.workspaceId === root.currentWorkspaceId()
            && operation.peerEndpoint === peerEndpoint
    }

    function backupEvidenceTimeLabel(timestamp) {
        var date = new Date(String(timestamp || ""))
        return isNaN(date.getTime()) ? "" : Qt.formatDateTime(date, "MMM d, yyyy HH:mm")
    }

    function backupPeerStatusText(peerEndpoint) {
        var evidence = backupPeerWorkspaceEvidence(peerEndpoint)
        var confirmed = backupEvidenceTimeLabel(evidence.lastSuccessAt)
        var checked = backupEvidenceTimeLabel(evidence.lastCheckedAt)
        var details = []
        var state = backupPeerStateLabel(peerEndpoint)
        if (state === "Incomplete copy") {
            var files = Number(evidence.lastMissingBlobCount || 0)
            var gaps = Number(evidence.lastSkippedGapCount || 0)
            if (files > 0) {
                details.push(files + (files === 1 ? " file still needed." : " files still needed."))
            }
            if (gaps > 0) {
                details.push(gaps + (gaps === 1 ? " history item still needed." : " history items still needed."))
            }
        }
        if ((state === "Incomplete copy" || state === "Check failed") && checked.length > 0) {
            details.push("Checked " + checked + ".")
        }
        if (confirmed.length > 0) {
            details.push("Last confirmed " + confirmed + ".")
        }
        if (state === "Check failed") {
            details.push("Check that the teammate is online, then try again.")
        } else if (state === "No confirmed copy" || state === "Check interrupted") {
            details.push("Run a backup to confirm this workspace’s copy.")
        }
        var statuses = chaftController.backupPeerStatuses || {}
        if (root.backupPeerSuspectScore(statuses[peerEndpoint]) > 0) {
            details.push("Review this address in Safety tools.")
        }
        return details.join(" ")
    }

    function backupPeerStateLabel(peerEndpoint) {
        if (backupPeerIsChecking(peerEndpoint)) {
            return "Backing up…"
        }
        var evidence = backupPeerWorkspaceEvidence(peerEndpoint)
        var attemptAt = new Date(String(evidence.lastAttemptAt || "")).getTime()
        var checkedAt = new Date(String(evidence.lastCheckedAt || "")).getTime()
        if (!isNaN(attemptAt) && (isNaN(checkedAt) || attemptAt > checkedAt)) {
            return "Check interrupted"
        }
        if (Number(evidence.failureCount || 0) > 0) {
            return "Check failed"
        }
        if (evidence.lastPartial === true) {
            return "Incomplete copy"
        }
        return backupEvidenceTimeLabel(evidence.lastSuccessAt).length > 0
            ? "Copy confirmed" : "No confirmed copy"
    }

    function backupPeerStateColor(peerEndpoint) {
        var state = backupPeerStateLabel(peerEndpoint)
        if (state === "Copy confirmed") {
            return Tokens.success
        }
        return state === "Incomplete copy" || state === "Check failed"
            || state === "Check interrupted" ? Tokens.warningText : Tokens.textMuted
    }

    function normalizedPeerEndpointHints() {
        var hints = []
        var seen = {}
        var endpoints = root.workspaceSnapshot.peerEndpoints || []
        for (var i = 0; i < endpoints.length; i++) {
            var hint = endpoints[i] || {}
            var endpoint = String(hint.endpoint || "").trim()
            if (endpoint.length === 0
                    || seen[endpoint]
                    || !root.peerEndpointHintIsSupported(hint)) {
                continue
            }
            seen[endpoint] = true
            hints.push({
                deviceId: String(hint.deviceId || ""),
                displayName: hint.displayName,
                endpointId: String(hint.endpointId || ""),
                endpoint: endpoint,
                transport: String(hint.transport || "").trim(),
                isBackupPeer: Boolean(hint.isBackupPeer),
                expiresAtMs: hint.expiresAtMs,
                publishedEventId: String(hint.publishedEventId || ""),
                physicalMs: hint.physicalMs
            })
        }
        return hints
    }

    function isPeerEndpointExpired(peer) {
        var expiresAtMs = (peer || {}).expiresAtMs
        if (expiresAtMs === undefined || expiresAtMs === null) {
            return false
        }
        var date = new Date(Number(expiresAtMs))
        return !isNaN(date.getTime()) && date.getTime() <= new Date().getTime()
    }

    function filteredPeerEndpointHints(backupOnly) {
        var filtered = []
        for (var i = 0; i < root.peerEndpointHints.length; i++) {
            var peer = root.peerEndpointHints[i] || {}
            if (root.isPeerEndpointExpired(peer)) {
                continue
            }
            if (backupOnly && !Boolean(peer.isBackupPeer)) {
                continue
            }
            filtered.push(peer)
        }
        return filtered
    }

    function peerEndpointHintIsSupported(peer) {
        var endpoint = String((peer || {}).endpoint || "").trim()
        if (endpoint.length === 0) {
            return false
        }
        var transport = String((peer || {}).transport || "").trim().toLowerCase()
        var route = root.supportedPeerEndpointRouteKind(endpoint)
        if (route === "direct-tcp") {
            return transport === "direct-tcp"
        }
        if (route === "iroh-direct") {
            return transport === "iroh" || transport === "iroh-direct"
        }
        if (route === "iroh-relay") {
            return transport === "iroh" || transport === "iroh-relay"
        }
        if (route === "iroh-discovery") {
            return transport === "iroh" || transport === "iroh-discovery"
        }
        return false
    }

    function containsAsciiWhitespace(value) {
        return /[\t\n\r\f\v ]/.test(String(value || ""))
    }

    function splitHostPort(address) {
        var normalized = String(address || "").trim()
        if (normalized.length === 0 || root.containsAsciiWhitespace(normalized)) {
            return null
        }
        if (normalized.charAt(0) === "[") {
            var separator = normalized.indexOf("]:")
            if (separator <= 1 || separator + 2 >= normalized.length) {
                return null
            }
            return {
                host: normalized.slice(1, separator),
                port: normalized.slice(separator + 2),
                bracketedIpv6: true
            }
        }

        var colon = normalized.lastIndexOf(":")
        if (colon <= 0 || colon === normalized.length - 1) {
            return null
        }
        var host = normalized.slice(0, colon)
        if (host.indexOf(":") >= 0) {
            return null
        }
        return {
            host: host,
            port: normalized.slice(colon + 1),
            bracketedIpv6: false
        }
    }

    function validTcpPort(port) {
        var text = String(port || "")
        if (!/^[0-9]+$/.test(text)) {
            return false
        }
        var value = Number(text)
        return value >= 1 && value <= 65535
    }

    function validDirectTcpHost(host, bracketedIpv6) {
        var value = String(host || "")
        if (value.length === 0) {
            return false
        }
        if (bracketedIpv6) {
            return /^[0-9A-Fa-f:.]+$/.test(value) && value.indexOf(":") >= 0
        }
        return /^[A-Za-z0-9._-]+$/.test(value)
    }

    function validNativeIrohAddrHost(host, bracketedIpv6) {
        var value = String(host || "")
        if (bracketedIpv6) {
            return /^[0-9A-Fa-f:.]+$/.test(value) && value.indexOf(":") >= 0
        }
        if (!/^([0-9]{1,3}\.){3}[0-9]{1,3}$/.test(value)) {
            return false
        }
        var parts = value.split(".")
        for (var i = 0; i < parts.length; i++) {
            var segmentValue = Number(parts[i])
            if (segmentValue < 0 || segmentValue > 255) {
                return false
            }
        }
        return true
    }

    function directTcpAddressIsValid(address) {
        var parsed = root.splitHostPort(address)
        return parsed !== null
            && root.validTcpPort(parsed.port)
            && root.validDirectTcpHost(parsed.host, parsed.bracketedIpv6)
    }

    function nativeIrohDirectAddrIsValid(address) {
        var parsed = root.splitHostPort(address)
        return parsed !== null
            && root.validTcpPort(parsed.port)
            && root.validNativeIrohAddrHost(parsed.host, parsed.bracketedIpv6)
    }

    function nativeIrohEndpointIdSyntaxIsValid(endpointId) {
        var value = String(endpointId || "")
        return /^[0-9a-f]{64}$/.test(value) || /^[A-Za-z2-7]{52}$/.test(value)
    }

    function nativeIrohRelayUrlIsValid(relayUrl) {
        var value = String(relayUrl || "").trim()
        return value.length > 0
            && !root.containsAsciiWhitespace(value)
            && /^https:\/\/[^/]+/.test(value)
    }

    function supportedPeerEndpointRouteKind(endpoint) {
        var normalized = String(endpoint || "").trim()
        if (normalized.length === 0) {
            return "unsupported"
        }
        if (normalized.indexOf("direct+tcp://") === 0) {
            return root.directTcpAddressIsValid(normalized.slice(13))
                ? "direct-tcp"
                : "unsupported"
        }
        if (normalized.indexOf("tcp://") === 0) {
            return root.directTcpAddressIsValid(normalized.slice(6))
                ? "direct-tcp"
                : "unsupported"
        }
        if (normalized.indexOf("iroh://") === 0) {
            var rest = normalized.slice(7)
            var querySeparator = rest.indexOf("?")
            if (querySeparator === 0) {
                return "unsupported"
            }
            var endpointId = querySeparator < 0 ? rest : rest.slice(0, querySeparator)
            if (!root.nativeIrohEndpointIdSyntaxIsValid(endpointId)) {
                return "unsupported"
            }
            if (querySeparator < 0) {
                return "iroh-discovery"
            }
            var query = rest.slice(querySeparator + 1)
            var fragmentSeparator = query.indexOf("#")
            if (fragmentSeparator >= 0) {
                query = query.slice(0, fragmentSeparator)
            }
            var parameters = query.split("&")
            var hasDirectAddr = false
            var hasRelay = false
            for (var i = 0; i < parameters.length; i++) {
                var parameter = parameters[i]
                var equals = parameter.indexOf("=")
                var key = equals >= 0 ? parameter.slice(0, equals).trim() : parameter.trim()
                var value = equals >= 0 ? parameter.slice(equals + 1).trim() : ""
                if (key === "relay") {
                    if (!root.nativeIrohRelayUrlIsValid(value)) {
                        return "unsupported"
                    }
                    hasRelay = true
                    continue
                }
                if (key !== "addr" || !root.nativeIrohDirectAddrIsValid(value)) {
                    return "unsupported"
                }
                hasDirectAddr = true
            }
            if (hasRelay) {
                return "iroh-relay"
            }
            return hasDirectAddr ? "iroh-direct" : "unsupported"
        }
        if (normalized.indexOf("://") >= 0) {
            return "unsupported"
        }
        return root.directTcpAddressIsValid(normalized) ? "direct-tcp" : "unsupported"
    }

    function preferredSyncPeerEndpoint(unavailable) {
        if (root.smokePrivateRoomRepairSavedAddressActive) {
            return "direct+tcp://127.0.0.1:44944"
        }
        var savedEndpoint = String(
            chaftController.defaultPeerEndpoint || "").trim()
        if (savedEndpoint.length > 0 && !(unavailable && unavailable.has(savedEndpoint))
                && chaftController.peerAddressAvailableForSync(savedEndpoint, false)) {
            return savedEndpoint
        }

        var fallback = ""
        var localDeviceId = String(chaftController.deviceId || "")
        for (var i = 0; i < root.peerEndpointHints.length; i++) {
            var peer = root.peerEndpointHints[i] || {}
            var endpoint = String(peer.endpoint || "").trim()
            if ((unavailable && unavailable.has(endpoint))
                    || !chaftController.peerAddressAvailableForSync(endpoint, true)
                    || root.isPeerEndpointExpired(peer)) {
                continue
            }
            if (String(peer.deviceId || "") === localDeviceId) {
                continue
            }
            if (!Boolean(peer.isBackupPeer)) {
                return endpoint
            }
            if (fallback.length === 0) {
                fallback = endpoint
            }
        }
        return fallback
    }

    function workspaceClosurePeerEndpoints(workspaceId) {
        if (!workspaceId || workspaceId !== root.currentWorkspaceId()
                || workspaceId !== String(root.workspaceSnapshot.workspaceId || "")) {
            return []
        }

        var ownEndpoint = String(chaftController.shareableHostedPeerEndpoint || "").trim()
        var saved = String(chaftController.defaultPeerEndpoint || "").trim()
        var lastDeviceId = String((chaftController.lastPeerContact || {}).deviceId || "")
        var routes = new Set()
        if (saved && saved !== ownEndpoint && chaftController.peerAddressAvailableForSync(saved, false)) {
            routes.add(saved)
        }

        var hints = root.peerEndpointHints.filter(function (hint) {
            return hint.deviceId && hint.deviceId !== chaftController.deviceId
                && hint.endpoint !== ownEndpoint && !root.isPeerEndpointExpired(hint)
                && chaftController.peerAddressAvailableForSync(hint.endpoint, true)
        }).sort(function (left, right) {
            return Number(left.isBackupPeer === true) - Number(right.isBackupPeer === true)
                || Number(right.deviceId === lastDeviceId) - Number(left.deviceId === lastDeviceId)
                || Number(right.physicalMs || 0) - Number(left.physicalMs || 0)
        })
        for (var hint of hints) {
            routes.add(hint.endpoint)
        }
        return Array.from(routes)
    }

    function syncTeammateOptions() {
        if (String(root.workspaceSnapshot.workspaceId || "") !== root.currentWorkspaceId()) {
            return []
        }
        var preferred = root.preferredSyncPeerEndpoint()
        var hints = root.peerEndpointHints.filter(function(hint) {
            return String(hint.deviceId || "").length > 0 && hint.deviceId !== chaftController.deviceId
                && !root.isPeerEndpointExpired(hint)
                && chaftController.peerAddressAvailableForSync(hint.endpoint, true)
        })
        var routes = []
        var seenDevices = new Set()
        if (preferred.length > 0 && !hints.some(function(hint) { return hint.endpoint === preferred })) {
            routes.push({ key: "saved", endpoint: preferred, label: "Saved address", detail: "Set on this device" })
        }
        hints.sort(function(a, b) {
            return Number(b.endpoint === preferred) - Number(a.endpoint === preferred)
                || Number(a.isBackupPeer) - Number(b.isBackupPeer)
                || Number(b.physicalMs || 0) - Number(a.physicalMs || 0)
        })
        for (var hint of hints) {
            if (seenDevices.has(hint.deviceId)) {
                continue
            }
            seenDevices.add(hint.deviceId)
            var member = root.memberByDeviceId(hint.deviceId)
            var name = String((member && member.displayName) || hint.displayName || "").trim()
            routes.push({ key: hint.deviceId, endpoint: hint.endpoint,
                label: name || "Unnamed teammate",
                detail: hint.isBackupPeer ? "Backup address" : "Shared with this workspace" })
        }
        var members = root.members.filter(function(member) {
            return String(member.deviceId || "").length > 0
                && member.deviceId !== chaftController.deviceId
                && !seenDevices.has(member.deviceId)
        })
        members.sort(function(a, b) {
            return Number(Boolean(b.displayName)) - Number(Boolean(a.displayName))
                || Number(b.role === "owner" || b.role === "admin")
                    - Number(a.role === "owner" || a.role === "admin")
                || String(a.displayName || "").localeCompare(String(b.displayName || ""))
        })
        for (var member of members) {
            var name = String(member.displayName || "").trim()
            routes.push({ key: member.deviceId, endpoint: "", name: name,
                label: name || "Unnamed teammate", detail: "No sharing address yet" })
        }
        return peerLogicRoot.disambiguatedSyncTeammates(routes)
    }

    function disambiguatedSyncTeammates(rows) {
        var counts = new Map()
        for (var row of rows) {
            counts.set(row.label, (counts.get(row.label) || 0) + 1)
        }
        for (var option of rows) {
            option.choiceLabel = option.label + (counts.get(option.label) > 1
                ? " · " + root.shortDeviceId(option.key) : "")
        }
        return rows
    }

    function lastPeerContactLabel() {
        var contact = chaftController.lastPeerContact || ({})
        var time = root.physicalMsTimeLabel(contact.contactedAtMs)
        if (time.length === 0) {
            return "No contact recorded this session"
        }
        var member = root.memberByDeviceId(contact.deviceId)
        var name = String((member && member.displayName) || "").trim()
        return "Last contact " + time + (name.length > 0 ? " via " + name + "’s address" : "")
    }

    function preferredInvitePeerEndpoint() {
        return String(chaftController.shareableHostedPeerEndpoint || "").trim()
    }

    function preferredManualBackupPeerEndpoint() {
        var savedPeers = chaftController.backupPeerEndpoints || []
        for (var i = 0; i < savedPeers.length; i++) {
            var savedEndpoint = String(savedPeers[i] || "").trim()
            if (savedEndpoint.length > 0) {
                return savedEndpoint
            }
        }

        var discoveredBackup = root.preferredBackupPeerEndpoint()
        if (discoveredBackup.length > 0) {
            return discoveredBackup
        }

        return root.preferredSyncPeerEndpoint()
    }

    function preferredRetryPeerEndpoint() {
        var discoveredBackup = root.preferredBackupPeerEndpoint()
        if (discoveredBackup.length > 0) {
            return discoveredBackup
        }
        // The controller retries configured backup destinations in order.
        return (chaftController.backupPeerEndpoints || []).length > 0
            ? "" : root.preferredSyncPeerEndpoint()
    }

    function preferredBackupPeerEndpoint() {
        for (var i = 0; i < root.backupPeerEndpointHints.length; i++) {
            var endpoint = String((root.backupPeerEndpointHints[i] || {}).endpoint || "").trim()
            if (endpoint.length > 0) {
                return endpoint
            }
        }
        return ""
    }

    function endpointRouteKind(endpoint) {
        var value = String(endpoint || "").trim().toLowerCase()
        if (value.length === 0) {
            return "none"
        }
        if (value.indexOf("iroh+relay://") === 0
                || value.indexOf("relay://") === 0
                || value.indexOf("relay=") >= 0) {
            return "iroh-relay"
        }
        if (value.indexOf("iroh+discovery://") === 0
                || value.indexOf("discovery://") === 0) {
            return "iroh-discovery"
        }
        if (value.indexOf("iroh://") === 0) {
            return value.indexOf("addr=") >= 0 ? "iroh-direct" : "iroh-discovery"
        }
        if (value.indexOf("direct+tcp://") === 0 || value.indexOf("tcp://") === 0) {
            return "direct-tcp"
        }
        return value.indexOf("://") >= 0 ? "custom" : "direct-tcp"
    }

    function endpointRouteLabel(endpoint) {
        switch (root.endpointRouteKind(endpoint)) {
        case "direct-tcp":
            return "Direct address"
        case "iroh-direct":
            return "Direct address"
        case "iroh-relay":
            return "Relay address"
        case "iroh-discovery":
            return "Discovery address"
        case "custom":
            return "Custom address"
        default:
            return "Not sharing"
        }
    }

    function endpointIsBackupPeer(endpoint) {
        var normalized = String(endpoint || "").trim()
        if (normalized.length === 0) {
            return false
        }
        var savedPeers = chaftController.backupPeerEndpoints || []
        for (var i = 0; i < savedPeers.length; i++) {
            if (String(savedPeers[i] || "").trim() === normalized) {
                return true
            }
        }
        for (var j = 0; j < root.backupPeerEndpointHints.length; j++) {
            if (String((root.backupPeerEndpointHints[j] || {}).endpoint || "").trim() === normalized) {
                return true
            }
        }
        return false
    }

    function activePeerRouteLabel() {
        if (chaftController.runtimeLocked) {
            return "Workspace locked"
        }
        if (chaftController.runtimeUnlockRequired) {
            return "Unlock workspace"
        }
        if (chaftController.rawEventStoreMode) {
            return "Read-only history"
        }
        if (!chaftController.hasRuntimeWorkspace) {
            return "No workspace"
        }
        if (chaftController.syncInFlight) {
            return "Updating"
        }
        if (chaftController.timelineLoadInFlight) {
            return "Loading messages"
        }

        var endpoint = root.preferredSyncPeerEndpoint()
        if (endpoint.length === 0) {
            return (root.queuedPublishableEventCount > 0 || root.queuedBackupEventCount > 0)
                ? "Local history"
                : "Local only"
        }
        return root.endpointIsBackupPeer(endpoint)
            ? "Backup address"
            : root.endpointRouteLabel(endpoint)
    }

    function activePeerRouteDetail() {
        var endpoint = root.preferredSyncPeerEndpoint()
        if (endpoint.length === 0) {
            return root.publishQueueDetailText()
        }
        return endpoint
    }

    function activePeerRouteIsWarning() {
        return chaftController.runtimeLocked
            || chaftController.runtimeUnlockRequired
    }

    function shortDeviceId(deviceId) {
        var value = String(deviceId || "")
        return value.length > 14 ? value.slice(0, 7) + "..." + value.slice(value.length - 4) : value
    }

    function supportDeviceCodeLabel(deviceId) {
        var value = String(deviceId || "").trim()
        if (value.length === 0) {
            return "Unavailable"
        }
        var shortValue = root.shortDeviceId(value)
        return shortValue === value ? value : shortValue + " (full code: " + value + ")"
    }

    function peerEndpointKindLabel(peer) {
        var title = Boolean((peer || {}).isBackupPeer) ? "Backup address" : "Teammate address"
        var route = root.endpointRouteLabel((peer || {}).endpoint)
        return route.length > 0 && route !== "Not sharing" ? title + " - " + route : title
    }

    function peerEndpointDetailLabel(peer) {
        var displayName = String((peer || {}).displayName || "").trim()
        var device = root.shortDeviceId((peer || {}).deviceId)
        var endpointId = String((peer || {}).endpointId || "")
        var expiry = root.peerEndpointExpiryLabel((peer || {}).expiresAtMs)
        var parts = []
        if (displayName.length > 0) {
            parts.push(displayName)
        } else if (device.length > 0) {
            parts.push("Unnamed teammate")
        }
        if (device.length > 0) {
            parts.push("Support code " + device)
        }
        if (endpointId.length > 0) {
            parts.push("Route ID " + root.shortDeviceId(endpointId))
        }
        if (expiry.length > 0) {
            parts.push(expiry)
        }
        return parts.join(" - ")
    }

    function peerEndpointExpiryLabel(expiresAtMs) {
        if (expiresAtMs === undefined || expiresAtMs === null) {
            return ""
        }
        var date = new Date(Number(expiresAtMs))
        if (isNaN(date.getTime())) {
            return ""
        }
        return date.getTime() <= new Date().getTime()
            ? "expired"
            : "until " + Qt.formatDateTime(date, "MMM d HH:mm")
    }

    function isBackupPeerSaved(peerEndpoint) {
        var endpoint = String(peerEndpoint || "").trim()
        var peers = chaftController.backupPeerEndpoints || []
        for (var i = 0; i < peers.length; i++) {
            if (String(peers[i] || "").trim() === endpoint) {
                return true
            }
        }
        return false
    }

    function peerEndpointFormValue() {
        return String(root.peerEndpointField.text || "").trim()
    }

    function peerEndpointFormIsValid() {
        return root.supportedPeerEndpointRouteKind(
            root.peerEndpointFormValue()) !== "unsupported"
    }

    function savePeerEndpointFromField() {
        var endpoint = root.peerEndpointFormValue()
        if (!root.peerEndpointFormIsValid()) {
            root.peerEndpointFormError = "Enter a valid teammate address."
            return false
        }
        if (!chaftController.saveDefaultPeerEndpoint(endpoint)) {
            root.peerEndpointFormError = String(chaftController.syncStatus || "")
                || "Could not save the teammate address."
            return false
        }
        root.peerEndpointFormError = ""
        root.toastHost.show("success", "Teammate address saved.", "", "", 2500)
        return true
    }

    function connectPeerEndpointFromField() {
        var endpoint = root.peerEndpointFormValue()
        if (endpoint.length === 0) {
            return root.syncWorkspaceFromPreferredPeer()
        }
        if (!root.peerEndpointFormIsValid()) {
            root.peerEndpointFormError = "Enter a valid teammate address."
            return false
        }
        root.peerEndpointFormError = ""
        if (!root.runtimeWorkReady || root.workspaceOperationInFlight) {
            return false
        }
        if (!chaftController.syncWorkspace(endpoint)) {
            root.peerEndpointFormError = String(chaftController.syncStatus || "")
            return false
        }
        return true
    }

    function currentWorkspaceId() {
        var selectedWorkspaceId = String(chaftController.selectedWorkspaceId || "")
        if (selectedWorkspaceId.length > 0) {
            return selectedWorkspaceId
        }
        return String(root.workspaceSnapshot.workspaceId || "")
    }

    function channelMuteKey(workspaceId, channelId) {
        var normalizedWorkspaceId = String(workspaceId || "")
        var normalizedChannelId = String(channelId || "")
        return normalizedWorkspaceId.length > 0 && normalizedChannelId.length > 0
            ? normalizedWorkspaceId + "::" + normalizedChannelId
            : ""
    }

    function channelIdMuted(workspaceId, channelId) {
        var key = root.channelMuteKey(workspaceId, channelId)
        return key.length > 0 && root.mutedChannels[key] === true
    }

    function channelMuted(channel) {
        var row = channel || {}
        return root.channelIdMuted(root.currentWorkspaceId(), row.channelId)
    }

    function channelArchived(channel) {
        var row = channel || {}
        return row.archived === true
    }

    function channelMemberCount(channel) {
        var row = channel || {}
        if (row.memberCount !== undefined && row.memberCount !== null) {
            var parsed = Number(row.memberCount)
            if (!isNaN(parsed) && parsed >= 0) {
                var count = Math.floor(parsed)
                if (!root.channelIsDirectMessage(row) || count > 0) {
                    return count
                }
            }
        }
        if (root.channelIsDirectMessage(row)) {
            var directIds = root.channelDirectMessageParticipantDeviceIds(row)
            return directIds.length > 0 ? directIds.length : 2
        }
        return Boolean(row.isPrivate) ? 0 : root.memberCount
    }

    function channelMemberDeviceIds(channel) {
        var row = channel || {}
        var ids = row.memberDeviceIds || []
        var normalized = []
        for (var i = 0; i < ids.length; i += 1) {
            var id = String(ids[i] || "").trim()
            if (id.length > 0 && normalized.indexOf(id) === -1) {
                normalized.push(id)
            }
        }
        return normalized
    }

    function channelDirectMessageParticipantDeviceIds(channel) {
        var row = channel || {}
        if (row.personalNotes === true) {
            return root.channelMemberDeviceIds(row)
        }
        var ids = row.directMessageParticipantDeviceIds || []
        var normalized = []
        for (var i = 0; i < ids.length; i += 1) {
            var id = String(ids[i] || "").trim()
            if (id.length > 0 && normalized.indexOf(id) === -1) {
                normalized.push(id)
            }
        }
        return normalized
    }

    function deviceIdListContains(deviceIds, deviceId) {
        var target = String(deviceId || "").trim()
        if (target.length === 0) {
            return false
        }
        var ids = deviceIds || []
        for (var i = 0; i < ids.length; i += 1) {
            if (String(ids[i] || "") === target) {
                return true
            }
        }
        return false
    }

    function memberByDeviceId(deviceId) {
        var target = String(deviceId || "").trim()
        if (target.length === 0) {
            return null
        }
        for (var i = 0; i < root.members.length; i += 1) {
            if (String(root.members[i].deviceId || "") === target) {
                return root.members[i]
            }
        }
        return null
    }

    function memberAvatarId(member) {
        var row = member || ({})
        var resolvedAvatarId = root.avatarIdForDevice(
            String(row.deviceId || ""))
        if (AvatarCatalog.isValid(resolvedAvatarId)) {
            return resolvedAvatarId
        }
        var directAvatarId = String(row.avatarId || "").trim()
        return AvatarCatalog.isValid(directAvatarId) ? directAvatarId : ""
    }

    function avatarIdForDevice(deviceId) {
        var target = String(deviceId || "").trim()
        if (target.length === 0) {
            return ""
        }
        for (var linkIndex = 0;
                linkIndex < root.personDeviceLinks.length;
                linkIndex += 1) {
            var link = root.personDeviceLinks[linkIndex] || ({})
            if (String(link.deviceId || "").trim() !== target) {
                continue
            }
            var linkedAvatarId = String(
                link.personAvatarId || "").trim()
            if (AvatarCatalog.isValid(linkedAvatarId)) {
                return linkedAvatarId
            }
            var linkedDeviceAvatarId = String(
                link.deviceAvatarId || "").trim()
            if (AvatarCatalog.isValid(linkedDeviceAvatarId)) {
                return linkedDeviceAvatarId
            }
        }
        for (var memberIndex = 0;
                memberIndex < root.members.length;
                memberIndex += 1) {
            var member = root.members[memberIndex] || ({})
            if (String(member.deviceId || "").trim() === target
                    && AvatarCatalog.isValid(member.avatarId)) {
                return String(member.avatarId)
            }
        }
        for (var profileIndex = 0;
                profileIndex < root.profiles.length;
                profileIndex += 1) {
            var profile = root.profiles[profileIndex] || ({})
            if (String(profile.deviceId || "").trim() === target
                    && AvatarCatalog.isValid(profile.avatarId)) {
                return String(profile.avatarId)
            }
        }
        return ""
    }

    function usedWorkspaceAvatarIds() {
        var ids = []
        for (var i = 0; i < root.members.length; i += 1) {
            var member = root.members[i] || ({})
            var avatarId = root.memberAvatarId(member)
            if (!AvatarCatalog.isValid(avatarId)) {
                avatarId = AvatarCatalog.deterministicAvatarId(
                    root.currentWorkspaceId(),
                    String(member.deviceId || ""))
            }
            if (AvatarCatalog.isValid(avatarId)
                    && ids.indexOf(avatarId) === -1) {
                ids.push(avatarId)
            }
        }
        return ids
    }

    function directMessageParticipantDeviceId(channel) {
        var ids = root.channelDirectMessageParticipantDeviceIds(channel)
        var localDeviceId = String(chaftController.deviceId || "").trim()
        for (var i = 0; i < ids.length; i += 1) {
            var deviceId = String(ids[i] || "").trim()
            if (deviceId.length > 0 && deviceId !== localDeviceId) {
                return deviceId
            }
        }
        return ids.length === 1 ? String(ids[0] || "") : ""
    }

    function directMessageAvatarId(channel) {
        var deviceId = root.directMessageParticipantDeviceId(channel)
        var member = root.memberByDeviceId(deviceId)
        return member === null
            ? root.avatarIdForDevice(deviceId)
            : root.memberAvatarId(member)
    }

    function memberAccessRow(member, deviceId) {
        var row = member || ({})
        var normalizedDeviceId = String(deviceId || row.deviceId || "").trim()
        var displayName = member === null ? "" : String(row.displayName || "").trim()
        var hasDisplayName = displayName.length > 0
        return ({
            deviceId: normalizedDeviceId,
            displayLabel: !hasDisplayName
                ? root.unnamedPersonLabel(normalizedDeviceId)
                : displayName,
            grantDisplayLabel: !hasDisplayName ? "Unnamed teammate" : displayName,
            supportLabel: !hasDisplayName && normalizedDeviceId.length > 0
                ? "Support code " + root.shortDeviceId(normalizedDeviceId)
                : "",
            roleLabel: member === null ? "" : root.roleLabel(row.role)
        })
    }

    function membersWithDeviceIds(deviceIds) {
        var rows = []
        var ids = deviceIds || []
        for (var i = 0; i < ids.length; i += 1) {
            var deviceId = String(ids[i] || "").trim()
            if (deviceId.length === 0) {
                continue
            }
            rows.push(root.memberAccessRow(root.memberByDeviceId(deviceId), deviceId))
        }
        return rows
    }

    function channelAccessHistory(channel) {
        return ((channel || {}).accessHistory || [])
    }

    function recentChannelAccessHistory(limit) {
        var rows = root.selectedChannelAccessHistory || []
        var max = Number(limit || 0)
        return max > 0 ? rows.slice(0, max) : rows
    }

    function channelAccessHistoryRows(limit, expanded) {
        var rows = root.selectedChannelAccessHistory || []
        if (expanded) {
            return rows
        }
        var max = Number(limit || 0)
        return max > 0 ? rows.slice(0, max) : rows
    }
}
