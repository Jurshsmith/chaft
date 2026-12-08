import QtQuick
import Chaft

QtObject {
    id: handoffLogic
    required property var root

    readonly property var nativeOpenQueue: typeof workspaceOpenRequests !== "undefined"
        ? workspaceOpenRequests : null
    readonly property bool nativePreviewAvailable: Boolean(root.workspaceEntryDialog
        && !root.workspaceEntryDialog.visible
        && !root.workspaceRequestsDialog.visible
        && !root.confirmDialog.visible
        && !root.composerContextBusy
        && !chaftController.runtimeLocked
        && !chaftController.runtimeUnlockRequired
        && root.canOpenNotificationTarget())

    property Connections nativeOpenConnection: Connections {
        target: handoffLogic.nativeOpenQueue
        function onPendingChanged() { Qt.callLater(handoffLogic.presentNativeWorkspaceRequest) }
    }

    Component.onCompleted: Qt.callLater(handoffLogic.presentNativeWorkspaceRequest)
    onNativePreviewAvailableChanged: {
        if (nativePreviewAvailable) {
            Qt.callLater(handoffLogic.presentNativeWorkspaceRequest)
        }
    }

    function presentNativeWorkspaceRequest() {
        if (!nativePreviewAvailable || !nativeOpenQueue || !nativeOpenQueue.hasPending) {
            return
        }
        var request = nativeOpenQueue.peekNext()
        var source = String(request.source || "")
        var text = request.file ? chaftController.readCredentialFile(source) : source
        var credential = root.parsedCredentialObject(text)
        var kind = String((credential && credential.kind) || "")
        var invite = kind === "chaft.workspace-invite.v1"
            || kind === "chaft.workspace-invite.v2"
            || kind === "chaft.workspace-invite-response.v1"
        var accessRequest = kind === "chaft.workspace-join-request.v1"
            || kind === "chaft.workspace-invite-claim.v1"
        var recoverKeys = request.format === "recovery"
            && root.credentialRecoveryBundleObject(credential) !== null
        var supported = (request.format === "invite" && invite)
            || (request.format === "request" && accessRequest)
            || (request.format === "workspace" && kind === "chaft.workspace-card.v1")
            || (request.format === "access" && (invite
                || root.credentialWorkspaceKeyObject(credential) !== null))
            || recoverKeys
        if (!supported) {
            nativeOpenQueue.takeNext()
            root.toastHost.show("warning", "Could not open this Chaft link or file.", "", "", 5000)
            return
        }
        if (root.openWorkspaceEntry("join", recoverKeys ? "restore" : "join")) {
            root.loadWorkspaceCredentialText(text)
            nativeOpenQueue.takeNext()
        }
    }

    function confirmMemberRoleChange(deviceId, displayLabel, role, directoryMember) {
        var normalizedDeviceId = String(deviceId || "").trim()
        var normalizedRole = root.normalizedRole(role)
        if (normalizedDeviceId.length === 0 || normalizedRole.length === 0) {
            return false
        }
        var label = String(displayLabel || "").trim()
        if (label.length === 0) {
            label = "this person"
        }
        var member = root.memberByDeviceId(normalizedDeviceId)
        if (!member && directoryMember && directoryMember.deviceId === normalizedDeviceId) {
            member = directoryMember
        }
        if (!member || !root.canChangeMemberRole(member)) {
            return false
        }
        var currentRole = root.normalizedRole(member ? member.role : "")
        if (currentRole === normalizedRole) {
            return false
        }
        var nextRoleLabel = root.roleLabel(normalizedRole)
        var currentRoleLabel = root.roleLabel(currentRole)
        var grantsAccessManagement = normalizedRole === "admin"
            || normalizedRole === "owner"
        var removesAccessManagement = (currentRole === "admin"
                || currentRole === "owner")
            && !grantsAccessManagement
        var consequence = root.roleDescription(normalizedRole)
        if (grantsAccessManagement) {
            consequence += " This grants access-management privileges, including the ability to invite or remove people."
        } else if (removesAccessManagement) {
            consequence += " They will no longer be able to manage workspace access."
        }
        root.confirmDialog.ask(
            "Make " + label + " " + nextRoleLabel.toLowerCase() + "?",
            "Change from " + currentRoleLabel + " to " + nextRoleLabel
                + ". " + consequence
                + " The change takes effect after their device receives it.",
            "Change to " + nextRoleLabel,
            "update-member-role:" + encodeURIComponent(root.currentWorkspaceId())
                + "::" + encodeURIComponent(normalizedDeviceId) + "::" + normalizedRole,
            grantsAccessManagement || removesAccessManagement)
        return true
    }

    function inviteExpiresAtIso(days) {
        var count = Number(days)
        if (!isFinite(count) || count <= 0) {
            return ""
        }
        return new Date(Date.now() + count * 24 * 60 * 60 * 1000).toISOString()
    }

    function inviteExpiryLabel(expiresAt) {
        var value = String(expiresAt || "").trim()
        if (value.length === 0) {
            return "Never expires"
        }
        var timestamp = Date.parse(value)
        if (!isFinite(timestamp)) {
            return "Expiry unknown"
        }
        var delta = timestamp - Date.now()
        if (delta <= 0) {
            return "Expired"
        }
        var days = Math.ceil(delta / (24 * 60 * 60 * 1000))
        return days === 1 ? "Expires in 1 day" : "Expires in " + days + " days"
    }

    function inviteExpired(expiresAt) {
        var value = String(expiresAt || "").trim()
        if (value.length === 0) {
            return false
        }
        var timestamp = Date.parse(value)
        return isFinite(timestamp) && timestamp <= Date.now()
    }

    function inviteIsPeerShareable(invite) {
        return Boolean(invite && (invite.peerDelegated === true || invite.peerSharing))
    }

    function inviteMaxClaims(invite) {
        var value = Number(invite && invite.maxClaims)
        if (!isFinite(value) || value < 1) {
            return 1
        }
        return Math.floor(value)
    }

    function inviteClaimCount(invite) {
        var value = Number(invite && invite.claimCount)
        if (!isFinite(value) || value < 0) {
            return 0
        }
        var count = Math.floor(value)
        return root.inviteIsPeerShareable(invite) ? count
            : Math.min(root.inviteMaxClaims(invite), count)
    }

    function inviteRemainingClaims(invite) {
        var maximum = root.inviteMaxClaims(invite)
        var explicit = invite && invite.remainingClaims !== undefined
                && invite.remainingClaims !== null
            ? Number(invite.remainingClaims)
            : NaN
        if (isFinite(explicit) && explicit >= 0) {
            return Math.min(maximum, Math.floor(explicit))
        }
        return Math.max(0, maximum - root.inviteClaimCount(invite))
    }

    function inviteClaimLimitLabel(invite) {
        var maximum = root.inviteMaxClaims(invite)
        return maximum === 1 ? "1 join" : maximum + " joins"
    }

    function inviteClaimAvailabilityLabel(invite) {
        var maximum = root.inviteMaxClaims(invite)
        var remaining = root.inviteRemainingClaims(invite)
        if (remaining === 0) {
            return "No joins remaining"
        }
        if (maximum === 1) {
            return "1 join remaining"
        }
        return remaining + " of " + maximum + " joins remaining"
    }

    function inviteClaimUsageLabel(invite) {
        var maximum = root.inviteMaxClaims(invite)
        var used = root.inviteClaimCount(invite)
        if (used === 0) {
            return "Not used"
        }
        if (maximum === 1) {
            return "1 join used"
        }
        return used + " of " + maximum + " joins used"
    }

    function inviteApprovalLabel(policy) {
        var value = String(policy || "preapproved").trim()
        return value === "admin_required" ? "Needs admin approval" : "Approved when created"
    }

    function inviteApprovalBlocksJoin(policy) {
        return String(policy || "preapproved").trim() === "admin_required"
    }

    function inviteSyncExpectation(invite, fallbackPeerEndpoint) {
        var policy = String((invite && invite.approvalPolicy) || "preapproved").trim()
        if (root.inviteApprovalBlocksJoin(policy)) {
            return "waiting_for_admin_approval"
        }
        var explicit = String((invite && invite.syncExpectation) || "").trim()
        if (explicit === "auto_fetch_from_invite_source"
                || explicit === "needs_reachable_teammate"
                || explicit === "waiting_for_admin_approval") {
            return explicit
        }
        var endpoint = String((invite && invite.peerEndpoint) || fallbackPeerEndpoint || "").trim()
        return endpoint.length > 0
            ? "auto_fetch_from_invite_source"
            : "needs_reachable_teammate"
    }

    function inviteSyncExpectationLabel(invite, fallbackPeerEndpoint) {
        var expectation = root.inviteSyncExpectation(invite, fallbackPeerEndpoint)
        if (expectation === "waiting_for_admin_approval") {
            return "Waiting for admin approval"
        }
        if (expectation === "auto_fetch_from_invite_source") {
            return "History can load from the invite"
        }
        return "Needs a reachable teammate"
    }

    function inviteSyncExpectationMessage(invite, fallbackPeerEndpoint) {
        var expectation = root.inviteSyncExpectation(invite, fallbackPeerEndpoint)
        if (expectation === "waiting_for_admin_approval") {
            return "Ask a workspace admin to approve this invite before messages can load."
        }
        if (expectation === "auto_fetch_from_invite_source") {
            return "Chaft will join and start loading history from the invite."
        }
        return "Chaft can join now. History loads when someone with this workspace is reachable."
    }

    function isOpenMlsKeyPackage(keyPackage) {
        return String(keyPackage.protocol || "").indexOf("openmls/key-package") === 0
    }

    function workspaceInitial(workspace) {
        var name = String((workspace && (workspace.name || workspace.workspaceId)) || "C").trim()
        if (name.length === 0) {
            return "C"
        }
        var words = name.split(/[\s_-]+/).filter(function(part) { return part.length > 0 })
        if (words.length >= 2) {
            return (words[0].charAt(0) + words[1].charAt(0)).toUpperCase()
        }
        return name.slice(0, name.length >= 2 ? 2 : 1).toUpperCase()
    }

    function workspaceDisplayName(workspace) {
        var row = workspace || {}
        var name = String(row.name || row.workspaceName || "").trim()
        var workspaceId = String(row.workspaceId || "").trim()
        if (name.length > 0 && name !== workspaceId) {
            return name
        }
        return workspaceId.length > 0
            ? "Workspace unavailable"
            : "Workspace"
    }

    function workspaceRailItemsForSummaries(summaries) {
        var selectedId = String(chaftController.selectedWorkspaceId
            || root.workspaceSnapshot.workspaceId || "")
        var hidden = Array.from(chaftController.hiddenWorkspaceIds || [])
        var selectedDeleted = root.workspaceStatus.workspaceIsDeleted(selectedId)
        var items = []
        for (var i = 0; i < summaries.length; i += 1) {
            var summary = summaries[i]
            var workspaceId = String(summary.workspaceId || "")
            if (summary.deleted !== true
                    && !(workspaceId === selectedId && selectedDeleted)
                    && (workspaceId === selectedId || hidden.indexOf(workspaceId) < 0)) {
                items.push(summary)
            }
        }

        if (selectedId.length === 0 || selectedDeleted) {
            return items
        }

        for (var index = 0; index < items.length; index += 1) {
            if (String(items[index].workspaceId || "") === selectedId) {
                return items
            }
        }

        items.push({
            workspaceId: selectedId,
            name: root.workspaceSnapshot.workspaceId === selectedId
                ? root.workspaceSnapshot.name : ""
        })
        return items
    }

    function openWorkspaceEntry(mode, intent) {
        if (root.composerContextChangeBlocked()) {
            return false
        }
        root.workspaceEntryMode = mode === "create" ? "create" : "join"
        root.workspaceEntryIntent = String(intent || root.workspaceEntryMode)
        root.workspaceEntryDialog.open()
        return true
    }

    function readyApprovalRequestIdForInvite(invite) {
        if (!invite || !chaftController.keyTransferFromJoinResponseInbox
                || !root.keyTransferIsInviteResponse()) {
            return ""
        }
        var response = root.parsedCredentialObject(chaftController.keyTransferJson)
        if (!response || !invite.inviteId || !invite.workspaceId
                || response.inviteId !== invite.inviteId
                || response.workspaceId !== invite.workspaceId) {
            return ""
        }
        var requestId = String(response.requestId || "").trim()
        var request = root.pendingAccessRequestRowByRequestId(requestId)
        return request.status === "approved" && request.workspaceId === invite.workspaceId
            ? requestId : ""
    }

    function openReceivedApprovalInvite(forceOpen, expectedRequestId, fromInviteForm) {
        var inviteText = String(chaftController.keyTransferJson || "").trim()
        if (inviteText.length === 0
                || !chaftController.keyTransferFromJoinResponseInbox
                || (!root.keyTransferIsInvitePackage()
                    && !root.keyTransferIsInviteResponse())) {
            return false
        }
        var response = root.parsedCredentialObject(inviteText)
        var responseRequestId = String((response && response.requestId) || "").trim()
        if (responseRequestId.length === 0
                || (expectedRequestId && responseRequestId !== expectedRequestId)) {
            return false
        }
        var pendingRequest = root.pendingAccessRequestRowByRequestId(responseRequestId)
        if (pendingRequest.status !== "approved"
                || String(pendingRequest.workspaceId || "").trim()
                    !== String(response.workspaceId || "").trim()) {
            return false
        }
        var entry = root.workspaceEntryDialog
        var matchesEntry = entry.visible
            && ((entry.joinRequestPrepared
                    && entry.joinRequestPreparedRequestId === responseRequestId)
                || entry.retryingPeerShareableRequestId === responseRequestId)
        var requestedFromMatchingInvite = forceOpen === true && fromInviteForm === true
            && entry.visible && entry.requestAccessContext
            && readyApprovalRequestIdForInvite(entry.claimableInvite) === responseRequestId
        var entryAvailable = !entry.visible || matchesEntry || requestedFromMatchingInvite
        var autoJoin = forceOpen !== true && pendingRequest.autoJoin === true
            && pendingRequest.sourceType === "invite_claim"
            && root.keyTransferIsInviteResponse()
            && (matchesEntry || (!entry.visible && root.currentWorkspaceId().length === 0))
            && root.runtimeAccessReady && !chaftController.joinRequestSubmitInFlight
            && !root.composerContextBusy
        var actionId = "open-received-approval:" + responseRequestId
        if (forceOpen !== true && !autoJoin) {
            if (pendingRequest.reminderHidden !== true) {
                root.toastHost.show(
                    "success",
                    "Workspace access is ready to review.",
                    "Open access",
                    actionId,
                    9000)
            }
            return false
        }
        if (root.workspaceEntryDialog.createOperationPending) {
            root.toastHost.show(
                "success",
                "Workspace access received. Finish creating the workspace; Chaft will keep it ready to open.",
                "Open when ready",
                actionId,
                9000)
            return false
        }
        if (!entryAvailable || entry.credentialImportPending || root.composerContextBusy) {
            root.toastHost.show(
                "success",
                "Workspace access is ready. Finish what you’re doing, then open it under Pending access.",
                "",
                "",
                9000)
            return false
        }
        var pendingDisplayName = String(
            (pendingRequest && pendingRequest.displayName) || "").trim()
        root.workspaceEntryDialog.beginReceivedApproval(
            pendingDisplayName, responseRequestId)
        root.openWorkspaceEntry("join", "received-approval")
        root.loadWorkspaceCredentialText(inviteText)
        if (autoJoin) {
            root.submitWorkspaceJoin()
        }
        return true
    }

    function openAddWorkspaceChooser() {
        if (root.composerContextChangeBlocked()) {
            return false
        }
        root.addWorkspacePopup.open()
        return true
    }

    function chooseWorkspaceEntry(mode, intent) {
        root.addWorkspacePopup.close()
        return root.openWorkspaceEntry(mode, intent)
    }

    function chooseDemoWorkspace() {
        root.addWorkspacePopup.close()
        root.startDemoTour()
    }

    function openWorkspaceCredentialFile() {
        if (!root.workspaceEntryDialog.acceptsCredentialReplacement) {
            return
        }
        root.workspaceCredentialDialog.openedForSelection =
            root.workspaceEntryDialog.credentialSelectionRevision
        root.workspaceCredentialDialog.open()
    }

    function parsedJsonObject(text) {
        try {
            var parsed = JSON.parse(String(text || ""))
            return parsed && typeof parsed === "object" && !Array.isArray(parsed)
                ? parsed
                : null
        } catch (error) {
            return null
        }
    }

    function artifactPayloadFromLink(text) {
        var value = String(text || "").trim()
        if (value.indexOf("chaft-invite:") !== 0
                && value.indexOf("chaft-request:") !== 0
                && value.indexOf("chaft-workspace:") !== 0) {
            return ""
        }
        var payloadIndex = value.indexOf("payload=")
        var payload = payloadIndex >= 0
            ? value.slice(payloadIndex + 8)
            : value.slice(value.indexOf(":") + 1)
        var ampIndex = payload.indexOf("&")
        if (ampIndex >= 0) {
            payload = payload.slice(0, ampIndex)
        }
        if (payload.charAt(0) === "?") {
            payload = payload.slice(1)
        }
        if (payload.length === 0) {
            return ""
        }
        try {
            return decodeURIComponent(payload)
        } catch (error) {
            return ""
        }
    }

    function credentialObjectFromArtifactObject(parsed) {
        if (parsed === null) {
            return null
        }
        var kind = String(parsed.kind || "")
        if (kind === "chaft.invite-file.v1"
                && parsed.invite !== undefined
                && parsed.invite !== null
                && typeof parsed.invite === "object"
                && !Array.isArray(parsed.invite)) {
            return parsed.invite
        }
        if (kind === "chaft.join-request-file.v1"
                && parsed.request !== undefined
                && parsed.request !== null
                && typeof parsed.request === "object"
                && !Array.isArray(parsed.request)) {
            return parsed.request
        }
        if (kind === "chaft.workspace-card-file.v1"
                && parsed.card !== undefined
                && parsed.card !== null
                && typeof parsed.card === "object"
                && !Array.isArray(parsed.card)) {
            return parsed.card
        }
        return null
    }

    function credentialPayloadText(credentials) {
        var text = String(credentials || "").trim()
        var linkPayload = root.artifactPayloadFromLink(text)
        if (linkPayload.length > 0) {
            text = linkPayload
        }
        var parsed = root.parsedJsonObject(text)
        var artifactObject = root.credentialObjectFromArtifactObject(parsed)
        return artifactObject === null ? text : JSON.stringify(artifactObject)
    }

    function parsedCredentialObject(credentials) {
        return root.parsedJsonObject(root.credentialPayloadText(credentials))
    }

    function credentialJsonForImport(credentials, passphrase) {
        var parsed = root.parsedCredentialObject(credentials)
        if (parsed === null) {
            return credentials
        }
        if (String(parsed.kind || "") === "chaft.workspace-invite.v1"
                && parsed.workspaceKey !== undefined) {
            return JSON.stringify(parsed.workspaceKey)
        }
        if (parsed.recoveryBundle !== undefined
                && String(passphrase || "").trim().length > 0) {
            return JSON.stringify(parsed.recoveryBundle)
        }
        if (parsed.workspaceKey !== undefined
                && String(passphrase || "").trim().length === 0) {
            return JSON.stringify(parsed.workspaceKey)
        }
        return credentials
    }

    function credentialUsesWorkspaceKey(credentials) {
        var parsed = root.parsedCredentialObject(credentials)
        return parsed !== null && parsed.workspaceKey !== undefined
    }

    function credentialPeerEndpoint(credentials) {
        var parsed = root.parsedCredentialObject(credentials)
        if (parsed === null) {
            return ""
        }
        return String(parsed.peerEndpoint || "").trim()
    }

    function credentialWorkspaceId(credentials) {
        var parsed = root.parsedCredentialObject(credentials)
        if (parsed === null) {
            return ""
        }
        if (parsed.workspaceId !== undefined) {
            return String(parsed.workspaceId || "").trim()
        }
        var workspaceKey = root.credentialWorkspaceKeyObject(parsed)
        if (workspaceKey !== null && workspaceKey.workspaceId !== undefined) {
            return String(workspaceKey.workspaceId || "").trim()
        }
        var recoveryBundle = root.credentialRecoveryBundleObject(parsed)
        if (recoveryBundle !== null && recoveryBundle.workspaceId !== undefined) {
            return String(recoveryBundle.workspaceId || "").trim()
        }
        return ""
    }

    function credentialRecoveryBundleObject(parsed) {
        if (parsed === null) {
            return null
        }
        if (parsed.recoveryBundle !== undefined
                && parsed.recoveryBundle !== null
                && typeof parsed.recoveryBundle === "object"
                && !Array.isArray(parsed.recoveryBundle)) {
            return parsed.recoveryBundle
        }
        if (parsed.schemaVersion !== undefined
                && parsed.workspaceId !== undefined
                && parsed.exporterDeviceId !== undefined
                && parsed.kdf !== undefined
                && parsed.sealedPayload !== undefined) {
            return parsed
        }
        return null
    }

    function credentialWorkspaceKeyObject(parsed) {
        if (parsed === null) {
            return null
        }
        if (String(parsed.kind || "") === "chaft.workspace-invite.v1"
                && parsed.workspaceKey !== undefined
                && parsed.workspaceKey !== null
                && typeof parsed.workspaceKey === "object"
                && !Array.isArray(parsed.workspaceKey)) {
            return parsed.workspaceKey
        }
        if (parsed.workspaceKey !== undefined
                && parsed.workspaceKey !== null
                && typeof parsed.workspaceKey === "object"
                && !Array.isArray(parsed.workspaceKey)) {
            return parsed.workspaceKey
        }
        if (parsed.workspaceId !== undefined
                && (parsed.aes256GcmSivKey !== undefined
                    || parsed.aes_256_gcm_siv_key !== undefined)) {
            return parsed
        }
        return null
    }

    function shortAccessIdentifier(value) {
        var text = String(value || "").trim()
        return text.length > 18 ? text.slice(0, 8) + "..." + text.slice(text.length - 6) : text
    }

    function credentialSummaryRow(label, value) {
        var normalized = String(value || "").trim()
        return normalized.length > 0
            ? ({ label: String(label || ""), value: normalized })
            : null
    }

    function workspaceCardAdminLabel(card) {
        var adminName = String((card && card.adminDisplayName) || "").trim()
        if (adminName.length > 0) {
            return adminName
        }
        return "a workspace admin"
    }

    function workspaceCardRequestRouteLabel(card) {
        var endpoint = String((card && card.peerEndpoint) || "").trim()
        if (endpoint.length === 0) {
            return ""
        }
        return root.workspaceCardAdminLabel(card) + " in Chaft"
    }

    function credentialImportSummary(credentials, peerEndpoint, passphrase) {
        var text = String(credentials || "").trim()
        if (text.length === 0) {
            return ({
                title: "",
                message: "",
                rows: [],
                canImport: false,
                warning: false
            })
        }

        var parsed = root.parsedCredentialObject(text)
        if (parsed === null) {
            return ({
                title: "This does not look like a Chaft file",
                message: "Open or paste an invite, workspace request link, recovery key backup, or access file.",
                rows: [],
                canImport: false,
                warning: true,
                unsupported: true
            })
        }

        var kind = String(parsed.kind || "")
        var rows = []
        var row
        if (kind === "chaft.workspace-card.v1") {
            var cardAllowsRequests = root.workspaceAccessPolicyAllowsRequests(parsed.accessPolicy)
            row = root.credentialSummaryRow("Workspace", parsed.workspaceName
                || root.shortAccessIdentifier(parsed.workspaceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Who can join",
                root.workspaceAccessPolicyLabel(parsed.accessPolicy))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Shared by", parsed.adminDisplayName
                || root.shortDeviceId(parsed.adminDeviceId))
            if (row !== null) {
                rows.push(row)
            }
            row = cardAllowsRequests
                ? root.credentialSummaryRow("Send request to",
                    root.workspaceCardRequestRouteLabel(parsed))
                : root.credentialSummaryRow("Invite contact",
                    root.workspaceCardAdminLabel(parsed))
            if (row !== null) {
                rows.push(row)
            }
            return ({
                title: cardAllowsRequests ? "Request link" : "Invite required",
                message: cardAllowsRequests
                    ? "This link does not grant access. Use it to send an access request for an owner or admin to approve."
                    : "This link does not grant access. Ask an owner or admin for a Chaft invite to join.",
                rows: rows,
                canImport: false,
                warning: false
            })
        }

        if (kind === "chaft.workspace-join-request.v1" || kind === "chaft.workspace-invite-claim.v1") {
            row = root.credentialSummaryRow("From", parsed.displayName || "Unnamed teammate")
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Workspace", parsed.workspaceName
                || root.shortAccessIdentifier(parsed.workspaceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Support code", root.shortDeviceId(parsed.deviceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Note", parsed.note)
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Send to", parsed.deliveryDisplayName
                || (String(parsed.deliveryDeviceId || "").trim().length > 0
                    ? "the workspace admin"
                    : ""))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Started with", root.joinRequestSourceLabel(parsed))
            if (row !== null) {
                rows.push(row)
            }
            return ({
                title: "Access request",
                message: "A workspace admin can review this request before granting access.",
                rows: rows,
                canImport: false,
                warning: true
            })
        }

        if (kind === "chaft.workspace-invite.v1") {
            var inviteExpired = root.inviteExpired(parsed.expiresAt)
            var approvalBlocksJoin = root.inviteApprovalBlocksJoin(parsed.approvalPolicy)
            row = root.credentialSummaryRow("Workspace", parsed.workspaceName
                || root.shortAccessIdentifier(parsed.workspaceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Invited by", parsed.inviterDisplayName
                || root.shortDeviceId(parsed.inviterDeviceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow(
                "Invite label", parsed.inviteeDisplayName)
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Access", root.roleLabel(parsed.role || "member"))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Expires", root.inviteExpiryLabel(parsed.expiresAt))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Approval", root.inviteApprovalLabel(parsed.approvalPolicy))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("History",
                root.inviteSyncExpectationLabel(parsed, peerEndpoint))
            if (row !== null) {
                rows.push(row)
            }
            return ({
                title: inviteExpired
                    ? "Invite expired"
                    : (approvalBlocksJoin
                        ? "Invite needs approval"
                        : "Invite ready"),
                message: inviteExpired
                    ? "Ask a workspace admin for a new invite."
                    : root.inviteSyncExpectationMessage(parsed, peerEndpoint),
                rows: rows,
                canImport: !inviteExpired && !approvalBlocksJoin,
                warning: inviteExpired || approvalBlocksJoin
            })
        }

        if (kind === "chaft.workspace-invite.v2") {
            var claimInviteExpired = root.inviteExpired(parsed.expiresAt)
            row = root.credentialSummaryRow("Workspace", parsed.workspaceName
                || root.shortAccessIdentifier(parsed.workspaceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Invited by", parsed.inviterDisplayName
                || root.shortDeviceId(parsed.inviterDeviceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Access", root.roleLabel(parsed.role || "member"))
            if (row !== null) {
                rows.push(row)
            }
            row = root.inviteIsPeerShareable(parsed)
                ? root.credentialSummaryRow("Link type", "Peer-shareable")
                : root.credentialSummaryRow("Maximum joins", root.inviteClaimLimitLabel(parsed))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Expires", root.inviteExpiryLabel(parsed.expiresAt))
            if (row !== null) {
                rows.push(row)
            }
            return ({
                title: claimInviteExpired ? "Invite expired" : "Secure invite ready",
                message: claimInviteExpired
                    ? "Ask a workspace admin for a new invite."
                    : (parsed.peerSharing
                        ? "Join from this device when a workspace teammate is reachable."
                        : "Join from this device. Workspace access stays encrypted until the owner responds."),
                rows: rows,
                canImport: false,
                warning: claimInviteExpired
            })
        }

        if (kind === "chaft.workspace-invite-response.v1") {
            var responseTargetsThisDevice = String(parsed.inviteeDeviceId || "").trim()
                === String(chaftController.deviceId || "").trim()
            row = root.credentialSummaryRow("Workspace", parsed.workspaceName
                || root.shortAccessIdentifier(parsed.workspaceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Access", root.roleLabel(parsed.role || "member"))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Approved by",
                root.shortDeviceId(parsed.responderDeviceId))
            if (row !== null) {
                rows.push(row)
            }
            return ({
                title: responseTargetsThisDevice
                    ? "Secure access approved"
                    : "Approval belongs to another device",
                message: responseTargetsThisDevice
                    ? "This encrypted approval can be opened only on the device that requested access."
                    : "Open this approval on the device that originally requested access.",
                rows: rows,
                canImport: responseTargetsThisDevice,
                warning: !responseTargetsThisDevice
            })
        }

        var recoveryBundle = root.credentialRecoveryBundleObject(parsed)
        if (recoveryBundle !== null) {
            row = root.credentialSummaryRow("Workspace",
                root.shortAccessIdentifier(recoveryBundle.workspaceId || parsed.workspaceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("Passphrase",
                String(passphrase || "").trim().length > 0 ? "Ready" : "Required")
            if (row !== null) {
                rows.push(row)
            }
            return ({
                title: "Decryption key kit found",
                message: String(passphrase || "").trim().length > 0
                    ? "This imports local decryption keys. If this device is not already authorized, an invite is required before Chaft can show or send workspace content."
                    : "Enter the passphrase used when this kit was saved. Keep the kit private; it is not an invite or an access approval.",
                rows: rows,
                canImport: String(passphrase || "").trim().length > 0,
                warning: false
            })
        }

        var workspaceKey = root.credentialWorkspaceKeyObject(parsed)
        if (workspaceKey !== null) {
            var historyAddress = String(peerEndpoint || "").trim()
                || root.credentialPeerEndpoint(text)
            row = root.credentialSummaryRow("Workspace",
                parsed.workspaceName || root.shortAccessIdentifier(workspaceKey.workspaceId || parsed.workspaceId))
            if (row !== null) {
                rows.push(row)
            }
            row = root.credentialSummaryRow("History",
                historyAddress.length > 0 ? "Ready to fetch" : "Fetch later")
            if (row !== null) {
                rows.push(row)
            }
            return ({
                title: "Workspace ready to join",
                message: historyAddress.length > 0
                    ? "Chaft can join and fetch history from the teammate address."
                    : "Chaft can join now. Add a reachable teammate later to fetch history.",
                rows: rows,
                canImport: true,
                warning: false
            })
        }

        return ({
            title: "Unknown Chaft file",
            message: "This file is valid, but it is not an invite, workspace request link, recovery key backup, or access file.",
            rows: [],
            canImport: false,
            warning: true,
            unsupported: true
        })
    }

    function credentialCanSubmit(credentials, passphrase) {
        return root.credentialImportSummary(credentials, "", passphrase).canImport === true
    }

    function credentialImportFailureSummary(source, status) {
        var rawStatus = String(status || "").trim()
        var normalized = rawStatus.toLowerCase()
        var recovery = String(source || "") === "recovery"
        var detail = rawStatus.length > 160
            ? rawStatus.slice(0, 157) + "..."
            : rawStatus
        var passphraseLike = normalized.indexOf("open failed") >= 0
            || normalized.indexOf("openfailed") >= 0
            || normalized.indexOf("crypto") >= 0
            || normalized.indexOf("passphrase") >= 0
        if (recovery && passphraseLike) {
            return ({
                title: "Couldn't restore recovery key backup",
                message: "The passphrase may be wrong. Re-enter it, or open a newer recovery key backup.",
                detail: detail
            })
        }
        if (recovery) {
            return ({
                title: "Couldn't restore recovery key backup",
                message: "Open the recovery key backup again. If access is also missing, ask an admin for a new invite.",
                detail: detail
            })
        }
        return ({
            title: "Couldn't join workspace",
            message: "Open the latest invite, workspace request link, or access file. Ask an admin for a new invite if it still fails.",
            detail: detail
        })
    }

    function clearPendingWorkspaceImport() {
        root.pendingWorkspaceImportActive = false
        root.pendingWorkspaceImportWorkspaceId = ""
        root.pendingWorkspaceImportRequestId = ""
        root.pendingWorkspaceImportUsesRuntimeProfile = false
        root.pendingWorkspaceImportPeerEndpoint = ""
        root.pendingWorkspaceImportSource = ""
        root.pendingWorkspaceImportInboxArtifact = ""
        root.workspaceEntryDialog.credentialImportPending = false
    }

    function recoverRejectedPeerShareableResponse(errorCode, requestId, inboxArtifact) {
        if (errorCode !== "workspace_invite_response_invalid" || !inboxArtifact
                || !chaftController.keyTransferFromJoinResponseInbox
                || String(chaftController.keyTransferJson || "").trim() !== inboxArtifact) {
            return false
        }
        var row = root.pendingAccessRequestRowByRequestId(requestId)
        if (!row.peerShareableHandoff || !chaftController.acknowledgeCurrentJoinResponseInboxEntry()) {
            return false
        }
        root.workspaceEntryDialog.showPeerShareableResponseRetry(requestId)
        return true
    }

    function handleWorkspaceCredentialImportFinished(source, workspaceId,
                                                     success, message, bootstrapRoutes, errorCode, profileReceipt) {
        if (!root.pendingWorkspaceImportActive) {
            return
        }
        var normalizedSource = String(source || "").trim()
        if (normalizedSource !== root.pendingWorkspaceImportSource) {
            return
        }
        var expectedWorkspaceId = root.pendingWorkspaceImportWorkspaceId
        var importedWorkspaceId = String(workspaceId || "").trim()
        if (success && expectedWorkspaceId.length > 0
                && importedWorkspaceId.length > 0
                && importedWorkspaceId !== expectedWorkspaceId) {
            success = false
            message = "The imported access belongs to a different workspace."
        }
        var requestId = root.pendingWorkspaceImportRequestId
        var usesRuntimeProfile = root.pendingWorkspaceImportUsesRuntimeProfile
        if (success && usesRuntimeProfile
                && (!profileReceipt || profileReceipt.profileManagedByRuntime !== true
                    || profileReceipt.requestId !== requestId)) {
            success = false
            message = "Chaft couldn’t confirm the saved join request."
        }
        if (success) {
            var completedWorkspaceId = importedWorkspaceId.length > 0
                ? importedWorkspaceId
                : expectedWorkspaceId
            var peerEndpoint = root.pendingWorkspaceImportPeerEndpoint
            var inboxArtifact = root.pendingWorkspaceImportInboxArtifact
            var privateRoomCount = normalizedSource === "recovery"
                ? chaftController.lastRecoveryImportedChannelCount
                : -1
            if (normalizedSource === "access") {
                var holdRequestUntilProfileConfirmed = !usesRuntimeProfile
                    && String(root.pendingEntryDisplayName || "").trim().length > 0
                    && root.pendingEntryDisplayNameWorkspaceId
                        === completedWorkspaceId
                if (holdRequestUntilProfileConfirmed) {
                    root.pendingEntryDisplayNameRequestId = requestId
                    root.persistPendingEntryDisplayNameState("profile_pending")
                } else if (requestId.length > 0) {
                    root.clearPendingAccessRequestForRequestId(requestId)
                } else {
                    root.clearPendingAccessRequestForWorkspace(completedWorkspaceId)
                }
            }
            // A different approval can arrive while this import is running.
            // Acknowledge only the exact inbox artifact that started it, never
            // whichever response happens to be staged at completion time.
            if (normalizedSource === "access"
                    && inboxArtifact.length > 0
                    && chaftController.keyTransferFromJoinResponseInbox
                    && String(chaftController.keyTransferJson || "").trim()
                        === inboxArtifact) {
                chaftController.acknowledgeCurrentJoinResponseInboxEntry()
            }
            root.clearPendingWorkspaceImport()
            root.workspaceEntryDialog.clearCredentialImportFailure()
            if (bootstrapRoutes && bootstrapRoutes.length > 0) {
                root.rememberJoinWaitingForPeer(
                    completedWorkspaceId, false, normalizedSource, privateRoomCount,
                    bootstrapRoutes, peerEndpoint)
                root.scheduleControllerIdleWork()
            } else if (peerEndpoint.length > 0) {
                if (completedWorkspaceId === chaftController.selectedWorkspaceId
                        && !chaftController.defaultPeerEndpoint) {
                    chaftController.saveDefaultPeerEndpoint(peerEndpoint)
                }
                var endpoints = Object.assign({}, root.pendingJoinPeerEndpoints)
                endpoints[completedWorkspaceId] = peerEndpoint
                root.pendingJoinPeerEndpoints = endpoints
                root.rememberJoinWaitingForPeer(
                    completedWorkspaceId,
                    false,
                    normalizedSource,
                    privateRoomCount)
                root.scheduleControllerIdleWork()
            } else {
                root.rememberJoinWaitingForPeer(
                    completedWorkspaceId,
                    true,
                    normalizedSource,
                    privateRoomCount)
            }
            root.workspaceEntryDialog.close()
            return
        }
        var failedSource = root.pendingWorkspaceImportSource
        if (normalizedSource === "access" && !usesRuntimeProfile
                && root.pendingEntryDisplayNameWorkspaceId === root.pendingWorkspaceImportWorkspaceId) {
            root.clearPendingEntryDisplayName()
        }
        var failedRequestId = root.pendingWorkspaceImportRequestId
        var failedInboxArtifact = root.pendingWorkspaceImportInboxArtifact
        root.clearPendingWorkspaceImport()
        if (failedSource === "access"
                && recoverRejectedPeerShareableResponse(errorCode, failedRequestId, failedInboxArtifact)) {
            return
        }
        root.workspaceEntryDialog.showCredentialImportFailure(
            failedSource, String(message || "Workspace import failed."))
    }

    function workspaceCredentialApprovalContext(credentials) {
        var parsed = root.parsedCredentialObject(credentials)
        var kind = String((parsed && parsed.kind) || "").trim()
        var candidateRequestId = String(
            (parsed && parsed.requestId) || "").trim()
        var pendingRequest = candidateRequestId.length > 0
            ? root.pendingAccessRequestRowByRequestId(candidateRequestId)
            : ({})
        var pendingDisplayName = String(
            (pendingRequest && pendingRequest.displayName) || "").trim()
        // A legacy approval can be reopened from disk outside the original
        // received-approval action. Only restore its identity when the exact
        // request is still recorded locally; never trust an invite-supplied
        // display name as the joiner's identity.
        var matchingLegacyApproval = kind === "chaft.workspace-invite.v1"
            && candidateRequestId.length > 0
            && (root.workspaceEntryIntent === "received-approval"
                || pendingDisplayName.length > 0)
        var recognized = kind === "chaft.workspace-invite-response.v1"
            || matchingLegacyApproval
        return {
            recognized: recognized,
            requestId: recognized ? candidateRequestId : "",
            pendingDisplayName: recognized ? pendingDisplayName : ""
        }
    }

    function rebindWorkspaceEntryIdentity(credentials) {
        var approval = root.workspaceCredentialApprovalContext(credentials)
        root.workspaceEntryDialog.bindCredentialIdentity(
            String(approval.pendingDisplayName || "").trim(),
            String(approval.requestId || "").trim(),
            approval.recognized === true)
    }

    function loadWorkspaceCredentialText(text) {
        var normalized = String(text || "").trim()
        if (normalized.length === 0) {
            return false
        }
        root.workspaceEntryDialog.credentialsText = normalized
        root.rebindWorkspaceEntryIdentity(normalized)
        return true
    }

    function loadWorkspaceCredentialUrl(fileUrl) {
        var entry = root.workspaceEntryDialog
        if (!entry.acceptsCredentialReplacement) {
            return false
        }
        var text = chaftController.readCredentialFile(root.localPathFromUrl(fileUrl))
        if (text.length === 0) {
            entry.showCredentialFileOpenFailure(
                "Check that the file is available, or choose another file.",
                String(chaftController.syncStatus || ""))
            return false
        }
        if (root.credentialImportSummary(text, "", "").unsupported === true) {
            entry.showCredentialFileOpenFailure(
                "Choose a Chaft invite, request link, recovery key backup, or access file.",
                "")
            return false
        }
        if (entry.credentialFileOpenFailed) {
            entry.clearCredentialImportFailure()
        }
        return root.loadWorkspaceCredentialText(text)
    }

    function submitWorkspaceCreate() {
        if (!root.runtimeAccessReady) {
            return false
        }
        if (root.composerContextBusy) {
            root.workspaceEntryDialog.createOperationError =
                "Finish the current message operation before changing workspaces."
            return false
        }
        if (root.workspaceEntryDialog.createOperationPending) {
            return false
        }
        if (root.localDeviceDisplayName().trim().length === 0
                && root.workspaceEntryDialog.displayNameText.trim().length === 0) {
            root.workspaceEntryDialog.createOperationError =
                "Enter your name before creating a workspace."
            root.workspaceEntryDialog.displayNameField.forceFieldFocus()
            return false
        }
        var displayNameError = chaftController.deviceDisplayNameValidationError(
            root.workspaceEntryDialog.displayNameText)
        if (displayNameError.length > 0) {
            root.workspaceEntryDialog.createOperationError = displayNameError
            return false
        }
        var avatarError = chaftController.avatarIdValidationError(
            root.workspaceEntryDialog.avatarIdText)
        if (avatarError.length > 0) {
            root.workspaceEntryDialog.createOperationError = avatarError
            return false
        }
        root.workspaceEntryDialog.createOperationError = ""
        if (chaftController.createWorkspace(
                    root.workspaceEntryDialog.createNameText,
                    root.workspaceEntryDialog.createChannelText,
                    root.workspaceEntryDialog.createAccessPolicyText)) {
            root.pendingWorkspaceCreateDisplayName =
                root.workspaceEntryDialog.displayNameText.trim()
            root.pendingWorkspaceCreateAvatarId =
                root.workspaceEntryDialog.avatarIdText.trim()
            root.workspaceEntryDialog.createOperationPending = true
            return true
        }
        root.workspaceEntryDialog.createOperationError = String(
            chaftController.syncStatus || "Could not create the workspace.")
        return false
    }

    function handleWorkspaceCreateFinished(workspaceId, success, selected,
                                           message) {
        if (!root.workspaceEntryDialog.createOperationPending) {
            return
        }
        root.workspaceEntryDialog.createOperationPending = false
        var createdWorkspaceId = String(workspaceId || "").trim()
        if (!success || createdWorkspaceId.length === 0) {
            root.pendingWorkspaceCreateDisplayName = ""
            root.pendingWorkspaceCreateAvatarId = ""
            root.workspaceEntryDialog.createOperationError = String(
                message || "Could not create the workspace.")
            return
        }

        var displayName = String(
            root.pendingWorkspaceCreateDisplayName || "").trim()
        var avatarId = String(
            root.pendingWorkspaceCreateAvatarId || "").trim()
        root.pendingWorkspaceCreateDisplayName = ""
        root.pendingWorkspaceCreateAvatarId = ""
        if (displayName.length > 0) {
            root.clearPendingEntryDisplayName()
            root.pendingEntryDisplayName = displayName
            root.pendingEntryAvatarId = avatarId
            root.pendingEntryDisplayNameWorkspaceId = createdWorkspaceId
            root.persistPendingEntryDisplayNameState("profile_pending")
        }
        root.setKeyKitReminder(createdWorkspaceId, true)
        root.pendingPostCreateExport = true
        root.pendingPostCreateWorkspaceId = createdWorkspaceId
        root.workspaceEntryDialog.createOperationError = ""
        root.workspaceEntryDialog.close()
        Qt.callLater(function() {
            if (chaftController.keyTransferFromJoinResponseInbox
                    && (root.keyTransferIsInvitePackage()
                        || root.keyTransferIsInviteResponse())) {
                root.openReceivedApprovalInvite(false)
            }
        })

        if (selected === true) {
            root.applyPendingEntryDisplayName()
            Qt.callLater(function() {
                root.openPostCreateCheckpointIfReady()
            })
            return
        }
        root.toastHost.show(
            "success",
            "Workspace created. Open it from the workspace switcher to finish setup.",
            "",
            "",
            6500)
    }

    function keyKitReminderPending(workspaceId) {
        var normalizedWorkspaceId = String(workspaceId || "").trim()
        var reminders = chaftController.keyKitReminders || ({})
        return normalizedWorkspaceId.length > 0
            && reminders[normalizedWorkspaceId] === true
    }
}
