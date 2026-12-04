import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: root
    property string channelName: "general"
    property bool directMessage: false
    property bool editMode: false
    property bool replyMode: false
    property string replyLabel: ""
    property string replyAvatarId: ""
    property string replyWorkspaceId: ""
    property string replyIdentityId: ""
    property string replyDisplayName: ""
    property bool operationPending: false
    property string blockedReason: ""
    property string blockedActionLabel: ""
    readonly property bool blocked: blockedReason.trim().length > 0
    signal sendRequested(string text)
    signal attachRequested(string text)
    signal fileDropped(url fileUrl, string text)
    signal saveEditRequested(string text)
    signal cancelEditRequested()
    signal cancelReplyRequested()
    signal draftChanged(string text)
    signal blockedActionRequested()
    readonly property int inputHeight: Math.min(112, Math.max(40, messageField.contentHeight + 16))

    function clearDraft() {
        messageField.text = ""
    }

    function setDraft(text) {
        messageField.text = text
        messageField.forceActiveFocus()
        messageField.selectAll()
    }

    function restoreDraft(text) {
        messageField.text = text
        messageField.cursorPosition = messageField.text.length
    }

    function draftText() {
        return messageField.text
    }

    function focusDraft() {
        messageField.forceActiveFocus()
        messageField.cursorPosition = messageField.text.length
    }

    function submitDraft() {
        if (!root.enabled || root.blocked || root.operationPending
                || messageField.text.trim().length === 0) {
            return false
        }
        if (root.editMode) {
            root.saveEditRequested(messageField.text)
        } else {
            root.sendRequested(messageField.text)
        }
        return true
    }

    function attachDraft() {
        if (!root.enabled || root.blocked || root.editMode || root.operationPending) {
            return false
        }
        root.attachRequested(messageField.text)
        return true
    }

    function cancelEdit() {
        if (!root.editMode || root.operationPending) {
            return false
        }
        root.cancelEditRequested()
        return true
    }

    implicitHeight: composerCardColumn.implicitHeight + 34
    height: implicitHeight
    clip: true
    color: Tokens.surfaceBase

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: 1
        color: Tokens.hairlineBorder
        opacity: 0.5
    }

    Rectangle {
        anchors.fill: parent
        anchors.topMargin: 12
        anchors.bottomMargin: 14
        anchors.leftMargin: 14
        anchors.rightMargin: 14
        clip: true
        radius: Tokens.radiusLg
        color: Tokens.surfaceRaised
        border.width: messageField.activeFocus || composerDropArea.containsDrag ? 2 : 1
        border.color: root.blocked
            ? Tokens.warning
            : (composerDropArea.containsDrag || messageField.activeFocus ? Tokens.accent : Tokens.cardBorder)

        Behavior on border.color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }

        DropArea {
            id: composerDropArea
            anchors.fill: parent
            keys: ["text/uri-list"]
            onDropped: function (drop) {
                if (!drop.hasUrls || drop.urls.length === 0
                        || !root.enabled || root.blocked || root.editMode || root.operationPending) {
                    return
                }
                root.fileDropped(drop.urls[0], messageField.text)
                drop.acceptProposedAction()
            }
        }

        ColumnLayout {
            id: composerCardColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 12
            anchors.rightMargin: 10
            anchors.topMargin: 6
            spacing: 4

            RowLayout {
                visible: root.blocked
                Layout.fillWidth: true
                spacing: 8

                Text {
                    objectName: "composerBlockedReason"
                    Layout.fillWidth: true
                    text: root.blockedReason
                    color: Tokens.warningText
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.AlertMessage
                    Accessible.name: text
                }

                Button {
                    objectName: "composerBlockedAction"
                    visible: root.blockedActionLabel.length > 0
                    text: root.blockedActionLabel
                    implicitWidth: Math.max(88, implicitContentWidth + leftPadding + rightPadding)
                    Layout.minimumWidth: implicitWidth
                    enabled: root.enabled && !root.operationPending
                    onClicked: root.blockedActionRequested()
                }
            }

            Text {
                visible: root.editMode
                Layout.fillWidth: true
                text: "Editing message"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                elide: Text.ElideRight
            }

            RowLayout {
                visible: root.replyMode && !root.editMode
                Layout.fillWidth: true
                spacing: 6

                AvatarMark {
                    Layout.preferredWidth: 22
                    Layout.preferredHeight: 22
                    avatarId: root.replyAvatarId
                    workspaceId: root.replyWorkspaceId
                    identityId: root.replyIdentityId
                    displayName: root.replyDisplayName
                }

                Text {
                    Layout.fillWidth: true
                    text: "Replying to " + root.replyLabel
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    elide: Text.ElideRight
                }

                Button {
                    text: "Cancel"
                    implicitWidth: 72
                    onClicked: root.cancelReplyRequested()
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                ScrollView {
                    id: messageScroll
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.preferredHeight: root.inputHeight
                    clip: true
                    contentWidth: availableWidth
                    contentHeight: Math.max(root.inputHeight, messageField.contentHeight + 16)
                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                    ScrollBar.vertical.policy: messageField.contentHeight + 16 > root.inputHeight
                        ? ScrollBar.AsNeeded
                        : ScrollBar.AlwaysOff

                    Item {
                        width: messageScroll.availableWidth
                        height: Math.max(root.inputHeight, messageField.contentHeight + 16)

                        Text {
                            id: composerPlaceholderText
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.topMargin: 9
                            visible: messageField.text.length === 0
                            text: root.editMode
                                ? "Edit message"
                                : "Message " + (root.directMessage ? "@" : "#") + root.channelName
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeMd
                            elide: Text.ElideRight
                        }

                        TextEdit {
                            id: messageField
                            objectName: "composerMessageField"
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.topMargin: 9
                            anchors.bottomMargin: 7
                            height: Math.max(root.inputHeight - 16, contentHeight)
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeMd
                            // A missing private-room key blocks delivery, not
                            // drafting. Keep the local draft fully editable.
                            enabled: root.enabled
                            wrapMode: TextEdit.Wrap
                            selectByMouse: true
                            selectByKeyboard: true
                            activeFocusOnTab: true
                            Accessible.role: Accessible.EditableText
                            Accessible.name: composerPlaceholderText.text
                            Accessible.editable: root.enabled
                            onTextChanged: root.draftChanged(text)
                            Keys.onEscapePressed: function(event) {
                                if (root.editMode) {
                                    root.cancelEdit()
                                    event.accepted = true
                                } else if (root.replyMode) {
                                    root.cancelReplyRequested()
                                    event.accepted = true
                                }
                            }
                            Keys.onReturnPressed: function(event) {
                                if (event.modifiers & Qt.ShiftModifier) {
                                    event.accepted = false
                                } else {
                                    root.submitDraft()
                                    event.accepted = true
                                }
                            }
                            Keys.onEnterPressed: function(event) {
                                if (event.modifiers & Qt.ShiftModifier) {
                                    event.accepted = false
                                } else {
                                    root.submitDraft()
                                    event.accepted = true
                                }
                            }
                        }
                    }
                }

                Button {
                    visible: root.editMode
                    text: "Cancel"
                    Layout.minimumWidth: implicitWidth
                    enabled: !root.operationPending
                    Layout.alignment: Qt.AlignBottom
                    Layout.bottomMargin: 3
                    onClicked: root.cancelEdit()
                }

                Button {
                    id: attachButton
                    flat: true
                    visible: !root.editMode
                    text: "Attach"
                    Layout.minimumWidth: implicitWidth
                    enabled: root.enabled && !root.blocked && !root.operationPending
                    Layout.alignment: Qt.AlignBottom
                    Layout.bottomMargin: 3
                    Accessible.name: "Attach file"
                    Accessible.description: "Choose a file to attach to this draft"
                    onClicked: root.attachDraft()

                    HoverHandler {
                        id: attachHover
                    }

                    ToolTip.visible: attachHover.hovered
                    ToolTip.text: root.blocked
                        ? root.blockedReason
                        : "Attach a file (or drop a file here)"
                }

                Button {
                    id: submitButton
                    highlighted: true
                    text: root.operationPending
                        ? (root.editMode ? "Saving..." : "Sending...")
                        : (root.editMode ? "Save" : "Send")
                    Layout.minimumWidth: implicitWidth
                    enabled: root.enabled && !root.blocked && !root.operationPending
                        && messageField.text.trim().length > 0
                    Layout.alignment: Qt.AlignBottom
                    Layout.bottomMargin: 3
                    Accessible.name: root.editMode ? "Save edited message" : "Send message"
                    Accessible.description: root.editMode
                        ? "Save changes to this message"
                        : "Send this message"
                    onClicked: root.submitDraft()

                    HoverHandler {
                        id: submitHover
                    }

                    ToolTip.visible: submitHover.hovered
                    ToolTip.text: root.blocked
                        ? root.blockedReason
                        : (messageField.text.trim().length === 0
                            ? "Type a message first"
                            : (root.editMode ? "Save message (Enter)" : "Send message (Enter)"))
                }
            }

            Text {
                Layout.fillWidth: true
                Layout.bottomMargin: 4
                visible: messageField.activeFocus || messageField.text.length > 0 || composerDropArea.containsDrag
                text: composerDropArea.containsDrag
                    ? "Drop file to attach and send"
                    : "Enter to send · Shift+Enter for new line"
                color: composerDropArea.containsDrag ? Tokens.accent : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }
        }
    }
}
