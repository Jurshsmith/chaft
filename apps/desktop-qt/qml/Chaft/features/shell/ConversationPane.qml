import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: pane
    required property var root
    property alias channelDetailsPopup: channelHeaderBar.channelDetailsPopup
    property alias composer: composer
    property alias peerEndpointField: syncPopover.peerEndpointField
    property alias setupPanel: setupPanel
    property alias timelineView: timelineView
    property alias searchResultsPane: searchResults

    Layout.fillWidth: true
    Layout.fillHeight: true
    Layout.minimumWidth: 0
    Layout.minimumHeight: 0
    clip: true
    color: Tokens.surfaceBase

    Connections {
        target: chaftController
        function onRuntimeWorkspaceChanged() {
            if (root.demoTourActive && chaftController.hasRuntimeWorkspace) {
                root.exitDemoTour()
            }
        }
    }

    ConfirmDialog {
        id: messageShareDialog
        objectName: "messageShareDialog"
        cancelFirst: true
        onConfirmed: function(contextId) {
            root.confirmMessageShare(JSON.parse(contextId))
        }
    }

    ColumnLayout {
        id: conversationView
        anchors.fill: parent
        visible: root.conversationDestination && !root.searchHasTerms
        spacing: 0

        EmptyWorkspaceView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !root.hasWorkspaceContent
            app: root
        }

        Rectangle {
            visible: root.demoTourActive
            Layout.fillWidth: true
            Layout.preferredHeight: visible
                ? Math.max(44, demoBannerRow.implicitHeight + Tokens.space2 * 2)
                : 0
            clip: true
            color: Tokens.accentSoft

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: Tokens.accentBorder
            }

            RowLayout {
                id: demoBannerRow
                anchors.fill: parent
                anchors.leftMargin: Tokens.space4
                anchors.rightMargin: Tokens.space3
                anchors.topMargin: Tokens.space1
                anchors.bottomMargin: Tokens.space1
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: "Read-only demo"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.Medium
                    wrapMode: Text.WordWrap
                }

                Button {
                    objectName: "demoCreateWorkspace"
                    text: "Create workspace"
                    Accessible.name: "Create workspace from demo"
                    enabled: root.runtimeAccessReady
                    onClicked: root.openWorkspaceEntry("create")
                }

                Button {
                    objectName: "demoJoinWorkspace"
                    text: "Join workspace"
                    Accessible.name: "Join workspace from demo"
                    enabled: root.runtimeAccessReady
                    onClicked: root.openWorkspaceEntry("join")
                }

                Button {
                    text: "Exit demo"
                    Accessible.name: "Exit demo workspace preview"
                    onClicked: root.exitDemoTour()
                }
            }
        }

        ChannelHeaderBar {
            id: channelHeaderBar
            root: pane.root
        }

        SyncStatusPopover {
            id: syncPopover
            root: pane.root
        }

        FirstSyncWaitingBanner {
            root: pane.root
        }

        PrivateRoomHistoryCard {
            recovery: root.privateRoomRecovery
            visible: root.conversationDestination && !root.searchHasTerms
                && root.privateRoomRecovery.showInConversation
        }

        PostCreateOnboardingBanner {
            root: pane.root
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Tokens.space4
            Layout.rightMargin: Tokens.space4
            visible: root.selectedChannelArchived

            Text {
                Layout.fillWidth: true
                text: "Archived room"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
            }

            Button {
                text: "Restore room"
                flat: true
                enabled: root.selectedChannelCanArchive
                onClicked: root.toggleSelectedChannelArchived()
            }
        }

        RowLayout {
            id: messageContextNotice
            Layout.fillWidth: true
            Layout.leftMargin: Tokens.space4
            Layout.rightMargin: Tokens.space4
            readonly property var context: root.timelineMessageContext
            visible: Boolean(context && (context.state !== "opened" || root.timelineWindow.hasMoreAfter))

            Text {
                Layout.fillWidth: true
                text: !messageContextNotice.context ? "" : messageContextNotice.context.state === "loading"
                    ? "Opening earlier conversation…"
                    : messageContextNotice.context.state === "failed"
                        ? "Chaft couldn’t open this message from local history."
                        : "Viewing earlier conversation"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.StaticText
            }

            Button {
                visible: Boolean(messageContextNotice.context && messageContextNotice.context.state === "failed")
                text: "Retry"
                flat: true
                onClicked: root.openTimelineMessageById(messageContextNotice.context.messageId)
            }

            Button {
                visible: Boolean(messageContextNotice.context && messageContextNotice.context.state === "opened")
                text: "Back to latest"
                flat: true
                enabled: root.runtimeWorkReady
                onClicked: root.returnToLatestTimeline()
            }

            Button {
                visible: Boolean(messageContextNotice.context && messageContextNotice.context.state !== "opened")
                text: messageContextNotice.context && messageContextNotice.context.state === "loading" ? "Cancel" : "Dismiss"
                flat: true
                onClicked: root.clearTimelineMessageContext()
            }
        }

        Button {
            Layout.alignment: Qt.AlignHCenter
            visible: root.hasWorkspaceContent
                && root.runtimeWorkReady
                && !root.runtimeSearchReady
                && Boolean(root.timelineWindow.hasMoreBefore)
            enabled: !root.workspaceOperationInFlight
            text: "Load older"
            onClicked: {
                timelineView.prepareForPrepend()
                var loaded = root.selectedChannelTimelineReady
                    ? chaftController.loadOlderChannelTimeline(root.selectedChannel.channelId)
                    : chaftController.loadOlderTimeline()
                if (!loaded) {
                    timelineView.cancelPrepend()
                }
            }
        }

        TimelineView {
            id: timelineView
            visible: root.hasWorkspaceContent
            Layout.fillWidth: true
            Layout.fillHeight: true
            timelineModel: root.visibleSelectedTimeline
            workspaceId: root.currentWorkspaceId()
            conversationLabel: root.selectedChannelDirectMessage
                ? "Messages with " + root.selectedChannelDisplayName
                : "Messages in " + root.selectedChannelDisplayName
            recentMessageSharing: chaftController.recentMessageSharing || ({})
            emptyText: root.selectedTimelineEmptyText()
            actionsEnabled: root.runtimeWorkReady
                && !root.composerOperationPending
            attachmentFetchStatus: function(messageId, selector) {
                return root.attachmentFetchState(messageId, selector)
            }
            supportsAttachmentPreview: function(attachment) {
                return root.supportsAttachmentPreview(attachment)
            }
            onAttachmentPreviewRequested: function(messageId, attachment) {
                root.showAttachmentPreview(messageId, attachment)
            }
            historyRepairEnabled: root.runtimeWorkReady && !root.privateRoomRecovery.roomSelected
                && !root.workspaceOperationInFlight
                && root.preferredSyncPeerEndpoint().length > 0
            historyRepairHasAddress: root.preferredSyncPeerEndpoint().length > 0
            historyRepairBusy: chaftController.syncInFlight
            openReactionPickerOnLoad: String(chaftController.smokeUiState || "") === "reaction-picker"
            selectedItemKey: root.inspectorItemKey
            pendingDeleteMessageIds: root.pendingDeleteIds
            deleteErrors: root.messageDeleteErrors
            onItemSelected: function(item) {
                root.selectInspectorItem(item)
            }
            onReactionRequested: function(messageId, reaction) {
                chaftController.addReaction(messageId, reaction)
            }
            onReactionRemoveRequested: function(messageId, reaction) {
                chaftController.removeReaction(messageId, reaction)
            }
            onReactionDetailsRequested: function(item, reaction, source) {
                root.openMessageReactionDetails(item, reaction, source)
            }
            onReplyRequested: function(item) {
                root.beginReplyMessage(item)
            }
            onReplyParentRequested: function(messageId) {
                root.openTimelineMessageById(messageId)
            }
            onThreadRequested: function(item) {
                root.selectInspectorItem(item)
            }
            onEditRequested: function(messageId, body) {
                root.beginEditMessage(messageId, body)
            }
            onDeleteRequested: function(messageId) {
                root.queueMessageDelete(messageId)
            }
            onExternalLinkRequested: function(link) {
                root.requestExternalLink(link)
            }
            onAttachmentSaveRequested: function(messageId, attachmentSelector, displayName) {
                root.openSaveAttachmentDialog(messageId, {
                    attachmentId: attachmentSelector, displayName: displayName
                })
            }
            onAttachmentFetchRequested: function(messageId, attachment) {
                root.fetchAttachment(messageId, attachment)
            }
            onProofPublishRequested: function(eventId) {
                var target = root.messageShareTarget(eventId)
                if (!target) {
                    return
                }
                messageShareDialog.ask(
                    "Share message with a peer?",
                    "Recipient\n" + target.label + "\n" + target.endpoint
                        + "\n\nChaft will send this message and any available attachments, "
                        + "along with the workspace trust record the device needs to verify it.",
                    "Share message", JSON.stringify(target), false)
            }
            onMessageReferenceCopyRequested: function(eventId) {
                root.copyTextToClipboard(eventId, "message reference")
            }
            onHistoryRepairRequested: {
                root.repairHistoryFromPeer()
            }
            onCryptoBadgeRequested: function (title, message) {
                root.showInfo(title, message)
            }
        }

        RowLayout {
            id: sendIssueNotice
            objectName: "composerSendIssueNotice"
            Layout.fillWidth: true
            Layout.leftMargin: Tokens.space4
            Layout.rightMargin: Tokens.space4
            readonly property var issue: root.selectedSendIssue
            visible: Boolean(issue) && root.hasWorkspaceContent

            Text {
                id: sendIssueLabel
                Layout.fillWidth: true
                text: sendIssueNotice.issue ? sendIssueNotice.issue.text : ""
                color: Tokens.dangerText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage
                onTextChanged: {
                    if (sendIssueLabel.text.length > 0 && sendIssueNotice.visible) {
                        Accessible.announce(sendIssueLabel.text, Accessible.Assertive)
                    }
                }
            }

            Button {
                visible: Boolean(sendIssueNotice.issue && sendIssueNotice.issue.keyPending)
                enabled: root.runtimeWorkReady
                flat: true
                text: "Check for key"
                onClicked: root.checkSelectedPrivateRoomKey()
            }

            Button {
                flat: true
                text: "Dismiss"
                onClicked: root.dismissSelectedSendIssue()
            }
        }

        ComposerBar {
            id: composer
            visible: root.hasWorkspaceContent
            Layout.fillWidth: true
            channelName: root.selectedChannelDisplayName
            directMessage: root.selectedChannelDirectMessage
            editMode: root.editingMessageId.length > 0
            editOriginalText: String(root.editingTarget.originalText || "")
            editTargetLabel: root.editingMessageId.length > 0
                ? root.compactInlineText(root.editingTarget.originalText, "Message")
                : ""
            pausedEditLabel: root.pausedMessageEdit
                ? root.compactInlineText(root.pausedMessageEdit.originalText, "Message")
                : ""
            editSavePending: root.pendingComposerOperationKind === "edit"
            replyMode: root.replyTargetMessageId.length > 0
            replyLabel: root.replyTargetMessageId.length > 0
                ? root.replyTargetLabel(root.replyTarget)
                : ""
            replyAvatarId: String(root.replyTarget.authorAvatarId || "")
            replyWorkspaceId: root.currentWorkspaceId()
            replyIdentityId: String(root.replyTarget.authorDeviceId || "")
            replyDisplayName: root.itemAuthorLabel(root.replyTarget)
            attachmentDraftContext: root.selectedComposerDraftKey()
            draftSaveFailed: root.composerDraftSaveFailed
            inspectAttachmentFile: function(url) {
                return chaftController.inspectAttachmentDraftFile(url)
            }
            operationPending: root.composerOperationPending
            enabled: root.conversationDestination && root.runtimeWorkReady
                && root.selectedChannelKey.length > 0 && chaftController.composerDraftStoreChecked
            blockedReason: root.selectedChannelKeyPending
                ? "Waiting for access to this private room. Your draft stays on this device."
                : ""
            blockedActionLabel: root.selectedChannelKeyPending && root.selectedChannelDirectMessage
                ? "Check for access"
                : ""
            onBlockedActionRequested: root.checkSelectedPrivateRoomKey()
            onAttachmentDraftsChanged: root.scheduleComposerDraftPersist()
            onRetryDraftSaveRequested: root.persistComposerDrafts()
            onResumeEditRequested: root.resumeMessageEdit()
            onDraftChanged: function(text) {
                if (!root.suppressComposerDraftSave) {
                    root.saveSelectedDraftText(text)
                }
            }
            onSendRequested: function(text) {
                if (root.composerOperationPending) {
                    return
                }
                var workspaceId = root.currentWorkspaceId()
                var channelId = root.selectedChannelKey
                var replyToMessageId = root.replyTargetMessageId
                var files = composer.stagedAttachmentPaths.slice()
                if (files.length > 0) {
                    if (replyToMessageId.length > 0
                            && String(root.replyTarget.channelId || "") !== channelId) {
                        composer.attachmentSendError = "Choose a reply in this conversation."
                        return
                    }
                    composer.attachmentSendError = ""
                    if (root.beginComposerOperation(
                            "attachment", workspaceId, channelId, replyToMessageId,
                            "", text, files)
                            && !chaftController.sendAttachments(
                                workspaceId, channelId, replyToMessageId, text, files)) {
                        root.clearPendingComposerOperation()
                        composer.attachmentSendError = root.friendlyComposerFailure(
                            chaftController.syncStatus, "Files were not sent. Try again.")
                    }
                    return
                }
                var sent = root.replyTargetMessageId.length > 0
                    ? chaftController.sendMessageReply(
                        channelId,
                        replyToMessageId,
                        text
                    )
                    : chaftController.sendMessage(channelId, text)
                if (sent) {
                    root.beginComposerOperation(
                        "message",
                        workspaceId,
                        channelId,
                        replyToMessageId,
                        "",
                        text,
                        "")
                }
            }
            onAttachRequested: {
                root.attachmentDialog.pendingDraftContext = composer.attachmentDraftContext
                root.attachmentDialog.open()
            }
            onSaveEditRequested: function(text) {
                if (root.composerOperationPending) {
                    return
                }
                var target = root.editingTarget
                if (target.workspaceId !== root.currentWorkspaceId()
                        || target.channelId !== root.selectedChannelKey) {
                    return
                }
                root.saveMessageEditDraft(target, text)
                if (!root.beginComposerOperation("edit", target.workspaceId,
                        target.channelId, "", target.messageId, text, [])) {
                    return
                }
                if (!chaftController.editMessage(target.messageId, text)) {
                    root.clearPendingComposerOperation()
                    root.toastHost.show("error", root.friendlyComposerFailure(
                        chaftController.syncStatus, "Couldn’t save the edit. Try again."))
                    return
                }
                root.leaveMessageEditor(true)
            }
            onCancelEditRequested: root.cancelEditMessage()
            onCancelReplyRequested: {
                if (!root.composerOperationPending || root.pendingComposerOperationKind === "edit") {
                    root.cancelReplyMessage()
                }
            }
        }
    }

    WorkspaceSearchPane {
        id: searchResults
        anchors.fill: parent
        visible: root.conversationDestination && root.searchHasTerms
        app: pane.root
    }

    SettingsView {
        id: setupPanel
        anchors.fill: parent
        visible: root.settingsDestination
            || (root.peopleAccessDestination && chaftController.hasRuntimeWorkspace)
        app: root
        destination: root.mainDestination
        category: root.settingsCategory
        onCloseRequested: root.closeMainDestination(true)
        onCategoryRequested: function(categoryId) {
            root.openSettings(categoryId)
        }
        onPeopleAccessRequested: function(focusInvite) {
            root.openPeopleAccess(focusInvite)
        }
    }
}
