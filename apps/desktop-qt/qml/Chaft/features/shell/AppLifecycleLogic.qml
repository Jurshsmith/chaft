import QtQuick
import QtCore
import Chaft

QtObject {
    id: lifecycle
    required property var root
    property var unavailableSyncRoutes: new Map()
    property Connections syncRouteEvents: Connections {
        target: chaftController
        function onSelectedWorkspaceChanged() { lifecycle.unavailableSyncRoutes.clear() }
        function onWorkspaceSyncRouteFinished(workspaceId, endpoint, reachedPeer) {
            if (workspaceId !== root.currentWorkspaceId()) {
                return
            }
            if (reachedPeer) {
                lifecycle.unavailableSyncRoutes.delete(endpoint)
            } else {
                lifecycle.unavailableSyncRoutes.set(endpoint, Date.now() + 30000)
            }
        }
    }
    property var attachmentFetchJob: ({})
    property var attachmentFetchFailures: ({})
    property var lastAccessResponseEndpointByRequest: ({})
    property var lastPeerShareableRetryByRequest: ({})
    readonly property int peerShareableRetryInterval: 30000
    property string firstHistoryAttemptWorkspaceId: ""
    property string firstHistoryRequestedWorkspaceId: ""
    property var attemptedFirstHistoryEndpoints: []
    property double firstHistoryRetryAt: 0

    function requestHasRecordedResponse(status) {
        return status === "unverified_response" || status === "approved"
            || status === "declined" || status === "closed"
            || status === "profile_pending" || status === "profile_written"
    }

    function recordPendingAccessRequestFromArtifact(status, artifactText,
                                                    selectedAvatarId, autoJoin) {
        var normalizedArtifactText = String(artifactText || "").trim()
        var request = root.parsedCredentialObject(normalizedArtifactText)
        var kind = String((request && request.kind) || "")
        if (kind !== "chaft.workspace-join-request.v1"
                && kind !== "chaft.workspace-invite-claim.v1") {
            return false
        }
        var normalizedStatus = String(status || "ready_to_send").trim()
        if (normalizedStatus !== "sent"
                && normalizedStatus !== "send_failed"
                && normalizedStatus !== "copied"
                && normalizedStatus !== "file_ready"
                && normalizedStatus !== "sending") {
            normalizedStatus = "ready_to_send"
        }
        var workspaceId = String(request.workspaceId || "").trim()
        var requestId = String(request.requestId || "").trim()
        // A workspace can have more than one access handoff in flight. The
        // cryptographic request ID is the correlation key; workspace-keyed
        // entries are read and migrated only for compatibility with older
        // saved state.
        var key = requestId.length > 0 ? requestId : workspaceId
        if (key.length === 0) {
            return false
        }
        if (normalizedArtifactText.length === 0) {
            return false
        }
        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        var existingKey = Object.prototype.hasOwnProperty.call(next, key)
            ? key
            : ""
        if (existingKey.length === 0 && requestId.length > 0) {
            for (var candidateKey in next) {
                if (Object.prototype.hasOwnProperty.call(next, candidateKey)
                        && String((next[candidateKey] || {}).requestId || "").trim()
                            === requestId) {
                    existingKey = candidateKey
                    break
                }
            }
        }
        var existing = root.copyMap(
            existingKey.length > 0 ? next[existingKey] : ({}))
        if (requestHasRecordedResponse(existing.status)
                || root.pendingAccessRequestRowByKey(existingKey).status === "approved") {
            return true
        }
        if (existingKey.length > 0 && existingKey !== key) {
            delete next[existingKey]
        }
        var now = (new Date()).toISOString()
        var avatarId = String(selectedAvatarId || "").trim()
        if (!AvatarCatalog.isValid(avatarId)) {
            avatarId = String(existing.avatarId || "").trim()
        }
        if (!AvatarCatalog.isValid(avatarId)
                && root.workspaceEntryDialog.visible
                && String(request.displayName || "").trim()
                    === root.workspaceEntryDialog.displayNameText.trim()
                && AvatarCatalog.isValid(
                    root.workspaceEntryDialog.avatarIdText)) {
            avatarId = root.workspaceEntryDialog.avatarIdText.trim()
        }
        next[key] = {
            requestId: requestId,
            workspaceId: workspaceId,
            workspaceName: String(request.workspaceName || "").trim(),
            displayName: String(request.displayName || "").trim(),
            avatarId: AvatarCatalog.isValid(avatarId) ? avatarId : "",
            deliveryDisplayName: String(request.deliveryDisplayName || "").trim(),
            deliveryDeviceId: String(request.deliveryDeviceId || "").trim(),
            deliveryPeerEndpoint: String(request.deliveryPeerEndpoint || "").trim(),
            sourceType: String(request.sourceType || "").trim(),
            sourceInviteId: String(request.sourceInviteId || "").trim(),
            sourceDisplayName: String(request.sourceDisplayName || "").trim(),
            sourceApprovalPolicy: String(request.sourceApprovalPolicy || "").trim(),
            autoJoin: kind === "chaft.workspace-invite-claim.v1"
                && (autoJoin === true || existing.autoJoin === true),
            status: normalizedStatus,
            createdAt: String(existing.createdAt || now),
            sentAt: normalizedStatus === "sent"
                ? now
                : String(existing.sentAt || ""),
            lastAttemptAt: normalizedStatus === "send_failed"
                    || normalizedStatus === "sending"
                ? now
                : String(existing.lastAttemptAt || ""),
            artifact: normalizedArtifactText
        }
        return chaftController.storePendingJoinRequests(next)
    }

    function recordPendingAccessRequestFromCurrentJoinRequest(status, autoJoin) {
        if (!root.keyTransferIsJoinRequest()) {
            return false
        }
        return recordPendingAccessRequestFromArtifact(
            status, root.keyTransferFileText(),
            root.workspaceEntryDialog.avatarIdText, autoJoin)
    }

    function pendingAccessRequestCopyText(row) {
        var artifactText = String((row && row.artifact) || "").trim()
        var artifact = root.parsedCredentialObject(artifactText)
        if (artifact !== null) {
            return root.artifactLink("chaft-request:", artifact)
        }
        return artifactText
    }

    function copyPendingAccessRequest(row) {
        if ((row && row.isTerminalStatus) || !(row && row.canShareRequest)) {
            return false
        }
        var text = root.pendingAccessRequestCopyText(row)
        if (text.length === 0) {
            return false
        }
        var secureClaim = String((row && row.sourceType) || "").trim()
            === "invite_claim"
        if (!root.copyTextToClipboard(
                text, secureClaim ? "join request" : "access request")) {
            return false
        }
        if (String((row && row.status) || "").trim() !== "sent") {
            root.updatePendingAccessRequestStatus(row, "copied", "")
        }
        return true
    }

    function openSavePendingAccessRequestDialog(row) {
        if ((row && row.isTerminalStatus) || !(row && row.canShareRequest)) {
            return false
        }
        var artifactText = String((row && row.artifact) || "").trim()
        if (artifactText.length === 0) {
            return false
        }
        root.pendingAccessRequestSaveText = artifactText
        root.pendingAccessRequestSaveKey = String(
            (row && (row.key || row.workspaceId || row.requestId)) || "").trim()
        root.pendingAccessRequestSaveLabel = String(
            (row && row.sourceType) || "").trim() === "invite_claim"
            ? "join request"
            : "access request"
        root.pendingAccessRequestSaveDialog.selectedFile =
            root.credentialSuggestedFileUrl(
                artifactText, root.pendingAccessRequestSaveLabel)
        root.pendingAccessRequestSaveDialog.open()
        return true
    }

    function pendingAccessRequestPayload(row) {
        var artifactText = String((row && row.artifact) || "").trim()
        if (artifactText.length === 0) {
            return null
        }
        var parsed = root.parsedCredentialObject(artifactText)
        return parsed !== null
            && (String(parsed.kind || "") === "chaft.workspace-join-request.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite-claim.v1")
            && String(parsed.deviceId || "").trim().length > 0
            ? parsed
            : null
    }

    function updatePendingAccessRequestStatus(row, status, error) {
        var key = String((row && row.key) || (row && row.workspaceId) || "").trim()
        if (key.length === 0) {
            return false
        }
        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        if (!Object.prototype.hasOwnProperty.call(next, key)) {
            return false
        }
        var updated = root.copyMap(next[key])
        if (requestHasRecordedResponse(updated.status)
                || root.pendingAccessRequestRowByKey(key).status === "approved") {
            return true
        }
        updated.status = String(status || "ready_to_send").trim()
        if (updated.status === "sent") {
            updated.sentAt = (new Date()).toISOString()
            updated.lastAttemptAt = updated.sentAt
        } else if (updated.status === "send_failed") {
            updated.lastAttemptAt = (new Date()).toISOString()
        } else if (updated.status === "ready_to_send"
                   && root.pendingAccessRequestSendingKey === key) {
            updated.lastAttemptAt = (new Date()).toISOString()
        }
        if (String(error || "").trim().length > 0) {
            updated.error = String(error || "").trim()
        } else {
            delete updated.error
        }
        next[key] = updated
        var stored = chaftController.storePendingJoinRequests(next)
        if (stored && key === root.pendingAccessRequestSentUnpersistedKey) {
            root.pendingAccessRequestSentUnpersistedKey = ""
        }
        return stored
    }

    function sendPendingAccessRequest(row) {
        if ((row && row.isTerminalStatus) || !(row && row.canSendDirect)) {
            return false
        }
        var key = String((row && row.key) || (row && row.workspaceId) || "").trim()
        var endpoint = String((row && row.deliveryPeerEndpoint) || "").trim()
        var payload = root.pendingAccessRequestPayload(row)
        if (key.length === 0 || payload === null) {
            return false
        }
        var endpoints = chaftController.accessHandoffPeerEndpoints(payload, endpoint)
        if (endpoints.length === 0) {
            root.toastHost.show("warning", "No teammate address is usable. Ask for a fresh invite or send the request to your inviter.")
            return false
        }
        if (chaftController.joinRequestSubmitInFlight) {
            return false
        }
        root.pendingAccessRequestSendingKey = key
        if (!root.updatePendingAccessRequestStatus(row, "ready_to_send", "")) {
            root.pendingAccessRequestSendingKey = ""
            root.toastHost.show(
                "warning",
                "Could not save the access handoff. Free disk space or restore write access, then try again.",
                "",
                "",
                6000)
            return false
        }
        if (!chaftController.submitWorkspaceJoinRequestDirect(
                    endpoint,
                    String(payload.workspaceId || row.workspaceId || "").trim(),
                    JSON.stringify(payload))) {
            root.pendingAccessRequestSendingKey = ""
            root.updatePendingAccessRequestStatus(row, "send_failed",
                                                  chaftController.syncStatus)
            var secureClaim = String((row && row.sourceType) || "").trim()
                === "invite_claim"
            root.toastHost.show(
                "warning",
                secureClaim
                    ? "Join request not sent. Copy or save it, or try again when "
                        + row.deliveryLabel + " is reachable."
                    : "Request not sent. Copy the request link or try again when "
                        + row.deliveryLabel + " is reachable.",
                "",
                "",
                6000)
            return false
        }
        return true
    }

    function pullPendingAccessRequestResponse(row, userInitiated) {
        if (!(row && row.canCheckResponse)) {
            return false
        }
        if (chaftController.accessEnvelopePullInFlight) {
            return false
        }
        var endpoint = String(row.deliveryPeerEndpoint || "").trim()
        var workspaceId = String(row.workspaceId || "").trim()
        var requestId = String(row.requestId || "").trim()
        if (row.peerShareableHandoff) {
            var payload = root.pendingAccessRequestPayload(row)
            var endpoints = payload ? chaftController.accessHandoffPeerEndpoints(payload, endpoint) : []
            if (endpoints.length === 0) {
                if (userInitiated) {
                    root.toastHost.show("info", "These teammate addresses expired. Ask for a fresh invite.")
                }
                return false
            }
            var previous = lastAccessResponseEndpointByRequest[requestId] || ""
            var index = endpoints.indexOf(previous)
            endpoint = endpoints[(index + 1) % endpoints.length]
        }
        if (endpoint.length === 0 || workspaceId.length === 0) {
            return false
        }
        if (String((row && row.status) || "") === "sent_unpersisted") {
            // Retry the durable status write, but do not block a response
            // check: the request artifact and correlation ID were saved before
            // network submission.
            root.updatePendingAccessRequestStatus(row, "sent", "")
        }
        if (requestId.length === 0
                || !chaftController.pullAccessResponsesFromPeer(
                    endpoint, workspaceId, requestId, userInitiated === true)) {
            return false
        }
        if (row.peerShareableHandoff) {
            var activeEndpoints = ({})
            for (var activeRow of root.pendingAccessRequests) {
                var activeRequestId = String(activeRow.requestId || "").trim()
                if (Object.prototype.hasOwnProperty.call(lastAccessResponseEndpointByRequest, activeRequestId)) {
                    activeEndpoints[activeRequestId] = lastAccessResponseEndpointByRequest[activeRequestId]
                }
            }
            activeEndpoints[requestId] = endpoint
            lastAccessResponseEndpointByRequest = activeEndpoints
        }
        if (userInitiated) {
            root.toastHost.show(
                "info",
                row.peerShareableHandoff ? "Checking a teammate for workspace access."
                    : "Checking for approval from " + String(row.deliveryLabel || "the workspace admin") + ".",
                "",
                "",
                3000)
        }
        return true
    }

    function checkPendingAccessRequestResponse(row) {
        return root.pullPendingAccessRequestResponse(row, true)
    }

    function retryPeerShareableAccessRequest(row, now) {
        if (!row.peerShareableHandoff || row.autoJoin !== true
                || chaftController.joinRequestSubmitInFlight
                || (row.status !== "ready_to_send" && row.status !== "send_failed"
                    && row.status !== "sent" && row.status !== "sent_unpersisted")) {
            return false
        }
        var requestId = String(row.requestId || "").trim()
        var workspaceId = String(row.workspaceId || "").trim()
        var payload = root.pendingAccessRequestPayload(row)
        if (requestId.length === 0 || workspaceId.length === 0 || !payload
                || payload.requestId !== requestId || payload.workspaceId !== workspaceId) {
            return false
        }
        var recordedAttempt = Date.parse(row.lastAttemptAt || row.sentAt || row.createdAt || "")
        var lastAttempt = lastPeerShareableRetryByRequest[requestId] || recordedAttempt
        if (isFinite(lastAttempt) && now >= lastAttempt
                && now - lastAttempt < peerShareableRetryInterval) {
            return false
        }
        var endpoints = chaftController.accessHandoffPeerEndpoints(
            payload, row.deliveryPeerEndpoint || "")
        if (endpoints.length === 0) {
            return false
        }
        var activeAttempts = ({})
        for (var activeRow of root.pendingAccessRequests) {
            var activeId = String(activeRow.requestId || "").trim()
            if (Object.prototype.hasOwnProperty.call(lastPeerShareableRetryByRequest, activeId)) {
                activeAttempts[activeId] = lastPeerShareableRetryByRequest[activeId]
            }
        }
        activeAttempts[requestId] = now
        lastPeerShareableRetryByRequest = activeAttempts
        return chaftController.queueWorkspaceJoinRequestOutbox(
            endpoints[0], workspaceId, row.artifact, true)
    }

    function autoCheckPendingAccessRequestResponse() {
        if (!root.runtimeAccessReady || chaftController.accessEnvelopePullInFlight) {
            return false
        }
        var rows = root.pendingAccessRequests || []
        if (rows.length === 0) {
            root.pendingAccessResponseAutoCheckLastKey = ""
            lastPeerShareableRetryByRequest = ({})
            lastAccessResponseEndpointByRequest = ({})
            return false
        }
        var startIndex = 0
        for (var i = 0; i < rows.length; i++) {
            if (String((rows[i] || {}).key || "").trim()
                    === root.pendingAccessResponseAutoCheckLastKey) {
                startIndex = i + 1
                break
            }
        }
        for (var offset = 0; offset < rows.length; offset++) {
            var row = rows[(startIndex + offset) % rows.length] || ({})
            var queued = retryPeerShareableAccessRequest(row, Date.now())
            if (!row.canCheckResponse && !queued) {
                continue
            }
            root.pendingAccessResponseAutoCheckLastKey =
                String(row.key || row.workspaceId || "").trim()
            return root.pullPendingAccessRequestResponse(row, false) || queued
        }
        return false
    }

    function setPendingAccessRequestReminderHidden(row, hidden) {
        var key = String((row && row.key) || "").trim()
        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        if (key.length === 0 || !Object.prototype.hasOwnProperty.call(next, key)) {
            return false
        }
        var request = root.copyMap(next[key])
        if (hidden) {
            request.reminderHidden = true
        } else {
            delete request.reminderHidden
        }
        next[key] = request
        if (!chaftController.storePendingJoinRequests(next)) {
            root.toastHost.show("warning", "Could not update this request. Try again.", "", "", 5000)
            return false
        }
        return true
    }

    function dismissPendingAccessRequest(row) {
        var key = String((row && row.key) || (row && row.workspaceId) || "").trim()
        if (key.length === 0) {
            return false
        }
        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        if (!Object.prototype.hasOwnProperty.call(next, key)) {
            return false
        }
        if (root.pendingAccessRequestRowByKey(key).status === "approved") {
            root.toastHost.show("info", "Open the approval or hide its reminder to keep it for later.")
            return false
        }
        delete next[key]
        var stored = chaftController.storePendingJoinRequests(next)
        if (stored && key === root.pendingAccessRequestSentUnpersistedKey) {
            root.pendingAccessRequestSentUnpersistedKey = ""
        }
        return stored
    }

    function confirmDismissPendingAccessRequest(row) {
        var key = String((row && row.key) || (row && row.workspaceId) || "").trim()
        if (key.length === 0 || root.pendingAccessRequestRowByKey(key).status === "approved") {
            return false
        }
        var workspace = String((row && row.workspaceLabel) || "this workspace").trim()
        root.confirmDialog.ask(
            "Stop tracking this request?",
            "Chaft will remove the saved request for " + workspace
                + " from this Mac and stop checking for approval. Keep a copy if you want to send it later.",
            "Stop tracking",
            "dismiss-pending-access-request:" + key,
            true)
        return true
    }

    function clearPendingAccessRequestForRequestId(requestId) {
        var normalizedRequestId = String(requestId || "").trim()
        if (normalizedRequestId.length === 0) {
            return false
        }
        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        var removedKeys = []
        for (var key in next) {
            if (Object.prototype.hasOwnProperty.call(next, key)
                    && (String(key).trim() === normalizedRequestId
                        || String((next[key] || {}).requestId || "").trim()
                            === normalizedRequestId)) {
                removedKeys.push(key)
                delete next[key]
            }
        }
        if (removedKeys.length === 0) {
            return false
        }
        var stored = chaftController.storePendingJoinRequests(next)
        if (stored) {
            for (var index = 0; index < removedKeys.length; index++) {
                if (removedKeys[index] === root.pendingAccessRequestSentUnpersistedKey) {
                    root.pendingAccessRequestSentUnpersistedKey = ""
                    break
                }
            }
        }
        return stored
    }

    function clearPendingAccessRequestForWorkspace(workspaceId) {
        var workspaceKey = String(workspaceId || "").trim()
        if (workspaceKey.length === 0) {
            return false
        }
        var next = root.copyMap(chaftController.pendingJoinRequests || ({}))
        var removedKeys = []
        if (Object.prototype.hasOwnProperty.call(next, workspaceKey)) {
            // Legacy state used workspaceId as the storage key. This is an
            // exact compatibility match and is safe to remove.
            removedKeys.push(workspaceKey)
        } else {
            for (var key in next) {
                if (Object.prototype.hasOwnProperty.call(next, key)
                        && String((next[key] || {}).workspaceId || "").trim()
                            === workspaceKey) {
                    removedKeys.push(key)
                }
            }
        }
        // Without a request ID, never guess between concurrent handoffs for
        // the same workspace.
        if (removedKeys.length !== 1) {
            return false
        }
        delete next[removedKeys[0]]
        var stored = chaftController.storePendingJoinRequests(next)
        if (stored) {
            for (var index = 0; index < removedKeys.length; index++) {
                if (removedKeys[index] === root.pendingAccessRequestSentUnpersistedKey) {
                    root.pendingAccessRequestSentUnpersistedKey = ""
                    break
                }
            }
        }
        return stored
    }

    function outputPathWithExtension(path, extension) {
        var value = String(path || "").trim()
        if (value.length === 0) {
            return value
        }
        var slashIndex = Math.max(value.lastIndexOf("/"), value.lastIndexOf("\\"))
        var fileName = value.slice(slashIndex + 1)
        if (fileName.indexOf(".") >= 0) {
            return value
        }
        return value + String(extension || ".json")
    }

    function copyKeyTransferArtifact(label) {
        return root.copyTextToClipboard(
            root.keyTransferCopyText(),
            String(label || root.keyTransferCopyLabel()))
    }

    function nextKeyTransferFileSaveToken() {
        root.keyTransferFileSaveSequence += 1
        return "key-transfer-save-" + String(Date.now()) + "-"
            + String(root.keyTransferFileSaveSequence)
    }

    function openSaveKeyTransferDialog(label, operationToken,
                                       trackPendingAccessRequest) {
        if (root.saveKeyTransferDialog.visible
                || chaftController.keyTransferJson.length === 0) {
            return false
        }
        var transferText = root.keyTransferFileText()
        if (String(transferText || "").trim().length === 0) {
            return false
        }
        var transfer = root.keyTransferObject()
        root.saveKeyTransferDialog.transferText = transferText
        root.saveKeyTransferDialog.transferIsRecoveryBundle = root.keyTransferIsRecoveryBundle()
        root.saveKeyTransferDialog.transferIsOutgoingInviteResponse =
            root.keyTransferIsInviteResponse() && !chaftController.keyTransferFromJoinResponseInbox
        root.saveKeyTransferDialog.transferKind = String(
            (transfer && transfer.kind) || "")
        root.saveKeyTransferDialog.operationToken = String(
            operationToken || root.nextKeyTransferFileSaveToken())
        root.saveKeyTransferDialog.trackPendingAccessRequest =
            trackPendingAccessRequest === true
        root.saveKeyTransferDialog.transferLabel = String(label || root.keyTransferLabel())
        root.saveKeyTransferDialog.selectedFile = root.credentialSuggestedFileUrl(
            transferText, root.saveKeyTransferDialog.transferLabel)
        root.saveKeyTransferDialog.open()
        return true
    }

    function inspectorBodyCopyText() {
        return String(root.inspectorItem.body || "").trim()
    }

    function copyInspectorBody() {
        return root.copyTextToClipboard(
            root.inspectorBodyCopyText(),
            Boolean(root.inspectorItem.bodyTruncated) ? "message preview" : "message text"
        )
    }

    function copyInspectorEventId() {
        return root.copyTextToClipboard(root.inspectorItem.eventId || "", "support ID")
    }

    function copyInspectorMessageId() {
        return root.copyTextToClipboard(root.inspectorItem.messageId || "", "message support ID")
    }

    function attachmentSelectorFor(attachment) {
        var attachmentId = String((attachment && attachment.attachmentId) || "")
        if (attachmentId.length > 0) {
            return attachmentId
        }
        return String((attachment && attachment.blobHash) || "")
    }

    function copyAttachmentSelector(attachment) {
        var selector = root.attachmentSelectorFor(attachment)
        if (selector.length === 0) {
            return false
        }
        return root.copyTextToClipboard(selector, "file support ID")
    }

    function attachmentPreviewsForItem(item) {
        var attachments = (item && item.attachments) || []
        return attachments.slice(0, root.inspectorAttachmentPreviewLimit)
    }

    function attachmentTotalCountForItem(item) {
        var attachments = (item && item.attachments) || []
        var count = Number((item && item.attachmentCount) === undefined
            ? attachments.length
            : item.attachmentCount)
        if (!isFinite(count)) {
            count = attachments.length
        }
        return Math.max(attachments.length, Math.max(0, count))
    }

    function attachmentOverflowLabelForItem(item) {
        var attachments = (item && item.attachments) || []
        var hidden = root.attachmentTotalCountForItem(item)
            - Math.min(attachments.length, root.inspectorAttachmentPreviewLimit)
        if (hidden <= 0) {
            return ""
        }
        return String(hidden) + (hidden === 1 ? " more file on message" : " more files on message")
    }

    function attachmentFileName(displayName) {
        var name = String(displayName || "").split(/[\\/]/).pop()
            .replace(/[<>:"|?*\u0000-\u001f\u007f]/g, "_")
            .replace(/^[. ]+/, "")
            .replace(/[. ]+$/, "")
        if (name.length === 0) {
            name = "Attachment"
        }
        if (Qt.platform.os === "windows"
                && /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\.|$)/i.test(name)) {
            name = "_" + name
        }
        return name
    }

    function openSaveAttachmentDialog(messageId, attachment) {
        var selector = root.attachmentSelectorFor(attachment)
        if (!root.runtimeWorkReady || selector.length === 0 || !messageId
                || !attachment || attachment.localBlobAvailable === false
                || root.saveAttachmentDialog.visible) {
            return false
        }
        var name = attachmentFileName(attachment.displayName)
        var downloads = root.localPathFromUrl(
            StandardPaths.writableLocation(StandardPaths.DownloadLocation))
        var suggested = downloads.length > 0
            ? root.fileUrlFromLocalPath(downloads.replace(/\/$/, "") + "/" + name)
            : root.suggestedFileUrl(name)
        root.saveAttachmentDialog.selectedFile = suggested.replace(/#/g, "%23")
        root.saveAttachmentDialog.workspaceId = root.currentWorkspaceId()
        root.saveAttachmentDialog.messageId = String(messageId || "")
        root.saveAttachmentDialog.attachmentSelector = selector
        root.saveAttachmentDialog.displayName = name
        root.saveAttachmentDialog.open()
        return true
    }

    function showAttachmentSaveResult(outputPath, success, message) {
        if (!success) {
            root.toastHost.show("error", String(message || "Could not save the file. Try again."))
            return
        }
        var fileName = attachmentFileName(outputPath)
        root.toastHost.show(
            "success", "Saved " + fileName + ".",
            Qt.platform.os === "osx" ? "Show in Finder" : "Open folder",
            "reveal-saved-attachment:" + encodeURIComponent(outputPath), 10000)
    }

    function attachmentFetchKey(workspaceId, messageId, selector) {
        return JSON.stringify([workspaceId, messageId, selector])
    }

    function attachmentPeerRoutes() {
        var options = root.syncTeammateOptions().map(function(route) {
            return {endpoint: route.endpoint, name: route.label === "Saved address" ? "the saved teammate" : route.label}
        })
        options.push({endpoint: root.preferredSyncPeerEndpoint(), name: "the saved teammate"})
        options.push({endpoint: root.preferredManualBackupPeerEndpoint(), name: "the backup teammate"})
        var seen = new Set()
        return options.filter(function(route) {
            if (seen.has(route.endpoint) || !chaftController.peerAddressAvailableForSync(route.endpoint, false)) return false
            seen.add(route.endpoint)
            return true
        })
    }

    function attachmentFetchState(messageId, selector) {
        var key = attachmentFetchKey(root.currentWorkspaceId(), messageId, selector)
        if (attachmentFetchJob.key === key) return "fetching"
        var failure = attachmentFetchFailures[key]
        if (!failure) return ""
        var routes = attachmentPeerRoutes()
        if (routes.length === 0) return "no_route"
        return failure.attempted.length > 0 && routes.some(function(route) {
            return !failure.attempted.includes(route.endpoint)
        }) ? "alternate" : "retry"
    }

    function fetchAttachment(messageId, attachment, address, catalog) {
        var workspaceId = root.currentWorkspaceId()
        var selector = root.attachmentSelectorFor(attachment)
        if (!root.runtimeWorkReady || workspaceId.length === 0 || !messageId
                || selector.length === 0 || attachment.localBlobAvailable !== false) {
            return false
        }
        if (root.workspaceOperationInFlight || attachmentFetchJob.key) {
            root.toastHost.show("info", "Wait for the current workspace check to finish before fetching this file.")
            return false
        }
        var key = attachmentFetchKey(workspaceId, messageId, selector)
        var failure = attachmentFetchFailures[key] || ({attempted: []})
        var attempted = failure.attempted
        var routes = attachmentPeerRoutes()
        var route = routes.find(function(candidate) { return !attempted.includes(candidate.endpoint) })
        if (address) {
            if (!chaftController.peerAddressAvailableForSync(address, false)) return false
            route = {endpoint: address, name: "the teammate at this address"}
        } else if (!route && routes.length > 0) {
            route = routes[0]
            attempted = []
        }
        if (!route) {
            var failures = Object.assign({}, attachmentFetchFailures)
            failures[key] = {attempted: attempted}
            attachmentFetchFailures = failures
            if (!catalog) {
                if (root.compactInspectorVisible) root.closeInspectorDetails()
                focusPeerAddressField("Add the address of a teammate who has this file, then try Fetch again.")
            }
            return false
        }
        attachmentFetchJob = {key: key, workspaceId: workspaceId, messageId: messageId, selector: selector,
            blobHash: String(attachment.blobHash || ""), displayName: attachmentFileName(attachment.displayName),
            peerName: route.name, attempted: attempted.concat(route.endpoint)}
        if (!chaftController.pullWorkspace(route.endpoint)) {
            finishAttachmentFetch(workspaceId, "not_started", [])
            return false
        }
        return true
    }

    function finishAttachmentFetch(workspaceId, outcome, receivedBlobHashes) {
        var job = attachmentFetchJob
        if (!job.key || job.workspaceId !== workspaceId) return
        attachmentFetchJob = ({})
        var failures = Object.assign({}, attachmentFetchFailures)
        var item = workspaceId === root.currentWorkspaceId() ? root.timelineMessageItemById(job.messageId) : null
        var file = item && (item.attachments || []).find(function(attachment) {
            return root.attachmentSelectorFor(attachment) === job.selector
        })
        if ((file && file.localBlobAvailable === true) || (job.blobHash && Array.from(receivedBlobHashes || []).includes(job.blobHash))) {
            delete failures[job.key]
            if (workspaceId === root.currentWorkspaceId()) root.toastHost.show("success", job.displayName + " is ready to save.")
        } else {
            failures[job.key] = {attempted: job.attempted}
            if (workspaceId === root.currentWorkspaceId()) {
                var message = outcome === "not_started" ? "Couldn’t start checking for " + job.displayName + "."
                    : outcome === "failed" ? "Couldn’t reach " + job.peerName + " to fetch " + job.displayName + "."
                    : job.peerName + " didn’t provide " + job.displayName + "."
                root.toastHost.show("info", message + " Try another teammate or check again later.")
            }
        }
        attachmentFetchFailures = failures
    }

    readonly property var updatePolicyController: typeof updateController === "undefined" ? null : updateController

    function updateSyncBlockedByPolicy() {
        return updatePolicyController !== null && Boolean(updatePolicyController.syncBlocked)
    }

    function nextAutomaticSyncEndpoint() {
        var now = Date.now()
        for (var [endpoint, retryAt] of unavailableSyncRoutes) {
            if (retryAt <= now) {
                unavailableSyncRoutes.delete(endpoint)
            }
        }
        return root.preferredSyncPeerEndpoint(unavailableSyncRoutes)
    }

    function syncSelectedPeerIfReady() {
        if (!root.workspaceTransportReady
                || updateSyncBlockedByPolicy()
                || root.workspaceOperationInFlight
                || root.pendingEntryDisplayNameUpdateInFlight
                || !root.autoSyncEnabled) {
            return
        }
        if (!root.workspaceDeleted && root.pendingJoinPeerEndpointTargetsCurrentWorkspace()
                && root.pullPendingJoinPeerIfReady()) {
            return
        }
        if (chaftController.peerHosting
                && root.hostedRuntimeReconcileDue) {
            if (root.reconcileHostedRuntimeIfReady()) {
                return
            }
            root.hostedRuntimeReconcileDue = false
        }
        if (!root.workspaceDeleted && firstHistoryBootstrapEndpoints().length > 0) {
            return
        }
        var endpoint = nextAutomaticSyncEndpoint()
        if (endpoint.length > 0) {
            if (chaftController.syncWorkspaceIfIdle(endpoint)
                    && chaftController.peerHosting) {
                // Ensure inbound writes are materialized before another
                // network sync can occupy the serialized workspace worker.
                root.hostedRuntimeReconcileDue = true
            }
        }
    }

    function scheduleImmediatePeerSync() {
        if (!root.runtimeWorkReady || !root.autoSyncEnabled
                || updateSyncBlockedByPolicy()
                || root.preferredSyncPeerEndpoint().length === 0) {
            root.immediateSyncPending = false
            return false
        }
        root.immediateSyncPending = true
        root.immediateSyncDebounce.interval = 180
        root.immediateSyncDebounce.restart()
        return true
    }

    function flushImmediatePeerSync() {
        if (!root.immediateSyncPending) {
            return false
        }
        var endpoint = nextAutomaticSyncEndpoint()
        if (!root.runtimeWorkReady || !root.autoSyncEnabled
                || updateSyncBlockedByPolicy()
                || endpoint.length === 0) {
            root.immediateSyncPending = false
            return false
        }
        if (root.workspaceOperationInFlight
                || root.pendingEntryDisplayNameUpdateInFlight
                || root.pendingJoinPeerEndpointTargetsCurrentWorkspace()) {
            root.immediateSyncDebounce.interval = 250
            root.immediateSyncDebounce.restart()
            return false
        }
        if (chaftController.syncWorkspaceIfIdle(endpoint)) {
            root.immediateSyncPending = false
            root.immediateSyncDebounce.interval = 180
            return true
        }
        root.immediateSyncDebounce.interval = 750
        root.immediateSyncDebounce.restart()
        return false
    }

    function reconcileHostedRuntimeIfReady() {
        if (root.workspaceTransportReady
                && chaftController.peerHosting
                && !root.workspaceOperationInFlight
                && !root.pendingEntryDisplayNameUpdateInFlight) {
            if (chaftController.reconcileRuntimeSnapshotIfIdle()) {
                root.hostedRuntimeReconcileDue = false
                return true
            }
        }
        return false
    }

    function rememberJoinWaitingForPeer(workspaceId, notify, source, privateRoomCount,
                                        bootstrapRoutes, primaryEndpoint) {
        var entrySource = String(source || "access").trim()
        var count = privateRoomCount === undefined ? -1 : Number(privateRoomCount)
        if (!chaftController.rememberFirstHistory(workspaceId, entrySource, count,
                bootstrapRoutes || [], String(primaryEndpoint || ""))) {
            root.toastHost.show("warning", "Chaft could not save this history reminder.", "", "", 5000)
        }
        if (notify !== false) {
            var toastMessage = entrySource === "recovery"
                ? "Message keys imported. A teammate may still need to share access or history."
                : "You joined the workspace. Earlier messages need a reachable teammate."
            root.toastHost.show(
                "info",
                toastMessage,
                "",
                "",
                5000)
        }
    }

    function clearJoinWaitingForPeer(workspaceId) {
        if (!chaftController.dismissFirstHistory(workspaceId)) {
            root.toastHost.show("warning", "Chaft could not save your reminder preference.", "", "", 5000)
        }
    }

    function historySyncStatusSucceeded(status) {
        var normalized = String(status || "").trim().toLowerCase()
        return normalized.indexOf("fetched ") === 0
            || normalized.indexOf("synced ") === 0
            || normalized.indexOf("up to date") === 0
    }

    function firstSyncWaitingTitleText() {
        return root.pendingFirstHistory.source === "recovery"
            ? "Message keys imported"
            : "You joined the workspace"
    }

    function recoveryPrivateRoomRestoreText() {
        var count = Number(root.pendingFirstHistory.privateRoomCount)
        if (count > 0) {
            return "Keys imported for " + String(count) + " private "
                + (count === 1 ? "room" : "rooms")
                + "."
        }
        if (count === 0) {
            return "No private-room keys were included in this key kit."
        }
        return "Private rooms may need a reachable teammate."
    }

    function firstSyncWaitingDetailText() {
        if (root.pendingJoinPullWorkspaceId === root.currentWorkspaceId()) {
            return "Checking for earlier messages with a teammate."
        }
        if (chaftController.peerUpdateState === "history_unavailable") {
            return "The last teammate checked had no workspace history. Try a different teammate."
        }
        if (chaftController.peerUpdateState === "failed") {
            return "The last history check failed. Try another teammate or retry when they have Chaft open."
        }
        if (root.autoSyncEnabled && firstHistoryBootstrapEndpoints().length > 0) {
            return "Chaft will fetch earlier messages when a teammate is reachable."
        }
        if (chaftController.peerUpdateState === "catching_up") {
            return "Earlier messages are still catching up."
        }
        if (root.pendingFirstHistory.source === "recovery") {
            return firstHistoryPeerEndpoint().length > 0
                ? root.recoveryPrivateRoomRestoreText()
                    + " Fetch history from a teammate who has access."
                : root.recoveryPrivateRoomRestoreText()
                    + " Add a teammate address to fetch history."
        }
        return firstHistoryPeerEndpoint().length > 0
            ? "Fetch earlier messages when your teammate has Chaft open."
            : "Add the address of a teammate who has earlier messages."
    }

    function firstSyncWaitingActionLabel() {
        if (root.pendingJoinPullWorkspaceId === root.currentWorkspaceId()) {
            return "Checking…"
        }
        if (chaftController.peerUpdateState === "history_unavailable") {
            return untriedFirstHistoryEndpoint().length > 0 ? "Try another teammate" : "Change address"
        }
        if (chaftController.peerUpdateState === "failed" && firstHistoryPeerEndpoint().length > 0) {
            return untriedFirstHistoryEndpoint().length > 0 ? "Try another teammate" : "Retry history"
        }
        return firstHistoryPeerEndpoint().length > 0 ? "Fetch history" : "Add address"
    }

    function firstSyncWaitingHelpNeedText() {
        if (firstHistoryPeerEndpoint().length > 0) {
            return "Please keep Chaft open while I fetch history from your address."
        }
        return "Please open Chaft, send me your address, and keep Chaft open while I fetch history."
    }

    function firstSyncWaitingHelpCopyText() {
        var lines = [
            "Chaft history help",
            "Workspace: " + String(root.workspaceSnapshot.name || "Workspace").trim(),
            "Status: " + root.firstSyncWaitingTitleText(),
            "What Chaft sees: " + root.firstSyncWaitingDetailText(),
            "What I need: " + root.firstSyncWaitingHelpNeedText(),
            "This device: " + root.supportDeviceCodeLabel(chaftController.deviceId)
        ]
        var endpoint = firstHistoryPeerEndpoint()
        if (endpoint.length > 0) {
            lines.push("Teammate address: " + endpoint)
        }
        return lines.join("\n")
    }

    function copyFirstSyncWaitingHelpNote() {
        return root.copyTextToClipboard(
            root.firstSyncWaitingHelpCopyText(),
            "history help"
        )
    }

    function confirmHideFirstSyncWaiting() {
        root.confirmDialog.ask(
            "Hide history reminder",
            "Hide this history reminder? You can still add a teammate address and fetch history later.",
            "Hide",
            "hide-first-sync-waiting:" + root.currentWorkspaceId(),
            false)
        return true
    }

    function focusPeerAddressField(helpText) {
        if (root.channelDetailsPopup.opened) {
            root.channelDetailsPopup.close()
        }
        root.syncDrawerOpen = true
        root.syncAdvancedToolsOpen = true
        Qt.callLater(function() {
            root.peerEndpointField.forceActiveFocus()
            root.peerEndpointField.selectAll()
        })
        root.toastHost.show(
            "info",
            helpText || "Ask someone with this history to open Chaft, then paste the address they share.",
            "",
            "",
            4500)
        return true
    }

    function untriedFirstHistoryEndpoint() {
        return firstHistoryBootstrapEndpoints().find(function(endpoint) {
            return attemptedFirstHistoryEndpoints.indexOf(endpoint) < 0
        }) || ""
    }

    function showFirstHistoryStartFailure() {
        root.toastHost.show("warning", "Couldn’t start a history check. Try again, or choose another teammate address.")
        return false
    }

    function handleFirstSyncWaitingAction() {
        var alternate = untriedFirstHistoryEndpoint()
        if (chaftController.peerUpdateState === "history_unavailable" && !alternate) {
            return root.focusPeerAddressField()
        }
        if (firstHistoryBootstrapEndpoints().length > 0) {
            if (root.workspaceOperationInFlight) {
                return false
            }
            firstHistoryRetryAt = 0
            if (!alternate) {
                attemptedFirstHistoryEndpoints = []
            }
            if (pullPendingJoinPeerIfReady(true)) {
                firstHistoryRequestedWorkspaceId = root.currentWorkspaceId()
                return true
            }
            return showFirstHistoryStartFailure()
        }
        var endpoint = firstHistoryPeerEndpoint()
        if (endpoint.length === 0
                || chaftController.peerUpdateState === "history_unavailable") {
            return root.focusPeerAddressField()
        }
        if (!root.runtimeWorkReady || root.workspaceOperationInFlight
                || !chaftController.pullWorkspace(endpoint)) {
            return showFirstHistoryStartFailure()
        }
        var workspaceId = root.currentWorkspaceId()
        forgetPendingJoinPeerEndpoint(workspaceId)
        root.pendingJoinPullWorkspaceId = workspaceId
        return true
    }

    function firstHistoryBootstrapEndpoints() {
        var history = root.pendingFirstHistory || ({})
        var routes = history.bootstrapRoutes || []
        var primary = String(history.primaryEndpoint || "").trim()
        if (!history.source && primary.length === 0 && routes.length === 0) {
            return []
        }
        var endpoints = []
        var saved = String(chaftController.defaultPeerEndpoint || "").trim()
        for (var directEndpoint of [saved, primary]) {
            if (directEndpoint.length > 0 && endpoints.indexOf(directEndpoint) < 0
                    && chaftController.peerAddressAvailableForSync(directEndpoint, false)) {
                endpoints.push(directEndpoint)
            }
        }
        for (var route of routes) {
            var endpoint = String(route.endpoint || "").trim()
            if (Number(route.expiresAtMs) > Date.now()
                    && endpoint.length > 0 && endpoints.indexOf(endpoint) < 0
                    && chaftController.peerAddressAvailableForSync(endpoint, true)) {
                endpoints.push(endpoint)
            }
        }
        var excluded = new Set(endpoints)
        var discovered = root.preferredSyncPeerEndpoint(excluded)
        while (discovered && !excluded.has(discovered)) {
            endpoints.push(discovered)
            excluded.add(discovered)
            discovered = root.preferredSyncPeerEndpoint(excluded)
        }
        return endpoints
    }

    function firstHistoryPeerEndpoint() {
        return root.preferredSyncPeerEndpoint()
            || String(root.pendingJoinPeerEndpoints[root.currentWorkspaceId()] || "").trim()
            || firstHistoryBootstrapEndpoints()[0] || ""
    }

    function forgetPendingJoinPeerEndpoint(workspaceId) {
        var endpoints = Object.assign({}, root.pendingJoinPeerEndpoints)
        delete endpoints[workspaceId]
        root.pendingJoinPeerEndpoints = endpoints
    }

    function nextPendingJoinPeerEndpoint() {
        var workspaceId = root.currentWorkspaceId()
        var initial = String(root.pendingJoinPeerEndpoints[workspaceId] || "").trim()
        if (initial.length > 0) {
            return initial
        }
        var endpoints = firstHistoryBootstrapEndpoints()
        if (firstHistoryAttemptWorkspaceId !== workspaceId
                || (firstHistoryRetryAt > 0 && Date.now() >= firstHistoryRetryAt)) {
            return endpoints[0] || ""
        }
        return untriedFirstHistoryEndpoint()
    }

    function pendingJoinPeerEndpointTargetsCurrentWorkspace() {
        return (root.autoSyncEnabled || firstHistoryRequestedWorkspaceId === root.currentWorkspaceId())
            && nextPendingJoinPeerEndpoint().length > 0
    }

    function pullPendingJoinPeerIfReady(userInitiated) {
        var workspaceId = root.currentWorkspaceId()
        if ((!root.autoSyncEnabled && userInitiated !== true
                    && firstHistoryRequestedWorkspaceId !== workspaceId)
                || !root.runtimeWorkReady || root.workspaceOperationInFlight
                || root.pendingEntryDisplayNameUpdateInFlight) {
            return false
        }
        var endpoint = nextPendingJoinPeerEndpoint()
        if (endpoint.length === 0 || !chaftController.pullWorkspace(endpoint)) {
            return false
        }
        forgetPendingJoinPeerEndpoint(workspaceId)
        if (firstHistoryAttemptWorkspaceId !== workspaceId || firstHistoryRetryAt > 0) {
            firstHistoryAttemptWorkspaceId = workspaceId
            attemptedFirstHistoryEndpoints = []
            firstHistoryRetryAt = 0
        }
        attemptedFirstHistoryEndpoints = attemptedFirstHistoryEndpoints.concat(endpoint)
        root.pendingJoinPullWorkspaceId = workspaceId
        return true
    }

    function handleFirstHistoryCheckFinished(workspaceId, outcome) {
        if (root.pendingJoinPullWorkspaceId !== workspaceId) {
            return
        }
        root.pendingJoinPullWorkspaceId = ""
        var manualFetch = firstHistoryRequestedWorkspaceId === workspaceId
        if (root.currentWorkspaceId() !== workspaceId) {
            if (manualFetch) {
                firstHistoryRequestedWorkspaceId = ""
            }
            if (firstHistoryAttemptWorkspaceId === workspaceId) {
                firstHistoryAttemptWorkspaceId = ""
            }
            return
        }
        if (outcome === "checked") {
            firstHistoryRequestedWorkspaceId = ""
            firstHistoryAttemptWorkspaceId = ""
            if (chaftController.peerHosting) {
                chaftController.refreshHostedPeerEndpointHint()
            }
            root.toastHost.show("success", "History checked with a teammate.", "", "", 4000)
        } else if (firstHistoryBootstrapEndpoints().length > 0) {
            if (nextPendingJoinPeerEndpoint().length > 0) {
                root.scheduleControllerIdleWork()
            } else {
                firstHistoryRequestedWorkspaceId = ""
                firstHistoryRetryAt = Date.now() + 30000
                if (manualFetch) {
                    root.toastHost.show("warning", "Couldn’t fetch history. Try again when a teammate is reachable.", "", "", 5000)
                }
            }
        } else {
            firstHistoryRequestedWorkspaceId = ""
            if (outcome === "failed") {
                root.toastHost.show("warning", "Couldn’t fetch history. Try again when a teammate is reachable.", "", "", 5000)
            }
        }
    }

    function repairHistoryFromPeer() {
        if (!root.runtimeWorkReady || root.workspaceOperationInFlight) {
            return false
        }
        var endpoint = root.preferredSyncPeerEndpoint()
        if (endpoint.length === 0) {
            return false
        }
        return chaftController.pullWorkspace(endpoint)
    }

    function syncWorkspaceFromPreferredPeer() {
        var endpoint = root.preferredSyncPeerEndpoint()
        return root.runtimeWorkReady
            && !root.workspaceOperationInFlight
            && endpoint.length > 0
            && chaftController.syncWorkspace(endpoint)
    }

    function openPrivateRoomKeyCheck(payload) {
        var target = payload.split("::").map(decodeURIComponent)
        if (target.length !== 2 || !target[0] || !target[1]) return false
        if (!root.runtimeWorkReady || root.currentWorkspaceId() !== target[0]) {
            root.toastHost.show("info", "Open the workspace where this message failed, then check for the key from that room.")
            return false
        }
        var channel = root.channelById(target[1])
        if (!channel.isPrivate || !root.selectChannelId(target[1], false) || root.selectedChannelKey !== target[1]) {
            root.toastHost.show("info", "Open the room where this message failed, then check for its key.")
            return false
        }
        return checkSelectedPrivateRoomKey()
    }

    function checkSelectedPrivateRoomKey() {
        var endpoint = root.preferredSyncPeerEndpoint()
        if (endpoint.length === 0) {
            root.syncDrawerOpen = true
            root.toastHost.show(
                "warning",
                "Add a reachable teammate address from someone who can open this private room.",
                "",
                "",
                6000)
            return false
        }
        if (root.workspaceOperationInFlight) {
            root.immediateSyncPending = true
            root.immediateSyncDebounce.restart()
            return true
        }
        return chaftController.syncWorkspace(endpoint)
    }

    function publishWorkspaceToPreferredPeer() {
        var endpoint = root.preferredSyncPeerEndpoint()
        return root.runtimeWorkReady
            && !root.workspaceOperationInFlight
            && endpoint.length > 0
            && chaftController.publishWorkspace(endpoint)
    }

    function backupWorkspaceToPreferredPeer() {
        var endpoint = root.preferredManualBackupPeerEndpoint()
        return root.runtimeWorkReady
            && !root.workspaceOperationInFlight
            && endpoint.length > 0
            && chaftController.backupWorkspace(endpoint)
    }

    function pullWorkspaceFromPreferredPeer() {
        var endpoint = root.preferredSyncPeerEndpoint()
        return root.runtimeWorkReady
            && !root.workspaceOperationInFlight
            && endpoint.length > 0
            && chaftController.pullWorkspace(endpoint)
    }

    function retryBlobTransfersWithPreferredPeers() {
        var endpoint = root.preferredRetryPeerEndpoint()
        return root.runtimeWorkReady
            && !root.workspaceOperationInFlight
            && chaftController.retryBlobTransfers(endpoint)
    }

    function repairStorageMetadata() {
        return root.runtimeWorkReady
            && root.storageMetadataRepairSuggested
            && chaftController.repairWorkspaceStorageMetadata()
    }

    function messageShareTarget(eventId) {
        if (!root.runtimeWorkReady || root.workspaceOperationInFlight
                || String(eventId || "").length === 0) {
            return null
        }
        var endpoint = root.preferredSyncPeerEndpoint()
        var workspaceId = root.currentWorkspaceId()
        if (endpoint.length === 0 || workspaceId.length === 0) {
            return null
        }
        var hints = root.peerEndpointHints || []
        var hint = hints.find(function(peer) { return peer.endpoint === endpoint })
        var label = hint ? root.peerEndpointDetailLabel(hint) : "Saved peer address"
        return { eventId: eventId, workspaceId: workspaceId, endpoint: endpoint, label: label }
    }

    function confirmMessageShare(target) {
        var current = root.messageShareTarget(target.eventId)
        if (!current || current.workspaceId !== target.workspaceId
                || current.endpoint !== target.endpoint) {
            root.showInfo("Peer changed", "Open the message menu again to review the current recipient.")
            return false
        }
        if (!chaftController.publishEventWithTrustSnapshot(target.eventId, target.endpoint)) {
            root.showInfo("Could not share message", String(chaftController.syncStatus || "Try again when the peer is reachable."))
            return false
        }
        return true
    }

    function backupConfiguredPeerIfReady() {
        var backupPeers = chaftController.backupPeerEndpoints || []
        if (!root.autoBackupEnabled || !root.workspaceTransportReady
                || root.workspaceOperationInFlight || !root.hasAutoBackupTargets) {
            return
        }
        if (backupPeers.length > 0 && chaftController.backupConfiguredPeersIfIdle()) {
            return
        }

        var discoveredBackup = root.preferredBackupPeerEndpoint()
        if (discoveredBackup.length > 0) {
            chaftController.backupWorkspaceIfIdle(discoveredBackup)
        }
    }
}
