import QtQuick
import Chaft

QtObject {
    required property var root
    readonly property string readyInviteApprovalRequestId: root.requestAccessContext === true && root.app
        ? root.app.readyApprovalRequestIdForInvite(root.claimableInvite) : ""
    readonly property bool outgoingAccessResponseBlocksJoin: root.requestAccessContext === true
        && root.workspaceCardAllowsRequests && root.app
        && root.app.keyTransferIsInviteResponse()
        && !chaftController.keyTransferFromJoinResponseInbox
    readonly property string joinResponseRecoveryAction: outgoingAccessResponseBlocksJoin
        ? "Save access file" : (readyInviteApprovalRequestId.length > 0 ? "Open access" : "")
    readonly property string joinResponseRecoveryMessage: outgoingAccessResponseBlocksJoin
        ? "Save the access response you prepared for someone else, then continue joining."
        : "Access is ready. Open it to finish joining."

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
            var sentAt = root.app.backupPeerTimeLabel(row.sentAt || "")
            var time = sentAt.length > 0 ? "Sent " + sentAt + ". " : ""
            return time + (root.secureInviteClaim
                ? "Chaft is checking for access from " + target
                    + ". If access does not arrive, ask an admin for a fresh invite."
                : "Chaft will let you know when access arrives.")
        }
        if (root.joinRequestPreparedAction === "send-failed") {
            if (root.secureInviteClaim && root.claimableInvite.peerSharing && row.autoJoin) {
                return "No listed teammate answered. Chaft will retry while it’s open. You can also send the request directly to a teammate."
            }
            return root.secureInviteClaim
                ? "Could not reach " + target + ". Try again or send the join request manually."
                : "Could not reach " + target + ". Copy the request link or save the file, then send it to them."
        }
        if (root.joinRequestPreparedAction === "save-failed") {
            return root.secureInviteClaim
                ? "The join request was not saved. Try again or copy it instead."
                : "The request file was not saved. Try again or copy the request link."
        }
        if (root.joinRequestPreparedAction === "copied") {
            return root.secureInviteClaim
                ? "Join request copied. Send it to " + target + ", then open the encrypted access response here."
                : "Request link copied. Send it to " + target + ", then open the invite here after approval."
        }
        if (root.joinRequestPreparedAction === "save") {
            return "Send the file to " + target + (root.secureInviteClaim
                ? ", then open their encrypted access response here."
                : ", then open their invite here.")
        }
        if (root.secureInviteClaim && root.claimableInvite.peerSharing
                && root.workspaceCardDeliveryPeerEndpoint().length === 0) {
            return "This link has no usable teammate address. Send the join request to your inviter or ask for a fresh invite."
        }
        return root.secureInviteClaim
            ? "Send this join request to " + target + ". You can return to it in Workspace requests."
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
            return "Waiting for " + root.joinRequestDeliveryLabel()
        }
        if (root.joinRequestPreparedAction === "send-failed") {
            return root.secureInviteClaim ? "Couldn't contact workspace" : "Request not sent"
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
        if (!root.joinRequestPrepared && !root.prepareJoinRequest("prepared")) {
            return
        }
        if (!canUsePreparedJoinRequest()) {
            return
        }
        if (!root.app.recordPendingAccessRequestFromCurrentJoinRequest(
                "sending", root.secureInviteClaim)) {
            root.joinRequestDirectSubmitError = root.secureInviteClaim
                ? "Could not save the pending join request."
                : "Could not save the pending access request."
            root.joinRequestPreparedAction = "send-failed"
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
        return root.joinRequestPrepared && !root.preparedAccessResponseReceived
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
