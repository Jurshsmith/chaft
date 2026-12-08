import QtQuick
import Chaft

Item {
    id: controllerConnections
    required property var root
    visible: false

    function refreshUnreadBadge() {
        chaftController.setDesktopUnreadBadge(root.runtimeWorkReady ? root.totalUnreadCount : 0)
    }

    Component.onCompleted: refreshUnreadBadge()
    Connections {
        target: root
        function onTotalUnreadCountChanged() { controllerConnections.refreshUnreadBadge() }
        function onRuntimeWorkReadyChanged() { controllerConnections.refreshUnreadBadge() }
        function onWorkspaceDeletedChanged() {
            if (root.workspaceDeleted) {
                root.searchQuery = ""
                root.closeMainDestination(false)
            }
        }
    }

    Connections {
        target: chaftController
        function onNotificationSettingsChanged() { controllerConnections.refreshUnreadBadge() }
        function onWorkspaceSnapshotChanged() {
            var channelChanged = root.ensureSelectedChannelInSnapshot()
            if (root.pendingDraftRestoreWorkspaceId.length > 0
                    && root.channels.length > 0
                    && root.currentWorkspaceId() === root.pendingDraftRestoreWorkspaceId) {
                if (!channelChanged) {
                    root.restoreSelectedDraft(false)
                    root.resetTimelineForChannelContext()
                }
                root.pendingDraftRestoreWorkspaceId = ""
            }
            root.handleAccessRequestNotification()
            Qt.callLater(root.notificationNavigation.continueNotificationOpen)
            root.scheduleMarkSelectedChannelRead()
            root.restorePendingEntryDisplayNameFromRequests()
            root.applyPendingEntryDisplayName()
            root.scheduleControllerIdleWork()
            if (root.autoBackupEnabled) {
                root.autoBackupDebounce.restart()
            }
            if (String(chaftController.smokeUiState || "") === "member-roles"
                    && root.memberCount > 1) {
                root.smokeMemberRolesScrollTimer.restart()
            }
            root.applyPendingSmokeSetupRoomAccessSelection()
            root.openPostCreateCheckpointIfReady()
        }
        function onMessageSendFinished(workspaceId, channelId,
                                       replyToMessageId, success, message) {
            root.completePendingMessageSend(
                workspaceId, channelId, replyToMessageId, success, message)
        }
        function onLocalWorkspaceMutationCommitted() {
            root.scheduleImmediatePeerSync()
        }
        function onMessageEditFinished(workspaceId, messageId, success,
                                       message) {
            root.completePendingMessageEdit(
                workspaceId, messageId, success, message)
        }
        function onMessageDeleteFinished(workspaceId, messageId, success, message) {
            root.completeMessageDelete(workspaceId, messageId, success, message)
        }
        function onChannelWriteFinished(operation, workspaceId, _channelId, success, message) {
            if ((operation !== "archive" && operation !== "restore") || workspaceId !== root.currentWorkspaceId()) {
                return
            }
            if (success) {
                root.toastHost.show("success", operation === "archive" ? "Room moved to Archived" : "Room restored")
            } else {
                root.toastHost.show("error", String(message || "Could not update the room. Try again."))
            }
        }
        function onAttachmentSendFinished(workspaceId, channelId,
                                          replyToMessageId, sentPaths, message) {
            root.completePendingAttachmentSend(
                workspaceId, channelId, replyToMessageId, sentPaths, message)
        }
        function onAttachmentSaveFinished(outputPath, success, message) {
            root.showAttachmentSaveResult(outputPath, success, message)
        }
        function onDesktopNotificationActivated(workspaceId, channelId, messageId) {
            root.openNotificationTarget(workspaceId, channelId, messageId)
        }
        function onSelectedWorkspaceChanged() {
            root.hostedRuntimeReconcileDue = true
            root.inspectorItemKey = ""
            root.searchQuery = ""
            root.searchField.text = ""
            root.resetAccessRequestNotificationBaseline()
            root.timelineView.resetToLatestOnNextModel()
            Qt.callLater(function() {
                root.restorePendingEntryDisplayNameFromRequests()
                root.applyPendingEntryDisplayName()
                root.scheduleControllerIdleWork()
                root.openPostCreateCheckpointIfReady()
            })
        }
        function onBackupPeerEndpointsChanged() {
            if (!root.hasAutoBackupTargets) {
                root.autoBackupEnabled = false
            } else if (root.autoBackupEnabled) {
                root.backupConfiguredPeerIfReady()
            }
        }
        function onHostedPeerChanged() {
            root.hostedRuntimeReconcileDue = true
            if (chaftController.peerHosting) {
                root.reconcileHostedRuntimeIfReady()
            }
        }
        function onKeyTransferJsonChanged() {
            if (root.postCreateExportDialog.openRecoverySaveWhenReady
                    && root.postCreateExportDialog.keyKitReady) {
                root.postCreateExportDialog.openRecoverySaveWhenReady = false
                root.openSaveKeyTransferDialog("recovery key backup")
            }
            if (chaftController.keyTransferFromJoinResponseInbox
                    && (root.keyTransferIsInvitePackage()
                        || root.keyTransferIsInviteResponse())) {
                var approval = root.keyTransferObject()
                var requestId = String((approval && approval.requestId) || "").trim()
                if (requestId.length > 0) {
                    Qt.callLater(root.openReceivedApprovalInvite, false, requestId)
                }
            }
        }
        function onAutoBackupEnabledChanged() {
            root.autoBackupEnabled = chaftController.autoBackupEnabled
        }
        function onLastCreatedChannelChanged() {
            var channelId = String(chaftController.lastCreatedChannelId || "")
            if (channelId.length > 0) {
                root.selectChannelId(channelId, true)
            }
        }
        function onSyncInFlightChanged() {
            if (!chaftController.syncInFlight) {
                root.applyPendingEntryDisplayName()
                root.scheduleMarkSelectedChannelRead()
                root.scheduleControllerIdleWork()
                Qt.callLater(function() {
                    root.openPostCreateCheckpointIfReady()
                })
            }
        }
        function onTimelineLoadInFlightChanged() {
            if (!chaftController.timelineLoadInFlight) {
                root.applyPendingEntryDisplayName()
                root.scheduleMarkSelectedChannelRead()
                if (root.controllerIdleWorkPending) {
                    root.scheduleControllerIdleWork()
                }
            }
        }
        function onWorkspaceOperationInFlightChanged() {
            if (!root.workspaceOperationInFlight) {
                root.restorePendingEntryDisplayNameFromRequests()
                root.applyPendingEntryDisplayName()
                root.scheduleMarkSelectedChannelRead()
                root.scheduleControllerIdleWork()
                if (root.immediateSyncPending) {
                    root.immediateSyncDebounce.restart()
                }
            }
        }
        function onPrivateRoomHistoryCheckFinished(workspaceId, channelId, outcome, receivedEventIds) {
            root.privateRoomRecovery.finishFetch(workspaceId, channelId, outcome, receivedEventIds)
        }
        function onWorkspaceHistoryCheckFinished(workspaceId, outcome, receivedBlobHashes) {
            root.handleFirstHistoryCheckFinished(workspaceId, outcome)
            root.finishAttachmentFetch(workspaceId, outcome, receivedBlobHashes)
        }
        function onWorkspaceCredentialImportFinished(source, workspaceId,
                                                     success, message, bootstrapRoutes, errorCode, profileReceipt) {
            root.handleWorkspaceCredentialImportFinished(
                source, workspaceId, success, message, bootstrapRoutes, errorCode, profileReceipt)
        }
        function onDeviceProfileUpdateFinished(workspaceId, displayName,
                                               success, message) {
            root.handleDeviceProfileUpdateFinished(
                workspaceId, displayName, success, message)
            root.scheduleMarkSelectedChannelRead()
            Qt.callLater(function() {
                root.openPostCreateCheckpointIfReady()
            })
        }
        function onWorkspaceCreateFinished(workspaceId, success, selected,
                                           message) {
            root.handleWorkspaceCreateFinished(
                workspaceId, success, selected, message)
        }
        function onWorkspaceExportFinished(success, outputPath, message) {
            var closeWhenFinished = root.closeAfterWorkspaceExport
            var job = chaftController.workspaceExportJob || ({})
            var workspaceId = String(job.workspaceId || "")
            var workspaceName = String(job.workspaceName || "").trim()
            var actionId = success
                ? "open-workspace-export-folder:"
                    + encodeURIComponent(String(outputPath || ""))
                : "review-workspace-export:"
                    + encodeURIComponent(workspaceId)
            var failureMessage = workspaceName.length > 0
                ? "Couldn’t export “" + workspaceName + "”"
                : "Workspace export failed"
            if (!success && String(message || "").length > 0) {
                failureMessage += ": " + String(message)
            }
            root.closeAfterWorkspaceExport = false
            var closingToast = root.toastHost.entries.find(function (entry) {
                return entry.actionId === "keep-open-during-workspace-export"
            })
            if (closingToast) {
                root.toastHost.dismiss(closingToast.toastId)
            }
            if (!closeWhenFinished || !success) {
                root.toastHost.show(
                    success ? "success" : "warning",
                    success
                        ? String(message || "Workspace export saved")
                        : failureMessage,
                    success ? "Open folder" : "Review",
                    actionId,
                    success ? 6500 : 8000)
            } else {
                Qt.callLater(function() {
                    root.close()
                })
            }
        }
        function onPendingJoinRequestsChanged() {
            root.restorePendingEntryDisplayNameFromRequests()
            root.applyPendingEntryDisplayName()
            var key = root.pendingAccessRequestSentUnpersistedKey
            if (key.length === 0) {
                return
            }
            var requests = chaftController.pendingJoinRequests || ({})
            if (!Object.prototype.hasOwnProperty.call(requests, key)) {
                root.pendingAccessRequestSentUnpersistedKey = ""
                return
            }
            var status = String((requests[key] || {}).status || "").trim()
            if (status !== "ready_to_send" && status !== "sending") {
                root.pendingAccessRequestSentUnpersistedKey = ""
            }
        }
        function onJoinRequestOutboxDelivered(workspaceId, requestId) {
            var row = root.pendingAccessRequestRowByRequestId(requestId)
            if (!row.peerShareableHandoff || row.autoJoin !== true
                    || row.workspaceId !== workspaceId
                    || (row.status !== "ready_to_send" && row.status !== "send_failed"
                        && row.status !== "sent_unpersisted")) {
                return
            }
            if (!root.updatePendingAccessRequestStatus(row, "sent", "")) {
                return
            }
            var dialog = root.workspaceEntryDialog
            if (dialog.visible && dialog.joinRequestPreparedRequestId === requestId
                    && dialog.joinRequestPreparedAction === "send-failed") {
                dialog.joinRequestDirectSubmitError = ""
                dialog.joinRequestPreparedAction = "sent"
            }
        }
        function onJoinRequestDirectSubmitCompleted(requestId, success, message) {
            if (root.pendingAccessRequestSendingKey.length === 0) {
                return
            }
            var row = root.pendingAccessRequestRowByKey(root.pendingAccessRequestSendingKey)
            if (String(row.requestId || "").trim()
                    !== String(requestId || "").trim()) {
                return
            }
            var deliveryLabel = String(row.deliveryLabel || "the workspace admin")
            var secureClaim = String(row.sourceType || "").trim()
                === "invite_claim"
            row.key = root.pendingAccessRequestSendingKey
            root.pendingAccessRequestSendingKey = ""
            if (row.isTerminalStatus || row.status === "unverified_response") {
                return
            }
            var statusSaved = root.updatePendingAccessRequestStatus(
                row,
                success ? "sent" : "send_failed",
                success ? "" : String(message || ""))
            if (success && !statusSaved) {
                root.pendingAccessRequestSentUnpersistedKey = row.key
                root.toastHost.show(
                    "warning",
                    "Request sent, but its status could not be saved. Restore disk access; Chaft will keep checking for the response.",
                    "",
                    "",
                    8000)
                return
            }
            var toastMessage = success
                ? (secureClaim
                    ? "Join request sent to " + deliveryLabel
                        + ". Chaft will check for encrypted access."
                    : "Request sent to " + deliveryLabel
                        + ". Wait for their invite after approval.")
                : (secureClaim
                    ? "Join request not sent. Copy or save it, or try again when "
                        + deliveryLabel + " is reachable."
                    : "Request not sent. Copy the request link or try again when "
                        + deliveryLabel + " is reachable.")
            root.toastHost.show(
                success ? "success" : "warning",
                toastMessage,
                "",
                "",
                success ? 4500 : 6000)
        }
        function onComposerDraftsChanged() {
            if (!chaftController.composerDraftStoreChecked) {
                return
            }
            if (!chaftController.composerDraftStoreAvailable) {
                root.toastHost.show("warning", "Saved drafts couldn’t be opened. New changes stay here while Chaft is open.")
                return
            }
            root.loadPersistedComposerDrafts()
        }
        function onRuntimeUnlockChanged() {
            if (chaftController.runtimeUnlockRequired) {
                root.runtimeUnlockDismissed = false
            }
            if (!root.runtimeAccessReady) {
                root.clearComposerDraftView()
                root.inspectorItemKey = ""
                root.replyTarget = ({})
                root.editingTarget = ({})
                root.searchQuery = ""
                root.suppressComposerDraftSave = true
                root.composer.clearDraft()
                root.suppressComposerDraftSave = false
                root.attachmentDialog.pendingDraftContext = ""
                root.attachmentDialog.close()
            }
        }
    }

    Connections {
        target: root.timelineView
        function onContentYChanged() {
            root.scheduleMarkSelectedChannelRead()
        }
        function onMovementEnded() {
            root.scheduleMarkSelectedChannelRead()
        }
    }
}
