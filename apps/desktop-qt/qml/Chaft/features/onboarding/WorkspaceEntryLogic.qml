import QtQuick
import Chaft

QtObject {
    id: entryLogic
    required property var root
    readonly property string readyInviteApprovalRequestId: root.requestAccessContext === true && root.app
        ? root.app.readyApprovalRequestIdForInvite(root.claimableInvite) : ""
    readonly property bool outgoingAccessResponseBlocksJoin: root.requestAccessContext === true
        && root.workspaceCardAllowsRequests && root.app
        && root.app.keyTransferIsInviteResponse()
        && !chaftController.keyTransferFromJoinResponseInbox
    readonly property var savedInviteRequest: findSavedInviteRequest()
    readonly property bool canSwitchToRequestWorkspace: root.incomingAccessRequestForAnotherWorkspace
        && root.app.runtimeWorkReady && root.app.workspaceRailItems.some(function(item) {
            return item.workspaceId === root.incomingAccessRequestWorkspaceId
        })
    readonly property string incomingAccessReviewMessage: root.canReviewIncomingAccessRequest ? ""
        : (canSwitchToRequestWorkspace ? "Switch workspaces to review this request here."
            : (root.incomingAccessRequestForAnotherWorkspace
                ? "Open this request on a Chaft device that has access to its workspace."
                : "Ask someone who manages access for this workspace to review the request."))
    property double replyClockMs: Date.now()

    property Timer replyClock: Timer {
        interval: 5000
        repeat: true
        running: root.visible && root.joinRequestPreparedAction === "sent"
        triggeredOnStart: true
        onTriggered: entryLogic.replyClockMs = Date.now()
    }

    readonly property string joinResponseRecoveryAction: outgoingAccessResponseBlocksJoin
        ? "Save access file" : (readyInviteApprovalRequestId.length > 0 ? "Open access"
            : (savedInviteRequest ? "Resume join" : ""))
    readonly property string joinResponseRecoveryMessage: outgoingAccessResponseBlocksJoin
        ? "Save the access response you prepared for someone else, then continue joining."
        : (readyInviteApprovalRequestId.length > 0 ? "Access is ready. Open it to finish joining."
            : "A join request for this invite is already saved on this Mac.")

    function findSavedInviteRequest() {
        if (!root.requestAccessContext || !root.secureInviteClaim || !root.app) {
            return null
        }
        for (var row of root.app.pendingAccessRequests || []) {
            if (row.isTerminalStatus || row.sourceType !== "invite_claim"
                    || row.workspaceId !== root.claimableInvite.workspaceId
                    || row.sourceInviteId !== root.claimableInvite.inviteId) {
                continue
            }
            var payload = root.app.pendingAccessRequestPayload(row)
            if (payload && payload.kind === "chaft.workspace-invite-claim.v1"
                    && payload.inviteId === root.claimableInvite.inviteId
                    && payload.workspaceId === root.claimableInvite.workspaceId
                    && payload.requestId === row.requestId
                    && payload.deviceId === chaftController.deviceId) {
                return row
            }
        }
        return null
    }

    function reviewIncomingAccessRequest() {
        if (canSwitchToRequestWorkspace) {
            if (!root.app.selectWorkspaceId(root.incomingAccessRequestWorkspaceId)) {
                root.app.toastHost.show("warning", "Couldn’t switch workspaces. This request is still open.")
            }
        } else if (root.canReviewIncomingAccessRequest
                   && root.app.setupPanel.reviewIncomingAccessRequest(root.credentialsText)) {
            root.close()
        }
    }

    function restoreSavedInviteRequest(row) {
        root.joinRequestPreparedWorkspaceLabel = row.workspaceLabel
        root.joinRequestPreparedDisplayName = row.displayLabel
        root.joinRequestPreparedRequestId = row.requestId
        root.joinRequestPreparedAction = row.status === "sent" || row.status === "sent_unpersisted"
            ? "sent" : (row.status === "sending" ? "sending"
                : (row.status === "send_failed" ? "send-failed" : "prepared"))
        root.joinRequestPrepared = true
        // Reuse the saved artifact, including its request ID and signed identity.
        root.stagedJoinRequestId = ""
    }

    function joinRequestWorkspaceId() {
        if (root.workspaceCard !== null) {
            return String(root.workspaceCard.workspaceId || "")
        }
        if (root.approvalInviteNeedsRequest) {
            return String(root.workspaceInvite.workspaceId || "")
        }
        return root.secureInviteClaim
            ? String(root.claimableInvite.workspaceId || "")
            : ""
    }

    function joinRequestWorkspaceName() {
        if (root.workspaceCard !== null) {
            return String(root.workspaceCard.workspaceName || "")
        }
        if (root.approvalInviteNeedsRequest) {
            return String(root.workspaceInvite.workspaceName || "")
        }
        return root.secureInviteClaim
            ? String(root.claimableInvite.workspaceName || "")
            : ""
    }

    function joinRequestTargetLabel() {
        if (root.workspaceCard !== null && root.app) {
            return root.app.workspaceCardLabel(root.workspaceCard)
        }
        if (root.approvalInviteNeedsRequest && root.app) {
            var workspaceName = String(root.workspaceInvite.workspaceName || "").trim()
            if (workspaceName.length > 0) {
                return workspaceName
            }
            var workspaceId = String(root.workspaceInvite.workspaceId || "").trim()
            if (workspaceId.length > 0) {
                return root.app.shortAccessIdentifier(workspaceId)
            }
        }
        if (root.secureInviteClaim && root.app) {
            var claimWorkspaceName = String(root.claimableInvite.workspaceName || "").trim()
            return claimWorkspaceName.length > 0
                ? claimWorkspaceName
                : root.app.shortAccessIdentifier(root.claimableInvite.workspaceId)
        }
        return "Workspace admin"
    }

    function workspaceCardDeliveryDeviceId() {
        if (root.workspaceCard !== null) {
            return String(root.workspaceCard.adminDeviceId || "").trim()
        }
        if (root.approvalInviteNeedsRequest) {
            return String(root.workspaceInvite.inviterDeviceId || "").trim()
        }
        return root.secureInviteClaim
            ? String(root.claimableInvite.inviterDeviceId || "").trim()
            : ""
    }

    function workspaceCardDeliveryDisplayName() {
        if (root.workspaceCard !== null) {
            return String(root.workspaceCard.adminDisplayName || "").trim()
        }
        if (root.approvalInviteNeedsRequest) {
            return String(root.workspaceInvite.inviterDisplayName || "").trim()
        }
        return root.secureInviteClaim
            ? String(root.claimableInvite.inviterDisplayName || "").trim()
            : ""
    }

    function workspaceCardDeliveryPeerEndpoint() {
        if (root.workspaceCard !== null) {
            return String(root.workspaceCard.peerEndpoint || "").trim()
        }
        if (root.approvalInviteNeedsRequest) {
            return String(root.workspaceInvite.peerEndpoint || "").trim()
        }
        if (!root.secureInviteClaim) {
            return ""
        }
        var legacyEndpoint = String(root.claimableInvite.peerEndpoint || "").trim()
        if (!root.claimableInvite.peerSharing) {
            return legacyEndpoint
        }
        var endpoints = chaftController.accessHandoffPeerEndpoints(
            root.claimableInvite, legacyEndpoint)
        return endpoints.length > 0 ? endpoints[0] : ""
    }

    function joinRequestSourceType() {
        if (root.secureInviteClaim) {
            return "invite_claim"
        }
        if (root.approvalInviteNeedsRequest) {
            return "approval_invite"
        }
        if (root.workspaceCard !== null) {
            return "workspace_card"
        }
        return ""
    }

    function joinRequestSourceInviteId() {
        if (root.approvalInviteNeedsRequest) {
            return String(root.workspaceInvite.inviteId || "").trim()
        }
        return root.secureInviteClaim
            ? String(root.claimableInvite.inviteId || "").trim()
            : ""
    }

    function joinRequestSourceDisplayName() {
        if (root.secureInviteClaim) {
            return String(root.claimableInvite.inviterDisplayName || "").trim()
        }
        if (root.approvalInviteNeedsRequest) {
            return String(root.workspaceInvite.inviterDisplayName || "").trim()
        }
        if (root.workspaceCard !== null) {
            return String(root.workspaceCard.adminDisplayName || "").trim()
        }
        return ""
    }

    function joinRequestSourceApprovalPolicy() {
        if (root.secureInviteClaim) {
            return "preapproved"
        }
        return root.approvalInviteNeedsRequest
            ? String(root.workspaceInvite.approvalPolicy || "").trim()
            : ""
    }

    function joinRequestDeliveryLabel() {
        if (root.secureInviteClaim && root.claimableInvite.peerSharing) {
            return "a workspace teammate"
        }
        var displayName = root.workspaceCardDeliveryDisplayName()
        if (displayName.length > 0) {
            return displayName
        }
        var deviceId = root.workspaceCardDeliveryDeviceId()
        if (deviceId.length > 0) {
            return "the workspace admin"
        }
        return "an owner or admin"
    }

    function manualJoinRequestRecipient() {
        return root.secureInviteClaim && root.claimableInvite.peerSharing
            ? "the device that created the invite" : root.joinRequestDeliveryLabel()
    }

    function replyUnconfirmed(row) {
        return row.replyUnconfirmedAt > 0 && replyClockMs >= row.replyUnconfirmedAt
    }

    function joinRequestDisplayNameLabel() {
        var displayName = root.displayNameField.text.trim()
        if (displayName.length > 0) {
            return displayName
        }
        var savedName = root.app ? root.app.localDeviceDisplayName().trim() : ""
        return savedName.length > 0 ? savedName : "You"
    }

    function joinRequestPreparedMessage() {
        var row = root.preparedAccessRequest
        if (root.preparedAccessResponseReceived) {
            return String(row.statusMessage || "")
        }
        var target = root.joinRequestDeliveryLabel()
        if (root.joinRequestPreparedAction === "sending") {
            return (root.secureInviteClaim ? "Contacting " : "Sending your request to ")
                + target + ". Keep this window open until delivery finishes."
        }
        if (root.joinRequestPreparedAction === "sent") {
            if (replyUnconfirmed(row)) {
                return row.unconfirmedReplyMessage
            }
            var sentAt = root.app.backupPeerTimeLabel(row.sentAt || "")
            var time = sentAt.length > 0 ? "Sent " + sentAt + ". " : ""
            return time + (root.secureInviteClaim
                ? "Chaft is checking for access from " + target
                    + ". If access does not arrive, ask an admin for a fresh invite."
                : "Chaft will let you know when access arrives.")
        }
        if (root.joinRequestPreparedAction === "send-failed") {
            if (root.secureInviteClaim && root.claimableInvite.peerSharing && row.autoJoin) {
                return "No listed teammate answered. Chaft will retry while it’s open. You can also send the request to the device that created the invite."
            }
            return root.secureInviteClaim
                ? "Could not reach " + target + ". Try again or send the request to " + manualJoinRequestRecipient() + "."
                : "Could not reach " + target + ". Copy the request link or save the file, then send it to them."
        }
        if (root.joinRequestPreparedAction === "storage-failed") {
            return "Retry saving the request here, or save a separate file to send manually."
        }
        if (root.joinRequestPreparedAction === "save-failed") {
            return root.secureInviteClaim
                ? "The join request was not saved. Try again or copy it instead."
                : "The request file was not saved. Try again or copy the request link."
        }
        if (root.joinRequestPreparedAction === "copied") {
            return root.secureInviteClaim
                ? "Join request copied. Send it to " + manualJoinRequestRecipient() + ", then open the encrypted access response here."
                : "Request link copied. Send it to " + target + ", then open the invite here after approval."
        }
        if (root.joinRequestPreparedAction === "save") {
            return "Send the file to " + manualJoinRequestRecipient() + (root.secureInviteClaim
                ? ", then open their encrypted access response here."
                : ", then open their invite here.")
        }
        if (root.secureInviteClaim && root.claimableInvite.peerSharing
                && root.workspaceCardDeliveryPeerEndpoint().length === 0) {
            return "This link has no usable teammate address. Send the join request to your inviter or ask for a fresh invite."
        }
        return root.secureInviteClaim
            ? "Send this join request to " + manualJoinRequestRecipient() + ". You can return to it in Workspace requests."
            : "Copy the request link or save the file, then send it to " + target + ". You can return to it in Workspace requests."
    }

    function joinRequestPreparedTitle() {
        if (root.preparedAccessResponseReceived) {
            return String(root.preparedAccessRequest.statusTitle || "")
        }
        if (root.joinRequestPreparedAction === "sending") {
            return "Sending request"
        }
        if (root.joinRequestPreparedAction === "sent") {
            return replyUnconfirmed(root.preparedAccessRequest)
                ? "Access still unconfirmed" : "Waiting for " + root.joinRequestDeliveryLabel()
        }
        if (root.joinRequestPreparedAction === "send-failed") {
            return root.secureInviteClaim ? "Couldn't contact workspace" : "Request not sent"
        }
        if (root.joinRequestPreparedAction === "storage-failed") {
            return "Couldn’t save the request on this Mac"
        }
        if (root.joinRequestPreparedAction === "save-failed") {
            return root.secureInviteClaim ? "Join request not saved" : "Request file not saved"
        }
        if (root.joinRequestPreparedAction === "copied") {
            return root.secureInviteClaim ? "Join request copied" : "Request link copied"
        }
        if (root.joinRequestPreparedAction === "save") {
            return "Request saved"
        }
        return root.secureInviteClaim ? "Manual transfer needed" : "Request ready"
    }

    function prepareJoinRequest(action) {
        if (!root.workspaceCardAllowsRequests) {
            return false
        }
        if (!root.displayNameReady) {
            root.displayNameEditing = true
            root.joinRequestDirectSubmitError =
                "Enter the name teammates should see."
            root.displayNameField.forceFieldFocus()
            return false
        }
        var prepared = root.secureInviteClaim
            ? chaftController.prepareWorkspaceInviteClaim(
                JSON.stringify(root.claimableInvite),
                root.displayNameField.text,
                root.joinRequestNoteArea.text,
                root.avatarIdText)
            : chaftController.stageWorkspaceJoinRequest(
                    root.displayNameField.text,
                    root.joinRequestNoteArea.text,
                    root.joinRequestWorkspaceId(),
                    root.joinRequestWorkspaceName(),
                    root.workspaceCardDeliveryDeviceId(),
                    root.workspaceCardDeliveryDisplayName(),
                    root.workspaceCardDeliveryPeerEndpoint(),
                    root.joinRequestSourceType(),
                    root.joinRequestSourceInviteId(),
                    root.joinRequestSourceDisplayName(),
                    root.joinRequestSourceApprovalPolicy())
        if (!prepared) {
            root.joinRequestDirectSubmitError = String(chaftController.syncStatus || "").trim()
                || "Could not prepare the join request."
            return false
        }
        root.joinRequestDirectSubmitError = ""
        root.joinRequestPrepared = true
        root.joinRequestPreparedAction = String(action || "prepared")
        root.joinRequestPreparedWorkspaceLabel = root.joinRequestTargetLabel()
        root.joinRequestPreparedDisplayName = root.joinRequestDisplayNameLabel()
        var preparedRequest = root.app ? root.app.keyTransferObject() : null
        root.joinRequestPreparedRequestId = String(
            (preparedRequest && preparedRequest.requestId) || "").trim()
        root.stagedJoinRequestId = root.joinRequestPreparedRequestId
        root.displayNameEditing = false
        return true
    }

    function joinRequestCanSendDirect() {
        return root.workspaceCardAllowsRequests
            && root.workspaceCardDeliveryPeerEndpoint().length > 0
            && root.app
            && root.app.runtimeAccessReady
    }

    function startWorkspaceAccess() {
        root.joinRequestDirectSubmitError = ""
        if (outgoingAccessResponseBlocksJoin) {
            root.app.openSaveKeyTransferDialog("secure access")
            return
        }
        if (readyInviteApprovalRequestId.length > 0) {
            root.app.openReceivedApprovalInvite(true, readyInviteApprovalRequestId, true)
            return
        }
        if (savedInviteRequest) {
            restoreSavedInviteRequest(savedInviteRequest)
            return
        }
        if (root.joinRequestCanSendDirect()) {
            root.sendPreparedJoinRequest()
            return
        }
        if (root.prepareJoinRequest("prepared") && root.secureInviteClaim
                && root.claimableInvite.peerSharing
                && !root.app.recordPendingAccessRequestFromCurrentJoinRequest("ready_to_send", true)) {
            root.joinRequestDirectSubmitError = "Chaft couldn’t save this request. Copy it or save it as a file to keep it."
        }
    }

    function sendPreparedJoinRequest() {
        if (isRestoredJoinRequest()) {
            if (root.app.sendPendingAccessRequest(root.preparedAccessRequest)) {
                root.joinRequestPreparedAction = "sending"
            }
            return
        }
        if (!root.joinRequestPrepared && !root.prepareJoinRequest("prepared")) {
            return
        }
        if (!canUsePreparedJoinRequest()) {
            return
        }
        if (!root.app.recordPendingAccessRequestFromCurrentJoinRequest(
                "sending", root.secureInviteClaim)) {
            root.joinRequestDirectSubmitError = root.secureInviteClaim
                ? "Chaft hasn’t sent the join request yet."
                : "Chaft hasn’t sent the access request yet."
            root.joinRequestPreparedAction = "storage-failed"
            return
        }
        if (chaftController.submitWorkspaceJoinRequestDirect(
                root.workspaceCardDeliveryPeerEndpoint(),
                root.joinRequestWorkspaceId(),
                chaftController.keyTransferJson)) {
            root.joinRequestDirectSubmitError = ""
            root.joinRequestPreparedAction = "sending"
        } else {
            root.joinRequestDirectSubmitError = String(chaftController.syncStatus || "")
            root.app.recordPendingAccessRequestFromCurrentJoinRequest("send_failed")
            root.joinRequestPreparedAction = "send-failed"
        }
    }

    function copyPreparedJoinRequest() {
        if (isRestoredJoinRequest()) {
            if (root.app.copyPendingAccessRequest(root.preparedAccessRequest)) {
                root.joinRequestPreparedAction = "copied"
            }
            return
        }
        if (!root.joinRequestPrepared && !root.prepareJoinRequest("prepared")) {
            return
        }
        if (!canUsePreparedJoinRequest()) {
            return
        }
        if (root.app.copyKeyTransferArtifact(
                root.secureInviteClaim ? "join request" : "access request")) {
            if (!root.app.recordPendingAccessRequestFromCurrentJoinRequest("copied")) {
                root.joinRequestDirectSubmitError = root.secureInviteClaim
                    ? "Join request copied, but Chaft could not save its pending response details. Keep this dialog open and restore disk access."
                    : "Request copied, but Chaft could not save its pending response details. Keep this dialog open and restore disk access."
                return
            }
            root.joinRequestDirectSubmitError = ""
            root.joinRequestPreparedAction = "copied"
        }
    }

    function savePreparedJoinRequest() {
        if (isRestoredJoinRequest()) {
            root.app.openSavePendingAccessRequestDialog(root.preparedAccessRequest)
            return
        }
        if (!root.joinRequestPrepared && !root.prepareJoinRequest("prepared")) {
            return
        }
        if (!canUsePreparedJoinRequest()) {
            return
        }
        root.joinRequestDirectSubmitError = ""
        var operationToken = root.app.nextKeyTransferFileSaveToken()
        root.joinRequestSaveOperationToken = operationToken
        if (!root.app.openSaveKeyTransferDialog(
                root.secureInviteClaim ? "join request" : "access request",
                operationToken,
                true)) {
            root.joinRequestSaveOperationToken = ""
            root.joinRequestDirectSubmitError = root.secureInviteClaim
                ? "Could not prepare the join request file."
                : "Could not prepare the request file."
            root.joinRequestPreparedAction = "save-failed"
        }
    }

    function editJoinRequest() {
        if (!root.joinRequestCanEditDetails()) {
            return
        }
        root.joinRequestPrepared = false
        root.joinRequestPreparedRequestId = ""
        root.joinRequestDirectSubmitError = ""
        root.joinRequestSaveOperationToken = ""
        root.joinRequestSavedPath = ""
        root.joinRequestNoteExpanded = root.joinRequestNoteArea.text.trim().length > 0
        root.joinRequestNoteArea.forceActiveFocus()
    }

    function joinRequestCanEditDetails() {
        return root.joinRequestPrepared && !isRestoredJoinRequest() && !root.preparedAccessResponseReceived
            && (root.joinRequestPreparedAction === "prepared"
                || root.joinRequestPreparedAction === "save-failed")
    }

    function preparedAccessActionLabel() {
        var action = root.joinRequestPreparedAction
        if (action === "sending") {
            return "Sending…"
        }
        if (root.preparedAccessResponseReceived) {
            return root.preparedAccessRequest.status === "approved" ? "Open access" : "Close"
        }
        if (action === "sent" || action === "copied" || action === "save") {
            return "Close"
        }
        if (action === "storage-failed") {
            return "Retry saving"
        }
        if (action === "save-failed") {
            return "Try saving again"
        }
        if (action === "send-failed") {
            return "Try again"
        }
        if (root.joinRequestCanSendDirect()) {
            return root.secureInviteClaim ? "Join workspace" : "Send request"
        }
        return "Copy request"
    }

    function isRestoredJoinRequest() {
        return root.joinRequestPrepared && root.stagedJoinRequestId.length === 0
            && Boolean(root.preparedAccessRequest.key)
    }

    function stagedJoinRequestMatches(requestId) {
        if (requestId.length === 0 || !root.app.keyTransferIsJoinRequest()) {
            return false
        }
        var artifact = root.app.keyTransferObject()
        return String((artifact && artifact.requestId) || "").trim() === requestId
    }

    function canUsePreparedJoinRequest() {
        if (root.preparedAccessResponseReceived) {
            return false
        }
        if (stagedJoinRequestMatches(root.joinRequestPreparedRequestId)) {
            return true
        }
        root.joinRequestDirectSubmitError =
            "This request is no longer staged. Check Pending access to continue."
        return false
    }

    function releaseTrackedJoinRequest() {
        var requestId = root.stagedJoinRequestId
        if (!stagedJoinRequestMatches(requestId)) {
            return
        }
        var row = root.app.pendingAccessRequestRowByRequestId(requestId)
        var savedArtifact = String(row.artifact || "").trim()
        if (savedArtifact.length > 0 && savedArtifact === root.app.keyTransferFileText().trim()) {
            chaftController.clearKeyTransferJson()
        }
    }

    function finishPreparedJoinRequest() {
        var row = root.preparedAccessRequest
        if (row.status === "approved") {
            root.app.openReceivedApprovalInvite(true, row.requestId)
            return
        }
        if (root.joinRequestPreparedAction === "save" && !row.key
                && (!canUsePreparedJoinRequest()
                    || !root.app.recordPendingAccessRequestFromCurrentJoinRequest("file_ready"))) {
            root.joinRequestDirectSubmitError =
                "The file is saved. Chaft couldn’t save its response tracking. Restore disk access and try again."
            return
        }
        root.close()
    }
}
