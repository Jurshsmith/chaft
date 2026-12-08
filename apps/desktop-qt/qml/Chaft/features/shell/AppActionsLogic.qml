import QtQuick
import QtQuick.Controls
import QtQuick.Window
import QtCore
import Chaft

QtObject {
    id: actions
    required property var root
    property var notificationTargets: []
    property var openingNotification: null
    property Timer notificationOpenTimer: Timer {
        interval: 250
        repeat: true
        running: actions.openingNotification !== null
        onTriggered: actions.continueNotificationOpen()
    }

    function openNotificationTarget(workspaceId, channelId, messageId) {
        if (!workspaceId || !channelId || !messageId) return
        if (root.visibility === Window.Minimized) root.showNormal()
        else if (!root.visible) root.show()
        root.raise()
        root.requestActivate()
        enqueueNotification(workspaceId, channelId, messageId)
    }

    function enqueueNotification(workspaceId, channelId, messageId) {
        var key = JSON.stringify([workspaceId, channelId, messageId])
        var target = notificationTargets.find(function(item) { return item.key === key })
        if (!target) {
            target = {key: key, workspaceId: workspaceId, channelId: channelId, messageId: messageId, status: ""}
            notificationTargets = notificationTargets.concat(target)
        }
        if (!openingNotification) resumeNotification(target)
    }

    function resumeNotification(target) {
        if (!target || openingNotification || target.status === "deleted") return
        if (chaftController.runtimeUnlockRequired) {
            root.runtimeUnlockDismissed = false
            return
        }
        openingNotification = Object.assign({}, target, {deadline: Date.now() + 20000, stage: ""})
        continueNotificationOpen()
    }

    function deferNotification(status) {
        var target = openingNotification
        if (!target) return
        notificationTargets = notificationTargets.map(function(item) {
            return item.key === target.key ? Object.assign({}, item, {status: status}) : item
        })
        openingNotification = null
    }

    function dismissNotification(target) {
        if (openingNotification && openingNotification.key === target.key) openingNotification = null
        notificationTargets = notificationTargets.filter(function(item) { return item.key !== target.key })
    }

    function notificationStatusText(target) {
        if (!target) return ""
        if (openingNotification && openingNotification.key === target.key) return "Opening notification message…"
        if (chaftController.runtimeUnlockRequired) return "Unlock the workspace to open the notification message."
        if (target.status === "deleted") return "The workspace for this notification was deleted."
        if (target.status === "workspace") return "The workspace for this notification is unavailable on this Mac."
        if (target.status === "room") return "This notification’s conversation is unavailable on this Mac."
        if (target.status === "message") return "Couldn’t load this message. Check for new history, then try again."
        if (target.status === "blocked") {
            return root.canOpenNotificationTarget() ? "A notification message is waiting to open."
                : "Finish the current action to open the notification message."
        }
        if (target.status === "timeout") return "This message took too long to open. Try again when the workspace has loaded."
        return "A notification message is waiting to open."
    }

    function continueNotificationOpen() {
        var target = openingNotification
        if (!target) return
        if (root.workspaceStatus.workspaceIsDeleted(target.workspaceId)) return deferNotification("deleted")
        if (!root.canOpenNotificationTarget() || !root.runtimeWorkReady) return deferNotification("blocked")
        if (Date.now() >= target.deadline) return deferNotification("timeout")
        if (target.workspaceId !== root.currentWorkspaceId()) {
            if (target.stage) return deferNotification("blocked")
            if (!(chaftController.workspaceSummaries || []).some(function(item) {
                return item.workspaceId === target.workspaceId
            }) || !root.selectWorkspaceId(target.workspaceId)) return deferNotification("workspace")
            openingNotification = Object.assign({}, target, {stage: "workspace"})
            return
        }
        if (target.workspaceId !== String(root.workspaceSnapshot.workspaceId || "")) return
        if (!root.hasChannelId(target.channelId) && root.channelCount <= root.channels.length) {
            if (root.selectedChannelTimelineReady || root.channels.length > 0) return deferNotification("room")
            return
        }
        if (root.selectedChannelKey !== target.channelId || !root.conversationDestination || root.searchHasTerms) {
            if (target.stage === "room" || target.stage === "message") return deferNotification("blocked")
            if (!root.selectChannelId(target.channelId, false)) return deferNotification("room")
            openingNotification = Object.assign({}, target, {stage: "room"})
            return
        }
        if (!root.selectedChannelTimelineReady || root.workspaceOperationInFlight) return
        if (target.stage !== "message" && !root.openTimelineMessageById(target.messageId)) {
            return deferNotification("message")
        }
        var context = root.timelineMessageContext
        if (context && context.workspaceId === target.workspaceId && context.channelId === target.channelId
                && context.messageId === target.messageId) {
            if (context.state === "failed") return deferNotification("message")
            if (context.state === "loading") {
                if (target.stage !== "message") openingNotification = Object.assign({}, target, {stage: "message"})
                return
            }
        }
        dismissNotification(target)
    }

    function setKeyKitReminder(workspaceId, pending) {
        var normalizedWorkspaceId = String(workspaceId || "").trim()
        if (normalizedWorkspaceId.length === 0) {
            return false
        }
        var existing = chaftController.keyKitReminders || ({})
        var reminders = ({})
        for (var key in existing) {
            if (Object.prototype.hasOwnProperty.call(existing, key)
                    && existing[key] === true) {
                reminders[key] = true
            }
        }
        if (pending) {
            reminders[normalizedWorkspaceId] = true
        } else {
            delete reminders[normalizedWorkspaceId]
        }
        return chaftController.storeKeyKitReminders(reminders)
    }

    function openPostCreateCheckpointIfReady() {
        // Non-blocking onboarding: the inline banner in ConversationPane
        // reads keyKitReminderPending() without interrupting the user with
        // an unrequested modal on workspace creation.
        if (root.pendingPostCreateExport) {
            root.pendingPostCreateExport = false
            root.pendingPostCreateWorkspaceId = ""
        }
        return false
    }

    function openPostCreateBackupPrompt() {
        var workspaceId = root.currentWorkspaceId()
        if (!root.runtimeWorkReady || workspaceId.length === 0
                || root.postCreateExportDialog.visible) {
            return false
        }
        root.postCreateExportDialog.workspaceId = workspaceId
        root.postCreateExportDialog.openedForNewWorkspace = true
        root.postCreateExportDialog.keyKitBackedUp = false
        root.postCreateExportDialog.explicitlyDeferred = false
        root.postCreateExportDialog.recoverySetupOpen = true
        root.postCreateExportDialog.open()
        return true
    }

    function showMessageKeyBackupReminder(workspaceId) {
        root.toastHost.show(
            "info",
            "Back up message keys anytime in Settings → Devices & keys.",
            "Open key backup",
            "open-message-key-backup:" + encodeURIComponent(workspaceId),
            6000)
    }

    function openMessageKeyBackup(workspaceId) {
        if (root.currentWorkspaceId() !== workspaceId
                && !root.selectWorkspaceId(workspaceId)) {
            return false
        }
        if (!root.openSettings("devices")) {
            return false
        }
        Qt.callLater(function() {
            if (root.settingsDestination && root.settingsCategory === "devices"
                    && root.currentWorkspaceId() === workspaceId) {
                root.setupPanel.openMessageKeyBackup()
            }
        })
        return true
    }

    function submitWorkspaceJoin() {
        var credentials = root.workspaceEntryDialog.credentialsText.trim()
        var parsedCredential = root.parsedCredentialObject(credentials)
        var recoveryBundle = root.credentialRecoveryBundleObject(
            parsedCredential)
        var isRecoveryRestore = recoveryBundle !== null
        if (!root.runtimeAccessReady) {
            root.workspaceEntryDialog.showCredentialImportFailure(
                isRecoveryRestore ? "recovery" : "access",
                "Workspace access is not ready yet.")
            return false
        }
        if (root.composerContextBusy) {
            root.workspaceEntryDialog.showCredentialImportFailure(
                isRecoveryRestore ? "recovery" : "access",
                "Finish the current message operation before changing workspaces.")
            return false
        }
        if (credentials.length === 0) {
            return false
        }
        // Correctness must not depend on the zero-delay paste helper having
        // fired before the user presses Join.
        root.rebindWorkspaceEntryIdentity(credentials)
        if (root.workspaceEntryDialog.joinIdentityVisible
                && root.workspaceEntryDialog.displayNameText.trim().length === 0) {
            return false
        }
        root.workspaceEntryDialog.clearCredentialImportFailure()
        if (!root.credentialCanSubmit(
                    credentials,
                    root.workspaceEntryDialog.recoveryPassphraseText)) {
            return false
        }
        var packagePeerEndpoint = root.credentialPeerEndpoint(credentials)
        var peerEndpoint = root.workspaceEntryDialog.peerEndpointText.trim()
        if (peerEndpoint.length === 0 && packagePeerEndpoint.length > 0) {
            peerEndpoint = packagePeerEndpoint
        }
        // Whitespace-only input is blank, but leading and trailing whitespace
        // in a real passphrase is significant and must reach crypto unchanged.
        var passphrase = root.workspaceEntryDialog.recoveryPassphraseText
        var credentialJson = root.credentialJsonForImport(credentials, passphrase)
        var credentialKind = parsedCredential === null
            ? ""
            : String(parsedCredential.kind || "")
        var approvalContext = root.workspaceCredentialApprovalContext(credentials)
        var responseRequestId = approvalContext.recognized === true
            ? String(approvalContext.requestId || "").trim()
            : ""
        var pendingRequest = approvalContext.recognized === true
            ? root.pendingAccessRequestRowByRequestId(responseRequestId)
            : ({})
        // The signed peer-shareable response completes its original profile
        // from the local Rust claim receipt, even after a restart.
        var usesRuntimeProfile = credentialKind === "chaft.workspace-invite-response.v1"
            && (parsedCredential.peerShareable === true || pendingRequest.peerShareableHandoff === true)
        // A decryption key kit does not carry device identity. Keep the
        // current local identity and do not overwrite its profile with a name
        // copied from whichever workspace was selected before the import.
        var entryDisplayName = isRecoveryRestore
            ? ""
            : root.workspaceEntryDialog.displayNameText.trim()
        var entryAvatarId = isRecoveryRestore
            ? ""
            : root.workspaceEntryDialog.avatarIdText.trim()
        var requestedDisplayName = String(
            (pendingRequest && pendingRequest.displayName) || "").trim()
        var requestedAvatarId = String(
            (pendingRequest && pendingRequest.avatarId) || "").trim()
        var requestedDisplayNameError = requestedDisplayName.length > 0
            ? chaftController.deviceDisplayNameValidationError(
                requestedDisplayName)
            : ""
        if (requestedDisplayName.length > 0
                && requestedDisplayNameError.length === 0) {
            entryDisplayName = requestedDisplayName
        }
        if (AvatarCatalog.isValid(requestedAvatarId)) {
            entryAvatarId = requestedAvatarId
        }
        if (!isRecoveryRestore && entryDisplayName.length > 0) {
            var entryDisplayNameError =
                chaftController.deviceDisplayNameValidationError(entryDisplayName)
            if (entryDisplayNameError.length > 0) {
                if (requestedDisplayNameError.length > 0) {
                    root.workspaceEntryDialog.receivedApprovalDisplayNamePreserved = false
                }
                root.workspaceEntryDialog.displayNameEditing = true
                return false
            }
            var entryAvatarError =
                chaftController.avatarIdValidationError(entryAvatarId)
            if (entryAvatarError.length > 0) {
                root.workspaceEntryDialog.displayNameEditing = true
                return false
            }
        }
        var accepted = credentialKind === "chaft.workspace-invite-response.v1"
            ? chaftController.importWorkspaceInviteResponse(JSON.stringify(parsedCredential))
            : (isRecoveryRestore
                ? chaftController.importRecoveryBundle(credentialJson, passphrase)
                : chaftController.importWorkspaceKey(credentialJson))
        if (accepted) {
            if (!usesRuntimeProfile) {
                root.clearPendingEntryDisplayName()
                if (entryDisplayName.length > 0) {
                    root.pendingEntryDisplayName = entryDisplayName
                    root.pendingEntryAvatarId = entryAvatarId
                    root.pendingEntryDisplayNameWorkspaceId =
                        root.credentialWorkspaceId(credentials)
                    root.pendingEntryDisplayNameRequestId = responseRequestId
                }
            }
            root.pendingWorkspaceImportActive = true
            root.pendingWorkspaceImportUsesRuntimeProfile = usesRuntimeProfile
            root.pendingWorkspaceImportWorkspaceId = root.credentialWorkspaceId(credentials)
            root.pendingWorkspaceImportRequestId = responseRequestId
            root.pendingWorkspaceImportPeerEndpoint = peerEndpoint
            root.pendingWorkspaceImportSource = isRecoveryRestore ? "recovery" : "access"
            var stagedInboxArtifact = String(
                chaftController.keyTransferJson || "").trim()
            root.pendingWorkspaceImportInboxArtifact =
                !isRecoveryRestore
                    && chaftController.keyTransferFromJoinResponseInbox
                    && stagedInboxArtifact === credentials
                ? credentials
                : ""
            root.workspaceEntryDialog.credentialImportPending = true
        } else {
            root.workspaceEntryDialog.showCredentialImportFailure(
                isRecoveryRestore ? "recovery" : "access",
                chaftController.syncStatus)
        }
        return accepted
    }

    function selectedChannelIndex() {
        var selectedId = String(root.selectedChannel.channelId || "")
        for (var i = 0; i < root.channels.length; i += 1) {
            if (root.channels[i].channelId === selectedId) {
                return i
            }
        }
        return root.channels.length > 0 ? 0 : -1
    }

    function composerContextChangeBlocked(requireIdle) {
        if (requireIdle && root.composerOperationPending) {
            root.toastHost.show(
                "info",
                "Wait for the current message to save before locking Chaft.",
                "",
                "",
                4000)
            return true
        }
        return false
    }

    function lockWorkspace() {
        if (root.composerContextChangeBlocked(true)) {
            return false
        }
        root.saveCurrentDraft()
        if (!root.persistComposerDrafts()) {
            root.confirmDialog.ask(
                "Lock without saving drafts?",
                "Chaft couldn’t save your latest drafts to this device.",
                "Lock anyway", "lock-with-unsaved-drafts", true)
            return false
        }
        chaftController.clearRuntimeUnlock()
        return true
    }

    function selectChannelAtIndex(channelIndex, focusDraft) {
        if (root.channels.length === 0) {
            return false
        }
        var nextIndex = Math.max(0, Math.min(root.channels.length - 1, channelIndex))
        return root.selectChannelId(root.channels[nextIndex].channelId, focusDraft)
    }

    function selectChannelId(channelId, focusDraft) {
        var normalizedChannelId = String(channelId || "")
        if (!root.hasChannelId(normalizedChannelId)
                && !(normalizedChannelId.length > 0
                    && root.channelCount > root.channels.length
                    && chaftController.hasRuntimeWorkspace)) {
            return false
        }
        if (root.selectedChannelId !== normalizedChannelId
                && root.composerContextChangeBlocked()) {
            return false
        }
        root.saveCurrentDraft()
        root.mainDestination = "conversation"
        if (root.searchHasTerms) {
            root.searchField.text = ""
            root.searchQuery = ""
        }
        if (root.selectedChannelId !== normalizedChannelId) {
            root.selectedChannelId = normalizedChannelId
        }
        root.clearMarkedUnread(normalizedChannelId)
        if (focusDraft) {
            Qt.callLater(function() {
                if (root.conversationDestination && root.hasWorkspaceContent) {
                    root.focusComposer()
                }
            })
        }
        root.requestChannelPageForId(normalizedChannelId)
        root.requestChannelTimelineForId(normalizedChannelId)
        return true
    }

    function selectChannelByOffset(offset) {
        var currentIndex = root.selectedChannelIndex()
        if (currentIndex < 0) {
            return false
        }
        return root.selectChannelAtIndex(currentIndex + offset, true)
    }

    function selectedWorkspaceIndex() {
        var selectedId = String(chaftController.selectedWorkspaceId || "")
        var items = root.workspaceRailItems || []
        for (var i = 0; i < items.length; i += 1) {
            if (String(items[i].workspaceId || "") === selectedId) {
                return i
            }
        }
        return items.length > 0 ? 0 : -1
    }

    function selectWorkspaceAtIndex(workspaceIndex) {
        var items = root.workspaceRailItems || []
        if (items.length === 0) {
            return false
        }
        var nextIndex = Math.max(0, Math.min(items.length - 1, workspaceIndex))
        return root.selectWorkspaceId(items[nextIndex].workspaceId)
    }

    function selectWorkspaceId(workspaceId) {
        var normalizedWorkspaceId = String(workspaceId || "")
        if (normalizedWorkspaceId.length === 0 || root.workspaceStatus.workspaceIsDeleted(normalizedWorkspaceId)) {
            return false
        }
        if (normalizedWorkspaceId
                !== String(chaftController.selectedWorkspaceId || "")
                && root.composerContextChangeBlocked()) {
            return false
        }
        root.saveCurrentDraft()
        root.pendingDraftRestoreWorkspaceId = normalizedWorkspaceId
        if (!chaftController.selectWorkspace(normalizedWorkspaceId)) {
            root.pendingDraftRestoreWorkspaceId = ""
            return false
        }
        root.mainDestination = "conversation"
        root.leaveMessageEditor(false)
        return true
    }

    function selectWorkspaceByOffset(offset) {
        var currentIndex = root.selectedWorkspaceIndex()
        if (currentIndex < 0) {
            return false
        }
        return root.selectWorkspaceAtIndex(currentIndex + offset)
    }

    function focusSearch() {
        root.mainDestination = "conversation"
        root.searchField.forceActiveFocus()
        root.searchField.selectAll()
    }

    function focusComposer() {
        root.mainDestination = "conversation"
        if (root.searchHasTerms) {
            root.searchField.text = ""
            root.searchQuery = ""
        }
        root.composer.focusDraft()
    }

    function resetTimelineForChannelContext() {
        if (root.normalizedSearchQuery.length === 0) {
            if (Number(root.selectedChannel.unreadCount || 0) > 0) {
                root.timelineView.resetToUnreadOnNextModel()
            } else {
                root.timelineView.resetToLatestOnNextModel()
            }
        }
    }

    function activateSearchResult() {
        return root.searchResultsPane.activateSelection()
    }

    function dismissFocusedState() {
        if (root.syncDrawerOpen) {
            root.syncDrawerOpen = false
            return true
        }
        if (!root.conversationDestination) {
            return root.closeMainDestination(true)
        }
        if (root.searchQuery.length > 0) {
            root.searchField.text = ""
            root.searchQuery = ""
            root.focusComposer()
            return true
        }
        if (root.composer.inputHasFocus && root.composer.cancelEdit()) {
            return true
        }
        if (root.cancelReplyMessage()) {
            root.focusComposer()
            return true
        }
        return false
    }

    function scheduleMarkSelectedChannelRead() {
        if (!root.runtimeWorkReady || root.searchHasTerms || !hasLatestTimelineWindow()) {
            return
        }
        if (String(root.selectedChannel.channelId || "").length === 0) {
            return
        }
        root.markReadDebounce.restart()
    }

    function hasLatestTimelineWindow() {
        return !Boolean((root.timelineWindow || {}).hasMoreAfter)
            && !Boolean(root.timelineMessageContext && root.timelineMessageContext.state === "loading")
    }

    function markSelectedChannelRead() {
        var channelId = String(root.selectedChannel.channelId || "")
        if (!root.runtimeWorkReady || channelId.length === 0) {
            return
        }
        if (!root.active
                || !root.conversationDestination
                || root.normalizedSearchQuery.length > 0
                || !root.timelineView.visible
                || !root.selectedChannelTimelineReady
                || !hasLatestTimelineWindow()
                || root.timelineChannelId !== channelId
                || root.timelineView.pendingInitialScroll
                || root.timelineView.pendingUnreadScroll
                || root.timelineView.preservingPrepend
                || !root.timelineView.followLatest
                || !root.timelineView.isNearLatest()) {
            return
        }
        if (root.workspaceOperationInFlight
                || root.pendingEntryDisplayNameUpdateInFlight) {
            root.markReadDebounce.restart()
            return
        }
        chaftController.markChannelRead(channelId)
    }

    function beginEditMessage(messageId, body) {
        var normalizedMessageId = String(messageId || "")
        var workspaceId = root.currentWorkspaceId()
        var channelId = root.selectedChannelKey
        if (normalizedMessageId.length === 0 || workspaceId.length === 0 || channelId.length === 0) {
            return false
        }
        if (root.composerOperationPending) {
            root.toastHost.show(
                "info",
                "Wait for the current message operation to finish.",
                "",
                "",
                4000)
            return false
        }
        root.saveCurrentDraft()
        var key = root.messageEditDraftKey(workspaceId, channelId, normalizedMessageId)
        var savedDraft = root.composerEditDrafts[key]
        root.editingTarget = {
            workspaceId: workspaceId,
            channelId: channelId,
            messageId: normalizedMessageId,
            originalText: String(body || "")
        }
        var previouslySuppressingSave = root.suppressComposerDraftSave
        root.suppressComposerDraftSave = true
        root.replyTarget = ({})
        root.composer.setDraft(savedDraft ? savedDraft.text : root.editingTarget.originalText)
        root.suppressComposerDraftSave = previouslySuppressingSave
        root.focusComposer()
        return true
    }

    function cancelEditMessage() {
        if (root.editingMessageId.length > 0) {
            root.discardMessageEditDraft(root.editingTarget)
            root.leaveMessageEditor(true)
        }
    }

    function leaveMessageEditor(focusDraft) {
        if (root.editingMessageId.length === 0) {
            return
        }
        root.editingTarget = ({})
        root.restoreSelectedDraft(focusDraft)
    }

    function resumeMessageEdit() {
        var draft = root.pausedMessageEdit
        return draft && root.beginEditMessage(draft.messageId, draft.originalText)
    }

    function beginReplyMessage(item) {
        var messageId = String((item && item.messageId) || "")
        var channelId = String((item && item.channelId) || "")
        if (messageId.length === 0 || channelId !== String(root.selectedChannel.channelId || "")) {
            return false
        }
        if (root.composerOperationPending && root.pendingComposerOperationKind !== "edit") {
            root.toastHost.show(
                "info",
                "Wait for the current message operation to finish.",
                "",
                "",
                4000)
            return false
        }
        if (root.editingMessageId.length > 0) {
            root.saveCurrentDraft()
            root.leaveMessageEditor(false)
        }
        root.saveComposerReplyDraft(root.currentWorkspaceId(), channelId, item)
        root.replyTarget = root.composerReplyDrafts[root.selectedComposerDraftKey()] || ({})
        root.focusComposer()
        return true
    }

    function cancelReplyMessage() {
        if (root.replyTargetMessageId.length === 0) {
            return false
        }
        root.saveComposerReplyDraft(root.currentWorkspaceId(), root.selectedChannelKey, null)
        root.replyTarget = ({})
        return true
    }

    function localPathFromUrl(fileUrl) {
        var value = String(fileUrl || "")
        if (value.indexOf("file://") === 0) {
            value = decodeURIComponent(value.slice(7))
        }
        if (Qt.platform.os === "windows" && value.charAt(0) === "/") {
            value = value.slice(1)
        }
        return value
    }

    function copyTextToClipboard(text, label) {
        return chaftController.copyText(String(text || ""), String(label || "text"))
    }

    function keyTransferObject() {
        return root.parsedCredentialObject(chaftController.keyTransferJson)
    }

    function keyTransferIsInvitePackage() {
        var parsed = root.keyTransferObject()
        return parsed !== null
            && (String(parsed.kind || "") === "chaft.workspace-invite.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite.v2")
    }

    function keyTransferIsInviteResponse() {
        var parsed = root.keyTransferObject()
        return parsed !== null
            && String(parsed.kind || "") === "chaft.workspace-invite-response.v1"
    }

    function keyTransferIsJoinRequest() {
        var parsed = root.keyTransferObject()
        return parsed !== null
            && (String(parsed.kind || "") === "chaft.workspace-join-request.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite-claim.v1")
            && parsed.deviceId !== undefined
    }

    function keyTransferIsWorkspaceCard() {
        var parsed = root.keyTransferObject()
        return parsed !== null
            && String(parsed.kind || "") === "chaft.workspace-card.v1"
            && parsed.workspaceId !== undefined
    }

    function workspaceCardObjectFromCredentials(credentials) {
        var parsed = root.parsedCredentialObject(credentials)
        return parsed !== null
            && String(parsed.kind || "") === "chaft.workspace-card.v1"
            ? parsed
            : null
    }

    function workspaceCardLabel(card) {
        var name = String((card && card.workspaceName) || "").trim()
        if (name.length > 0) {
            return name
        }
        return root.shortAccessIdentifier(card ? card.workspaceId : "")
    }

    function keyTransferIsRecoveryBundle() {
        var parsed = root.keyTransferObject()
        return parsed !== null
            && parsed.schemaVersion !== undefined
            && parsed.workspaceId !== undefined
            && parsed.exporterDeviceId !== undefined
            && parsed.kdf !== undefined
            && parsed.sealedPayload !== undefined
    }

    function keyTransferIsAccessFile() {
        var parsed = root.keyTransferObject()
        return root.credentialWorkspaceKeyObject(parsed) !== null
            || (parsed !== null
                && parsed.channelId !== undefined
                && (parsed.aes256GcmSivKey !== undefined
                    || parsed.aes_256_gcm_siv_key !== undefined))
    }

    function keyTransferLabel() {
        if (root.keyTransferIsInvitePackage()) {
            return "invite"
        }
        if (root.keyTransferIsInviteResponse()) {
            return "secure access"
        }
        if (root.keyTransferIsJoinRequest()) {
            var request = root.keyTransferObject()
            return String((request && request.kind) || "")
                === "chaft.workspace-invite-claim.v1"
                ? "join request"
                : "access request"
        }
        if (root.keyTransferIsWorkspaceCard()) {
            return "workspace request link"
        }
        if (root.keyTransferIsRecoveryBundle()) {
            return "recovery key backup"
        }
        if (root.keyTransferIsAccessFile()) {
            return "access file"
        }
        return "support detail"
    }

    function inviteArtifactObject(invite) {
        return ({
            kind: "chaft.invite-file.v1",
            schemaVersion: 1,
            workspaceId: String(invite.workspaceId || ""),
            workspaceName: String(invite.workspaceName || ""),
            inviteId: String(invite.inviteId || ""),
            inviterDisplayName: String(invite.inviterDisplayName || ""),
            inviterDeviceId: String(invite.inviterDeviceId || ""),
            inviteeDisplayName: String(invite.inviteeDisplayName || ""),
            inviteeDeviceId: String(invite.inviteeDeviceId || ""),
            role: String(invite.role || "member"),
            peerEndpoint: String(invite.peerEndpoint || ""),
            createdAt: String(invite.createdAt || ""),
            expiresAt: String(invite.expiresAt || ""),
            approvalPolicy: String(invite.approvalPolicy || "preapproved"),
            syncExpectation: root.inviteSyncExpectation(invite, ""),
            invite: invite
        })
    }

    function joinRequestArtifactObject(request) {
        return ({
            kind: "chaft.join-request-file.v1",
            schemaVersion: 1,
            requestId: String(request.requestId || ""),
            workspaceId: String(request.workspaceId || ""),
            workspaceName: String(request.workspaceName || ""),
            displayName: String(request.displayName || ""),
            deviceId: String(request.deviceId || ""),
            note: String(request.note || ""),
            deliveryDisplayName: String(request.deliveryDisplayName || ""),
            deliveryDeviceId: String(request.deliveryDeviceId || ""),
            deliveryPeerEndpoint: String(request.deliveryPeerEndpoint || ""),
            sourceType: String(request.sourceType || ""),
            sourceInviteId: String(request.sourceInviteId || ""),
            sourceDisplayName: String(request.sourceDisplayName || ""),
            sourceApprovalPolicy: String(request.sourceApprovalPolicy || ""),
            createdAt: String(request.createdAt || ""),
            request: request
        })
    }

    function workspaceCardArtifactObject(card) {
        return ({
            kind: "chaft.workspace-card-file.v1",
            schemaVersion: 1,
            workspaceId: String(card.workspaceId || ""),
            workspaceName: String(card.workspaceName || ""),
            accessPolicy: root.normalizedWorkspaceAccessPolicy(card.accessPolicy),
            peerEndpoint: String(card.peerEndpoint || ""),
            adminDisplayName: String(card.adminDisplayName || ""),
            adminDeviceId: String(card.adminDeviceId || ""),
            createdAt: String(card.createdAt || ""),
            card: card
        })
    }

    function keyTransferArtifactObject() {
        return root.credentialArtifactForFileText(chaftController.keyTransferJson)
    }

    function credentialArtifactForFileText(text) {
        var parsed = root.parsedJsonObject(String(text || "").trim())
        if (parsed === null) {
            return null
        }
        var kind = String(parsed.kind || "")
        if (kind === "chaft.invite-file.v1"
                || kind === "chaft.join-request-file.v1"
                || kind === "chaft.workspace-card-file.v1") {
            return parsed
        }
        if (kind === "chaft.workspace-invite.v1"
                || kind === "chaft.workspace-invite.v2") {
            return root.inviteArtifactObject(parsed)
        }
        if (kind === "chaft.workspace-join-request.v1"
                || kind === "chaft.workspace-invite-claim.v1") {
            return root.joinRequestArtifactObject(parsed)
        }
        if (kind === "chaft.workspace-card.v1") {
            return root.workspaceCardArtifactObject(parsed)
        }
        return parsed
    }

    function artifactLink(prefix, artifact) {
        if (artifact === null) {
            return ""
        }
        return prefix + "?payload=" + encodeURIComponent(JSON.stringify(artifact))
    }

    function keyTransferCopyText() {
        var parsed = root.keyTransferObject()
        if (parsed === null) {
            return chaftController.keyTransferJson
        }
        if (String(parsed.kind || "") === "chaft.workspace-invite.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite.v2") {
            return root.artifactLink("chaft-invite:", root.inviteArtifactObject(parsed))
        }
        if (String(parsed.kind || "") === "chaft.workspace-invite-response.v1") {
            return root.artifactLink("chaft-invite:", parsed)
        }
        if (String(parsed.kind || "") === "chaft.workspace-join-request.v1"
                || String(parsed.kind || "") === "chaft.workspace-invite-claim.v1") {
            return root.artifactLink("chaft-request:", root.joinRequestArtifactObject(parsed))
        }
        if (String(parsed.kind || "") === "chaft.workspace-card.v1") {
            return root.artifactLink("chaft-workspace:", root.workspaceCardArtifactObject(parsed))
        }
        return chaftController.keyTransferJson
    }

    function keyTransferCopyLabel() {
        if (root.keyTransferIsInvitePackage()) {
            return "invite link"
        }
        if (root.keyTransferIsJoinRequest()) {
            return root.keyTransferLabel()
        }
        if (root.keyTransferIsWorkspaceCard()) {
            return "request link"
        }
        return root.keyTransferLabel()
    }

    function keyTransferFileText() {
        var artifact = root.keyTransferArtifactObject()
        return artifact === null ? chaftController.keyTransferJson : JSON.stringify(artifact, null, 2)
    }

    function keyTransferFileExtension(label) {
        var normalized = String(label || root.keyTransferLabel()).toLowerCase()
        if (normalized.indexOf("invite claim") >= 0
                || normalized.indexOf("join request") >= 0
                || normalized.indexOf("access request") >= 0) {
            return ".chaftrequest"
        }
        if (normalized.indexOf("invite") >= 0) {
            return ".chaftinvite"
        }
        if (normalized.indexOf("workspace card") >= 0
                || normalized.indexOf("request card") >= 0
                || normalized.indexOf("request link") >= 0) {
            return ".chaftworkspace"
        }
        if (normalized.indexOf("recovery") >= 0
                || normalized.indexOf("key kit") >= 0) {
            return ".chaftrecovery"
        }
        if (normalized.indexOf("access file") >= 0
                || normalized.indexOf("workspace access") >= 0
                || normalized.indexOf("room access") >= 0
                || normalized.indexOf("secure access") >= 0) {
            return ".chaftaccess"
        }
        return ".json"
    }

    function keyTransferNameFilters(label) {
        var normalized = String(label || root.keyTransferLabel()).toLowerCase()
        var extension = root.keyTransferFileExtension(label)
        var olderSupportFilter = "Older support files (*.json)"
        if (extension === ".chaftinvite") {
            return [ "Chaft invites (*.chaftinvite)", olderSupportFilter, "All files (*)" ]
        }
        if (extension === ".chaftrequest") {
            if (normalized.indexOf("join request") >= 0) {
                return [ "Chaft join requests (*.chaftrequest)", olderSupportFilter, "All files (*)" ]
            }
            return normalized.indexOf("invite claim") >= 0
                ? [ "Chaft join requests (*.chaftrequest)", olderSupportFilter, "All files (*)" ]
                : [ "Chaft access requests (*.chaftrequest)", olderSupportFilter, "All files (*)" ]
        }
        if (extension === ".chaftworkspace") {
            return [ "Chaft workspace request links (*.chaftworkspace)", olderSupportFilter, "All files (*)" ]
        }
        if (extension === ".chaftrecovery") {
            return [ "Chaft recovery key backups (*.chaftrecovery)", olderSupportFilter, "All files (*)" ]
        }
        if (extension === ".chaftaccess") {
            return [ "Chaft access files (*.chaftaccess)", olderSupportFilter, "All files (*)" ]
        }
        return [ olderSupportFilter, "All files (*)" ]
    }

    function workspaceCredentialNameFilters(restoreMode) {
        var allChaft = "All Chaft credentials (*.chaftinvite *.chaftrequest *.chaftworkspace *.chaftrecovery *.chaftaccess)"
        var olderSupportFilter = "Older support files (*.json)"
        if (restoreMode) {
            return [
                "Chaft recovery key backups (*.chaftrecovery)",
                allChaft,
                olderSupportFilter,
                "All files (*)"
            ]
        }
        return [
            allChaft,
            "Chaft invites (*.chaftinvite)",
            "Chaft workspace request links (*.chaftworkspace)",
            "Chaft access requests (*.chaftrequest)",
            "Chaft recovery key backups (*.chaftrecovery)",
            "Chaft access files (*.chaftaccess)",
            olderSupportFilter,
            "All files (*)"
        ]
    }

    function fileNameSegment(value, fallback, maxLength) {
        var source = String(value || "").trim()
        var limit = Math.max(8, maxLength || 48)
        var segment = ""
        var lastSeparator = false
        for (var i = 0; i < source.length && segment.length < limit; i += 1) {
            var ch = source.charAt(i)
            var code = source.charCodeAt(i)
            var alnum = (code >= 48 && code <= 57)
                || (code >= 65 && code <= 90)
                || (code >= 97 && code <= 122)
            var allowedPunctuation = ch === "." || ch === "-" || ch === "_"
            if (alnum || allowedPunctuation) {
                segment += ch
                lastSeparator = false
            } else if (!lastSeparator && segment.length > 0) {
                segment += " "
                lastSeparator = true
            }
        }
        while (segment.length > 0) {
            var tail = segment.charAt(segment.length - 1)
            if (tail !== " " && tail !== "." && tail !== "-" && tail !== "_") {
                break
            }
            segment = segment.slice(0, -1)
        }
        while (segment.length > 0) {
            var head = segment.charAt(0)
            if (head !== " " && head !== "." && head !== "-" && head !== "_") {
                break
            }
            segment = segment.slice(1)
        }
        if (segment.length > 0) {
            return segment
        }
        if (fallback === "") {
            return ""
        }
        return String(fallback || "Workspace")
    }

    function artifactSuggestedFileName(artifact, label) {
        var value = artifact || ({})
        var normalized = String(label || root.keyTransferLabel()).toLowerCase()
        var extension = root.keyTransferFileExtension(normalized)
        var workspace = root.fileNameSegment(
            value.workspaceName || value.workspaceId,
            "Workspace",
            48)
        var person = root.fileNameSegment(
            value.inviteeDisplayName || value.displayName
                || value.deliveryDisplayName || value.inviteeDeviceId
                || value.deviceId,
            "",
            40)
        var date = root.fileNameSegment(String(value.createdAt || "").slice(0, 10), "", 16)
        var parts = [ "Chaft", workspace ]
        if (extension === ".chaftinvite") {
            parts.push("Invite")
            if (person.length > 0) {
                parts.push(person)
            }
        } else if (extension === ".chaftrequest") {
            parts.push("Access Request")
            if (person.length > 0) {
                parts.push(person)
            }
        } else if (extension === ".chaftworkspace") {
            parts.push("Request Card")
        } else if (extension === ".chaftrecovery") {
            parts.push("Decryption Key Kit")
        } else if (extension === ".chaftaccess") {
            parts.push("Access File")
        } else {
            parts.push("Credentials")
        }
        if (date.length > 0) {
            parts.push(date)
        }
        return parts.join(" - ") + extension
    }

    function keyTransferSuggestedFileName(label) {
        return root.artifactSuggestedFileName(
            root.keyTransferArtifactObject() || ({}),
            label)
    }

    function fileUrlFromLocalPath(path) {
        var normalized = String(path || "").replace(/\\/g, "/")
        if (normalized.length === 0) {
            return ""
        }
        if (Qt.platform.os === "windows") {
            return "file:///" + encodeURI(normalized)
        }
        if (normalized.charAt(0) !== "/") {
            return encodeURI(normalized)
        }
        return "file://" + encodeURI(normalized)
    }

    function keyTransferSuggestedFileUrl(label) {
        return root.suggestedFileUrl(root.keyTransferSuggestedFileName(label))
    }

    function credentialSuggestedFileUrl(text, label) {
        var artifact = root.credentialArtifactForFileText(text) || ({})
        return root.suggestedFileUrl(root.artifactSuggestedFileName(artifact, label))
    }

    function suggestedFileUrl(fileName) {
        var folder = StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
        if (String(folder || "").length === 0) {
            folder = StandardPaths.writableLocation(StandardPaths.HomeLocation)
        }
        if (String(folder || "").length === 0) {
            return fileName
        }
        return root.fileUrlFromLocalPath(String(folder).replace(/\/$/, "") + "/" + fileName)
    }

    function joinRequestSourceLabel(request) {
        var sourceType = String((request && request.sourceType) || "").trim()
        var sourceName = String((request && request.sourceDisplayName) || "").trim()
        if (sourceType === "approval_invite") {
            return sourceName.length > 0
                ? "Approval invite from " + sourceName
                : "Approval invite"
        }
        if (sourceType === "workspace_card") {
            return sourceName.length > 0
                ? "Request link from " + sourceName
                : "Request link"
        }
        if (sourceType === "invite_claim") {
            return sourceName.length > 0
                ? "Secure invite from " + sourceName
                : "Secure invite"
        }
        return ""
    }

    function copyMap(source) {
        var row = {}
        var value = source || {}
        for (var key in value) {
            if (Object.prototype.hasOwnProperty.call(value, key)) {
                row[key] = value[key]
            }
        }
        return row
    }

    function pendingAccessRequestRows(requests) {
        var rows = []
        var source = requests || {}
        var receivedApproval = chaftController.keyTransferFromJoinResponseInbox
            ? root.parsedCredentialObject(chaftController.keyTransferJson) : null
        if (receivedApproval && (receivedApproval.inviteeDeviceId !== chaftController.deviceId
                || (receivedApproval.kind !== "chaft.workspace-invite.v1"
                    && receivedApproval.kind !== "chaft.workspace-invite-response.v1"))) {
            receivedApproval = null
        }
        var approvalRequestId = String((receivedApproval && receivedApproval.requestId) || "").trim()
        var approvalWorkspaceId = String((receivedApproval && receivedApproval.workspaceId) || "").trim()
        for (var key in source) {
            if (Object.prototype.hasOwnProperty.call(source, key)) {
                var row = root.copyMap(source[key])
                var persistedStatus = String(
                    row.status || "").trim()
                if (persistedStatus === "profile_pending"
                        || persistedStatus === "profile_written") {
                    continue
                }
                row.key = key
                row.workspaceLabel = String(row.workspaceName || "").trim().length > 0
                    ? String(row.workspaceName || "").trim()
                    : (String(row.workspaceId || "").trim().length > 0
                        ? root.shortAccessIdentifier(row.workspaceId)
                        : "Workspace admin")
                row.displayLabel = String(row.displayName || "").trim().length > 0
                    ? String(row.displayName || "").trim()
                    : root.localDeviceDisplayName()
                row.deliveryLabel = String(row.deliveryDisplayName || "").trim().length > 0
                    ? String(row.deliveryDisplayName || "").trim()
                    : (String(row.deliveryDeviceId || "").trim().length > 0
                        ? "the workspace admin"
                        : "an owner or admin")
                row.deliveryHasAddress = String(row.deliveryPeerEndpoint || "").trim().length > 0
                row.sourceLabel = root.joinRequestSourceLabel(row)
                row.status = String(row.status || "ready_to_send").trim()
                row.reminderHidden = row.reminderHidden === true
                var secureClaim = String(row.sourceType || "").trim()
                    === "invite_claim"
                var payload = secureClaim ? root.pendingAccessRequestPayload(row) : null
                row.peerShareableHandoff = Boolean(payload && payload.peerSharing)
                if (row.peerShareableHandoff) {
                    row.deliveryLabel = "a workspace teammate"
                    row.deliveryHasAddress = chaftController.accessHandoffPeerEndpoints(
                        payload, row.deliveryPeerEndpoint || "").length > 0
                }
                var badgeLabels = {
                    approved: "Approved",
                    closed: "Closed",
                    copied: "Copied",
                    declined: "Declined",
                    file_ready: "File ready",
                    ready_to_send: "Ready",
                    send_failed: "Not sent",
                    sending: "Sending",
                    sent: "Waiting",
                    sent_unpersisted: "Storage",
                    unverified_response: "Review"
                }
                var titleLabels = {
                    approved: "Approval received",
                    closed: "Request closed",
                    copied: "Request link copied",
                    declined: "Request declined",
                    file_ready: "Request file ready",
                    ready_to_send: "Request ready",
                    send_failed: "Request not sent",
                    sending: "Sending request",
                    sent: "Waiting for approval",
                    sent_unpersisted: "Sent; status not saved",
                    unverified_response: "Unverified response"
                }
                if (secureClaim) {
                    badgeLabels.approved = row.peerShareableHandoff ? "Review" : "Ready"
                    titleLabels = {
                        approved: row.peerShareableHandoff
                            ? "Workspace reply received" : "Encrypted access received",
                        closed: "Join request closed",
                        copied: "Join request copied",
                        declined: "Join request declined",
                        file_ready: "Join request ready",
                        ready_to_send: "Join request ready",
                        send_failed: "Join request not sent",
                        sending: "Sending join request",
                        sent: "Waiting for access",
                        sent_unpersisted: "Sent; status not saved",
                        unverified_response: "Unverified response"
                    }
                }
                if (approvalRequestId.length > 0
                        && approvalWorkspaceId === String(row.workspaceId || "").trim()
                        && approvalRequestId === String(row.requestId || row.key).trim()) {
                    row.status = "approved"
                } else if (row.key === root.pendingAccessRequestSendingKey) {
                    row.status = "sending"
                } else if (row.key === root.pendingAccessRequestSentUnpersistedKey
                           && (row.status === "ready_to_send"
                               || row.status === "sending")) {
                    row.status = "sent_unpersisted"
                } else if (row.status === "sending") {
                    // The app restarted before the in-flight send resolved.
                    // Keep the persisted artifact available for a safe retry.
                    row.status = "ready_to_send"
                } else if (!Object.prototype.hasOwnProperty.call(
                               badgeLabels, row.status)) {
                    row.status = "ready_to_send"
                }
                row.isTerminalStatus = row.status === "approved"
                    || row.status === "declined"
                    || row.status === "closed"
                row.statusBadgeLabel = badgeLabels[row.status]
                row.statusTitle = titleLabels[row.status]
                row.canSendDirect = row.deliveryHasAddress
                    && root.runtimeAccessReady
                    && !row.isTerminalStatus
                    && row.status !== "sent_unpersisted"
                    && String(row.artifact || "").trim().length > 0
                row.canShareRequest = !row.isTerminalStatus
                    && String(row.artifact || "").trim().length > 0
                row.canOpenInvite = row.status !== "declined"
                    && row.status !== "closed"
                    && row.status !== "unverified_response"
                row.canCheckResponse = row.deliveryHasAddress
                    && root.runtimeAccessReady
                    && !row.isTerminalStatus
                    && String(row.workspaceId || "").trim().length > 0
                    && row.status !== "ready_to_send"
                    && row.status !== "sending"
                var deliveredAt = Date.parse(row.sentAt || row.lastAttemptAt || row.createdAt || "")
                row.replyUnconfirmedAt = secureClaim && row.status === "sent" && isFinite(deliveredAt)
                    ? deliveredAt + 120000 : 0
                row.unconfirmedReplyMessage = row.deliveryHasAddress
                    ? "A peer accepted delivery. Chaft hasn’t received encrypted access. Check again or ask the inviter for a fresh invite."
                    : "Chaft hasn’t received encrypted access and these addresses are no longer usable. Ask the inviter for a fresh invite."
                row.statusMessage = root.pendingAccessRequestStatusMessage(row)
                row.receiptLabel = root.pendingAccessRequestReceiptLabel(row)
                rows.push(row)
            }
        }
        rows.sort(function(a, b) {
            return String(b.createdAt || "").localeCompare(String(a.createdAt || ""))
        })
        return rows
    }

    function pendingAccessRequestRowByKey(key) {
        var normalizedKey = String(key || "").trim()
        if (normalizedKey.length === 0) {
            return ({})
        }
        var rows = root.pendingAccessRequests || []
        for (var i = 0; i < rows.length; i++) {
            if (String((rows[i] || {}).key || "").trim() === normalizedKey
                    || String((rows[i] || {}).requestId || "").trim()
                        === normalizedKey) {
                return rows[i]
            }
        }
        return ({})
    }

    function pendingAccessRequestRowByRequestId(requestId) {
        var normalizedRequestId = String(requestId || "").trim()
        if (normalizedRequestId.length === 0) {
            return ({})
        }
        var rows = root.pendingAccessRequests || []
        for (var i = 0; i < rows.length; i++) {
            if (String((rows[i] || {}).requestId || "").trim()
                    === normalizedRequestId) {
                return rows[i]
            }
        }
        return ({})
    }
}
