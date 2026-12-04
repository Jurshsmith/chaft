pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: root
    property int replyCount: 0
    property var replyPreviews: []
    property var olderReplies: []
    property var requestReplyPage: null
    property bool replyPagePending: false
    property bool replyPageAtBeginning: false
    property int replyPageRequestId: 0
    property string replyPageError: ""
    property string channelId: ""
    property bool runtimeReady: false
    property bool operationPending: false
    property bool replySending: false
    property bool replyBlocked: false
    property var sendThreadReplyHandler: null
    property string workspaceId: ""
    property string messageId: ""
    property bool messageDeleted: false
    property var threadDrafts: ({})
    property var storeThreadDraft: null
    property string replyStatus: ""
    readonly property string activeDraftKey: root.draftKey(root.workspaceId, root.messageId)
    readonly property bool hasReplies: replyCount > 0
    onActiveDraftKeyChanged: {
        replyStatus = ""
        root.resetReplyPage()
    }
    onChannelIdChanged: root.resetReplyPage()
    onReplyCountChanged: {
        if (root.replyPageAtBeginning && root.replyCount > root.visibleReplies.length) {
            root.resetReplyPage()
        }
    }
    signal replySelected(string messageId)
    signal sendThreadReplyRequested(string messageId, string text)

    readonly property var visibleReplies: {
        var latestIds = new Set(root.replyPreviews.map(function (row) {
            return row.messageId
        }))
        return root.olderReplies.filter(function (row) {
            return !latestIds.has(row.messageId)
        }).concat(root.replyPreviews)
    }

    function resetReplyPage() {
        root.replyPageRequestId += 1
        root.replyPagePending = false
        root.replyPageAtBeginning = false
        root.replyPageError = ""
        root.olderReplies = []
    }

    function loadOlderReplies() {
        if (!root.runtimeReady || root.replyPagePending || root.visibleReplies.length === 0
                || typeof root.requestReplyPage !== "function") {
            return
        }
        root.replyPageError = ""
        root.replyPageRequestId += 1
        root.replyPagePending = root.requestReplyPage(
            root.channelId, root.messageId, root.visibleReplies[0].messageId,
            root.replyPageRequestId)
        if (!root.replyPagePending) {
            root.replyPageError = "Couldn’t load older replies. Try again."
        }
    }

    function completeReplyPage(workspaceId, channelId, parentMessageId, requestId, page) {
        if (!root.replyPagePending || requestId !== root.replyPageRequestId
                || workspaceId !== root.workspaceId || channelId !== root.channelId
                || parentMessageId !== root.messageId) {
            return
        }
        root.replyPagePending = false
        if (!page || page.replies === undefined || page.replies === null) {
            root.replyPageError = "Couldn’t load older replies. Try again."
            return
        }
        root.olderReplies = Array.from(page.replies).concat(root.visibleReplies)
        root.replyPageAtBeginning = !page.hasOlder
    }

    function draftKey(workspaceId, messageId) {
        return JSON.stringify([workspaceId, messageId])
    }

    function draftText(key) {
        const draft = root.threadDrafts[key]
        return typeof draft === "string" ? draft : String((draft || {}).text || "")
    }

    function setDraft(key, text) {
        if (root.draftText(key) === text) {
            return
        }
        var next = Object.assign({}, root.threadDrafts)
        if (text.length > 0) {
            next[key] = { channelId: root.channelId, text: text }
        } else {
            delete next[key]
        }
        if (typeof root.storeThreadDraft === "function") {
            root.storeThreadDraft(next)
        } else {
            root.threadDrafts = next
        }
    }

    function completeReply(workspaceId, messageId, text, success, status) {
        var key = root.draftKey(workspaceId, messageId)
        if (success && root.draftText(key) === text) {
            root.setDraft(key, "")
        }
        if (key === root.activeDraftKey) {
            root.replyStatus = success ? "" : String(status || "Reply could not be saved. Try again.")
        }
    }

    function submitInlineReply() {
        var rawText = inlineReplyField.text
        if (rawText.trim().length === 0 || !root.runtimeReady || root.operationPending
                || root.replyBlocked || root.messageId.length === 0 || root.messageDeleted) {
            return false
        }
        root.setDraft(root.activeDraftKey, rawText)
        root.replyStatus = ""
        if (typeof root.sendThreadReplyHandler !== "function"
                || !root.sendThreadReplyHandler(root.messageId, rawText)) {
            return false
        }
        root.sendThreadReplyRequested(root.messageId, rawText)
        return true
    }

    Layout.fillWidth: true
    visible: messageId.length > 0 && !messageDeleted
    spacing: 8

    Accessible.name: "Thread"
    Accessible.description: root.replyCountLabel(root.replyCount)

    function authorLabel(authorDisplayName, authorDeviceId) {
        var displayName = String(authorDisplayName || "").trim();
        if (displayName.length > 0) {
            return displayName;
        }
        var deviceId = String(authorDeviceId || "");
        return deviceId.length > 0 ? "Unnamed teammate" : "";
    }

    function replyCountLabel(count) {
        var value = Number(count || 0);
        return value === 1 ? "1 reply" : String(value) + " replies";
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        Text {
            Layout.fillWidth: true
            text: "Thread"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeLg
            font.weight: Font.DemiBold
        }

        Rectangle {
            visible: root.hasReplies
            Layout.preferredWidth: Math.max(70, threadCountText.implicitWidth + 16)
            Layout.preferredHeight: 22
            radius: Tokens.radiusSm
            color: Tokens.accentSoft
            border.width: 1
            border.color: Tokens.accentBorder

            Text {
                id: threadCountText
                anchors.centerIn: parent
                text: root.replyCountLabel(root.replyCount)
                color: Tokens.accent
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }
        }
    }

    Text {
        Layout.fillWidth: true
        visible: !root.hasReplies
        text: "No replies yet. Start a thread below."
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
    }

    Button {
        objectName: "loadOlderThreadRepliesButton"
        flat: true
        Layout.alignment: Qt.AlignLeft
        visible: !root.replyPageAtBeginning && root.replyCount > root.visibleReplies.length
        enabled: root.runtimeReady && !root.operationPending && !root.replyPagePending
        text: root.replyPagePending ? "Loading older replies…" : "Load older replies"
        onClicked: root.loadOlderReplies()
    }

    Text {
        Layout.fillWidth: true
        visible: root.replyPageError.length > 0
        text: root.replyPageError
        color: Tokens.dangerText
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
        Accessible.role: Accessible.AlertMessage
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.hasReplies
        spacing: 6

        Repeater {
            model: root.visibleReplies

            delegate: Rectangle {
                id: replyRow
                objectName: "threadReplyRow"
                required property var modelData
                readonly property string authorText: root.authorLabel(
                    modelData.authorDisplayName, modelData.authorDeviceId)
                readonly property string bodyText: String(modelData.body || "")
                readonly property string replyMessageId: String(modelData.messageId || "")

                Layout.fillWidth: true
                implicitHeight: Math.max(54, replyRowContent.implicitHeight + 16)
                radius: Tokens.radiusSm
                color: replyRow.activeFocus || replyMouse.containsMouse
                    ? Tokens.surfaceRaised
                    : Tokens.surfaceBase
                border.color: replyRow.activeFocus ? Tokens.accent : Tokens.borderSubtle
                border.width: replyRow.activeFocus ? 2 : 1
                activeFocusOnTab: replyMessageId.length > 0

                Accessible.role: Accessible.Button
                Accessible.name: authorText + ": " + bodyText
                Accessible.description: "Go to this reply"
                Accessible.onPressAction: replyRow.activate()

                function activate() {
                    if (replyRow.replyMessageId.length > 0) {
                        root.replySelected(replyRow.replyMessageId)
                    }
                }

                RowLayout {
                    id: replyRowContent
                    anchors.fill: parent
                    anchors.margins: 8
                    spacing: 8

                    AvatarMark {
                        Layout.preferredWidth: 30
                        Layout.preferredHeight: 30
                        Layout.alignment: Qt.AlignTop
                        Accessible.ignored: true
                        avatarId: String(replyRow.modelData.authorAvatarId || "")
                        workspaceId: root.workspaceId
                        identityId: String(replyRow.modelData.authorDeviceId || "")
                        displayName: replyRow.authorText
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        Text {
                            Layout.fillWidth: true
                            text: replyRow.authorText
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: replyRow.modelData.deleted ? "(deleted)" : replyRow.bodyText
                            color: replyRow.modelData.deleted ? Tokens.textMuted : Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                MouseArea {
                    id: replyMouse
                    anchors.fill: parent
                    scrollGestureEnabled: false
                    enabled: replyRow.replyMessageId.length > 0
                    hoverEnabled: true
                    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: replyRow.activate()
                }

                Keys.onPressed: function (event) {
                    if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter
                            || event.key === Qt.Key_Space) {
                        replyRow.activate()
                        event.accepted = true
                    }
                }
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: Tokens.space2

        TextField {
            id: inlineReplyField
            objectName: "inspectorInlineReplyField"
            Layout.fillWidth: true
            text: root.draftText(root.activeDraftKey)
            enabled: root.runtimeReady && !root.operationPending && !root.replyBlocked
                && root.messageId.length > 0 && !root.messageDeleted
            placeholderText: root.replyBlocked
                ? "Preparing private-room access..."
                : "Reply in thread..."
            Accessible.name: "Reply in thread"
            onTextEdited: {
                root.setDraft(root.activeDraftKey, text)
                root.replyStatus = ""
            }
            onAccepted: root.submitInlineReply()
        }

        Button {
            highlighted: true
            text: root.replySending ? "Saving…" : "Reply"
            enabled: root.runtimeReady && !root.operationPending && !root.replyBlocked
                && root.messageId.length > 0 && !root.messageDeleted
                && inlineReplyField.text.trim().length > 0
            Accessible.name: "Send thread reply"
            onClicked: root.submitInlineReply()
        }
    }

    Text {
        Layout.fillWidth: true
        visible: root.replyStatus.length > 0
        text: root.replyStatus
        textFormat: Text.PlainText
        color: Tokens.dangerText
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
    }
}
