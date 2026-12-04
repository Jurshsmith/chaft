import QtQuick
import QtQuick.Controls

Menu {
    id: menu
    objectName: "timelineMessageActionsMenu"
    required property var timeline
    required property var messageRow
    required property Item messageBody
    required property var picker
    property Item focusReturnItem: null
    property string messageKeyAtOpen: ""
    property bool actionTaken: false

    function openFromControl(anchorItem, focusedItem) {
        focusReturnItem = focusedItem
        messageKeyAtOpen = messageRow.rowItemKey
        popup(anchorItem, 0, anchorItem.height)
    }

    function runAction(action) {
        actionTaken = true
        action()
    }

    onAboutToShow: actionTaken = false
    onClosed: {
        const target = focusReturnItem
        const messageKey = messageKeyAtOpen
        focusReturnItem = null
        if (!target) return
        Qt.callLater(function() {
            if (!menu.visible && !menu.actionTaken && target && target.visible && target.enabled
                    && menu.messageRow.rowItemKey === messageKey) {
                target.forceActiveFocus(Qt.PopupFocusReason)
            }
        })
    }

    MenuItem {
        objectName: "timelineReplyInConversationAction"
        text: "Reply in conversation"
        visible: messageRow.canReply
        onTriggered: menu.runAction(function() { timeline.replyRequested(messageRow.modelData) })
    }

    MenuItem {
        text: "See reactions"
        visible: timeline.reactionTotalCount(messageRow.modelData) > 0 && !messageRow.messageDeleted && !messageRow.warningRow
        onTriggered: menu.runAction(function() { timeline.reactionDetailsRequested(messageRow.modelData, "", messageRow) })
    }

    MenuItem {
        text: "Add reaction"
        visible: timeline.actionsEnabled && messageRow.rowMessageId.length > 0 && !messageRow.messageDeleted && !messageRow.warningRow
        onTriggered: menu.runAction(function() { picker.open() })
    }

    MenuItem {
        text: "Reply in thread"
        visible: Boolean(messageRow.modelData.messageId) && !messageRow.modelData.deleted && !messageRow.warningRow
        onTriggered: menu.runAction(function() { timeline.threadRequested(messageRow.modelData) })
    }

    MenuItem {
        objectName: "timelineCopyMessageAction"
        text: messageBody.selectedText.length > 0 ? "Copy selection" : "Copy message"
        visible: String(messageRow.modelData.body || "").length > 0
        onTriggered: menu.runAction(function() { messageRow.copy() })
    }

    MenuItem {
        text: "Edit message"
        enabled: timeline.actionsEnabled && Boolean(messageRow.modelData.canEdit)
            && Boolean(messageRow.modelData.messageId)
            && !messageRow.modelData.deleted && !Boolean(messageRow.modelData.bodyTruncated)
        onTriggered: menu.runAction(function() { timeline.editRequested(messageRow.modelData.messageId || "", messageRow.modelData.body || "") })
    }

    MenuItem {
        objectName: "destructive"
        text: "Delete message"
        enabled: timeline.actionsEnabled && Boolean(messageRow.modelData.canDelete)
            && Boolean(messageRow.modelData.messageId)
            && !messageRow.modelData.deleted
        onTriggered: menu.runAction(function() { timeline.deleteRequested(messageRow.modelData.messageId || "") })
    }

    MenuSeparator {
        visible: timeline.actionsEnabled && messageRow.rowEventId.length > 0
    }

    MenuItem {
        text: "Copy message reference"
        visible: messageRow.rowEventId.length > 0
        onTriggered: menu.runAction(function() { timeline.messageReferenceCopyRequested(messageRow.rowEventId) })
    }

    MenuItem {
        text: "Share message with a peer…"
        visible: timeline.actionsEnabled && messageRow.rowEventId.length > 0
        enabled: timeline.historyRepairEnabled
        onTriggered: menu.runAction(function() { timeline.proofPublishRequested(messageRow.rowEventId) })
    }
}
