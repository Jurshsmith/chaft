import QtQuick
import Chaft

QtObject {
    required property var root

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
        return root.secureInviteClaim
            ? String(root.claimableInvite.peerEndpoint || "").trim()
            : ""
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
        var target = root.joinRequestDeliveryLabel()
        if (root.joinRequestPreparedAction === "sending") {
            return (root.secureInviteClaim ? "Contacting " : "Sending your request to ")
                + target + ". Keep this window open until delivery finishes."
        }
        if (root.joinRequestPreparedAction === "sent") {
            var row = root.app.pendingAccessRequestRowByRequestId(root.joinRequestPreparedRequestId)
            var sentAt = root.app.backupPeerTimeLabel((row && row.sentAt) || "")
            var time = sentAt.length > 0 ? "Sent " + sentAt + ". " : ""
            return time + (root.secureInviteClaim
                ? "Chaft will open the workspace as soon as access arrives."
                : "Chaft will let you know when access arrives.")
        }
        if (root.joinRequestPreparedAction === "send-failed") {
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
        return root.secureInviteClaim
            ? "Send this join request to " + target + ". You can return to it in Workspace requests."
            : "Copy the request link or save the file, then send it to " + target + ". You can return to it in Workspace requests."
    }

    function joinRequestPreparedTitle() {
        if (root.joinRequestPreparedAction === "sending") {
            return root.secureInviteClaim ? "Joining workspace" : "Sending request"
        }
        if (root.joinRequestPreparedAction === "sent") {
            return root.secureInviteClaim ? "Joining workspace"
                : "Waiting for " + root.joinRequestDeliveryLabel()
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
                root.joinRequestNoteArea.text)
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
            return false
        }
        root.joinRequestPrepared = true
        root.joinRequestPreparedAction = String(action || "prepared")
        root.joinRequestPreparedWorkspaceLabel = root.joinRequestTargetLabel()
        root.joinRequestPreparedDisplayName = root.joinRequestDisplayNameLabel()
        var preparedRequest = root.app ? root.app.keyTransferObject() : null
        root.joinRequestPreparedRequestId = String(
            (preparedRequest && preparedRequest.requestId) || "").trim()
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
        if (root.joinRequestCanSendDirect()) {
            root.sendPreparedJoinRequest()
            return
        }
        if (!root.prepareJoinRequest("prepared")) {
            root.joinRequestDirectSubmitError = String(
                chaftController.syncStatus || "Could not prepare the join request.")
        }
    }

    function sendPreparedJoinRequest() {
        if (!root.joinRequestPrepared && !root.prepareJoinRequest("prepared")) {
            if (root.joinRequestDirectSubmitError.length === 0) {
                root.joinRequestDirectSubmitError = "Could not prepare the join request."
            }
            return
        }
        if (root.joinRequestPrepared && !root.app.keyTransferIsJoinRequest()) {
            root.joinRequestDirectSubmitError =
                "Encrypted workspace access has arrived. Open it to finish joining."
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
        if (!root.app.keyTransferIsJoinRequest()) {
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
        if (!root.app.keyTransferIsJoinRequest()) {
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
        return root.joinRequestPrepared
            && (root.joinRequestPreparedAction === "prepared"
                || root.joinRequestPreparedAction === "save-failed")
    }

    function finishPreparedJoinRequest() {
        var status = "ready_to_send"
        if (root.joinRequestPreparedAction === "sent") {
            status = "sent"
        } else if (root.joinRequestPreparedAction === "send-failed") {
            status = "send_failed"
        } else if (root.joinRequestPreparedAction === "copied") {
            status = "copied"
        } else if (root.joinRequestPreparedAction === "save") {
            status = "file_ready"
        }
        var row = root.app.pendingAccessRequestRowByRequestId(
            root.joinRequestPreparedRequestId)
        if (row.status === "approved"
                && root.app.openReceivedApprovalInvite(true, row.requestId)) {
            return
        }
        if (row.status !== "approved" && row.status !== status
                && !root.app.recordPendingAccessRequestFromCurrentJoinRequest(status)) {
            root.joinRequestDirectSubmitError = root.app.keyTransferIsJoinRequest()
                ? "Could not save the pending request. Try again before closing."
                : "This request is no longer staged. Check Pending access to continue."
            return
        }
        root.close()
    }
}
