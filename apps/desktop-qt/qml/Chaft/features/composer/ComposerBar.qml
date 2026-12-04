import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: root
    property string channelName: "general"
    property bool directMessage: false
    property bool editMode: false
    property string editOriginalText: ""
    property string editTargetLabel: ""
    property string pausedEditLabel: ""
    property bool editSavePending: false
    property bool replyMode: false
    property string replyLabel: ""
    property string replyAvatarId: ""
    property string replyWorkspaceId: ""
    property string replyIdentityId: ""
    property string replyDisplayName: ""
    property bool operationPending: false
    property string blockedReason: ""
    property string blockedActionLabel: ""
    property string attachmentDraftContext: ""
    property var inspectAttachmentFile
    property var attachmentDrafts: ({})
    property string attachmentSendError: ""
    property bool draftSaveFailed: false
    property bool showDraftsAndSharing: false
    property bool attachmentSendAvailable: true
    property bool teammateLookupEnabled: true
    property alias teammateSuggestions: teammateSuggestions
    readonly property var stagedAttachments: attachmentDrafts[attachmentDraftContext] || []
    readonly property var stagedAttachmentPaths: stagedAttachments
        .map(function(file) { return file.path })
        .filter(function(path) { return path.length > 0 })
    readonly property bool attachmentSelectionInvalid:
        stagedAttachmentPaths.length !== stagedAttachments.length
    readonly property string captionFileName:
        !editMode && stagedAttachments.length > 0 ? stagedAttachments[0].name : ""
    readonly property bool inputHasFocus: messageField.activeFocus
    readonly property bool blocked: blockedReason.trim().length > 0
    readonly property bool attachmentActionsEnabled:
        root.enabled && !root.blocked && !root.editMode
            && !root.operationPending && root.attachmentDraftContext.length > 0
    readonly property bool canSubmit:
        root.enabled && !root.blocked && !root.operationPending
            && (root.editMode
                ? messageField.text.trim().length > 0
                    && messageField.text.trim() !== root.editOriginalText.trim()
                : !root.attachmentSelectionInvalid
                    && (root.stagedAttachments.length === 0 || root.attachmentSendAvailable)
                    && (messageField.text.trim().length > 0
                        || root.stagedAttachmentPaths.length > 0))
    signal sendRequested(string text)
    signal attachRequested()
    signal saveEditRequested(string text)
    signal cancelEditRequested()
    signal resumeEditRequested()
    signal cancelReplyRequested()
    signal draftChanged(string text)
    signal retryDraftSaveRequested()
    signal blockedActionRequested()
    signal draftsAndSharingRequested()
    readonly property int inputHeight: Math.min(112, Math.max(40, messageField.contentHeight + 16))

    onAttachmentDraftContextChanged: attachmentSendError = ""

    function setAttachmentsForContext(context, files) {
        var drafts = Object.assign({}, root.attachmentDrafts)
        if (files.length > 0) {
            drafts[context] = files
        } else {
            delete drafts[context]
        }
        root.attachmentDrafts = drafts
    }

    function attachmentDraftUrls() {
        var result = {}
        for (var context in root.attachmentDrafts) {
            var urls = root.attachmentDrafts[context].map(function(file) { return file.url })
            if (urls.length > 0) {
                result[context] = urls
            }
        }
        return result
    }

    function restoreAttachmentDrafts(drafts) {
        var restored = {}
        for (var context in drafts) {
            var urls = Array.from(drafts[context] || [])
            if (urls.length > 0) {
                restored[context] = urls.map(function(url) { return root.attachmentDraftFile(url) })
            }
        }
        root.attachmentDrafts = restored
    }

    function attachmentDraftFile(url) {
        var details = root.inspectAttachmentFile(url)
        return {
            url: String(url),
            path: String(details.path || ""),
            name: String(details.name || "File"),
            error: String(details.error || "")
        }
    }

    function stageAttachments(context, urls) {
        if (!root.attachmentActionsEnabled || context !== root.attachmentDraftContext
                || typeof root.inspectAttachmentFile !== "function" || urls.length === 0) {
            return false
        }
        var files = root.stagedAttachments.slice()
        for (var i = 0; i < urls.length; ++i) {
            var staged = root.attachmentDraftFile(urls[i])
            if (files.some(function(file) {
                    return file.url === staged.url || (staged.path.length > 0 && file.path === staged.path)
                })) {
                continue
            }
            files.push(staged)
        }
        root.attachmentSendError = ""
        root.setAttachmentsForContext(context, files)
        return true
    }

    function removeStagedAttachment(index) {
        if (!root.enabled || root.editMode || root.operationPending
                || index < 0 || index >= root.stagedAttachments.length) {
            return
        }
        var files = root.stagedAttachments.slice()
        files.splice(index, 1)
        root.attachmentSendError = ""
        root.setAttachmentsForContext(root.attachmentDraftContext, files)
    }

    function reconcileAttachmentSend(context, sentPaths, failedPath, failure) {
        var remaining = (root.attachmentDrafts[context] || []).filter(function(file) {
            return sentPaths.indexOf(file.path) === -1
        }).map(function(file) {
            return file.path === failedPath && failure.length > 0
                ? Object.assign({}, file, { error: failure })
                : file
        })
        root.setAttachmentsForContext(context, remaining)
    }

    function clearDraft() {
        messageField.text = ""
    }

    function setDraft(text) {
        root.restoreDraft(text)
        root.focusDraft()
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
        if (!root.canSubmit) {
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
        if (!root.attachmentActionsEnabled) {
            return false
        }
        root.attachRequested()
        return true
    }

    function cancelEdit() {
        if (!root.editMode || root.operationPending) {
            return false
        }
        root.cancelEditRequested()
        return true
    }

    ComposerMentions {
        id: teammateSuggestions
        editor: messageField
        available: root.teammateLookupEnabled && root.enabled && !root.editMode && !root.operationPending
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
                if (drop.hasUrls
                        && root.stageAttachments(root.attachmentDraftContext, drop.urls)) {
                    drop.acceptProposedAction()
                }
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

            RowLayout {
                visible: root.draftSaveFailed
                Layout.fillWidth: true

                Text {
                    Layout.fillWidth: true
                    text: "Draft changes are only here while Chaft is open."
                    color: Tokens.warningText
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.AlertMessage
                    Accessible.name: text
                }

                Button {
                    text: "Retry save"
                    onClicked: root.retryDraftSaveRequested()
                }
            }

            RowLayout {
                visible: root.editMode || (root.pausedEditLabel.length > 0 && !root.operationPending)
                Layout.fillWidth: true

                Text {
                    Layout.fillWidth: true
                    text: root.editMode ? "Editing: " + root.editTargetLabel
                        : "Unsaved edit: " + root.pausedEditLabel
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    elide: Text.ElideRight
                }

                Button {
                    visible: !root.editMode
                    text: "Resume edit"
                    onClicked: root.resumeEditRequested()
                }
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
                    enabled: !root.operationPending || root.editSavePending
                    onClicked: root.cancelReplyRequested()
                }
            }

            ScrollView {
                id: attachmentScroll
                visible: !root.editMode && root.stagedAttachments.length > 0
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(106, attachmentList.implicitHeight)
                contentWidth: availableWidth
                contentHeight: attachmentList.implicitHeight
                clip: true
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                ColumnLayout {
                    id: attachmentList
                    width: attachmentScroll.availableWidth
                    spacing: 3

                    Repeater {
                        model: root.stagedAttachments

                        delegate: RowLayout {
                            id: attachmentRow
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            spacing: 6

                            Text {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                text: attachmentRow.modelData.name
                                    + (attachmentRow.modelData.error.length > 0
                                        ? " · " + attachmentRow.modelData.error : "")
                                color: attachmentRow.modelData.error.length > 0
                                    ? Tokens.warningText : Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeSm
                                wrapMode: Text.Wrap
                            }

                            Button {
                                text: "Remove"
                                flat: true
                                enabled: root.enabled && !root.operationPending
                                Accessible.name: "Remove " + attachmentRow.modelData.name
                                onClicked: root.removeStagedAttachment(attachmentRow.index)
                            }
                        }
                    }
                }
            }

            Text {
                visible: !root.editMode && root.attachmentSendError.length > 0
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: root.attachmentSendError
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.Wrap
                Accessible.role: Accessible.AlertMessage
            }

            Text {
                visible: root.captionFileName.length > 0
                Layout.fillWidth: true
                text: "Caption for " + root.captionFileName
                textFormat: Text.PlainText
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                elide: Text.ElideRight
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
                                : (root.captionFileName.length > 0 ? "Write a caption"
                                : "Message " + (root.directMessage ? "@" : "#") + root.channelName)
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
                            Accessible.name: root.captionFileName.length > 0
                                ? "Caption for " + root.captionFileName
                                : composerPlaceholderText.text
                            Accessible.description: root.editMode ? root.editTargetLabel : ""
                            Accessible.editable: root.enabled
                            onTextChanged: root.draftChanged(text)
                            Keys.onEscapePressed: function(event) {
                                if (teammateSuggestions.visible) {
                                    teammateSuggestions.clear()
                                    event.accepted = true
                                } else if (root.editMode) {
                                    root.cancelEdit()
                                    event.accepted = true
                                } else if (root.replyMode && (!root.operationPending || root.editSavePending)) {
                                    root.cancelReplyRequested()
                                    event.accepted = true
                                }
                            }
                            Keys.onReturnPressed: function(event) {
                                if (event.modifiers & Qt.ShiftModifier) {
                                    event.accepted = false
                                } else {
                                    if (!teammateSuggestions.accept(teammateSuggestions.currentIndex)) {
                                        root.submitDraft()
                                    }
                                    event.accepted = true
                                }
                            }
                            Keys.onEnterPressed: function(event) {
                                if (event.modifiers & Qt.ShiftModifier) {
                                    event.accepted = false
                                } else {
                                    if (!teammateSuggestions.accept(teammateSuggestions.currentIndex)) {
                                        root.submitDraft()
                                    }
                                    event.accepted = true
                                }
                            }
                            Keys.onUpPressed: function(event) {
                                event.accepted = teammateSuggestions.move(-1)
                            }
                            Keys.onDownPressed: function(event) {
                                event.accepted = teammateSuggestions.move(1)
                            }
                            Keys.onTabPressed: function(event) {
                                event.accepted = teammateSuggestions.accept(teammateSuggestions.currentIndex)
                            }
                        }
                    }
                }

                Button {
                    visible: root.editMode
                    text: "Cancel"
                    Accessible.description: "Discard changes to this message"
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
                    text: "Add files"
                    Layout.minimumWidth: implicitWidth
                    enabled: root.attachmentActionsEnabled
                    Layout.alignment: Qt.AlignBottom
                    Layout.bottomMargin: 3
                    Accessible.name: "Add files"
                    Accessible.description: "Choose files to attach to this draft"
                    onClicked: root.attachDraft()

                    HoverHandler {
                        id: attachHover
                    }

                    ToolTip.visible: attachHover.hovered
                    ToolTip.text: root.blocked
                        ? root.blockedReason
                        : "Choose files or drop them here"
                }

                Button {
                    id: submitButton
                    highlighted: true
                    text: root.editMode ? "Save changes"
                        : (root.operationPending && !root.editSavePending ? "Sending…" : "Send")
                    Layout.minimumWidth: implicitWidth
                    enabled: root.canSubmit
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
                        : (root.attachmentSelectionInvalid && !root.editMode
                            ? "Remove files that could not be added"
                            : (root.captionFileName.length > 0 && !root.attachmentSendAvailable
                                ? "Wait for the current workspace operation"
                                : (root.editMode ? "Save changes (Enter)" : "Send message (Enter)")))
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: 2
                visible: hint.visible || draftsButton.visible

                Text {
                    id: hint
                    Layout.fillWidth: true
                    visible: messageField.activeFocus || messageField.text.length > 0
                        || composerDropArea.containsDrag || root.stagedAttachmentPaths.length > 1
                    text: composerDropArea.containsDrag
                        ? "Drop files to add them to the draft"
                        : (root.editMode ? "Enter to save · Shift+Enter for new line"
                            : (root.stagedAttachmentPaths.length > 1
                            ? "Additional files send without a caption."
                            : "Enter to send · Shift+Enter for new line"))
                    color: composerDropArea.containsDrag ? Tokens.accent : Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideRight
                }

                Item { Layout.fillWidth: true; visible: !hint.visible }

                Button {
                    id: draftsButton
                    objectName: "composerDraftsAndSharingButton"
                    visible: root.showDraftsAndSharing
                    flat: true
                    text: "Drafts & sharing"
                    Accessible.description: "Review local drafts and recent message sharing"
                    onClicked: root.draftsAndSharingRequested()
                }
            }
        }
    }
}
