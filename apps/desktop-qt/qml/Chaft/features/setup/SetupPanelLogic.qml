import QtQuick
import Chaft

QtObject {
    required property var setupScroll
    readonly property var app: setupScroll.app

    function requestCategory(categoryId) {
        if (setupScroll.category !== categoryId) {
            setupScroll.categoryRequested(categoryId)
        }
    }

    function startAddAnotherDeviceFlow() {
        if (!chaftController.hasRuntimeWorkspace) {
            return false
        }
        setupScroll.requestCategory("devices")
        setupScroll.addAnotherDeviceGuideVisible = true
        setupScroll.peopleAccessSection.expanded = false
        setupScroll.advancedAccessSection.expanded = true
        Qt.callLater(function() {
            if (setupScroll.contentItem !== null) {
                setupScroll.contentItem.contentY = Math.max(
                    0, setupScroll.advancedAccessSection.y + setupScroll.addAnotherDeviceRecoveryPanel.y
                        - Tokens.space2)
            }
            setupScroll.addDeviceRecoveryPassphraseField.forceFieldFocus()
        })
        return true
    }

    function createAddAnotherDeviceRecoveryKit() {
        if (!setupScroll.app || !setupScroll.app.runtimeWorkReady
                || setupScroll.hasUnreturnedInviteResponse()
                || chaftController.keyTransferInFlight
                || setupScroll.addAnotherDeviceOpenSaveWhenReady) {
            return false
        }
        if (setupScroll.addDeviceRecoveryPassphraseField.text.trim().length === 0) {
            setupScroll.addDeviceRecoveryPassphraseField.forceFieldFocus()
            return false
        }
        if (setupScroll.addDeviceRecoveryPassphraseField.text.length
                < setupScroll.decryptionKitPassphraseMinimumLength) {
            setupScroll.addDeviceRecoveryPassphraseField.forceFieldFocus()
            return false
        }
        if (setupScroll.addDeviceRecoveryPassphraseConfirmationField.text
                !== setupScroll.addDeviceRecoveryPassphraseField.text) {
            setupScroll.addDeviceRecoveryPassphraseConfirmationField.forceFieldFocus()
            return false
        }
        setupScroll.messageKeyBackupError = ""
        setupScroll.addAnotherDeviceOpenSaveWhenReady = true
        var started = chaftController.exportRecoveryBundle(
            setupScroll.addDeviceRecoveryPassphraseField.text)
        if (started) {
            setupScroll.addDeviceRecoveryPassphraseField.text = ""
            setupScroll.addDeviceRecoveryPassphraseConfirmationField.text = ""
        } else {
            setupScroll.addAnotherDeviceOpenSaveWhenReady = false
            setupScroll.messageKeyBackupError = String(chaftController.syncStatus
                || "Could not prepare the message key backup. Try again.")
        }
        return started
    }

    function clearRecoveryPassphraseDrafts() {
        setupScroll.recoveryPassphraseField.text = ""
        setupScroll.recoveryPassphraseConfirmationField.text = ""
        setupScroll.addDeviceRecoveryPassphraseField.text = ""
        setupScroll.addDeviceRecoveryPassphraseConfirmationField.text = ""
    }

    function localPersonDeviceLink() {
        if (!setupScroll.app) {
            return ({})
        }
        var rows = setupScroll.app.workspaceSnapshot.personDeviceLinks || []
        var localDeviceId = String(chaftController.deviceId || "").trim()
        for (var i = 0; i < rows.length; i += 1) {
            var row = rows[i] || ({})
            if (String(row.deviceId || "").trim() === localDeviceId) {
                return row
            }
        }
        return ({})
    }

    function localProfileName() {
        var link = setupScroll.localPersonDeviceLink()
        var personName = String(link.personDisplayName || "").trim()
        if (personName.length > 0) {
            return personName
        }
        return setupScroll.app ? setupScroll.app.localDeviceDisplayName().trim() : ""
    }

    function localProfileStatusText() {
        var name = setupScroll.localProfileName()
        if (name.length > 0) {
            return name + " is saved for this device."
        }
        return "Set your name so teammates can recognize you."
    }

    function localProfileAvatarId() {
        if (!setupScroll.app) {
            return ""
        }
        var storedAvatarId = setupScroll.app.avatarIdForDevice(
            String(chaftController.deviceId || ""))
        return AvatarCatalog.isValid(storedAvatarId)
            ? storedAvatarId
            : AvatarCatalog.deterministicAvatarId(
                setupScroll.app.currentWorkspaceId(),
                String(chaftController.deviceId || ""))
    }

    function profileDraftDirty() {
        return setupScroll.displayNameField.dirty
            || setupScroll.profileDraftAvatarId
                !== setupScroll.profileSavedAvatarId
    }

    function openProfileAvatarPicker() {
        setupScroll.profileAvatarPicker.openPicker()
    }

    function storeProfileWorkspaceDraft(workspaceId, draft) {
        if (workspaceId.length === 0) {
            return
        }
        var drafts = Object.assign({}, setupScroll.profileWorkspaceDrafts)
        if (draft) {
            drafts[workspaceId] = draft
        } else {
            delete drafts[workspaceId]
        }
        setupScroll.profileWorkspaceDrafts = drafts
    }

    function syncDisplayNameDraft(force) {
        if (!setupScroll.app) {
            return false
        }
        var workspaceId = setupScroll.app.currentWorkspaceId()
        var workspaceChanged = workspaceId !== setupScroll.profileDraftWorkspaceId
        if (!workspaceChanged) {
            if (setupScroll.profileSavePending || (!force && setupScroll.profileDraftDirty())) {
                return false
            }
            if (force) {
                storeProfileWorkspaceDraft(workspaceId, null)
            }
        } else if (setupScroll.profileDraftDirty()) {
            storeProfileWorkspaceDraft(setupScroll.profileDraftWorkspaceId, {
                displayName: setupScroll.displayNameField.text,
                avatarId: setupScroll.profileDraftAvatarId,
                error: setupScroll.profileSaveError
            })
        }
        var draft = setupScroll.profileWorkspaceDrafts[workspaceId]
        setupScroll.displayNameField.text = setupScroll.app.localDeviceDisplayName()
        setupScroll.displayNameField.markClean()
        setupScroll.profileSavedAvatarId = setupScroll.localProfileAvatarId()
        setupScroll.profileDraftAvatarId = draft ? draft.avatarId : setupScroll.profileSavedAvatarId
        setupScroll.profileDraftWorkspaceId = workspaceId
        setupScroll.profileSaveError = draft ? draft.error : ""
        if (workspaceChanged || force) {
            setupScroll.profileSaveStatus = ""
        }
        if (draft) {
            setupScroll.displayNameField.text = draft.displayName
        }
        return true
    }

    function saveDisplayNameDraft() {
        if (!setupScroll.app) {
            setupScroll.profileSaveError = "Workspace profile is unavailable."
            return false
        }
        var workspaceId = setupScroll.app.currentWorkspaceId()
        if (workspaceId !== setupScroll.profileDraftWorkspaceId) {
            setupScroll.syncDisplayNameDraft(false)
            setupScroll.profileSaveError =
                "The workspace changed. Review the name for this workspace before saving."
            return false
        }
        if (setupScroll.profileSaveAttempt !== null || !setupScroll.profileDraftDirty()) {
            return false
        }
        var displayName = setupScroll.displayNameField.text.trim()
        var validationError = chaftController.deviceDisplayNameValidationError(displayName)
        if (validationError.length > 0) {
            setupScroll.profileSaveError = validationError
            setupScroll.displayNameField.forceFieldFocus()
            return false
        }
        if (!setupScroll.app.runtimeWorkReady) {
            setupScroll.profileSaveError = "Unlock this workspace before saving your name."
            return false
        }
        var avatarId = AvatarCatalog.isValid(setupScroll.profileDraftAvatarId)
            ? setupScroll.profileDraftAvatarId
            : setupScroll.localProfileAvatarId()
        var saved = typeof chaftController.updateDeviceProfileWithAvatar === "function"
            ? chaftController.updateDeviceProfileWithAvatar(displayName, avatarId)
            : chaftController.updateDeviceProfile(displayName)
        if (!saved) {
            setupScroll.profileSaveError = String(chaftController.syncStatus
                || "Could not save your profile. Try again.")
            return false
        }
        setupScroll.profileSaveError = ""
        setupScroll.profileSaveStatus = ""
        setupScroll.profileSaveAttempt = {
            workspaceId: workspaceId,
            displayName: displayName,
            avatarId: avatarId
        }
        return true
    }

    function finishDisplayNameSave(workspaceId, displayName, success, message) {
        var attempt = setupScroll.profileSaveAttempt
        if (!attempt || workspaceId !== attempt.workspaceId || displayName !== attempt.displayName) {
            return
        }
        setupScroll.profileSaveAttempt = null
        var activeDraft = setupScroll.profileDraftWorkspaceId === workspaceId
        if (!success) {
            var error = String(message || "Could not save your profile. Try again.")
            if (activeDraft) {
                setupScroll.profileSaveError = error
            } else {
                storeProfileWorkspaceDraft(workspaceId, {
                    displayName: attempt.displayName,
                    avatarId: attempt.avatarId,
                    error: error
                })
            }
            return
        }
        storeProfileWorkspaceDraft(workspaceId, null)
        if (activeDraft) {
            setupScroll.displayNameField.text = attempt.displayName
            setupScroll.displayNameField.markClean()
            setupScroll.profileDraftAvatarId = attempt.avatarId
            setupScroll.profileSavedAvatarId = attempt.avatarId
            setupScroll.profileSaveStatus = "Profile saved"
        }
    }

    function localDeviceLinkStatusText() {
        var link = setupScroll.localPersonDeviceLink()
        if (String(link.personId || "").trim().length > 0) {
            return "This device has a saved profile. Other devices still show separately until Chaft can safely link them."
        }
        return "Other devices show separately until Chaft can safely link them."
    }

    function workspaceAccessPolicyIndex(policy) {
        var options = setupScroll.workspaceAccessPolicyOptionsForPolicy(policy)
        var normalized = setupScroll.app
            ? setupScroll.app.normalizedWorkspaceAccessPolicy(policy)
            : "invite_only"
        for (var i = 0; i < options.length; i += 1) {
            if (options[i].value === normalized) {
                return i
            }
        }
        return 0
    }

    function workspaceAccessPolicyOptionsForPolicy(policy) {
        var options = setupScroll.primaryWorkspaceAccessPolicyOptions.slice()
        var normalized = setupScroll.app
            ? setupScroll.app.normalizedWorkspaceAccessPolicy(policy)
            : "invite_only"
        if (normalized === "discoverable") {
            options.push({
                label: "Discoverable not live",
                value: "discoverable"
            })
        }
        return options
    }

    function updateWorkspaceAccessPolicy(policy) {
        if (!setupScroll.app || !setupScroll.app.canManageWorkspaceAccess()) {
            return false
        }
        var normalized = setupScroll.app.normalizedWorkspaceAccessPolicy(policy)
        if (normalized === setupScroll.app.accessPolicy) {
            return true
        }
        return chaftController.updateWorkspaceAccessPolicy(normalized)
    }

    function workspaceAccessPolicy() {
        return setupScroll.app
            ? setupScroll.app.normalizedWorkspaceAccessPolicy(setupScroll.app.accessPolicy)
            : "invite_only"
    }

    function workspacePolicyEncouragesRequests() {
        var policy = setupScroll.workspaceAccessPolicy()
        return policy === "request_access" || policy === "discoverable"
    }

    function canShareWorkspaceCard() {
        return setupScroll.app
            && setupScroll.app.runtimeWorkReady
            && setupScroll.app.canManageWorkspaceAccess()
            && setupScroll.workspacePolicyEncouragesRequests()
            && !setupScroll.hasUnreturnedInviteResponse()
            && !chaftController.keyTransferInFlight
    }

    function workspaceCardUnavailableReason() {
        if (!setupScroll.app) {
            return "Workspace access unavailable."
        }
        if (!setupScroll.app.canManageWorkspaceAccess()) {
            return setupScroll.app.workspaceAccessUnavailableReason()
        }
        if (!setupScroll.app.runtimeWorkReady) {
            return "Open a workspace before sharing a request link."
        }
        if (!setupScroll.workspacePolicyEncouragesRequests()) {
            return "Set Who can join to People can request access before sharing a request link."
        }
        if (setupScroll.hasUnreturnedInviteResponse()) {
            return setupScroll.unreturnedInviteResponseReason()
        }
        if (chaftController.keyTransferInFlight) {
            return "Finish the current invite before sharing a request link."
        }
        return "Request link unavailable."
    }

    function copyRequestOnlyInvite() {
        if (!setupScroll.canShareWorkspaceCard()) {
            return false
        }
        if (chaftController.stageWorkspaceAccessCard()) {
            return setupScroll.app.copyKeyTransferArtifact("request link")
        }
        return false
    }

    function saveRequestOnlyInvite() {
        if (!setupScroll.canShareWorkspaceCard()) {
            return false
        }
        if (chaftController.stageWorkspaceAccessCard()) {
            return setupScroll.app.openSaveKeyTransferDialog("request card")
        }
        return false
    }

    function peopleAccessPolicyHintText() {
        switch (setupScroll.workspaceAccessPolicy()) {
        case "request_access":
            return "People can ask to join. Have them send an access request, then approve it here."
        case "discoverable":
            return "Discovery is not live yet. Use access requests or direct invites."
        case "invite_only":
        default:
            return "Invite only is on. Create an invite and set its join limit."
        }
    }

    function createInviteActionLabel() {
        if (setupScroll.loadedJoinRequestObject() !== null) {
            return "Approve request"
        }
        return "Create secure invite"
    }

    function inviteRoleOptions() {
        var options = [
            { label: "Member", role: "member" },
            { label: "Guest", role: "guest" }
        ]
        if (setupScroll.app && setupScroll.app.canManageWorkspaceOwners()) {
            options.splice(1, 0, { label: "Admin", role: "admin" })
        }
        return options
    }

    // Preserves the manual-vs-system slot routing: in system mode a pick
    // updates the matching dark/light slot, otherwise the single manual theme.
    function applyThemeChoice(themeId) {
        if (app.systemThemeMode) {
            if (Themes.themeById(themeId).dark) {
                chaftController.darkThemeId = themeId
            } else {
                chaftController.lightThemeId = themeId
            }
        } else {
            chaftController.themeId = themeId
        }
    }

    function keyTransferObject() {
        var json = String(chaftController.keyTransferJson || "").trim()
        if (json.length === 0) {
            return null
        }
        try {
            return JSON.parse(json)
        } catch (error) {
            return null
        }
    }

    function keyTransferIsInvitePackage() {
        var parsed = setupScroll.keyTransferObject()
        return parsed !== null
            && (String(parsed.kind || "") === "chaft.workspace-invite.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite.v2")
    }

    function invitePackageObject() {
        return setupScroll.keyTransferIsInvitePackage()
            ? setupScroll.keyTransferObject()
            : null
    }

    function invitePackageIsClaimable() {
        var invite = setupScroll.invitePackageObject()
        return invite !== null
            && String(invite.kind || "") === "chaft.workspace-invite.v2"
    }

    function workspaceInviteUsesClaims(invite) {
        return invite !== null && invite !== undefined
            && (String(invite.kind || "") === "chaft.workspace-invite.v2"
                || Boolean(invite.claimable)
                || String(invite.capabilityPublicKey || "").trim().length > 0
                || Number(invite.maxClaims || 1) > 1)
    }

    function workspaceInviteMaxClaims(invite) {
        return setupScroll.app
            ? setupScroll.app.inviteMaxClaims(invite)
            : 1
    }

    function workspaceInviteClaimAvailabilityLabel(invite) {
        if (!setupScroll.app) {
            return "1 join remaining"
        }
        var maximum = setupScroll.workspaceInviteMaxClaims(invite)
        if (setupScroll.workspaceInviteStatus(invite) === "invited") {
            var remaining = setupScroll.app.inviteRemainingClaims(invite)
            if (remaining === 0) {
                return "No joins remaining"
            }
            return maximum === 1
                ? "1 join remaining"
                : remaining + " of " + maximum + " joins remaining"
        }
        var used = setupScroll.app.inviteClaimCount(invite)
        if (used === 0) {
            return "Not used"
        }
        return maximum === 1
            ? "1 join used"
            : used + " of " + maximum + " joins used"
    }

    function invitePackageClaimLimitLabel() {
        var invite = setupScroll.invitePackageObject()
        var maximum = setupScroll.workspaceInviteMaxClaims(invite)
        return maximum === 1 ? "1 join" : maximum + " joins"
    }

    function invitePackageId() {
        var invite = setupScroll.invitePackageObject()
        return invite === null ? "" : String(invite.inviteId || "").trim()
    }

    function invitePackageRequestId() {
        var invite = setupScroll.invitePackageObject()
        return invite === null ? "" : String(invite.requestId || "").trim()
    }

    function invitePackageRecipientLabel() {
        var invite = setupScroll.invitePackageObject()
        if (invite === null) {
            return "your teammate"
        }
        if (String(invite.kind || "") === "chaft.workspace-invite.v2") {
            return "the people you share it with"
        }
        var displayName = String(invite.inviteeDisplayName || "").trim()
        if (displayName.length === 0) {
            displayName = String(invite.displayName || "").trim()
        }
        if (displayName.length > 0) {
            return displayName
        }
        var deviceId = String(invite.inviteeDeviceId || "").trim()
        return deviceId.length > 0
            ? setupScroll.app.unnamedPersonLabel(deviceId)
            : "your teammate"
    }

    function invitePackageRoleLabel() {
        var invite = setupScroll.invitePackageObject()
        return setupScroll.app.roleLabel(invite ? invite.role : "member")
    }

    function invitePackageExpiryLabel() {
        var invite = setupScroll.invitePackageObject()
        return setupScroll.app.inviteExpiryLabel(invite ? invite.expiresAt : "")
    }

    function invitePackageApprovalLabel() {
        var invite = setupScroll.invitePackageObject()
        if (setupScroll.invitePackageIsClaimable()) {
            return setupScroll.workspaceInviteMaxClaims(invite) === 1
                ? "Approval required"
                : "Approval required per device"
        }
        return setupScroll.app.inviteApprovalLabel(invite ? invite.approvalPolicy : "preapproved")
    }

    function invitePackageRequiresApproval() {
        var invite = setupScroll.invitePackageObject()
        return invite !== null && setupScroll.app.inviteApprovalBlocksJoin(invite.approvalPolicy)
    }

    function invitePackageReadySummaryText() {
        var invite = setupScroll.invitePackageObject()
        if (invite !== null
                && String(invite.kind || "") === "chaft.workspace-invite.v2") {
            var maximum = setupScroll.workspaceInviteMaxClaims(invite)
            if (maximum === 1) {
                return "Send this invite privately. It allows one device to join with "
                    + setupScroll.invitePackageRoleLabel() + " access."
            }
            return "Share this invite privately. It allows up to " + maximum
                + " devices to join with "
                + setupScroll.invitePackageRoleLabel() + " access."
        }
        if (setupScroll.invitePackageRequiresApproval()) {
            return "Send this approval invite to "
                + setupScroll.invitePackageRecipientLabel()
                + ". They'll request " + setupScroll.invitePackageRoleLabel()
                + " access before messages load."
        }
        return "Send this invite to " + setupScroll.invitePackageRecipientLabel()
            + ". They'll join as " + setupScroll.invitePackageRoleLabel() + "."
    }

    function inviteAccessModeText() {
        if (setupScroll.loadedJoinRequestObject() !== null) {
            return "Approves this request and creates an invite only this person should receive."
        }
        if (setupScroll.approvalInviteMode()) {
            return "Records the invite but shares no message access. They send a request before messages load."
        }
        if (setupScroll.workspacePolicyEncouragesRequests()) {
            return "For people you already know. They can join as soon as they import it."
        }
        return "They can join as soon as they import it."
    }

    function invitePackagePeerEndpoint() {
        var invite = setupScroll.invitePackageObject()
        return invite === null ? "" : String(invite.peerEndpoint || "").trim()
    }

    function invitePackageHasSyncSource() {
        return setupScroll.invitePackagePeerEndpoint().length > 0
    }

    function invitePackageSyncExpectationLabel() {
        var invite = setupScroll.invitePackageObject()
        return setupScroll.app
            ? setupScroll.app.inviteSyncExpectationLabel(invite, "")
            : ""
    }

    function invitePackageSyncExpectationMessage() {
        var invite = setupScroll.invitePackageObject()
        if (!setupScroll.app) {
            return ""
        }
        if (setupScroll.invitePackageRequiresApproval()) {
            return "They will send a request before messages load. Approve it from Access Requests."
        }
        if (setupScroll.invitePackageHasSyncSource()) {
            return setupScroll.app.inviteSyncExpectationMessage(invite, "")
                + " Keep Chaft open until they finish joining."
        }
        return chaftController.peerHosting
            ? "History can be shared now. Add it to the invite before sharing."
            : setupScroll.app.inviteSyncExpectationMessage(invite, "")
    }

    function keyTransferIsJoinRequest() {
        var parsed = setupScroll.keyTransferObject()
        return parsed !== null
            && (String(parsed.kind || "") === "chaft.workspace-join-request.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite-claim.v1")
            && parsed.deviceId !== undefined
    }

    function keyTransferIsInviteResponse() {
        var parsed = setupScroll.keyTransferObject()
        return parsed !== null
            && String(parsed.kind || "") === "chaft.workspace-invite-response.v1"
    }

    function keyTransferIsInviteDenial() {
        var parsed = setupScroll.keyTransferObject()
        return parsed !== null
            && String(parsed.kind || "") === "chaft.workspace-invite-denial.v1"
    }

    function hasUnreturnedInviteResponse() {
        return setupScroll.keyTransferIsInviteResponse() || setupScroll.keyTransferIsInviteDenial()
    }

    function unreturnedInviteResponseReason() {
        return setupScroll.keyTransferIsInviteDenial()
            ? "Return or save the invite response before starting another access handoff."
            : "Return or save the encrypted access response before starting another access handoff."
    }

    function discardSecureInviteResponse() {
        if (!setupScroll.hasUnreturnedInviteResponse()) {
            return false
        }
        if (chaftController.keyTransferFromJoinResponseInbox) {
            if (setupScroll.secureResponseDiscardPending) {
                return false
            }
            if (!chaftController.acknowledgeCurrentJoinResponseInboxEntry()) {
                setupScroll.manualInviteClaimError =
                    "Could not clear the received response. Try again."
                return false
            }
            setupScroll.manualInviteClaimError = ""
            setupScroll.secureResponseDiscardPending = true
            return true
        }
        setupScroll.manualInviteClaimError = ""
        setupScroll.secureAccessReadyDismissed = true
        chaftController.clearKeyTransferJson()
        return true
    }

    function confirmDiscardSecureInviteResponse() {
        if (!setupScroll.hasUnreturnedInviteResponse()) {
            return false
        }
        var denial = setupScroll.keyTransferIsInviteDenial()
        setupScroll.app.confirmSetupAction(
            denial ? "Clear invite response" : "Clear encrypted access",
            denial ? "Clear this invite response after you’ve copied, saved, or returned it to the requester."
                : "Clear this encrypted access response? Do this only after you copied, saved, or returned it. Otherwise the recipient cannot finish joining.",
            "Clear response",
            "discard-secure-invite-response")
        return true
    }

    function keyTransferIsWorkspaceCard() {
        var parsed = setupScroll.keyTransferObject()
        return parsed !== null
            && String(parsed.kind || "") === "chaft.workspace-card.v1"
            && parsed.workspaceId !== undefined
    }

    function keyTransferIsWorkspaceKey() {
        var parsed = setupScroll.keyTransferObject()
        return parsed !== null
            && (parsed.aes256GcmSivKey !== undefined
                || parsed.aes_256_gcm_siv_key !== undefined)
    }

    function keyTransferIsAccessFile() {
        var parsed = setupScroll.keyTransferObject()
        return setupScroll.keyTransferIsWorkspaceKey()
            || (parsed !== null
                && parsed.channelId !== undefined
                && (parsed.aes256GcmSivKey !== undefined
                    || parsed.aes_256_gcm_siv_key !== undefined))
    }

    function keyTransferIsRecoveryBundle() {
        return setupScroll.keyTransferRecoveryBundleObject() !== null
    }

    function keyTransferRecoveryBundleObject() {
        var parsed = setupScroll.keyTransferObject()
        if (parsed === null) {
            return null
        }
        if (parsed.recoveryBundle !== undefined
                && parsed.recoveryBundle !== null
                && typeof parsed.recoveryBundle === "object"
                && !Array.isArray(parsed.recoveryBundle)) {
            return parsed.recoveryBundle
        }
        return parsed.schemaVersion !== undefined
                && parsed.workspaceId !== undefined
                && parsed.exporterDeviceId !== undefined
                && parsed.kdf !== undefined
                && parsed.sealedPayload !== undefined
            ? parsed
            : null
    }

    function keyTransferIsCurrentWorkspaceRecoveryBundle() {
        var bundle = setupScroll.keyTransferRecoveryBundleObject()
        return bundle !== null
            && setupScroll.app !== null
            && String(bundle.workspaceId || "").trim().length > 0
            && String(bundle.workspaceId || "").trim()
                === setupScroll.app.currentWorkspaceId()
    }

    function keyTransferCopyLabel() {
        if (setupScroll.keyTransferIsInvitePackage()) {
            return "invite link"
        }
        if (setupScroll.keyTransferIsInviteResponse()) {
            return "secure access"
        }
        if (setupScroll.keyTransferIsInviteDenial()) {
            return "invite response"
        }
        if (setupScroll.keyTransferIsJoinRequest()) {
            return setupScroll.joinRequestIsSecureClaim(
                setupScroll.keyTransferObject())
                ? "join request"
                : "access request"
        }
        if (setupScroll.keyTransferIsWorkspaceCard()) {
            return "workspace request link"
        }
        if (setupScroll.keyTransferIsRecoveryBundle()) {
            return "recovery key backup"
        }
        if (setupScroll.keyTransferIsAccessFile()) {
            return "access file"
        }
        return "support detail"
    }

    function keyTransferDisplayLabel() {
        return setupScroll.keyTransferIsRecoveryBundle()
            ? "message key backup"
            : setupScroll.keyTransferCopyLabel()
    }

    function joinRequestObjectFromText(text) {
        var value = String(text || "").trim()
        if (value.length === 0) {
            return null
        }
        var parsed = setupScroll.app.parsedCredentialObject(value)
        return parsed !== null
            && (String(parsed.kind || "") === "chaft.workspace-join-request.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite-claim.v1")
            ? parsed
            : null
    }

    function joinRequestIsSecureClaim(request) {
        return request !== null
            && String(request.kind || "") === "chaft.workspace-invite-claim.v1"
    }

    function loadedJoinRequestIsSecureClaim() {
        return setupScroll.joinRequestIsSecureClaim(
            setupScroll.loadedJoinRequestObject())
    }

    function secureClaimTargetsThisDevice(request) {
        if (!setupScroll.joinRequestIsSecureClaim(request)) {
            return true
        }
        var deliveryDeviceId = String(
            (request && request.deliveryDeviceId) || "").trim()
        return deliveryDeviceId.length > 0
            && deliveryDeviceId === String(chaftController.deviceId || "").trim()
    }

    function secureClaimCanBeAccepted(request) {
        return !setupScroll.joinRequestIsSecureClaim(request)
            || (setupScroll.secureClaimTargetsThisDevice(request)
                && !setupScroll.secureClaimIsKnownExpired(request))
    }

    function secureClaimInvite(request) {
        if (!setupScroll.joinRequestIsSecureClaim(request)) {
            return null
        }
        var inviteId = String(
            (request && (request.inviteId || request.sourceInviteId)) || "").trim()
        var invite = setupScroll.workspaceInviteById(inviteId)
        if (invite !== null) {
            return invite
        }
        var persisted = chaftController.workspaceInviteArtifactSummary(inviteId)
        return String((persisted && persisted.inviteId) || "").trim().length > 0
            ? persisted
            : null
    }

    function secureClaimAccessLabel(request) {
        var invite = setupScroll.secureClaimInvite(request)
        return invite === null
            ? ""
            : setupScroll.workspaceInviteAccessLabel(invite)
    }

    function secureClaimExpiryLabel(request) {
        var invite = setupScroll.secureClaimInvite(request)
        return invite === null
            ? ""
            : setupScroll.workspaceInviteExpirySummary(invite)
    }

    function secureClaimIsKnownExpired(request) {
        var invite = setupScroll.secureClaimInvite(request)
        return invite !== null
            && setupScroll.app
            && setupScroll.app.inviteExpired(invite.expiresAt)
    }

    function secureClaimIssuerLabel(request) {
        if (!setupScroll.joinRequestIsSecureClaim(request)
                || !setupScroll.secureClaimTargetsThisDevice(request)) {
            return ""
        }
        var name = setupScroll.app
            ? setupScroll.app.localDeviceDisplayName().trim()
            : ""
        if (name.length > 0) {
            return name
        }
        var deviceId = String(chaftController.deviceId || "").trim()
        return deviceId.length > 0 && setupScroll.app
            ? setupScroll.app.unnamedPersonLabel(deviceId)
            : "this device"
    }

    function loadedJoinRequestObject() {
        return setupScroll.joinRequestObjectFromText(setupScroll.loadedJoinRequestText)
    }

    function loadedJoinRequestLabel() {
        var request = setupScroll.loadedJoinRequestObject()
        if (request === null) {
            return "Unknown person"
        }
        var displayName = String(request.displayName || "").trim()
        if (displayName.length > 0) {
            return displayName
        }
        var deviceId = String(request.deviceId || "").trim()
        return deviceId.length > 0
            ? setupScroll.app.unnamedPersonLabel(deviceId)
            : "Unknown person"
    }

    function loadedJoinRequestDeviceLabel() {
        var request = setupScroll.loadedJoinRequestObject()
        if (request === null) {
            return ""
        }
        var deviceId = String(request.deviceId || "").trim()
        return deviceId.length > 0
            ? "Support code " + setupScroll.app.shortDeviceId(deviceId)
            : ""
    }

    function loadedJoinRequestNote() {
        var request = setupScroll.loadedJoinRequestObject()
        return request === null ? "" : String(request.note || "").trim()
    }

    function loadedJoinRequestId() {
        var request = setupScroll.loadedJoinRequestObject()
        return request === null ? "" : setupScroll.joinRequestId(request)
    }

    function joinRequestId(request) {
        return String((request && (request.requestId || request.request_id)) || "").trim()
    }

    function joinRequestDeviceId(request) {
        return String((request && (request.deviceId || request.requesterDeviceId)) || "").trim()
    }

    function shortDeviceCode(deviceId) {
        var value = String(deviceId || "").trim()
        if (value.length <= 16) {
            return value
        }
        return value.slice(0, 8) + "..." + value.slice(value.length - 6)
    }

    function joinRequestDisplayName(request) {
        return String((request && (request.displayName || request.requesterDisplayName)) || "").trim()
    }

    function joinRequestNoteText(request) {
        return String((request && request.note) || "").trim()
    }

    function joinRequestCompactContextLabel(request) {
        var sourceType = String((request && request.sourceType) || "").trim()
        if (sourceType === "invite_claim") {
            return "Invite join request"
        }
        if (sourceType === "approval_invite") {
            return "Approval invite"
        }
        if (sourceType === "workspace_card") {
            return "Request link"
        }
        var workspace = setupScroll.joinRequestWorkspaceLabel(request)
        return workspace.length > 0 ? "Requesting " + workspace : "Requesting access"
    }

    function joinRequestNoteSummary(request) {
        var note = setupScroll.joinRequestNoteText(request)
        return note.length > 0 ? "Note: " + note : ""
    }

    function joinRequestWorkspaceId(request) {
        return String((request && request.workspaceId) || "").trim()
    }

    function joinRequestWorkspaceName(request) {
        return String((request && request.workspaceName) || "").trim()
    }

    function joinRequestWorkspaceLabel(request) {
        var name = setupScroll.joinRequestWorkspaceName(request)
        if (name.length > 0) {
            return name
        }
        var workspaceId = setupScroll.joinRequestWorkspaceId(request)
        return workspaceId.length > 0 && setupScroll.app
            ? setupScroll.app.shortAccessIdentifier(workspaceId)
            : ""
    }

    function joinRequestSourceLabel(request) {
        return setupScroll.app
            ? setupScroll.app.joinRequestSourceLabel(request)
            : ""
    }

    function joinRequestTargetsCurrentWorkspace(request) {
        var workspaceId = setupScroll.joinRequestWorkspaceId(request)
        return workspaceId.length === 0
            || (setupScroll.app && workspaceId === setupScroll.app.currentWorkspaceId())
    }

    function joinRequestLabel(request) {
        var name = setupScroll.joinRequestDisplayName(request)
        if (name.length > 0) {
            return name
        }
        var deviceId = setupScroll.joinRequestDeviceId(request)
        return deviceId.length > 0 ? setupScroll.shortDeviceCode(deviceId) : "Teammate"
    }

    function joinRequestStatusLabel(status) {
        var normalized = String(status || "").trim().toLowerCase()
        if (normalized === "approved") {
            return "Approved"
        }
        if (normalized === "declined") {
            return "Declined"
        }
        if (normalized === "revoked") {
            return "Revoked"
        }
        return "Waiting"
    }

    function joinRequestResolvedByLabel(request) {
        var displayName = String((request && request.resolvedByDisplayName) || "").trim()
        if (displayName.length > 0) {
            return displayName
        }
        var deviceId = String((request && request.resolvedByDeviceId) || "").trim()
        if (deviceId.length > 0) {
            return setupScroll.app.unnamedPersonLabel(deviceId)
        }
        return "an admin"
    }

    function joinRequestStatusDetail(request) {
        var normalized = String((request && request.status) || "").trim().toLowerCase()
        if (normalized === "approved") {
            var invite = setupScroll.workspaceInviteForJoinRequest(request)
            if (invite !== null && setupScroll.workspaceInviteStatus(invite) === "accepted") {
                return "Access received. " + setupScroll.joinRequestLabel(request)
                    + " opened Chaft and received workspace updates."
            }
            if (setupScroll.canShareCurrentInviteForJoinRequest(request)) {
                return "Approval ready to send."
            }
            if (setupScroll.hasLostInviteForJoinRequest(request)) {
                return "Approved by " + setupScroll.joinRequestResolvedByLabel(request)
                    + ". The original invite link or file is not available here; replace it to create a fresh one."
            }
            if (setupScroll.canCreateReplacementInviteForJoinRequest(request)) {
                return "Approved by " + setupScroll.joinRequestResolvedByLabel(request)
                    + ". The previous invite is closed; create a new invite from this row."
            }
            return "Approved by " + setupScroll.joinRequestResolvedByLabel(request)
                + ". No invite link or file is ready here. Use the matching invite row to replace it or create a new one."
        }
        if (normalized === "declined") {
            return "Declined by " + setupScroll.joinRequestResolvedByLabel(request)
                + ". They will need a new request before joining."
        }
        if (normalized === "revoked") {
            return "Revoked by " + setupScroll.joinRequestResolvedByLabel(request)
                + ". This request is closed."
        }
        return "Waiting for review."
    }

    function joinRequestNextActionText(request) {
        var normalized = String((request && request.status) || "").trim().toLowerCase()
        var label = setupScroll.joinRequestLabel(request)
        if (normalized === "approved") {
            var invite = setupScroll.workspaceInviteForJoinRequest(request)
            if (invite !== null && setupScroll.workspaceInviteStatus(invite) === "accepted") {
                return ""
            }
            if (setupScroll.canShareCurrentInviteForJoinRequest(request)) {
                return "Send the link or file to " + label + "."
            }
            if (setupScroll.hasLostInviteForJoinRequest(request)) {
                return "Replace the missing invite, then send the new link or file to " + label + "."
            }
            if (setupScroll.canCreateReplacementInviteForJoinRequest(request)) {
                return "Create a new invite, then send it to " + label + "."
            }
            return "Use the matching invite row to replace it or create a new one."
        }
        if (normalized === "waiting" && setupScroll.app.canManageWorkspaceAccess()) {
            return "Approve to create an invite, decline if they should not join, or close a stale duplicate."
        }
        if (normalized === "declined") {
            return "Wait for a new request before inviting this person."
        }
        if (normalized === "revoked") {
            return "No action unless they send a fresh request."
        }
        return ""
    }

    function joinRequestReceiptLabel(request) {
        var normalized = String((request && request.status) || "").trim().toLowerCase()
        var requestedAt = setupScroll.app
            ? setupScroll.app.physicalMsTimeLabel((request && request.requestedPhysicalMs) || 0)
            : ""
        var resolvedAt = setupScroll.app
            ? setupScroll.app.physicalMsTimeLabel((request && request.resolvedPhysicalMs) || 0)
            : ""
        if (normalized === "waiting" && requestedAt.length > 0) {
            return "Request received " + requestedAt
        }
        if (resolvedAt.length > 0) {
            return "Request reviewed " + resolvedAt
        }
        if (requestedAt.length > 0) {
            return "Request received " + requestedAt
        }
        return ""
    }

    function inviteExpiryDays() {
        return 7
    }

    function inviteExpiryChoiceLabel() {
        return "7 days"
    }

}
