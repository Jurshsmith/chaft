import QtQuick
import Chaft

QtObject {
    required property var setupScroll
    readonly property var app: setupScroll.app

    function workspaceInviteLabel(invite) {
        if (setupScroll.workspaceInviteUsesClaims(invite)) {
            var inviteLabel = setupScroll.workspaceInviteTrackingLabel(invite)
            if (inviteLabel.length > 0) {
                return inviteLabel
            }
            var maximum = setupScroll.workspaceInviteMaxClaims(invite)
            return maximum === 1
                ? "Single-use invite"
                : maximum + "-join invite"
        }
        var name = String((invite
            && (invite.inviteeDisplayName || invite.displayName)) || "").trim()
        if (name.length > 0) {
            return name
        }
        var deviceId = String((invite && invite.inviteeDeviceId) || "").trim()
        return deviceId.length > 0
            ? setupScroll.app.unnamedPersonLabel(deviceId)
            : "Teammate"
    }

    function workspaceInviteTrackingLabel(invite) {
        if (!setupScroll.workspaceInviteUsesClaims(invite)) {
            return ""
        }
        // Older v2 snapshots exposed the tracking label as displayName. Keep
        // that compatibility path without treating it as recipient identity.
        return String((invite && (invite.inviteLabel || invite.displayName))
            || "").trim()
    }

    function workspaceInviteAccessLabel(invite) {
        var label = setupScroll.app.roleLabel(
            invite && invite.role ? invite.role : "member") + " access"
        if (setupScroll.workspaceInviteUsesClaims(invite)) {
            label += " · " + setupScroll.workspaceInviteClaimAvailabilityLabel(invite)
        }
        return label
    }

    function workspaceInviteExpirySummary(invite) {
        var label = setupScroll.app.inviteExpiryLabel(invite ? invite.expiresAt : "")
        return label.length > 0
            ? label.charAt(0).toUpperCase() + label.slice(1)
            : ""
    }

    function workspaceInviteStatus(invite) {
        var normalized = String((invite && invite.status) || "").trim().toLowerCase()
        if (normalized === "invited" && setupScroll.app.inviteExpired(invite.expiresAt)) {
            return "expired"
        }
        return normalized
    }

    function workspaceInviteRequiresApproval(invite) {
        return String((invite && invite.approvalPolicy) || "preapproved").trim()
            === "admin_required"
    }

    function workspaceInviteStatusLabel(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        if (status === "accepted") {
            if (setupScroll.workspaceInviteUsesClaims(invite)) {
                return setupScroll.workspaceInviteMaxClaims(invite) === 1
                    ? "Used"
                    : "Fully used"
            }
            return "Accepted"
        }
        if (status === "expired") {
            return "Expired"
        }
        if (status === "revoked") {
            return "Revoked"
        }
        if (setupScroll.workspaceInviteRequiresApproval(invite)) {
            return "Approval first"
        }
        return "Invited"
    }

    function workspaceInviteStatusDetail(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        if (status === "accepted") {
            if (setupScroll.workspaceInviteUsesClaims(invite)) {
                var maximum = setupScroll.workspaceInviteMaxClaims(invite)
                return maximum === 1
                    ? "This invite has been used and cannot be used again."
                    : "All " + maximum
                        + " joins are used. This invite cannot be used again."
            }
            return "They have opened Chaft and received updates at least once."
        }
        if (status === "expired") {
            return "This invite expired. Create a new invite if they still need access."
        }
        if (status === "revoked") {
            return "This invite was revoked. Create a new invite if they still need access."
        }
        if (setupScroll.canShareCurrentWorkspaceInvite(invite)) {
            if (setupScroll.workspaceInviteRequiresApproval(invite)) {
                return "This approval invite is ready to send. They will send a request before messages load."
            }
            return "This invite is ready to send. Copy the link or save the file from this row."
        }
        if (status === "invited") {
            if (setupScroll.workspaceInviteRequiresApproval(invite)) {
                return "This approval invite is still open, but the original link or file is not available here. Replace it to create a fresh one."
            }
            return "This invite is still open, but the original link or file is not available here. Replace it to create a fresh one."
        }
        return setupScroll.app.inviteSyncExpectationMessage(invite, "")
            + " If the invite link or file was lost, create a fresh invite from this row when it is available."
    }

    function workspaceInviteNextActionText(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        var label = setupScroll.workspaceInviteLabel(invite)
        if (status === "accepted") {
            return "No action needed."
        }
        if (setupScroll.canShareCurrentWorkspaceInvite(invite)) {
            return setupScroll.workspaceInviteUsesClaims(invite)
                ? "Send the invite privately."
                : "Send the invite link or file to " + label + "."
        }
        if (status === "invited") {
            return setupScroll.workspaceInviteUsesClaims(invite)
                ? "Replace the missing invite, then share the new one privately."
                : "Replace the missing invite, then send the new link or file to " + label + "."
        }
        if (status === "expired" || status === "revoked") {
            return setupScroll.workspaceInviteUsesClaims(invite)
                ? "Create a new invite if access is still needed."
                : "Create a new invite if " + label + " still needs access."
        }
        return ""
    }

    function joinRequestInviteRecoveryLabel(request) {
        if (setupScroll.hasLostInviteForJoinRequest(request)) {
            return "Missing invite"
        }
        return "Send another invite"
    }

    function workspaceInviteRecoveryLabel(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        if (status === "invited" && !setupScroll.canShareCurrentWorkspaceInvite(invite)) {
            return "Missing invite"
        }
        return "Send another invite"
    }

    function canShareCurrentWorkspaceInvite(invite) {
        var inviteId = String((invite && invite.inviteId) || "").trim()
        var currentlyStaged = setupScroll.invitePackageId().length > 0
            && setupScroll.invitePackageId() === inviteId
            && setupScroll.keyTransferIsInvitePackage()
        return setupScroll.workspaceInviteStatus(invite) === "invited"
            && inviteId.length > 0
            && (currentlyStaged
                || chaftController.hasWorkspaceInviteArtifact(inviteId))
    }

    function stageWorkspaceInviteForSharing(invite) {
        if (setupScroll.hasUnreturnedInviteResponse()) {
            return false
        }
        var inviteId = String((invite && invite.inviteId) || "").trim()
        if (setupScroll.invitePackageId() === inviteId
                && setupScroll.keyTransferIsInvitePackage()) {
            return true
        }
        return chaftController.stageWorkspaceInviteArtifact(inviteId)
    }

    function copyCurrentWorkspaceInvite(invite) {
        if (!setupScroll.canShareCurrentWorkspaceInvite(invite)
                || !setupScroll.stageWorkspaceInviteForSharing(invite)) {
            return false
        }
        return setupScroll.app.copyKeyTransferArtifact("invite link")
    }

    function saveCurrentWorkspaceInvite(invite) {
        if (!setupScroll.canShareCurrentWorkspaceInvite(invite)
                || !setupScroll.stageWorkspaceInviteForSharing(invite)) {
            return false
        }
        return setupScroll.app.openSaveKeyTransferDialog("invite")
    }

    function workspaceInviteById(inviteId) {
        var normalizedInviteId = String(inviteId || "").trim()
        if (!setupScroll.app || normalizedInviteId.length === 0) {
            return null
        }
        var rows = setupScroll.app.invites || []
        for (var i = 0; i < rows.length; i += 1) {
            var invite = rows[i]
            if (String(invite.inviteId || "").trim() === normalizedInviteId) {
                return invite
            }
        }
        return null
    }

    function canShareCurrentInviteForJoinRequest(request) {
        return String((request && request.status) || "").trim().toLowerCase() === "approved"
            && setupScroll.invitePackageRequestId().length > 0
            && setupScroll.invitePackageRequestId() === setupScroll.joinRequestId(request)
            && setupScroll.keyTransferIsInvitePackage()
    }

    function copyCurrentInviteForJoinRequest(request) {
        if (!setupScroll.canShareCurrentInviteForJoinRequest(request)) {
            return false
        }
        return setupScroll.app.copyKeyTransferArtifact("invite link")
    }

    function saveCurrentInviteForJoinRequest(request) {
        if (!setupScroll.canShareCurrentInviteForJoinRequest(request)) {
            return false
        }
        return setupScroll.app.openSaveKeyTransferDialog("invite")
    }

    function workspaceInviteForJoinRequest(request) {
        var requestId = setupScroll.joinRequestId(request)
        if (!setupScroll.app || requestId.length === 0) {
            return null
        }
        var rows = setupScroll.app.invites || []
        var closedInvite = null
        for (var i = 0; i < rows.length; i += 1) {
            var invite = rows[i]
            if (String(invite.requestId || "").trim() !== requestId) {
                continue
            }
            var status = setupScroll.workspaceInviteStatus(invite)
            if (status === "invited" || status === "accepted") {
                return invite
            }
            if (closedInvite === null) {
                closedInvite = invite
            }
        }
        return closedInvite
    }

    function canCreateReplacementInviteForJoinRequest(request) {
        var normalized = String((request && request.status) || "").trim().toLowerCase()
        if (normalized !== "approved"
                || setupScroll.canShareCurrentInviteForJoinRequest(request)) {
            return false
        }
        var invite = setupScroll.workspaceInviteForJoinRequest(request)
        var inviteStatus = invite === null ? "" : setupScroll.workspaceInviteStatus(invite)
        return setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && setupScroll.joinRequestDeviceId(request).length > 0
            && (invite === null || inviteStatus === "expired" || inviteStatus === "revoked")
            && !setupScroll.hasUnreturnedInviteResponse()
            && !chaftController.keyTransferInFlight
    }

    function replacementInviteForJoinRequestUnavailableReason(request) {
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before creating invites."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (String((request && request.status) || "").trim().toLowerCase() !== "approved") {
            return "Approve the request before creating an invite."
        }
        if (setupScroll.joinRequestDeviceId(request).length === 0) {
            return "This request is missing support details."
        }
        if (setupScroll.canShareCurrentInviteForJoinRequest(request)) {
            return "The current invite is ready to send."
        }
        var invite = setupScroll.workspaceInviteForJoinRequest(request)
        var inviteStatus = invite === null ? "" : setupScroll.workspaceInviteStatus(invite)
        if (inviteStatus === "invited" || inviteStatus === "accepted") {
            return "The existing invite is still open."
        }
        if (setupScroll.hasUnreturnedInviteResponse()) {
            return setupScroll.unreturnedInviteResponseReason()
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before creating another one."
        }
        return ""
    }

    function hasLostInviteForJoinRequest(request) {
        var normalized = String((request && request.status) || "").trim().toLowerCase()
        if (normalized !== "approved"
                || setupScroll.canShareCurrentInviteForJoinRequest(request)) {
            return false
        }
        var invite = setupScroll.workspaceInviteForJoinRequest(request)
        return invite !== null && setupScroll.workspaceInviteStatus(invite) === "invited"
    }

    function canReplaceLostInviteForJoinRequest(request) {
        if (!setupScroll.hasLostInviteForJoinRequest(request)) {
            return false
        }
        var invite = setupScroll.workspaceInviteForJoinRequest(request)
        return invite !== null && setupScroll.canReplaceLostWorkspaceInvite(invite)
    }

    function replaceLostInviteForJoinRequestUnavailableReason(request) {
        if (setupScroll.canShareCurrentInviteForJoinRequest(request)) {
            return "The current invite is ready to send."
        }
        var invite = setupScroll.workspaceInviteForJoinRequest(request)
        if (invite === null) {
            return "No previous invite was found for this request."
        }
        return setupScroll.replaceLostWorkspaceInviteUnavailableReason(invite)
    }

    function confirmReplaceLostInviteForJoinRequest(request) {
        var invite = setupScroll.workspaceInviteForJoinRequest(request)
        if (invite === null) {
            return false
        }
        return setupScroll.confirmReplaceLostWorkspaceInvite(invite)
    }

    function createReplacementInviteForJoinRequest(request) {
        if (!setupScroll.canCreateReplacementInviteForJoinRequest(request)) {
            return false
        }
        return chaftController.prepareWorkspaceInvitePackage(
            setupScroll.joinRequestDeviceId(request),
            setupScroll.inviteRoleValue(),
            setupScroll.app.preferredInvitePeerEndpoint(),
            setupScroll.joinRequestDisplayName(request),
            setupScroll.app.inviteExpiresAtIso(setupScroll.inviteExpiryDays()),
            "preapproved",
            setupScroll.joinRequestId(request))
    }

    function canCreateReplacementWorkspaceInvite(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        var hasRecipient = setupScroll.workspaceInviteUsesClaims(invite)
            || String((invite && invite.inviteeDeviceId) || "").trim().length > 0
        return setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && hasRecipient
            && (status === "expired" || status === "revoked")
            && !setupScroll.hasUnreturnedInviteResponse()
            && !chaftController.keyTransferInFlight
    }

    function replacementWorkspaceInviteUnavailableReason(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before creating invites."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (!setupScroll.workspaceInviteUsesClaims(invite)
                && String((invite && invite.inviteeDeviceId) || "").trim().length === 0) {
            return "This invite is missing support details."
        }
        if (status !== "expired" && status !== "revoked") {
            return "This invite is still open."
        }
        if (setupScroll.hasUnreturnedInviteResponse()) {
            return setupScroll.unreturnedInviteResponseReason()
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before creating another one."
        }
        return ""
    }

    function createWorkspaceInviteWithPolicy(deviceId, role, displayName, expiresAt,
                                             approvalPolicy, requestId) {
        if (String(approvalPolicy || "preapproved").trim() === "admin_required") {
            return chaftController.prepareApprovalInvitePackage(
                deviceId,
                role,
                setupScroll.app.preferredInvitePeerEndpoint(),
                displayName,
                expiresAt)
        }
        return chaftController.prepareWorkspaceInvitePackage(
            deviceId,
            role,
            setupScroll.app.preferredInvitePeerEndpoint(),
            displayName,
            expiresAt,
            "preapproved",
            requestId)
    }

    function createReplacementWorkspaceInvite(invite) {
        if (!setupScroll.canCreateReplacementWorkspaceInvite(invite)) {
            return false
        }
        if (setupScroll.workspaceInviteUsesClaims(invite)) {
            return chaftController.prepareClaimableWorkspaceInviteWithMaxClaims(
                setupScroll.workspaceInviteTrackingLabel(invite),
                String(invite.role || "member").trim(),
                setupScroll.app.preferredInvitePeerEndpoint(),
                setupScroll.app.inviteExpiresAtIso(setupScroll.inviteExpiryDays()),
                setupScroll.workspaceInviteMaxClaims(invite))
        }
        return setupScroll.createWorkspaceInviteWithPolicy(
            String(invite.inviteeDeviceId || "").trim(),
            String(invite.role || "member").trim(),
            setupScroll.workspaceInviteLabel(invite),
            setupScroll.app.inviteExpiresAtIso(setupScroll.inviteExpiryDays()),
            String(invite.approvalPolicy || "preapproved").trim(),
            String(invite.requestId || "").trim())
    }

    function canReplaceLostWorkspaceInvite(invite) {
        var hasRecipient = setupScroll.workspaceInviteUsesClaims(invite)
            || String((invite && invite.inviteeDeviceId) || "").trim().length > 0
        return setupScroll.workspaceInviteStatus(invite) === "invited"
            && !setupScroll.canShareCurrentWorkspaceInvite(invite)
            && setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && String((invite && invite.inviteId) || "").trim().length > 0
            && hasRecipient
            && !setupScroll.hasUnreturnedInviteResponse()
            && !chaftController.keyTransferInFlight
            && !setupScroll.pendingReplacementInviteWaitingForClose
    }

    function replaceLostWorkspaceInviteUnavailableReason(invite) {
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before replacing invites."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (setupScroll.canShareCurrentWorkspaceInvite(invite)) {
            return "The current invite is ready to send."
        }
        if (setupScroll.workspaceInviteStatus(invite) !== "invited") {
            return "Only open invites can be replaced from this row."
        }
        if (String((invite && invite.inviteId) || "").trim().length === 0) {
            return "This invite is missing support details."
        }
        if (!setupScroll.workspaceInviteUsesClaims(invite)
                && String((invite && invite.inviteeDeviceId) || "").trim().length === 0) {
            return "This invite is missing support details."
        }
        if (setupScroll.pendingReplacementInviteWaitingForClose) {
            return "Another invite replacement is already running."
        }
        if (setupScroll.hasUnreturnedInviteResponse()) {
            return setupScroll.unreturnedInviteResponseReason()
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before replacing another one."
        }
        return ""
    }

    function clearPendingWorkspaceInviteReplacement() {
        setupScroll.pendingReplacementInviteId = ""
        setupScroll.pendingReplacementInviteDeviceId = ""
        setupScroll.pendingReplacementInviteRole = "member"
        setupScroll.pendingReplacementInviteDisplayName = ""
        setupScroll.pendingReplacementInviteRequestId = ""
        setupScroll.pendingReplacementInviteApprovalPolicy = "preapproved"
        setupScroll.pendingReplacementInviteMaxClaims = 1
        setupScroll.pendingReplacementInviteClaimable = false
        setupScroll.pendingReplacementInviteWaitingForClose = false
    }

    function rememberPendingWorkspaceInviteReplacement(invite) {
        setupScroll.pendingReplacementInviteId = String((invite && invite.inviteId) || "").trim()
        setupScroll.pendingReplacementInviteDeviceId = String((invite && invite.inviteeDeviceId) || "").trim()
        setupScroll.pendingReplacementInviteRole = String((invite && invite.role) || "member").trim()
        setupScroll.pendingReplacementInviteDisplayName =
            setupScroll.workspaceInviteUsesClaims(invite)
                ? setupScroll.workspaceInviteTrackingLabel(invite)
                : setupScroll.workspaceInviteLabel(invite)
        setupScroll.pendingReplacementInviteRequestId = String((invite && invite.requestId) || "").trim()
        setupScroll.pendingReplacementInviteApprovalPolicy =
            String((invite && invite.approvalPolicy) || "preapproved").trim()
        // Replacing a lost artifact must preserve the old invite's remaining
        // authority, not reset its original capacity after partial use.
        setupScroll.pendingReplacementInviteMaxClaims = Math.max(
            1,
            setupScroll.app
                ? setupScroll.app.inviteRemainingClaims(invite)
                : 1)
        setupScroll.pendingReplacementInviteClaimable =
            setupScroll.workspaceInviteUsesClaims(invite)
    }

    function confirmReplaceLostWorkspaceInvite(invite) {
        if (!setupScroll.canReplaceLostWorkspaceInvite(invite)) {
            return false
        }
        setupScroll.rememberPendingWorkspaceInviteReplacement(invite)
        var label = setupScroll.workspaceInviteLabel(invite)
        var reusableMessage = setupScroll.workspaceInviteTrackingLabel(invite).length > 0
            ? "Close the \"" + label + "\" invite and create a fresh link or file? "
            : "Close this invite and create a fresh link or file? "
        return setupScroll.app.confirmSetupAction(
            "Replace invite",
            (setupScroll.workspaceInviteUsesClaims(invite)
                ? reusableMessage
                : "Close the old invite for " + label + " and create a fresh invite link or file? ")
                + "This does not remove access from anyone who already joined.",
            "Replace invite",
            "replace-workspace-invite:" + setupScroll.pendingReplacementInviteId)
    }

    function startPendingWorkspaceInviteReplacement(inviteId) {
        var normalizedInviteId = String(inviteId || "").trim()
        if (normalizedInviteId.length === 0) {
            return false
        }
        if (setupScroll.pendingReplacementInviteId !== normalizedInviteId) {
            var invite = setupScroll.workspaceInviteById(normalizedInviteId)
            if (invite === null || !setupScroll.canReplaceLostWorkspaceInvite(invite)) {
                setupScroll.clearPendingWorkspaceInviteReplacement()
                return false
            }
            setupScroll.rememberPendingWorkspaceInviteReplacement(invite)
        }
        setupScroll.pendingReplacementInviteWaitingForClose = true
        if (!chaftController.resolveWorkspaceInvite(normalizedInviteId, "revoked")) {
            setupScroll.clearPendingWorkspaceInviteReplacement()
            return false
        }
        return true
    }

    function maybeCompletePendingWorkspaceInviteReplacement() {
        if (!setupScroll.pendingReplacementInviteWaitingForClose) {
            return
        }
        var invite = setupScroll.workspaceInviteById(setupScroll.pendingReplacementInviteId)
        if (invite !== null) {
            var status = setupScroll.workspaceInviteStatus(invite)
            if (status === "invited") {
                return
            }
            if (status === "accepted") {
                setupScroll.clearPendingWorkspaceInviteReplacement()
                return
            }
            if (setupScroll.pendingReplacementInviteClaimable) {
                var remainingClaims = setupScroll.app
                    ? setupScroll.app.inviteRemainingClaims(invite)
                    : 0
                if (remainingClaims < 1) {
                    setupScroll.clearPendingWorkspaceInviteReplacement()
                    return
                }
                // Use the post-revocation snapshot so a claim accepted while
                // the close was in flight cannot expand the total budget.
                setupScroll.pendingReplacementInviteMaxClaims = remainingClaims
            }
        }
        if (!setupScroll.app.runtimeWorkReady
                || !setupScroll.app.canManageWorkspaceAccess()
                || setupScroll.hasUnreturnedInviteResponse()
                || chaftController.keyTransferInFlight) {
            return
        }
        var ok = setupScroll.pendingReplacementInviteClaimable
            ? chaftController.prepareClaimableWorkspaceInviteWithMaxClaims(
                setupScroll.pendingReplacementInviteDisplayName,
                setupScroll.pendingReplacementInviteRole,
                setupScroll.app.preferredInvitePeerEndpoint(),
                setupScroll.app.inviteExpiresAtIso(setupScroll.inviteExpiryDays()),
                setupScroll.pendingReplacementInviteMaxClaims)
            : setupScroll.createWorkspaceInviteWithPolicy(
                setupScroll.pendingReplacementInviteDeviceId,
                setupScroll.pendingReplacementInviteRole,
                setupScroll.pendingReplacementInviteDisplayName,
                setupScroll.app.inviteExpiresAtIso(setupScroll.inviteExpiryDays()),
                setupScroll.pendingReplacementInviteApprovalPolicy,
                setupScroll.pendingReplacementInviteRequestId)
        if (ok) {
            setupScroll.clearPendingWorkspaceInviteReplacement()
        }
    }

    function canRevokeWorkspaceInvite(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        return setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && String((invite && invite.inviteId) || "").trim().length > 0
            && (status === "invited" || status === "expired")
            && !chaftController.keyTransferInFlight
    }

    function revokeWorkspaceInviteUnavailableReason(invite) {
        var status = setupScroll.workspaceInviteStatus(invite)
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before changing invites."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (String((invite && invite.inviteId) || "").trim().length === 0) {
            return "This invite is missing support details."
        }
        if (status !== "invited" && status !== "expired") {
            return "This invite is already closed."
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before changing another one."
        }
        return ""
    }

    function confirmRevokeWorkspaceInvite(invite) {
        var inviteId = String((invite && invite.inviteId) || "").trim()
        if (inviteId.length === 0) {
            return false
        }
        var label = setupScroll.workspaceInviteLabel(invite)
        var lostOpenInvite = setupScroll.workspaceInviteStatus(invite) === "invited"
            && !setupScroll.canShareCurrentWorkspaceInvite(invite)
        var title = lostOpenInvite ? "Close invite" : "Revoke invite"
        var confirmLabel = lostOpenInvite ? "Close invite" : "Revoke invite"
        var message = lostOpenInvite
            ? "Close the old invite for " + label + " without creating a replacement? This does not remove workspace access from anyone who already joined."
            : "Close the invite for " + label + "? This does not remove workspace access from anyone who already joined."
        return setupScroll.app.confirmSetupAction(
            title,
            message,
            confirmLabel,
            "revoke-workspace-invite:" + inviteId)
    }

    function joinRequestAlreadyTracked(request) {
        if (!app) {
            return false
        }
        var requestId = setupScroll.joinRequestId(request)
        var deviceId = setupScroll.joinRequestDeviceId(request)
        var rows = app.joinRequests || []
        for (var i = 0; i < rows.length; i += 1) {
            var row = rows[i]
            if (requestId.length > 0 && String(row.requestId || "") === requestId) {
                return true
            }
            if (requestId.length === 0
                    && deviceId.length > 0
                    && String(row.requesterDeviceId || "") === deviceId
                    && String(row.status || "") === "waiting") {
                return true
            }
        }
        return false
    }

    function trackLoadedJoinRequest() {
        var request = setupScroll.loadedJoinRequestObject()
        if (request === null || setupScroll.joinRequestIsSecureClaim(request)) {
            return false
        }
        if (!setupScroll.joinRequestTargetsCurrentWorkspace(request)) {
            return false
        }
        return chaftController.recordWorkspaceJoinRequest(
            setupScroll.joinRequestId(request),
            setupScroll.joinRequestDeviceId(request),
            setupScroll.joinRequestDisplayName(request),
            setupScroll.joinRequestNoteText(request),
            String(request.sourceType || "").trim(),
            String(request.sourceInviteId || "").trim(),
            String(request.sourceDisplayName || "").trim(),
            String(request.sourceApprovalPolicy || "").trim(),
            String(request.responsePeerEndpoint || "").trim())
    }

    function acceptLoadedWorkspaceInviteClaim() {
        var request = setupScroll.loadedJoinRequestObject()
        if (!setupScroll.joinRequestIsSecureClaim(request)) {
            return false
        }
        if (String(chaftController.keyTransferJson || "").trim().length > 0) {
            setupScroll.manualInviteClaimError = setupScroll.hasUnreturnedInviteResponse()
                ? setupScroll.unreturnedInviteResponseReason()
                : "Finish the current access handoff before approving this join request."
            return false
        }
        if (!setupScroll.secureClaimTargetsThisDevice(request)) {
            setupScroll.manualInviteClaimError =
                "Open this join request on the device that created the invite."
            return false
        }
        if (setupScroll.secureClaimIsKnownExpired(request)) {
            setupScroll.manualInviteClaimError =
                "This invite has expired. Create and send a new invite."
            return false
        }
        if (!setupScroll.joinRequestTargetsCurrentWorkspace(request)) {
            setupScroll.manualInviteClaimError = "Switch to "
                + setupScroll.joinRequestWorkspaceLabel(request)
                + " before approving this join request."
            return false
        }
        setupScroll.manualInviteClaimError = ""
        setupScroll.manualInviteClaimPending = true
        setupScroll.secureAccessReadyDismissed = false
        if (chaftController.acceptWorkspaceInviteClaim(
                    JSON.stringify(request))) {
            return true
        }
        setupScroll.manualInviteClaimPending = false
        setupScroll.manualInviteClaimError = String(
            chaftController.syncStatus || "Could not approve this join request.")
        return false
    }

    function joinRequestPayloadObject(request) {
        var requestId = setupScroll.joinRequestId(request)
        var deviceId = setupScroll.joinRequestDeviceId(request)
        if (requestId.length === 0 || deviceId.length === 0) {
            return null
        }
        return {
            kind: "chaft.workspace-join-request.v1",
            schemaVersion: 1,
            requestId: requestId,
            deviceId: deviceId,
            displayName: setupScroll.joinRequestDisplayName(request),
            note: setupScroll.joinRequestNoteText(request),
            workspaceId: setupScroll.joinRequestWorkspaceId(request),
            workspaceName: setupScroll.joinRequestWorkspaceName(request),
            sourceType: String((request && request.sourceType) || "").trim(),
            sourceInviteId: String((request && request.sourceInviteId) || "").trim(),
            sourceDisplayName: String((request && request.sourceDisplayName) || "").trim(),
            sourceApprovalPolicy: String((request && request.sourceApprovalPolicy) || "").trim()
        }
    }

    function joinRequestArtifactObject(request) {
        var payload = setupScroll.joinRequestPayloadObject(request)
        if (payload === null) {
            return null
        }
        return {
            kind: "chaft.join-request-file.v1",
            schemaVersion: 1,
            workspaceId: payload.workspaceId,
            workspaceName: payload.workspaceName,
            displayName: payload.displayName,
            deviceId: payload.deviceId,
            note: payload.note,
            sourceType: payload.sourceType,
            sourceInviteId: payload.sourceInviteId,
            sourceDisplayName: payload.sourceDisplayName,
            sourceApprovalPolicy: payload.sourceApprovalPolicy,
            request: payload
        }
    }

    function joinRequestArtifactText(request) {
        var payload = setupScroll.joinRequestPayloadObject(request)
        return payload === null ? "" : JSON.stringify(payload, null, 2)
    }

    function canShareJoinRequest(request) {
        return setupScroll.joinRequestArtifactObject(request) !== null
    }

    function shareJoinRequestUnavailableReason(request) {
        if (setupScroll.joinRequestId(request).length === 0) {
            return "This request is missing its request ID."
        }
        if (setupScroll.joinRequestDeviceId(request).length === 0) {
            return "This request is missing support details."
        }
        return "This request cannot be rebuilt here."
    }

    function copyJoinRequest(request) {
        var artifact = setupScroll.joinRequestArtifactObject(request)
        if (artifact === null) {
            return false
        }
        var link = setupScroll.app.artifactLink("chaft-request:", artifact)
        return setupScroll.app.copyTextToClipboard(link, "access request")
    }

    function saveJoinRequest(request) {
        var artifact = setupScroll.joinRequestArtifactObject(request)
        if (artifact === null) {
            return false
        }
        setupScroll.pendingJoinRequestFileText = JSON.stringify(artifact, null, 2)
        setupScroll.saveTrackedJoinRequestDialog.selectedFile =
            setupScroll.app.credentialSuggestedFileUrl(
                setupScroll.pendingJoinRequestFileText,
                "access request")
        setupScroll.saveTrackedJoinRequestDialog.open()
        return true
    }

    function focusInviteForm() {
        setupScroll.requestCategory("people")
        setupScroll.peopleAccessTab = "invites"
        setupScroll.peopleAccessSection.expanded = true
        Qt.callLater(function() {
            if (setupScroll.contentItem !== null) {
                setupScroll.contentItem.contentY = Math.max(
                    0, setupScroll.peopleAccessSection.y - Tokens.space2)
            }
            setupScroll.invitePeopleDialog.open()
        })
    }

    function openPeopleAccessSection() {
        setupScroll.requestCategory("people")
        setupScroll.peopleAccessTab = "members"
        setupScroll.peopleAccessSection.expanded = true
        Qt.callLater(function() {
            if (setupScroll.contentItem !== null) {
                setupScroll.contentItem.contentY = Math.max(
                    0, setupScroll.peopleAccessSection.y - Tokens.space2)
            }
        })
    }

    function openAccessRequestsSection() {
        setupScroll.requestCategory("people")
        setupScroll.peopleAccessTab = "requests"
        setupScroll.peopleAccessSection.expanded = true
        Qt.callLater(function() {
            if (setupScroll.contentItem !== null) {
                setupScroll.contentItem.contentY = Math.max(
                    0, setupScroll.peopleAccessSection.y - Tokens.space2)
            }
        })
    }

    function openInvitationsSection() {
        setupScroll.requestCategory("people")
        setupScroll.peopleAccessTab = "invites"
        setupScroll.peopleAccessSection.expanded = true
    }

    function loadJoinRequestForInvite(request) {
        var text = setupScroll.joinRequestArtifactText(request)
        if (text.length === 0) {
            return false
        }
        setupScroll.applyJoinRequestText(text)
        setupScroll.focusInviteForm()
        return true
    }

    function canApproveJoinRequest(request) {
        return setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && String((request && request.status) || "") === "waiting"
            && setupScroll.joinRequestId(request).length > 0
            && setupScroll.joinRequestDeviceId(request).length > 0
            && setupScroll.joinRequestTargetsCurrentWorkspace(request)
            && !setupScroll.hasUnreturnedInviteResponse()
            && !chaftController.keyTransferInFlight
    }

    function approveJoinRequestUnavailableReason(request) {
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before approving requests."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (String((request && request.status) || "") !== "waiting") {
            return "This request is already resolved."
        }
        if (setupScroll.joinRequestId(request).length === 0) {
            return "This request is missing its request ID."
        }
        if (setupScroll.joinRequestDeviceId(request).length === 0) {
            return "This request is missing support details."
        }
        if (!setupScroll.joinRequestTargetsCurrentWorkspace(request)) {
            return "This request is for " + setupScroll.joinRequestWorkspaceLabel(request) + "."
        }
        if (setupScroll.hasUnreturnedInviteResponse()) {
            return setupScroll.unreturnedInviteResponseReason()
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before approving another request."
        }
        return ""
    }

    function openJoinRequestReview(request) {
        if (!setupScroll.canApproveJoinRequest(request)) {
            return false
        }
        setupScroll.reviewAccessRequest = request || ({})
        setupScroll.reviewAccessRequestDialog.open()
        return true
    }

    function openFirstWaitingJoinRequestReview() {
        var requests = setupScroll.waitingJoinRequests()
        if (requests.length === 0) {
            return false
        }
        setupScroll.peopleAccessTab = "requests"
        return setupScroll.openJoinRequestReview(requests[0])
    }

    function approveJoinRequestWithOptions(request, role, expiryDays) {
        if (!setupScroll.canApproveJoinRequest(request)) {
            return false
        }
        if (chaftController.prepareWorkspaceInvitePackage(
                    setupScroll.joinRequestDeviceId(request),
                    String(role || "member"),
                    setupScroll.app.preferredInvitePeerEndpoint(),
                    setupScroll.joinRequestDisplayName(request),
                    setupScroll.app.inviteExpiresAtIso(expiryDays),
                    "preapproved",
                    setupScroll.joinRequestId(request),
                    String(request.responsePeerEndpoint || "").trim())) {
            setupScroll.loadedJoinRequestText = ""
            setupScroll.inviteDeviceField.text = ""
            setupScroll.reviewAccessRequestDialog.close()
            return true
        }
        return false
    }

    function waitingJoinRequests() {
        return (setupScroll.app ? setupScroll.app.joinRequests : []).filter(function(request) {
            return String((request && request.status) || "") === "waiting"
        })
    }

    function resolvedJoinRequests() {
        return (setupScroll.app ? setupScroll.app.joinRequests : []).filter(function(request) {
            return String((request && request.status) || "") !== "waiting"
        })
    }

    function activeWorkspaceInvites() {
        return (setupScroll.app ? setupScroll.app.invites : []).filter(function(invite) {
            return setupScroll.workspaceInviteStatus(invite) === "invited"
        })
    }

    function resolvedWorkspaceInvites() {
        return (setupScroll.app ? setupScroll.app.invites : []).filter(function(invite) {
            return setupScroll.workspaceInviteStatus(invite) !== "invited"
        })
    }

    function canResolveJoinRequest(request) {
        return setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && String((request && request.status) || "") === "waiting"
            && setupScroll.joinRequestId(request).length > 0
            && !chaftController.keyTransferInFlight
    }

    function resolveJoinRequestUnavailableReason(request) {
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before resolving requests."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (String((request && request.status) || "") !== "waiting") {
            return "This request is already resolved."
        }
        if (setupScroll.joinRequestId(request).length === 0) {
            return "This request is missing support details."
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before resolving another request."
        }
        return ""
    }

    function confirmDeclineJoinRequest(request) {
        if (!setupScroll.canResolveJoinRequest(request)) {
            return false
        }
        var requestId = setupScroll.joinRequestId(request)
        var responsePeerEndpoint = String((request && request.responsePeerEndpoint) || "").trim()
        var label = setupScroll.joinRequestLabel(request)
        return setupScroll.app.confirmSetupAction(
            "Decline request",
            "Decline " + label + "'s access request? They will need to send a new request before joining.",
            "Decline",
            "decline-join-request:" + encodeURIComponent(requestId)
                + "::" + encodeURIComponent(responsePeerEndpoint))
    }

    function confirmRevokeJoinRequest(request) {
        if (!setupScroll.canResolveJoinRequest(request)) {
            return false
        }
        var requestId = setupScroll.joinRequestId(request)
        var responsePeerEndpoint = String((request && request.responsePeerEndpoint) || "").trim()
        var label = setupScroll.joinRequestLabel(request)
        return setupScroll.app.confirmSetupAction(
            "Close request",
            "Close " + label + "'s access request without approving it? Use this for duplicate or stale requests. They will need to send a new request before joining.",
            "Close request",
            "revoke-join-request:" + encodeURIComponent(requestId)
                + "::" + encodeURIComponent(responsePeerEndpoint))
    }

    function loadedJoinRequestFieldLabel(request) {
        var displayName = String((request && request.displayName) || "").trim()
        if (displayName.length > 0) {
            return "Request from " + displayName
        }
        var deviceId = String((request && request.deviceId) || "").trim()
        return deviceId.length > 0
            ? "Request from " + setupScroll.app.unnamedPersonLabel(deviceId)
            : "Request loaded"
    }

    function applyJoinRequestText(text) {
        var value = String(text || "").trim()
        var request = setupScroll.joinRequestObjectFromText(value)
        if (request === null) {
            setupScroll.loadedJoinRequestText = ""
            return false
        }
        setupScroll.accessRequestImportError = ""
        setupScroll.manualInviteClaimError = ""
        setupScroll.loadedJoinRequestText = value
        setupScroll.updatingInviteDeviceField = true
        setupScroll.inviteDeviceField.text = setupScroll.loadedJoinRequestFieldLabel(request)
        setupScroll.updatingInviteDeviceField = false
        return true
    }

    function applyJoinRequestFileText(text) {
        var value = String(text || "").trim()
        if (value.length === 0 || !setupScroll.applyJoinRequestText(value)) {
            setupScroll.loadedJoinRequestText = ""
            setupScroll.updatingInviteDeviceField = true
            setupScroll.inviteDeviceField.text = ""
            setupScroll.updatingInviteDeviceField = false
            setupScroll.accessRequestImportError =
                "Chaft could not read that access request. Ask them to send a new request link or .chaftrequest file."
            return false
        }
        return true
    }

    function inviteDeviceCodeFromText(text) {
        var request = setupScroll.loadedJoinRequestObject()
        if (request === null) {
            request = setupScroll.joinRequestObjectFromText(text)
        }
        if (request !== null) {
            return String(request.deviceId || "").trim()
        }
        return String(text || "").trim()
    }

    function inviteDisplayNameFromText(text) {
        var request = setupScroll.loadedJoinRequestObject()
        if (request === null) {
            request = setupScroll.joinRequestObjectFromText(text)
        }
        return request !== null ? String(request.displayName || "").trim() : ""
    }

    function inviteRoleValue() {
        return String(setupScroll.inviteRoleBox.currentValue || "member")
    }

    function approvalInviteModeAvailable() {
        return false
    }

    function approvalInviteMode() {
        return setupScroll.approvalInviteModeAvailable()
            && setupScroll.approvalInviteModeEnabled
    }

    function canCreateWorkspaceInvite() {
        var request = setupScroll.loadedJoinRequestObject()
        var role = setupScroll.inviteRoleValue()
        return setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && (role !== "admin" && role !== "owner"
                || setupScroll.app.canManageWorkspaceOwners())
            && (request === null || setupScroll.joinRequestTargetsCurrentWorkspace(request))
            && !setupScroll.hasUnreturnedInviteResponse()
            && !chaftController.keyTransferInFlight
    }

    function inviteCreateUnavailableReason() {
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before creating an invite."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (setupScroll.app.keyTransferIsInviteResponse()) {
            return "Return or save the encrypted access response before creating another invite."
        }
        var role = setupScroll.inviteRoleValue()
        if ((role === "admin" || role === "owner")
                && !setupScroll.app.canManageWorkspaceOwners()) {
            return "Only an owner can invite admins or owners."
        }
        var request = setupScroll.loadedJoinRequestObject()
        if (request !== null && !setupScroll.joinRequestTargetsCurrentWorkspace(request)) {
            return "This request is for " + setupScroll.joinRequestWorkspaceLabel(request) + "."
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before creating another one."
        }
        return ""
    }

    function inviteFormHelperText() {
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        var request = setupScroll.loadedJoinRequestObject()
        var displayName = request !== null
            ? setupScroll.inviteDisplayNameFromText(setupScroll.inviteDeviceField.text)
            : setupScroll.inviteDeviceField.text.trim()
        if (displayName.length > 0) {
            return setupScroll.createInviteActionLabel() + " for " + displayName
                + ". The invite " + setupScroll.inviteExpiryChoiceLabel() + "."
        }
        return "Create a secure invite, then send the link or file privately. No workspace key is included."
    }

    function loadedJoinRequestStatusText() {
        var label = setupScroll.loadedJoinRequestLabel()
        var request = setupScroll.loadedJoinRequestObject()
        if (request !== null && !setupScroll.joinRequestTargetsCurrentWorkspace(request)) {
            return label + " is requesting " + setupScroll.joinRequestWorkspaceLabel(request)
                + ". Switch to that workspace before approving."
        }
        if (setupScroll.joinRequestIsSecureClaim(request)) {
            if (!setupScroll.secureClaimTargetsThisDevice(request)) {
                return "This join request belongs on the device that created the invite. Open Requests there to approve it."
            }
            if (setupScroll.secureClaimIsKnownExpired(request)) {
                return label
                    + " used an expired invite. Create and send a new invite."
            }
            var access = setupScroll.secureClaimAccessLabel(request)
            var expiry = setupScroll.secureClaimExpiryLabel(request)
            var context = access.length > 0
                ? " for " + access
                : " after Chaft verifies the original access and expiry"
            if (expiry.length > 0) {
                context += ", " + expiry.toLowerCase()
            }
            return "Approve " + label
                + "'s signed join request" + context
                + ", then return the encrypted access file to them."
        }
        if (setupScroll.app.canManageWorkspaceAccess()) {
            return label + " is waiting for an invite. Choose access and expiry, then create an approved invite."
        }
        return label + " is waiting for an invite from an owner or admin."
    }

    function smokeAccessRequestTargetY(rowIndex) {
        if (!setupScroll.accessRequestsPanel.visible) {
            return setupScroll.peopleAccessSection.y - Tokens.space2
        }
        var targetY = setupScroll.peopleAccessSection.y + setupScroll.accessRequestsPanel.y - Tokens.space2
        var rowCount = setupScroll.accessRequestsRepeater.count || 0
        if (rowCount <= 0 || rowIndex <= 0) {
            return targetY
        }
        var clampedIndex = Math.max(0, Math.min(rowIndex, rowCount - 1))
        var rowItem = setupScroll.accessRequestsRepeater.itemAt(clampedIndex)
        if (rowItem !== null) {
            targetY = setupScroll.peopleAccessSection.y + setupScroll.accessRequestsPanel.y
                + setupScroll.accessRequestsColumn.y + rowItem.y - Tokens.space2
        }
        return targetY
    }
}
