import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: panel
    required property var root
    property Flickable replyViewport: null

    Layout.fillWidth: true
    spacing: Tokens.space3

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: inspectorCardContent.implicitHeight + 20
        visible: panel.root.timelineItemKey(panel.root.inspectorItem).length > 0
        radius: Tokens.radiusSm
        color: Tokens.surfaceBase
        border.width: 1
        border.color: Tokens.borderSubtle

        ColumnLayout {
            id: inspectorCardContent
            anchors.fill: parent
            anchors.margins: 10
            spacing: 8

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                AvatarMark {
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                    warning: panel.root.inspectorItem.kind === "missing_history_gap"
                        || panel.root.inspectorItem.kind === "invalid_signature"
                    avatarId: String(panel.root.inspectorItem.authorAvatarId || "")
                    workspaceId: panel.root.currentWorkspaceId()
                    identityId: String(panel.root.inspectorItem.authorDeviceId || "")
                    displayName: panel.root.itemAuthorLabel(panel.root.inspectorItem)
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Text {
                        Layout.fillWidth: true
                        text: panel.root.inspectorItem.kind === "missing_history_gap"
                            ? "History missing"
                            : panel.root.inspectorItem.kind === "invalid_signature"
                                ? "Security check failed"
                                : panel.root.itemAuthorLabel(panel.root.inspectorItem)
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }

                    Text {
                        Layout.fillWidth: true
                        text: panel.root.timelineKindLabel(panel.root.inspectorItem)
                        color: (panel.root.inspectorItem.kind === "missing_history_gap"
                            || panel.root.inspectorItem.kind === "invalid_signature")
                            ? Tokens.warningText
                            : Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                text: panel.root.inspectorItem.body || ""
                color: (panel.root.inspectorItem.kind === "missing_history_gap"
                    || panel.root.inspectorItem.kind === "invalid_signature")
                    ? Tokens.warningText
                    : Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.Wrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    text: panel.root.inspectorItem.bodyTruncated ? "Copy preview" : "Copy text"
                    Layout.fillWidth: true
                    enabled: panel.root.inspectorBodyCopyText().length > 0
                    onClicked: panel.root.copyInspectorBody()
                }

                Button {
                    text: panel.root.inspectorDetailsOpen ? "Hide details" : "Details"
                    flat: true
                    onClicked: panel.root.inspectorDetailsOpen = !panel.root.inspectorDetailsOpen
                }
            }

            Button {
                id: inspectorReactionDetailsButton
                objectName: "inspectorReactionDetailsButton"
                visible: panel.root.reactionDistinctCountForItem(panel.root.inspectorItem) > 0
                    && !panel.root.inspectorItem.deleted
                text: "See reactions"
                onClicked: panel.root.openMessageReactionDetails(
                    panel.root.inspectorItem, "", inspectorReactionDetailsButton)
            }

            GridLayout {
                Layout.fillWidth: true
                visible: panel.root.inspectorDetailsOpen
                columns: 2
                columnSpacing: 10
                rowSpacing: 4

                Text {
                    text: "Support ID"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                }

                Text {
                    Layout.fillWidth: true
                    text: String(panel.root.inspectorItem.eventId || "")
                    color: Tokens.textMuted
                    font.family: Tokens.fontMono
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideMiddle
                }

                Text {
                    visible: String(panel.root.inspectorItem.messageId || "").length > 0
                    text: "Message ID"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                }

                Text {
                    Layout.fillWidth: true
                    visible: String(panel.root.inspectorItem.messageId || "").length > 0
                    text: String(panel.root.inspectorItem.messageId || "")
                    color: Tokens.textMuted
                    font.family: Tokens.fontMono
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideMiddle
                }

                Text {
                    text: "Files"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                }

                Text {
                    Layout.fillWidth: true
                    text: String((panel.root.inspectorItem.attachments || []).length)
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                }

                Text {
                    text: "Reaction kinds"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                }

                Text {
                    Layout.fillWidth: true
                    text: String(panel.root.reactionDistinctCountForItem(panel.root.inspectorItem))
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                }
            }

            RowLayout {
                visible: panel.root.inspectorDetailsOpen
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    text: "Copy support ID"
                    Layout.fillWidth: true
                    enabled: String(panel.root.inspectorItem.eventId || "").length > 0
                    onClicked: panel.root.copyInspectorEventId()
                }

                Button {
                    text: "Copy message ID"
                    Layout.fillWidth: true
                    visible: String(panel.root.inspectorItem.messageId || "").length > 0
                    enabled: String(panel.root.inspectorItem.messageId || "").length > 0
                    onClicked: panel.root.copyInspectorMessageId()
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: panel.root.inspectorAttachmentCount > 0
                spacing: 6

                Repeater {
                    model: panel.root.inspectorAttachmentPreviews

                    delegate: AttachmentRow {
                        Layout.fillWidth: true
                        attachment: modelData
                        detailText: panel.root.attachmentDetailLabel(modelData)
                        messageId: String(panel.root.inspectorItem.messageId || "")
                        selector: panel.root.attachmentSelectorFor(modelData)
                        runtimeReady: panel.root.runtimeWorkReady
                        fetchState: panel.root.attachmentFetchState(messageId, selector)
                        previewAvailable: panel.root.supportsAttachmentPreview(modelData)
                        onPreviewRequested: function(messageId, attachment) {
                            panel.root.showAttachmentPreview(messageId, attachment)
                        }
                        onSaveRequested: function(messageId, attachment) {
                            panel.root.openSaveAttachmentDialog(messageId, attachment)
                        }
                        onFetchRequested: function(messageId, attachment) {
                            panel.root.fetchAttachment(messageId, attachment)
                        }
                        onCopyRequested: function(attachment) {
                            panel.root.copyAttachmentSelector(attachment)
                        }
                        onJumpToMessageRequested: function(messageId) {
                            panel.root.openTimelineMessageById(messageId)
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: panel.root.inspectorAttachmentOverflowLabel.length > 0
                    text: panel.root.inspectorAttachmentOverflowLabel
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideRight
                }
            }
        }
    }

    InspectorThreadPanel {
        id: threadPanel
        Layout.fillWidth: true
        workspaceId: panel.root.currentWorkspaceId()
        channelId: String(panel.root.inspectorItem.channelId || panel.root.selectedChannelKey || "")
        replyCount: panel.root.inspectorThreadReplyCount
        replyPreviews: panel.root.inspectorThreadReplyPreviews
        replyViewport: panel.replyViewport
        threadActivityKey: panel.root.timeline.filter(function(item) {
            return item.replyToMessageId === threadPanel.messageId
        }).map(function(item) {
            return item.eventId + ":" + item.deleted
        }).join("|")
        runtimeReady: panel.root.runtimeWorkReady && chaftController.composerDraftStoreChecked
        operationPending: panel.root.composerOperationPending
        replySending: panel.root.pendingComposerContextMatches(
            "thread-reply", workspaceId, undefined, messageId, undefined)
        replyBlocked: panel.root.selectedChannelKeyPending
        messageId: String(panel.root.inspectorItem.messageId || "")
        messageDeleted: Boolean(panel.root.inspectorItem.deleted)
        threadDrafts: panel.root.composerThreadDrafts
        storeThreadDraft: function(drafts) {
            panel.root.composerThreadDrafts = drafts
            panel.root.scheduleComposerDraftPersist()
        }
        onReplySelected: function(messageId) {
            panel.root.openTimelineMessageById(messageId)
        }
        requestReplyPage: function(channelId, parentMessageId, beforeMessageId, requestId) {
            return chaftController.loadThreadReplyPage(
                channelId, parentMessageId, beforeMessageId, requestId)
        }
        replyDispatchErrorText: function() {
            return panel.root.friendlyComposerFailure(
                chaftController.syncStatus, "Couldn’t save this reply. Try again.")
        }
        sendThreadReplyHandler: function(messageId, text) {
            if (panel.root.composerOperationPending || panel.root.selectedChannelKeyPending) {
                return false
            }
            var workspaceId = panel.root.currentWorkspaceId()
            var channelId = String(
                panel.root.inspectorItem.channelId || panel.root.selectedChannelKey || "")
            if (channelId.length === 0) {
                return false
            }
            if (chaftController.sendMessageReply(channelId, messageId, text)) {
                panel.root.beginComposerOperation(
                    "thread-reply",
                    workspaceId,
                    channelId,
                    messageId,
                    "",
                    text,
                    "")
                return true
            }
            return false
        }
    }

    Connections {
        target: chaftController
        function onThreadReplyPageFinished(workspaceId, channelId, parentMessageId, requestId, page) {
            threadPanel.completeReplyPage(workspaceId, channelId, parentMessageId, requestId, page)
        }
    }

    Connections {
        target: panel.root
        function onThreadReplyFinished(workspaceId, messageId, text, success, status) {
            threadPanel.completeReply(workspaceId, messageId, text, success, status)
        }
    }
}
