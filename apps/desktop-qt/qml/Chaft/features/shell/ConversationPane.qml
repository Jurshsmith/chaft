import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: pane
    required property var root
    property alias channelDetailsPopup: channelHeaderBar.channelDetailsPopup
    property alias draftsSharingDialog: draftsSharingDialog
    property alias composer: composer
    property alias peerEndpointField: syncPopover.peerEndpointField
    property alias setupPanel: setupPanel
    property alias timelineView: timelineView
    property alias searchResultsPane: searchResults
    property var pendingDraftEdit: null
    readonly property bool olderTimelineSlice: root.selectedChannelTimelineReady
        && Boolean(root.timelineWindow.hasMoreAfter)
    property int newerPagePreviousCount: -1
    property bool newerPageFailed: false
    property bool latestHistoryFailed: false
    property bool olderHistoryFailed: false
    property int olderHistoryStart: -1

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
        function onWorkspaceMemberSearchFinished(workspaceId, requestToken, page) {
            composer.teammateSuggestions.finishSearch(workspaceId, requestToken, page)
        }
        function onLatestRoomHistoryFailed(workspaceId, channelId) {
            if (workspaceId === root.currentWorkspaceId() && channelId === root.selectedChannelId) {
                pane.latestHistoryFailed = true
            }
        }
        function onTimelineLoadInFlightChanged() {
            if (!chaftController.timelineLoadInFlight && pane.olderHistoryStart >= 0) {
                pane.olderHistoryFailed = Number(root.timelineWindow.startIndex || 0) >= pane.olderHistoryStart
                pane.olderHistoryStart = -1
                if (pane.olderHistoryFailed) timelineView.cancelPrepend()
            }
            if (!chaftController.timelineLoadInFlight && pane.newerPagePreviousCount >= 0) {
                pane.newerPageFailed = pane.olderTimelineSlice
                    && Number(pane.root.timelineWindow.itemCount) <= pane.newerPagePreviousCount
                pane.newerPagePreviousCount = -1
            }
        }
    }

    Connections {
        target: pane.root
        function onSelectedChannelIdChanged() {
            pane.newerPagePreviousCount = -1
            pane.newerPageFailed = false
            pane.resetHistoryFailure()
            if (pane.pendingDraftEdit
                    && pane.pendingDraftEdit.channelId !== pane.root.selectedChannelId) {
                pane.pendingDraftEdit = null
            }
        }
        function onSelectedChannelKeyChanged() { pane.resumeDraftEdit() }
        function onSelectedChannelTimelineReadyChanged() {
            if (root.selectedChannelTimelineReady) pane.latestHistoryFailed = false
        }
    }

    function resetHistoryFailure() {
        latestHistoryFailed = false
        olderHistoryFailed = false
        olderHistoryStart = -1
    }

    function loadOlderHistory() {
        olderHistoryFailed = false
        olderHistoryStart = Number(root.timelineWindow.startIndex || 0)
        timelineView.prepareForPrepend()
        var loaded = root.selectedChannelTimelineReady
            ? chaftController.loadOlderChannelTimeline(root.selectedChannel.channelId)
            : chaftController.loadOlderTimeline()
        if (!loaded) {
            olderHistoryStart = -1
            olderHistoryFailed = true
            timelineView.cancelPrepend()
        }
    }

    function localRoomName(channelId) {
        return pane.root.hasChannelId(channelId)
            ? pane.root.channelDisplayName(pane.root.channelById(channelId))
            : "Room"
    }

    function localDraftRows() {
        const workspaceId = pane.root.currentWorkspaceId()
        const prefix = workspaceId + "::"
        const rows = []
        const text = pane.root.composerDrafts
        const replies = pane.root.composerReplyDrafts
        const files = composer.attachmentDrafts
        const roomKeys = new Set(Object.keys(text).concat(Object.keys(replies), Object.keys(files)))
        for (const key of roomKeys) {
            if (!key.startsWith(prefix)) {
                continue
            }
            const channelId = key.slice(prefix.length)
            const details = []
            const fileCount = (files[key] || []).length
            if (String(text[key] || "").trim().length > 0) {
                details.push(fileCount > 0 ? "Caption" : "Message")
            }
            if (replies[key]) {
                details.push("Reply")
            }
            if (fileCount > 0) {
                details.push(fileCount === 1 ? "1 file" : fileCount + " files")
            }
            if (channelId.length > 0 && details.length > 0) {
                rows.push({
                    workspaceId: workspaceId, channelId: channelId, kind: "compose",
                    title: pane.localRoomName(channelId), detail: details.join(" · "), action: "Resume"
                })
            }
        }
        for (const draft of Object.values(pane.root.composerEditDrafts)) {
            if (draft.workspaceId === workspaceId) {
                rows.push({
                    workspaceId: workspaceId, channelId: draft.channelId, messageId: draft.messageId,
                    kind: "edit", title: pane.localRoomName(draft.channelId),
                    detail: "Unsaved edit", action: "Resume"
                })
            }
        }
        const threadPrefix = JSON.stringify([workspaceId]).slice(0, -1) + ","
        const timeline = pane.root.timeline
        for (const [key, draft] of Object.entries(pane.root.composerThreadDrafts)) {
            if (!draft || !key.startsWith(threadPrefix)) {
                continue
            }
            const messageId = JSON.parse(key)[1]
            const target = !draft.channelId
                ? timeline.find(function(item) { return item.messageId === messageId }) : null
            const channelId = String(draft.channelId || (target && target.channelId) || "")
            rows.push({
                workspaceId: workspaceId, kind: "thread", channelId: channelId, messageId: messageId,
                title: channelId.length > 0 ? pane.localRoomName(channelId) : "Thread",
                detail: channelId.length > 0 ? "Thread reply" : "Open the original thread to resume this reply",
                action: channelId.length > 0 ? "Resume" : ""
            })
        }
        return rows.sort(function(a, b) { return a.title.localeCompare(b.title) })
    }

    function localSharingRows() {
        const deviceId = String(chaftController.deviceId || "")
        const workspaceId = pane.root.currentWorkspaceId()
        const authoredRows = pane.root.timeline.filter(function(item) {
            return item.authorDeviceId === deviceId
        })
        const itemsByEvent = new Map(authoredRows.map(function(item) { return [item.eventId, item] }))
        const itemsByMessage = new Map(authoredRows.map(function(item) { return [item.messageId, item] }))
        const receipts = chaftController.recentMessageSharing || ({})
        const rows = []
        for (const eventId of Object.keys(receipts)) {
            const receipt = receipts[eventId]
            if (receipt.workspaceId !== workspaceId || deviceId.length === 0
                    || (receipt.authorDeviceId && receipt.authorDeviceId !== deviceId)) {
                continue
            }
            const target = itemsByEvent.get(eventId) || itemsByMessage.get(receipt.messageId)
            if (!receipt.authorDeviceId && !target) {
                continue
            }
            if (target && (target.deleted || eventId !== (target.editEventId || target.eventId))) {
                continue
            }
            const channelId = String(receipt.channelId || (target && target.channelId) || "")
            const messageId = String(receipt.messageId || (target && target.messageId) || "")
            const status = receipt.sharedWithPeer ? "Shared with a peer"
                : (Qt.platform.os === "osx" ? "Saved on this Mac" : "Saved on this device")
            const file = target && (target.attachments || [])[0]
            const roomName = pane.localRoomName(channelId)
            const title = file ? String(file.displayName || "File")
                : pane.root.compactInlineText(target && target.body, "Message " + messageId.slice(-6))
            rows.push({
                workspaceId: workspaceId, kind: "sharing", channelId: channelId, messageId: messageId,
                title: title,
                detail: (receipt.isEdit ? "Edit · " : "") + status + " · " + roomName + " · "
                    + new Date(receipt.savedAtMs).toLocaleString(Qt.locale(), Locale.ShortFormat),
                action: channelId.length > 0 && messageId.length > 0 ? "Open message" : "",
                savedAtMs: receipt.savedAtMs
            })
        }
        return rows.sort(function(a, b) { return b.savedAtMs - a.savedAtMs })
    }

    function resumeDraftEdit() {
        const row = pane.pendingDraftEdit
        if (row && row.workspaceId === pane.root.currentWorkspaceId()
                && row.channelId === pane.root.selectedChannelKey && pane.root.runtimeWorkReady) {
            pane.pendingDraftEdit = null
            const key = pane.root.messageEditDraftKey(row.workspaceId, row.channelId, row.messageId)
            const draft = pane.root.composerEditDrafts[key]
            if (draft) {
                pane.root.beginEditMessage(draft.messageId, draft.originalText)
            }
        }
    }

    DraftsSharingDialog {
        id: draftsSharingDialog
        workspaceId: pane.root.currentWorkspaceId()
        available: pane.root.runtimeWorkReady && chaftController.composerDraftStoreChecked
        draftSaveFailed: pane.root.composerDraftSaveFailed
        draftRows: visible ? pane.localDraftRows() : []
        sharingRows: visible ? pane.localSharingRows() : []
        onWorkspaceIdChanged: pane.pendingDraftEdit = null
        onAvailableChanged: {
            if (!available) {
                pane.pendingDraftEdit = null
            }
        }
        onRowRequested: function(row) {
            if (!available || row.workspaceId !== workspaceId || row.channelId.length === 0) {
                return
            }
            if (pane.root.composerOperationPending || !pane.root.selectChannelId(
                    row.channelId, row.kind === "compose")) {
                actionError = pane.root.composerOperationPending
                    ? "Wait for the current message operation to finish."
                    : "This room is unavailable on this device."
                return
            }
            close()
            if (row.kind === "edit") {
                pane.pendingDraftEdit = row
                pane.resumeDraftEdit()
            } else if (row.kind === "sharing" || row.kind === "thread") {
                pane.root.openTimelineMessageById(row.messageId)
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

    Rectangle {
        id: notificationContinuation
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        readonly property var navigation: pane.root.notificationNavigation
        readonly property var target: navigation.notificationTargets[0] || null
        visible: target !== null
        height: visible ? notificationContinuationRow.implicitHeight + Tokens.space2 * 2 : 0
        color: Tokens.surfaceRaised

        RowLayout {
            id: notificationContinuationRow
            anchors.fill: parent
            anchors.margins: Tokens.space2
            spacing: Tokens.space2
            Text {
                Layout.fillWidth: true
                text: notificationContinuation.navigation.notificationStatusText(notificationContinuation.target)
                textFormat: Text.PlainText
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.StatusBar
                Accessible.name: text
            }
            Button {
                visible: notificationContinuation.target && notificationContinuation.target.status !== "deleted"
                enabled: !notificationContinuation.navigation.openingNotification
                    && (chaftController.runtimeUnlockRequired || root.canOpenNotificationTarget())
                text: chaftController.runtimeUnlockRequired ? "Unlock workspace" : "Open message"
                onClicked: notificationContinuation.navigation.resumeNotification(notificationContinuation.target)
            }
            Button {
                flat: true
                text: "Dismiss"
                onClicked: notificationContinuation.navigation.dismissNotification(notificationContinuation.target)
            }
        }
    }

    ColumnLayout {
        id: conversationView
        anchors.fill: parent
        anchors.topMargin: notificationContinuation.height
        visible: root.conversationDestination && !root.searchHasTerms
        spacing: 0

        UpdatePolicyBanner {
            id: updatePolicyBanner
            updater: typeof updateController === "undefined" ? null : updateController
            Layout.margins: Tokens.space2
            onOpenUpdatesRequested: root.openSoftwareUpdates(false)
            onCopyCommandRequested: function(command) {
                root.copyTextToClipboard(command, "Homebrew upgrade command")
            }
        }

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

        Repeater {
            model: root.workspaceStatus.selectedRoomMembershipChanges.filter(function(change) {
                return change.leaving
            })
            delegate: RowLayout {
                id: leaveRoomStatus
                required property var modelData
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth: true
                    text: root.workspaceStatus.roomMembershipMessage(leaveRoomStatus.modelData)
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: leaveRoomStatus.modelData.outcome === "failed" ? Tokens.warningText : Tokens.textMuted
                    Accessible.role: Accessible.AlertMessage
                    Accessible.name: text
                }
                Button {
                    visible: leaveRoomStatus.modelData.outcome === "failed"
                    enabled: root.selectedChannelCanLeave
                    text: "Try leaving again"
                    onClicked: root.confirmLeaveSelectedPrivateRoom()
                }
            }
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
            visible: pane.olderTimelineSlice || Boolean(context && context.state !== "opened")

            Text {
                Layout.fillWidth: true
                text: !messageContextNotice.context ? "Viewing earlier messages"
                    : messageContextNotice.context.state === "loading"
                    ? "Opening earlier conversation…"
                    : messageContextNotice.context.state === "failed"
                        ? "Chaft couldn’t open this message from local history."
                        : "Viewing earlier messages"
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
                visible: Boolean(messageContextNotice.context && messageContextNotice.context.state !== "opened")
                text: messageContextNotice.context && messageContextNotice.context.state === "loading" ? "Cancel" : "Dismiss"
                flat: true
                onClicked: root.clearTimelineMessageContext()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Tokens.space4
            Layout.rightMargin: Tokens.space4
            visible: root.runtimeWorkReady && (pane.latestHistoryFailed || pane.olderHistoryFailed)

            Text {
                Layout.fillWidth: true
                text: pane.latestHistoryFailed
                    ? "Couldn’t load this room’s history." : "Couldn’t load older messages."
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage
            }

            Button {
                text: "Retry"
                flat: true
                enabled: !root.workspaceOperationInFlight && !chaftController.timelineLoadInFlight
                onClicked: {
                    if (pane.latestHistoryFailed) {
                        pane.latestHistoryFailed = false
                        if (!chaftController.loadChannelTimelineLatest(root.selectedChannelId)) {
                            pane.latestHistoryFailed = true
                        }
                    } else {
                        pane.loadOlderHistory()
                    }
                }
            }
        }

        Button {
            Layout.alignment: Qt.AlignHCenter
            visible: root.hasWorkspaceContent && root.runtimeWorkReady && !root.runtimeSearchReady
                && !pane.olderHistoryFailed && Boolean(root.timelineWindow.hasMoreBefore)
            enabled: !root.workspaceOperationInFlight && !chaftController.timelineLoadInFlight
            text: pane.olderHistoryStart >= 0 ? "Loading older messages…" : "Load older"
            onClicked: pane.loadOlderHistory()
        }

        TimelineView {
            id: timelineView
            visible: root.hasWorkspaceContent
            Layout.fillWidth: true
            Layout.fillHeight: true
            timelineModel: root.visibleSelectedTimeline
            workspaceId: root.currentWorkspaceId()
            hasNewerHistory: pane.olderTimelineSlice
            latestRequestAvailable: root.runtimeWorkReady && !chaftController.timelineLoadInFlight
            onLatestRequested: root.returnToLatestTimeline()
            conversationLabel: root.selectedChannelDirectMessage
                ? "Messages with " + root.selectedChannelDisplayName
                : "Messages in " + root.selectedChannelDisplayName
            recentMessageSharing: chaftController.recentMessageSharing || ({})
            emptyText: pane.latestHistoryFailed ? "Room history unavailable"
                : (root.runtimeWorkReady && !root.selectedChannelTimelineReady
                    && root.selectedChannelId.length > 0 ? "Loading room history…" : root.selectedTimelineEmptyText())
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
            Layout.alignment: Qt.AlignHCenter
            visible: pane.olderTimelineSlice && root.runtimeWorkReady

            Text {
                visible: pane.newerPageFailed
                text: "Couldn’t load newer messages."
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeSm
                Accessible.role: Accessible.AlertMessage
            }

            Button {
                objectName: "loadNewerTimelineButton"
                text: pane.newerPagePreviousCount >= 0 ? "Loading newer messages…" : "Load newer"
                flat: true
                enabled: !root.workspaceOperationInFlight
                onClicked: {
                    pane.newerPageFailed = false
                    pane.newerPagePreviousCount = Number(root.timelineWindow.itemCount)
                    if (!chaftController.loadNewerChannelTimeline(root.selectedChannelId)) {
                        pane.newerPagePreviousCount = -1
                        pane.newerPageFailed = true
                    }
                }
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
            showDraftsAndSharing: draftsSharingDialog.available
            attachmentSendAvailable: !root.workspaceOperationInFlight
            teammateLookupEnabled: root.hasChannelId(root.selectedChannelKey)
            teammateSuggestions.workspaceId: root.currentWorkspaceId()
            teammateSuggestions.channelId: root.selectedChannelKey
            teammateSuggestions.ownDeviceId: String(chaftController.deviceId || "")
            teammateSuggestions.localMembers: root.selectedChannelPrivate
                ? root.selectedChannelAccessMembers : root.members
            teammateSuggestions.privateParticipantIds: root.selectedChannelPrivate
                ? root.selectedChannelMemberDeviceIds : null
            teammateSuggestions.searchMembers: function(query, requestToken) {
                return chaftController.searchWorkspaceMembers(query, requestToken)
            }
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
            onDraftsAndSharingRequested: draftsSharingDialog.open()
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
                } else {
                    root.showMessageSendFailure(workspaceId, channelId, chaftController.syncStatus)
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
        anchors.topMargin: notificationContinuation.height
        visible: root.conversationDestination && root.searchHasTerms
        app: pane.root
    }

    SettingsView {
        id: setupPanel
        anchors.fill: parent
        anchors.topMargin: notificationContinuation.height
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
