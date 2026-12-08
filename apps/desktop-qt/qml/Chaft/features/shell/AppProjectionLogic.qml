import QtQuick
import Chaft

QtObject {
    required property var root

    function applySmokeUiState() {
        var state = String(chaftController.smokeUiState || "")
        if (state === "setup") {
            root.openSettings("profile")
        } else if (state === "setup-identity") {
            root.openSettings("profile")
        } else if (state === "setup-avatar-picker") {
            root.openSettings("profile")
            Qt.callLater(function() {
                root.setupPanel.openProfileAvatarPicker()
            })
        } else if (state === "setup-add-device") {
            root.openSettings("devices")
        } else if (state === "setup-access-updates") {
            root.openSettings("devices")
        } else if (state === "setup-security") {
            root.openSettings("advanced")
        } else if (state === "setup-backup") {
            root.openSettings("backup")
        } else if (state === "setup-room-access") {
            root.pendingSmokeSetupRoomAccessSelection = true
            root.applyPendingSmokeSetupRoomAccessSelection()
        } else if (state === "setup-people") {
            root.openPeopleAccess(false)
        } else if (state === "setup-invite-dialog") {
            root.openPeopleAccess(true)
        } else if (state === "setup-request-review") {
            root.openAccessRequestsPanel()
            root.smokeRequestReviewTimer.restart()
        } else if (state === "setup-invite") {
            root.openPeopleAccess(false)
            root.smokeInvitePackageTimer.restart()
        } else if (state === "setup-approval-invite") {
            root.openPeopleAccess(false)
            Qt.callLater(function() {
                root.setupPanel.approvalInviteModeEnabled = true
            })
            root.smokeApprovalInvitePackageTimer.restart()
        } else if (state === "setup-invite-lost") {
            root.openPeopleAccess(false)
            Qt.callLater(function() { root.setupPanel.openInvitationsSection() })
        } else if (state === "setup-request") {
            root.openAccessRequestsPanel()
        } else if (state === "setup-request-approved") {
            root.openAccessRequestsPanel()
            root.smokeApprovedRequestInviteTimer.restart()
        } else if (state === "setup-request-lost") {
            root.openAccessRequestsPanel()
        } else if (state === "setup-request-reinvite") {
            root.openAccessRequestsPanel()
        } else if (state === "drawer") {
            root.syncDrawerOpen = true
        } else if (state === "drawer-advanced") {
            root.syncDrawerOpen = true
            root.syncAdvancedToolsOpen = true
        } else if (state === "first-sync-waiting") {
            root.smokeFirstSyncWaitingTimer.restart()
        } else if (state === "first-sync-recovery") {
            root.smokeFirstSyncRecoveryTimer.restart()
        } else if (state === "member-roles") {
            root.openSmokeMemberRoles()
        } else if (state === "direct-message") {
            root.smokeDirectMessageTimer.restart()
        } else if (state === "palette") {
            root.commandPalette.open()
        } else if (state === "entry") {
            root.openWorkspaceEntry("create")
        } else if (state === "entry-join") {
            root.openWorkspaceEntry("join")
        } else if (state === "entry-restore") {
            root.openWorkspaceEntry("join", "restore")
            Qt.callLater(function() {
                root.loadWorkspaceCredentialText(JSON.stringify({
                    schemaVersion: 1,
                    workspaceId: "wrk_visual_smoke",
                    exporterDeviceId: "dev_visual_smoke_admin",
                    kdf: {
                        algorithm: "argon2id",
                        salt: "visual-smoke-salt",
                        memoryKiB: 19456,
                        iterations: 2,
                        parallelism: 1
                    },
                    sealedPayload: "visual-smoke-sealed-payload"
                }, null, 2))
                root.workspaceEntryDialog.recoveryPassphraseText = "visual-smoke-passphrase"
            })
        } else if (state === "entry-restore-failed") {
            root.openWorkspaceEntry("join", "restore")
            Qt.callLater(function() {
                root.loadWorkspaceCredentialText(JSON.stringify({
                    schemaVersion: 1,
                    workspaceId: "wrk_visual_smoke",
                    exporterDeviceId: "dev_visual_smoke_admin",
                    kdf: {
                        algorithm: "argon2id",
                        salt: "visual-smoke-salt",
                        memoryKiB: 19456,
                        iterations: 2,
                        parallelism: 1
                    },
                    sealedPayload: "visual-smoke-sealed-payload"
                }, null, 2))
                root.workspaceEntryDialog.prepareRecoveryFailureForSmoke()
            })
        } else if (state === "entry-join-invite") {
            root.openWorkspaceEntry("join")
            root.loadWorkspaceCredentialText(JSON.stringify({
                kind: "chaft.workspace-invite.v2",
                schemaVersion: 2,
                workspaceId: "wrk_visual_smoke",
                workspaceName: "Visual Smoke",
                inviteId: "inv_visual_smoke_secure",
                displayName: "Sam Rivera",
                inviterDeviceId: "dev_visual_smoke_admin",
                inviterDisplayName: "Mira Chen",
                inviterPublicKey: "visual-smoke-public-key",
                inviterSignature: "visual-smoke-signature",
                capabilityPublicKey: "visual-smoke-capability-public-key",
                capabilitySecret: "visual-smoke-one-time-capability",
                role: "member",
                peerEndpoint: "direct+tcp://127.0.0.1:44944",
                syncExpectation: "history_after_claim",
                createdAt: "2026-07-10T12:00:00Z",
                expiresAt: root.inviteExpiresAtIso(30)
            }, null, 2))
        } else if (state === "entry-approval-invite") {
            root.openWorkspaceEntry("join")
            root.loadWorkspaceCredentialText(JSON.stringify({
                kind: "chaft.workspace-invite.v1",
                schemaVersion: 1,
                workspaceId: "wrk_visual_smoke",
                workspaceName: "Visual Smoke",
                inviteId: "inv_visual_smoke_approval",
                inviteeDeviceId: "dev_visual_smoke_joiner",
                inviteeDisplayName: "Sam Rivera",
                inviterDeviceId: "dev_visual_smoke_admin",
                inviterDisplayName: "Mira Chen",
                role: "member",
                approvalPolicy: "admin_required",
                syncExpectation: "waiting_for_admin_approval",
                peerEndpoint: "direct+tcp://127.0.0.1:44944",
                expiresAt: root.inviteExpiresAtIso(30)
            }, null, 2))
        } else if (state === "entry-workspace-card") {
            root.openWorkspaceEntry("join")
            Qt.callLater(function() {
                root.loadWorkspaceCredentialText(JSON.stringify({
                    kind: "chaft.workspace-card.v1",
                    schemaVersion: 1,
                    workspaceId: "wrk_visual_smoke",
                    workspaceName: "Visual Smoke",
                    accessPolicy: "request_access",
                    adminDeviceId: "dev_visual_smoke_admin",
                    adminDisplayName: "Mira Chen",
                    peerEndpoint: "direct+tcp://127.0.0.1:44944",
                    createdAt: "2026-07-07T12:00:00Z"
                }, null, 2))
            })
        } else if (state === "entry-workspace-card-invite-only") {
            root.openWorkspaceEntry("join")
            Qt.callLater(function() {
                root.loadWorkspaceCredentialText(JSON.stringify({
                    kind: "chaft.workspace-card.v1",
                    schemaVersion: 1,
                    workspaceId: "wrk_visual_smoke",
                    workspaceName: "Visual Smoke",
                    accessPolicy: "invite_only",
                    adminDeviceId: "dev_visual_smoke_admin",
                    adminDisplayName: "Mira Chen",
                    peerEndpoint: "direct+tcp://127.0.0.1:44944",
                    createdAt: "2026-07-07T12:00:00Z"
                }, null, 2))
            })
        } else if (state === "entry-request-sent") {
            root.openWorkspaceEntry("join")
            Qt.callLater(function() {
                root.loadWorkspaceCredentialText(JSON.stringify({
                    kind: "chaft.workspace-card.v1",
                    schemaVersion: 1,
                    workspaceId: "wrk_visual_smoke",
                    workspaceName: "Visual Smoke",
                    accessPolicy: "request_access",
                    adminDeviceId: "dev_visual_smoke_admin",
                    adminDisplayName: "Mira Chen",
                    peerEndpoint: "direct+tcp://127.0.0.1:44944",
                    createdAt: "2026-07-07T12:00:00Z"
                }, null, 2))
                root.smokeEntryRequestSentTimer.restart()
            })
        } else if (state === "post-create") {
            root.postCreateExportDialog.open()
        } else if (state === "post-create-recovery") {
            root.postCreateExportDialog.open()
            root.postCreateExportDialog.recoverySetupOpen = true
        } else if (state === "add-workspace") {
            root.smokeAddWorkspaceTimer.restart()
        } else if (state === "channel-details") {
            root.channelDetailsPopup.open()
        } else if (state === "private-channel-details") {
            root.pendingSmokePrivateChannelDetailsSelection = true
            root.applyPendingSmokePrivateChannelDetailsSelection()
        } else if (state === "private-channel-access") {
            root.channelAccessToolsOpen = true
            root.pendingSmokePrivateChannelDetailsSelection = true
            root.applyPendingSmokePrivateChannelDetailsSelection()
        } else if (state === "private-channel-repair-failed") {
            root.channelAccessToolsOpen = true
            root.pendingSmokePrivateChannelRepairFailedSelection = true
            root.applyPendingSmokePrivateChannelDetailsSelection()
        } else if (state === "private-channel-repair-saved") {
            root.channelAccessToolsOpen = true
            root.pendingSmokePrivateChannelRepairFailedSelection = true
            root.pendingSmokePrivateChannelRepairFailedSavedAddress = true
            root.applyPendingSmokePrivateChannelDetailsSelection()
        } else if (state === "private-channel-inspector") {
            root.pendingSmokePrivateChannelInspectorSelection = true
            root.applyPendingSmokePrivateChannelInspectorSelection()
        } else if (state === "channel-archived") {
            root.pendingSmokeArchivedChannelSelection = true
            root.applyPendingSmokeArchivedChannelSelection()
        } else if (state === "external-link") {
            root.smokeExternalLinkTimer.restart()
        }
    }

    function openSmokeMemberRoles() {
        root.syncDrawerOpen = false
        root.inspectorItemKey = ""
        chaftController.inspectorPinned = true
        root.inspectorSmokeScrollOffsetY = root.smokeMemberRolesFallbackOffset()
        root.smokeMemberRolesScrollTimer.restart()
    }

    function smokeMemberRolesFallbackOffset() {
        return Math.max(420, Math.round(root.height * 0.34))
    }

    function scrollInspectorToPeople() {
        var mapped = root.inspectorPeopleSectionHeader && root.inspectorColumn
            ? root.inspectorPeopleSectionHeader.mapToItem(root.inspectorColumn, 0, 0)
            : null
        var mappedY = mapped ? Math.round(mapped.y - Tokens.space2) : 0
        var targetY = mappedY > 0 ? mappedY : root.smokeMemberRolesFallbackOffset()
        root.inspectorSmokeScrollOffsetY = Math.max(0, targetY)
    }

    function queueMessageDelete(messageId) {
        var id = String(messageId || "")
        var workspaceId = root.currentWorkspaceId()
        if (id.length === 0 || workspaceId.length === 0 || root.pendingDeleteIds.indexOf(id) !== -1) {
            return
        }
        var next = root.pendingDeletes.slice()
        next.push({
            messageId: id,
            workspaceId: workspaceId,
            deadlineMs: Date.now() + 5000
        })
        while (next.length > 8) {
            var index = next.findIndex(function(pending) { return !undoDeleteFocused(pending) })
            root.dispatchMessageDelete(next.splice(index, 1)[0])
        }
        root.pendingDeletes = next
        root.schedulePendingDeleteTimer()
        root.toastHost.show("info", "Deleting message…", "Undo", "undo-delete:" + id, 5000)
        if (root.editingMessageId === id) {
            root.cancelEditMessage()
        }
    }

    function pendingDeleteIdsForRows() {
        var workspaceId = root.currentWorkspaceId()
        return root.pendingDeletes.filter(function(pending) {
            return pending.workspaceId === workspaceId
        }).map(function(pending) { return pending.messageId }).concat(
            Object.keys(root.pendingDeleteWrites).filter(function(id) {
                return root.pendingDeleteWrites[id] === workspaceId
            }))
    }

    function schedulePendingDeleteTimer() {
        var candidates = root.pendingDeletes.filter(function(pending) {
            return !undoDeleteFocused(pending)
        })
        if (candidates.length === 0) {
            root.pendingDeleteTimer.stop()
            return
        }
        var now = Date.now()
        var nextDeadline = Number(candidates[0].deadlineMs || now)
        for (var i = 1; i < candidates.length; ++i) {
            nextDeadline = Math.min(nextDeadline, Number(candidates[i].deadlineMs || now))
        }
        root.pendingDeleteTimer.interval = Math.max(1, nextDeadline - now)
        root.pendingDeleteTimer.restart()
    }

    function undoDeleteFocused(pending) {
        return root.toastHost.focusedActionId === "undo-delete:" + pending.messageId
    }

    function undoMessageDelete(messageId) {
        var id = String(messageId || "")
        var next = []
        for (var i = 0; i < root.pendingDeletes.length; ++i) {
            if (String(root.pendingDeletes[i].messageId || "") !== id) {
                next.push(root.pendingDeletes[i])
            }
        }
        root.pendingDeletes = next
        root.schedulePendingDeleteTimer()
    }

    function dispatchMessageDelete(pending) {
        var writes = Object.assign({}, root.pendingDeleteWrites)
        writes[pending.messageId] = pending.workspaceId
        root.pendingDeleteWrites = writes
        if (!chaftController.deleteMessage(pending.workspaceId, pending.messageId)) {
            completeMessageDelete(pending.workspaceId, pending.messageId, false, chaftController.syncStatus)
        }
    }

    function completeMessageDelete(workspaceId, messageId, success, message) {
        if (root.pendingDeleteWrites[messageId] !== workspaceId) {
            return
        }
        var writes = Object.assign({}, root.pendingDeleteWrites)
        delete writes[messageId]
        root.pendingDeleteWrites = writes
        var errors = Object.assign({}, root.messageDeleteErrors)
        if (success) {
            delete errors[messageId]
            root.toastHost.show("success", "Deleted on this device. Changes sync when peers are reachable.")
        } else {
            errors[messageId] = String(message || "Could not delete this message. Try again.")
            root.toastHost.show("error", "Could not delete the message. You can try again.")
        }
        root.messageDeleteErrors = errors
    }

    function flushExpiredPendingDeletes() {
        var now = Date.now()
        var expired = []
        var remaining = []
        for (var i = 0; i < root.pendingDeletes.length; ++i) {
            var pending = root.pendingDeletes[i]
            if (!undoDeleteFocused(pending) && Number(pending.deadlineMs || 0) <= now) {
                expired.push(pending)
            } else {
                remaining.push(pending)
            }
        }
        root.pendingDeletes = remaining
        for (var j = 0; j < expired.length; ++j) {
            root.dispatchMessageDelete(expired[j])
        }
        root.schedulePendingDeleteTimer()
    }

    function flushPendingDeletes() {
        var pending = root.pendingDeletes
        root.pendingDeletes = []
        root.pendingDeleteTimer.stop()
        for (var i = 0; i < pending.length; ++i) {
            root.dispatchMessageDelete(pending[i])
        }
    }

    function isIncomingTimelineMessage(item) {
        if (!item || !item.messageId) {
            return false
        }
        var kind = String(item.kind || "")
        if (kind !== "message" && kind !== "encrypted_message") {
            return false
        }
        return String(item.authorDeviceId || "") !== String(chaftController.deviceId || "")
    }

    function copyTimelineItem(item) {
        var row = {}
        var source = item || {}
        for (var key in source) {
            if (Object.prototype.hasOwnProperty.call(source, key)) {
                row[key] = source[key]
            }
        }
        return row
    }

    function timelineWithUnreadDivider(items) {
        if (root.normalizedSearchQuery.length > 0 || Boolean((root.timelineWindow || {}).hasMoreAfter)) {
            return items
        }

        var unreadRemaining = Number(root.selectedChannel.unreadCount || 0)
        if (unreadRemaining <= 0) {
            return items
        }

        var dividerIndex = -1
        for (var i = items.length - 1; i >= 0 && unreadRemaining > 0; i -= 1) {
            if (root.isIncomingTimelineMessage(items[i])) {
                unreadRemaining -= 1
                dividerIndex = i
            }
        }
        if (dividerIndex < 0) {
            return items
        }

        var decorated = []
        for (var j = 0; j < items.length; j += 1) {
            var row = root.copyTimelineItem(items[j])
            row.unreadDividerBefore = j === dividerIndex
            decorated.push(row)
        }
        return decorated
    }

    function saveDraftForKey(key, text) {
        if (key.length === 0) {
            return
        }
        var draft = String(text || "")
        var drafts = {}
        var existingDrafts = root.composerDrafts || {}
        var existingValue = String(existingDrafts[key] || "")
        if (draft.trim().length > 0 && existingValue === draft) {
            return
        }
        if (draft.trim().length === 0
                && !Object.prototype.hasOwnProperty.call(existingDrafts, key)) {
            return
        }
        for (var draftKey in existingDrafts) {
            if (Object.prototype.hasOwnProperty.call(existingDrafts, draftKey)) {
                drafts[draftKey] = existingDrafts[draftKey]
            }
        }
        if (draft.trim().length > 0) {
            drafts[key] = draft
        } else {
            delete drafts[key]
        }
        root.composerDrafts = drafts
        root.scheduleComposerDraftPersist()
    }

    function saveSelectedDraftText(text) {
        if (root.editingMessageId.length > 0) {
            root.saveMessageEditDraft(root.editingTarget, text)
            return
        }
        root.saveDraftForKey(root.selectedComposerDraftKey(), text)
    }

    function saveCurrentDraft() {
        root.saveSelectedDraftText(root.composer.draftText())
    }

    function messageEditDraftKey(workspaceId, channelId, messageId) {
        return JSON.stringify([workspaceId, channelId, messageId])
    }

    function saveMessageEditDraft(target, text) {
        if (target.messageId.length === 0) {
            return
        }
        var key = root.messageEditDraftKey(target.workspaceId, target.channelId, target.messageId)
        if (text === target.originalText) {
            root.discardMessageEditDraft(target)
            return
        }
        var existing = root.composerEditDrafts[key]
        if (existing && existing.text === text) {
            return
        }
        var drafts = Object.assign({}, root.composerEditDrafts)
        drafts[key] = Object.assign({}, target, { text: text, updatedAt: Date.now() })
        root.composerEditDrafts = drafts
        root.scheduleComposerDraftPersist()
    }

    function discardMessageEditDraft(target) {
        var key = root.messageEditDraftKey(target.workspaceId, target.channelId, target.messageId)
        if (!root.composerEditDrafts[key]) {
            return
        }
        var drafts = Object.assign({}, root.composerEditDrafts)
        delete drafts[key]
        root.composerEditDrafts = drafts
        root.scheduleComposerDraftPersist()
    }

    function latestMessageEditDraft() {
        var workspaceId = root.currentWorkspaceId()
        var channelId = root.selectedChannelKey
        var latest = null
        for (var key in root.composerEditDrafts) {
            var draft = root.composerEditDrafts[key]
            if (draft.workspaceId === workspaceId && draft.channelId === channelId
                    && (!latest || draft.updatedAt > latest.updatedAt)) {
                latest = draft
            }
        }
        return latest
    }

    function restoreSelectedDraft(focusDraft) {
        if (root.editingMessageId.length > 0) {
            return
        }
        var wasSuppressingDraftSave = root.suppressComposerDraftSave
        root.suppressComposerDraftSave = true
        root.composer.restoreDraft(root.draftTextForChannel(root.selectedChannelId))
        var replyKey = root.composerDraftKey(root.currentWorkspaceId(), root.selectedChannelId)
        var reply = root.composerReplyDrafts[replyKey]
        root.replyTarget = reply && reply.channelId === root.selectedChannelId ? reply : ({})
        root.suppressComposerDraftSave = wasSuppressingDraftSave
        if (focusDraft) {
            root.focusComposer()
        }
    }

    function clearDraftForChannel(channelId) {
        root.saveDraftForKey(root.composerDraftKey(root.currentWorkspaceId(), channelId), "")
    }

    function clearDraftForWorkspaceChannel(workspaceId, channelId) {
        root.saveDraftForKey(root.composerDraftKey(workspaceId, channelId), "")
    }

    function saveComposerReplyDraft(workspaceId, channelId, item) {
        var key = root.composerDraftKey(workspaceId, channelId)
        if (key.length === 0 || (!item && !root.composerReplyDrafts[key])) {
            return
        }
        var drafts = Object.assign({}, root.composerReplyDrafts)
        if (item) {
            drafts[key] = {
                messageId: String(item.messageId || ""),
                channelId: channelId,
                authorDeviceId: String(item.authorDeviceId || ""),
                authorDisplayName: String(item.authorDisplayName || ""),
                authorAvatarId: String(item.authorAvatarId || ""),
                body: root.compactInlineText(item.body, "")
            }
        } else {
            delete drafts[key]
        }
        root.composerReplyDrafts = drafts
        root.scheduleComposerDraftPersist()
    }

    function clearSentReplyDraft(workspaceId, channelId, replyToMessageId, draftKey) {
        var reply = root.composerReplyDrafts[draftKey]
        if (reply && reply.messageId === replyToMessageId) {
            root.saveComposerReplyDraft(workspaceId, channelId, null)
        }
    }

    function pendingAttachmentName(filePath) {
        var normalized = String(filePath || "")
        if (Qt.platform.os === "windows") {
            normalized = normalized.replace(/\\/g, "/")
        }
        var parts = normalized.split("/")
        return parts.length > 0 && parts[parts.length - 1].length > 0
            ? parts[parts.length - 1]
            : "attachment"
    }

    function timelineWithPendingComposerFeedback() {
        var rows = (root.selectedTimeline || []).slice()
        if (!root.composerOperationPending || root.searchHasTerms
                || root.pendingComposerOperationWorkspaceId
                    !== root.currentWorkspaceId()) {
            return rows
        }
        if (root.pendingComposerOperationKind === "edit") {
            for (var i = 0; i < rows.length; i += 1) {
                if (String((rows[i] || {}).messageId || "")
                        === root.pendingComposerOperationMessageId) {
                    var edited = root.copyTimelineItem(rows[i])
                    edited.body = root.pendingComposerOperationText
                    edited.pendingLocal = true
                    edited.deliveryState = "Saving changes on this device..."
                    rows[i] = edited
                    break
                }
            }
            return rows
        }
        if ((root.pendingComposerOperationKind !== "message"
                && root.pendingComposerOperationKind !== "attachment")
                || root.pendingComposerOperationChannelId
                    !== root.selectedChannelKey) {
            return rows
        }
        var pendingAttachments = root.pendingComposerOperationFilePaths.map(function(path) {
            return {
                attachmentId: "",
                displayName: root.pendingAttachmentName(path),
                mediaType: "application/octet-stream",
                byteLen: 0,
                localBlobAvailable: true
            }
        })
        var pendingBody = root.pendingComposerOperationText
        if (pendingBody.trim().length === 0 && pendingAttachments.length > 0) {
            pendingBody = pendingAttachments.length === 1
                ? "Attachment: " + pendingAttachments[0].displayName
                : pendingAttachments.length + " attachments"
        }
        rows.push({
            kind: "message",
            eventId: "pending-local-" + String(root.pendingComposerSequence),
            messageId: "",
            channelId: root.pendingComposerOperationChannelId,
            channelName: root.selectedChannelDisplayName,
            authorDeviceId: String(chaftController.deviceId || ""),
            authorDisplayName: root.localDeviceDisplayName(),
            authorAvatarId: root.localDeviceAvatarId(),
            physicalMs: Date.now(),
            body: pendingBody,
            encrypted: root.selectedChannelPrivate,
            bodyDecrypted: true,
            deleted: false,
            attachments: pendingAttachments,
            reactions: ({}),
            myReactions: [],
            threadReplyCount: 0,
            replyPreview: root.pendingComposerOperationReplyToMessageId.length > 0
                ? root.replyTarget
                : null,
            pendingLocal: true,
            deliveryState: pendingAttachments.length > 1
                ? "Saving attachments on this device..."
                : (pendingAttachments.length === 1
                    ? "Saving attachment on this device..."
                    : "Saving on this device..."),
            canEdit: false,
            canDelete: false
        })
        return rows
    }

    function beginComposerOperation(kind, workspaceId, channelId,
                                    replyToMessageId, messageId, text,
                                    filePaths) {
        if (root.composerOperationPending) {
            return false
        }
        root.pendingComposerOperationWorkspaceId = String(workspaceId || "")
        root.pendingComposerOperationChannelId = String(channelId || "")
        root.pendingComposerOperationReplyToMessageId =
            String(replyToMessageId || "")
        root.pendingComposerOperationMessageId = String(messageId || "")
        root.pendingComposerOperationText = String(text || "")
        root.pendingComposerOperationFilePaths = Array.isArray(filePaths)
            ? filePaths.slice() : []
        root.pendingComposerSequence += 1
        root.pendingComposerOperationKind = String(kind || "")
        return root.composerOperationPending
    }

    function clearPendingComposerOperation() {
        root.pendingComposerOperationKind = ""
        root.pendingComposerOperationWorkspaceId = ""
        root.pendingComposerOperationChannelId = ""
        root.pendingComposerOperationReplyToMessageId = ""
        root.pendingComposerOperationMessageId = ""
        root.pendingComposerOperationText = ""
        root.pendingComposerOperationFilePaths = []
    }

    function pendingComposerContextMatches(kind, workspaceId, channelId,
                                           replyToMessageId, messageId) {
        if (root.pendingComposerOperationKind !== String(kind || "")
                || root.pendingComposerOperationWorkspaceId
                    !== String(workspaceId || "")) {
            return false
        }
        if (channelId !== undefined
                && root.pendingComposerOperationChannelId
                    !== String(channelId || "")) {
            return false
        }
        if (replyToMessageId !== undefined
                && root.pendingComposerOperationReplyToMessageId
                    !== String(replyToMessageId || "")) {
            return false
        }
        return messageId === undefined
            || root.pendingComposerOperationMessageId === String(messageId || "")
    }

    function isPrivateRoomKeyPendingError(message) {
        var normalized = String(message || "").trim().toLowerCase()
        return normalized.indexOf("channel content key is missing") !== -1
            || normalized.indexOf("missing channel content key") !== -1
            || normalized.indexOf("private room is still waiting for its message key") !== -1
    }

    function friendlyComposerFailure(message, fallback) {
        if (root.isPrivateRoomKeyPendingError(message)) {
            return "This private room is still waiting for its message key. "
                + "Check for updates from a teammate, then try again."
        }
        var normalized = String(message || "").trim()
        if (normalized.toLowerCase().includes("message is too large")) {
            return "Message is too long. Shorten it or split it into messages."
        }
        return normalized.length > 0 ? normalized : String(fallback || "Try again.")
    }

    function rememberPrivateRoomKeyPending(workspaceId, channelId, message) {
        if (!root.isPrivateRoomKeyPendingError(message)) {
            return false
        }
        root.lastKeyPendingWorkspaceId = String(workspaceId || "")
        root.lastKeyPendingChannelId = String(channelId || "")
        return true
    }

    property var sendIssues: ({})

    function setSendIssue(draftKey, issue) {
        if (!draftKey || (!issue && !sendIssues[draftKey])) {
            return
        }
        var next = Object.assign({}, sendIssues)
        if (issue) {
            next[draftKey] = issue
        } else {
            delete next[draftKey]
        }
        sendIssues = next
    }

    function showMessageSendFailure(workspaceId, channelId, message) {
        setSendIssue(root.composerDraftKey(workspaceId, channelId), {
            text: root.friendlyComposerFailure(message, "Couldn’t save this message.")
                + " Your draft is still here.",
            keyPending: root.rememberPrivateRoomKeyPending(workspaceId, channelId, message)
        })
    }

    function completePendingMessageSend(workspaceId, channelId,
                                        replyToMessageId, success, message) {
        if (root.pendingComposerContextMatches(
                    "thread-reply", workspaceId, channelId, replyToMessageId,
                    undefined)) {
            var threadText = root.pendingComposerOperationText
            var status = ""
            if (!success) {
                root.rememberPrivateRoomKeyPending(workspaceId, channelId, message)
                status = root.friendlyComposerFailure(message, "Reply could not be saved. Try again.")
            }
            root.clearPendingComposerOperation()
            root.threadReplyFinished(workspaceId, replyToMessageId, threadText, success, status)
            return
        }
        if (!root.pendingComposerContextMatches(
                    "message", workspaceId, channelId, replyToMessageId,
                    undefined)) {
            return
        }
        var sentText = root.pendingComposerOperationText
        var draftKey = root.composerDraftKey(workspaceId, channelId)
        var storedDraft = String(root.composerDrafts[draftKey] || "")
        var selectedContext = root.currentWorkspaceId() === String(workspaceId || "")
            && root.selectedChannelKey === String(channelId || "")
            && root.editingMessageId.length === 0
        var visibleDraftUnchanged = selectedContext
            && root.composer.draftText() === sentText
        if (success) {
            setSendIssue(draftKey, null)
            if (storedDraft === sentText) {
                root.clearDraftForWorkspaceChannel(workspaceId, channelId)
                clearSentReplyDraft(workspaceId, channelId, replyToMessageId, draftKey)
            }
            if (visibleDraftUnchanged) {
                root.composer.clearDraft()
                if (root.replyTargetMessageId
                        === String(replyToMessageId || "")) {
                    root.cancelReplyMessage()
                }
            }
        } else {
            showMessageSendFailure(workspaceId, channelId, message)
        }
        root.clearPendingComposerOperation()
    }

    function completePendingMessageEdit(workspaceId, messageId, success,
                                        message) {
        if (!root.pendingComposerContextMatches(
                    "edit", workspaceId, undefined, undefined, messageId)) {
            return
        }
        var editedText = root.pendingComposerOperationText
        var channelId = root.pendingComposerOperationChannelId
        var draftKey = root.messageEditDraftKey(workspaceId, channelId, messageId)
        var draft = root.composerEditDrafts[draftKey]
        root.clearPendingComposerOperation()
        if (success) {
            if (draft && draft.text === editedText) {
                root.discardMessageEditDraft(draft)
            }
        } else {
            var keyPending = root.rememberPrivateRoomKeyPending(
                workspaceId, channelId, message)
            root.toastHost.show(
                "error",
                root.friendlyComposerFailure(message, "Couldn’t save the edit.")
                    + " Resume the edit from its conversation.",
                keyPending ? "Check for key" : "",
                keyPending ? "check-private-room-key:" + encodeURIComponent(workspaceId)
                    + "::" + encodeURIComponent(channelId) : "",
                8000)
        }
    }

    function completePendingAttachmentSend(workspaceId, channelId,
                                           replyToMessageId, sentFilePaths, message) {
        if (!root.pendingComposerContextMatches(
                    "attachment", workspaceId, channelId, replyToMessageId)) {
            return
        }
        var sentPaths = Array.from(sentFilePaths)
        var queuedPaths = root.pendingComposerOperationFilePaths
        var failedPath = queuedPaths[sentPaths.length] || ""
        var failure = failedPath.length > 0
            ? root.friendlyComposerFailure(message, "File was not sent.") : ""
        var sentText = root.pendingComposerOperationText
        var draftKey = root.composerDraftKey(workspaceId, channelId)
        var storedDraft = String(root.composerDrafts[draftKey] || "")
        var selectedContext = root.currentWorkspaceId() === String(workspaceId || "")
            && root.selectedChannelKey === String(channelId || "")
            && root.editingMessageId.length === 0
        var visibleDraftUnchanged = selectedContext
            && root.composer.draftText() === sentText
        root.composer.reconcileAttachmentSend(draftKey, sentPaths, failedPath, failure)
        if (sentPaths.length > 0) {
            if (storedDraft === sentText) {
                root.clearDraftForWorkspaceChannel(workspaceId, channelId)
                if (failedPath.length === 0) {
                    clearSentReplyDraft(workspaceId, channelId, replyToMessageId, draftKey)
                }
            }
            if (visibleDraftUnchanged) {
                root.composer.clearDraft()
                if (failedPath.length === 0
                        && root.replyTargetMessageId === String(replyToMessageId || "")) {
                    root.cancelReplyMessage()
                }
            }
        }
        if (failure.length > 0) {
            var keyPending = root.rememberPrivateRoomKeyPending(
                workspaceId, channelId, message)
            root.toastHost.show(
                "error",
                root.pendingAttachmentName(failedPath) + " could not be sent."
                    + " Unsent files are still in the draft.",
                keyPending ? "Check for key" : "",
                keyPending ? "check-private-room-key:" + encodeURIComponent(workspaceId)
                    + "::" + encodeURIComponent(channelId) : "",
                9000)
        }
        root.clearPendingComposerOperation()
    }

    function queueCountLabel(value, singular, plural) {
        return String(value) + " " + (value === 1 ? singular : plural)
    }

    function publishQueueStatusText() {
        if (root.publishQueueError.length > 0) {
            return "Sharing needs attention"
        }
        if (root.queuedMissingBlobCount > 0) {
            return "Files need retry"
        }
        if (root.queuedSkippedGapCount > 0) {
            return "History needs update"
        }
        if (root.queuedPublishableEventCount > 0 || root.queuedBackupEventCount > 0) {
            return "Local history available"
        }
        return "No eligible local events"
    }

    function publishQueueDetailText() {
        if (root.publishQueueError.length > 0) {
            return root.publishQueueError
        }

        var parts = []
        if (root.queuedPublishableEventCount > 0) {
            parts.push(root.queueCountLabel(
                root.queuedPublishableEventCount,
                "update ready to share",
                "updates ready to share"))
        }
        if (root.queuedBackupEventCount > 0) {
            parts.push(root.queueCountLabel(
                root.queuedBackupEventCount,
                "update ready for backup",
                "updates ready for backup"))
        }
        if (root.queuedMissingBlobCount > 0) {
            parts.push(root.queueCountLabel(root.queuedMissingBlobCount, "file to retry", "files to retry"))
        }
        if (root.queuedSkippedGapCount > 0) {
            parts.push(root.queueCountLabel(root.queuedSkippedGapCount, "history item to fetch", "history items to fetch"))
        }
        return parts.length > 0 ? parts.join(" · ") : "Everything is shared"
    }

    function storageHealthStatusText() {
        if (root.storageHealthError.length > 0) {
            return "History check failed"
        }
        if (!root.storageHealthKnown) {
            return "Checking history"
        }
        if (root.storageHealthHasIssue) {
            return "History needs review"
        }
        return "History healthy"
    }

    function storageHealthDetailText() {
        if (root.storageHealthError.length > 0) {
            return root.storageHealthError
        }
        if (!root.storageHealthKnown) {
            return "Checking history"
        }
        var parts = []
        if (root.storageCorruptEventCount > 0) {
            parts.push(root.queueCountLabel(root.storageCorruptEventCount, "damaged item", "damaged items"))
        }
        if (root.storageNonServableParseableEventCount > 0) {
            parts.push(root.queueCountLabel(root.storageNonServableParseableEventCount, "untrusted item", "untrusted items"))
        }
        if (root.storagePoisonedMetadataCount > 0) {
            parts.push(root.queueCountLabel(root.storagePoisonedMetadataCount, "history record mismatch", "history record mismatches"))
        }
        if (root.storagePromotableMetadataCount > 0) {
            parts.push(root.queueCountLabel(root.storagePromotableMetadataCount, "history record gap", "history record gaps"))
        }
        if (parts.length > 0) {
            return parts.join(" | ")
        }

        return "History healthy | " + root.queueCountLabel(root.storageServableEventCount, "available item", "available items")
    }

    function backupDeviceReviewCount() {
        var statuses = chaftController.backupPeerStatuses || {}
        var count = 0
        for (var endpoint in statuses) {
            if (Object.prototype.hasOwnProperty.call(statuses, endpoint)
                    && root.backupPeerSuspectScore(statuses[endpoint]) > 0) {
                count += 1
            }
        }
        return count
    }

    function safetyChatStatusText() {
        if (!chaftController.hasRuntimeWorkspace) {
            return "Open a workspace to check safety."
        }
        if (!root.runtimeAccessReady) {
            return "Unlock this workspace before reviewing safety."
        }
        if (!root.runtimeWorkReady) {
            return "Open the live workspace before changing safety settings."
        }
        if (root.storageHealthHasIssue) {
            return "You can keep using Chaft, but history on this device needs review."
        }
        if (root.backupDeviceReviewCount() > 0) {
            return "You can keep chatting. Review backup addresses before relying on them."
        }
        return "You can keep chatting. No safety issues are visible on this device."
    }

    function safetyNextActionText() {
        if (!chaftController.hasRuntimeWorkspace) {
            return "Open or join a workspace first."
        }
        if (!root.runtimeAccessReady) {
            return "Unlock the workspace, then check access again."
        }
        if (root.storageMetadataRepairSuggested) {
            return "Fix history, then check again."
        }
        if (root.storageHealthHasIssue) {
            return "Review the history warning before sharing or refreshing access."
        }
        if (root.backupDeviceReviewCount() > 0) {
            return "Review backup addresses marked Needs review."
        }
        return "No action needed unless access looks wrong."
    }

    function safetySupportDetailText() {
        if (root.storageHealthHasIssue) {
            return "Share this history status if support asks: " + root.storageHealthDetailText()
        }
        if (root.backupDeviceReviewCount() > 0) {
            return "Share the backup address marked Needs review if someone helps you troubleshoot."
        }
        return "Use message support info or Export access record only when someone asks."
    }

    function safetySupportCopyText() {
        return [
            "Chaft safety summary",
            "Status: " + root.safetyChatStatusText(),
            "Next action: " + root.safetyNextActionText(),
            "Support detail: " + root.safetySupportDetailText()
        ].join("\n")
    }

    function channelActivityLabel(channel) {
        var activity = channel.latestActivity || {}
        var preview = String(activity.preview || "")
        if (preview.length === 0) {
            return ""
        }

        var author = String(activity.authorDisplayName || "")
        return author.length > 0 ? author + ": " + preview : preview
    }

    function compactInlineText(value, fallback) {
        var text = String(value || "").replace(/\s+/g, " ").trim()
        if (text.length === 0) {
            return fallback || ""
        }
        return text.length > 96 ? text.slice(0, 93) + "..." : text
    }

    function replyTargetLabel(item) {
        var author = root.itemAuthorLabel(item)
        var body = root.compactInlineText(item ? item.body : "", "message")
        return author.length > 0 ? author + ": " + body : body
    }

    function threadReplyCountForItem(item) {
        return Number((item && item.threadReplyCount) || 0)
    }

    function threadReplyPreviewsForItem(item) {
        return (item && item.threadReplyPreviews) || []
    }

    function byteSizeLabel(byteLen) {
        var value = Number(byteLen || 0)
        if (value >= 1024 * 1024) {
            return (value / (1024 * 1024)).toFixed(value >= 10 * 1024 * 1024 ? 0 : 1) + " MB"
        }
        if (value >= 1024) {
            return (value / 1024).toFixed(value >= 10 * 1024 ? 0 : 1) + " KB"
        }
        return String(value) + " B"
    }

    function friendlyMediaLabel(mediaType) {
        var mt = String(mediaType || "").toLowerCase()
        if (mt === "application/pdf") {
            return "PDF"
        }
        if (mt.indexOf("image/") === 0) {
            return "Image"
        }
        if (mt.indexOf("video/") === 0) {
            return "Video"
        }
        if (mt.indexOf("audio/") === 0) {
            return "Audio"
        }
        if (mt.indexOf("text/") === 0) {
            return "Text"
        }
        return "File"
    }

    function attachmentDetailLabel(attachment) {
        return friendlyMediaLabel(attachment && attachment.mediaType)
            + " · "
            + root.byteSizeLabel(Number((attachment && attachment.byteLen) || 0))
            + ((attachment && attachment.localBlobAvailable === false) ? " · missing on this device" : "")
    }

    function timelineItemKey(item) {
        if (!item) {
            return ""
        }
        var messageId = String(item.messageId || "")
        return messageId.length > 0 ? messageId : String(item.eventId || "")
    }

    function currentInspectorItem() {
        var key = String(root.inspectorItemKey || "")
        if (key.length > 0) {
            for (var i = 0; i < root.selectedTimeline.length; i += 1) {
                if (root.timelineItemKey(root.selectedTimeline[i]) === key) {
                    return root.selectedTimeline[i]
                }
            }
            if (root.timelineItemKey(root.inspectorSelectedItemSnapshot) === key) {
                return root.inspectorSelectedItemSnapshot
            }
        }
        return ({})
    }

    function selectInspectorItem(item) {
        var key = root.timelineItemKey(item)
        if (key.length === 0) {
            return false
        }
        var itemChannelId = String((item && item.channelId) || "")
        if (root.hasChannelId(itemChannelId)
                && itemChannelId
                    !== String(root.selectedChannel.channelId || "")) {
            if (!root.selectChannelId(itemChannelId, false)) {
                return false
            }
        }
        root.inspectorSelectedItemSnapshot = item
        root.inspectorItemKey = key
        return true
    }

    function timelineMessageItemById(messageId) {
        var targetId = String(messageId || "")
        var collections = [
            root.selectedTimeline || [],
            root.channelTimeline || [],
            root.timeline || []
        ]
        for (var collectionIndex = 0;
                collectionIndex < collections.length;
                collectionIndex += 1) {
            var items = collections[collectionIndex]
            for (var itemIndex = 0; itemIndex < items.length; itemIndex += 1) {
                var item = items[itemIndex] || {}
                if (String(item.messageId || "") === targetId) {
                    return item
                }
            }
        }
        return null
    }

    function positionTimelineMessageById(messageId) {
        var targetId = String(messageId || "")
        for (var i = 0; i < root.selectedTimeline.length; i += 1) {
            if (String((root.selectedTimeline[i] || {}).messageId || "")
                    === targetId) {
                root.timelineView.positionViewAtIndex(i, ListView.Center)
                root.timelineView.forceActiveFocus()
                return true
            }
        }
        return false
    }

    function selectedTimelineContainsMessageId(messageId) {
        var targetId = String(messageId || "")
        for (var i = 0; i < root.selectedTimeline.length; i += 1) {
            if (String((root.selectedTimeline[i] || {}).messageId || "")
                    === targetId) {
                return true
            }
        }
        return false
    }

    property var messageContext: null
    property int messageContextRequestId: 0
    readonly property var activeTimelineMessageContext: {
        var context = messageContext
        return context && context.workspaceId === root.currentWorkspaceId()
            && context.channelId === root.selectedChannelId ? context : null
    }

    property Connections messageContextSignals: Connections {
        target: typeof chaftController !== "undefined" ? chaftController : null
        function onTimelineMessageContextFinished(requestId, found) {
            var context = activeTimelineMessageContext
            if (!context || context.requestId !== requestId || context.state !== "loading") {
                return
            }
            if (!root.conversationDestination) {
                messageContext = null
                return
            }
            if (!found || !chaftController.applyTimelineMessageContext(requestId)) {
                messageContext = Object.assign({}, context, { state: "failed" })
                return
            }
            messageContext = Object.assign({}, context, { state: "opened" })
            openTimelineMessageById(context.messageId)
        }
    }

    property Connections messageContextSelectionSignals: Connections {
        target: root
        function onSelectedChannelIdChanged() {
            messageContext = null
        }
    }

    function openTimelineMessageById(messageId) {
        var targetId = String(messageId || "")
        if (targetId.length === 0) {
            return false
        }
        var item = root.timelineMessageItemById(targetId)
        if (item !== null) {
            var visibleInCurrentTimeline =
                root.selectedTimelineContainsMessageId(targetId)
            if (!root.selectInspectorItem(item)) {
                return false
            }
            // Keep direct search-result navigation in its result context. A
            // related message that does not match the query must leave search
            // so the loaded room timeline can reveal it.
            if (root.searchHasTerms && !visibleInCurrentTimeline) {
                root.searchField.text = ""
                root.searchQuery = ""
            }
            Qt.callLater(function() {
                root.positionTimelineMessageById(targetId)
            })
            return true
        }
        if (root.selectedChannelId.length === 0) {
            return false
        }
        messageContextRequestId += 1
        var context = {
            workspaceId: root.currentWorkspaceId(),
            channelId: root.selectedChannelId,
            messageId: targetId,
            requestId: messageContextRequestId,
            state: "loading"
        }
        messageContext = context
        if (!chaftController.loadTimelineMessageContext(
                context.channelId, targetId, context.requestId)) {
            messageContext = Object.assign({}, context, { state: "failed" })
            return false
        }
        return true
    }

    function countMissingHistoryGaps(items) {
        var count = 0
        for (var i = 0; i < items.length; i += 1) {
            if (items[i].kind === "missing_history_gap") {
                count += 1
            }
        }
        return count
    }

    function countInvalidSignatures(items) {
        var count = 0
        for (var i = 0; i < items.length; i += 1) {
            if (items[i].kind === "invalid_signature") {
                count += 1
            }
        }
        return count
    }

    function countLoadedMessages(items) {
        items = items || []
        var count = 0
        for (var i = 0; i < items.length; i += 1) {
            var kind = String(items[i].kind || "")
            var deleted = items[i].deleted === true
            if (!deleted && (kind === "message" || kind === "encrypted_message")) {
                count += 1
            }
        }
        return count
    }

    function countLockedMessages(items) {
        items = items || []
        var count = 0
        for (var i = 0; i < items.length; i += 1) {
            var kind = String(items[i].kind || "")
            var deleted = items[i].deleted === true
            if (kind === "encrypted_message" && items[i].bodyDecrypted !== true && !deleted) {
                count += 1
            }
        }
        return count
    }

    function attachmentsFromTimeline(items, limit) {
        items = items || []
        var result = []
        var maxItems = Number(limit === undefined ? -1 : limit)
        if (!isFinite(maxItems)) {
            maxItems = -1
        }
        maxItems = Math.floor(maxItems)
        if (maxItems === 0) {
            return result
        }
        for (var i = items.length - 1; i >= 0; i -= 1) {
            var item = items[i]
            var attachments = item.attachments || []
            for (var j = 0; j < attachments.length; j += 1) {
                var attachment = attachments[j]
                result.push({
                    blobHash: String(attachment.blobHash || ""),
                    attachmentId: String(attachment.attachmentId || ""),
                    mediaType: String(attachment.mediaType || "application/octet-stream"),
                    byteLen: Number(attachment.byteLen || 0),
                    displayName: String(attachment.displayName || "attachment"),
                    encrypted: Boolean(attachment.encrypted),
                    localBlobAvailable: attachment.localBlobAvailable,
                    messageId: String(item.messageId || ""),
                    eventId: String(item.eventId || ""),
                    authorDisplayName: String(item.authorDisplayName || ""),
                    authorDeviceId: String(item.authorDeviceId || "")
                })
                if (maxItems > 0 && result.length >= maxItems) {
                    return result
                }
            }
        }
        return result
    }

    function reactionTotal(reactions) {
        var total = 0
        var source = reactions || {}
        for (var key in source) {
            if (Object.prototype.hasOwnProperty.call(source, key)) {
                total += Number(source[key] || 0)
            }
        }
        return total
    }
}
