pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: root
    property int replyCount: 0
    property var replyPreviews: []
    property string threadActivityKey: ""
    property Flickable replyViewport: null
    property var loadedReplies: []
    property int fullReplyCount: 0
    property string nextBeforeId: ""
    property var requestReplyPage: null
    property string pendingReplyPage: ""
    property string failedReplyPage: ""
    property bool latestReplyRefreshNeeded: false
    property var pendingReplyViewport: null
    property int replyPageRequestId: 0
    property string replyPageError: ""
    property string channelId: ""
    property bool runtimeReady: false
    property bool operationPending: false
    property bool replySending: false
    property bool replyBlocked: false
    property var sendThreadReplyHandler: null
    property var replyDispatchErrorText: null
    property string workspaceId: ""
    property string messageId: ""
    property bool messageDeleted: false
    property var threadDrafts: ({})
    property var storeThreadDraft: null
    property string replyStatus: ""
    readonly property string activeDraftKey: root.draftKey(root.workspaceId, root.messageId)
    readonly property int totalReplyCount: Math.max(replyCount, fullReplyCount)
    readonly property bool hasReplies: totalReplyCount > 0 || threadActivityKey.length > 0
    readonly property string previewRevision: JSON.stringify([replyCount, replyPreviews])
    readonly property bool replyPagePending: pendingReplyPage.length > 0
    onActiveDraftKeyChanged: {
        replyStatus = ""
        root.resetReplyPage()
    }
    onChannelIdChanged: root.resetReplyPage()
    onVisibleChanged: root.queueLatestReplies()
    onRuntimeReadyChanged: {
        if (root.runtimeReady) {
            root.queueLatestReplies()
        } else {
            root.resetReplyPage()
        }
    }
    onThreadActivityKeyChanged: root.queueLatestReplies()
    onPreviewRevisionChanged: root.queueLatestReplies()
    onRequestReplyPageChanged: root.queueLatestReplies()
    signal replySelected(string messageId)
    signal sendThreadReplyRequested(string messageId, string text)

    readonly property var visibleReplies: typeof root.requestReplyPage === "function"
        ? root.loadedReplies : root.replyPreviews

    Timer {
        id: latestReplyTimer
        interval: 80
        onTriggered: {
            if (root.latestReplyRefreshNeeded && !root.replyPagePending) {
                root.latestReplyRefreshNeeded = false
                root.loadReplyPage("", "latest")
            }
        }
    }

    Timer {
        id: replyViewportTimer
        interval: 32
        onTriggered: root.restoreReplyViewport()
    }

    function resetReplyPage() {
        root.replyPageRequestId += 1
        root.pendingReplyPage = ""
        root.failedReplyPage = ""
        root.replyPageError = ""
        root.nextBeforeId = ""
        root.fullReplyCount = 0
        root.loadedReplies = []
        root.latestReplyRefreshNeeded = false
        root.pendingReplyViewport = null
        replyViewportTimer.stop()
        root.queueLatestReplies()
    }

    function queueLatestReplies() {
        if (root.visible && root.runtimeReady && root.hasReplies && root.messageId.length > 0
                && typeof root.requestReplyPage === "function") {
            root.latestReplyRefreshNeeded = true
            latestReplyTimer.restart()
        }
    }

    function loadOlderReplies() {
        if (root.nextBeforeId.length > 0) {
            root.loadReplyPage(root.nextBeforeId, "older")
        }
    }

    function loadReplyPage(beforeId, kind) {
        if (!root.runtimeReady || !root.visible || root.replyPagePending
                || typeof root.requestReplyPage !== "function") {
            return
        }
        root.replyPageError = ""
        root.failedReplyPage = ""
        root.replyPageRequestId += 1
        root.pendingReplyPage = kind
        if (!root.requestReplyPage(root.channelId, root.messageId, beforeId, root.replyPageRequestId)) {
            root.failReplyPage(kind)
        }
    }

    function failReplyPage(kind) {
        root.pendingReplyPage = ""
        root.failedReplyPage = kind
        root.replyPageError = kind === "older" ? "Couldn’t load older replies." : "Couldn’t load replies."
    }

    function completeReplyPage(workspaceId, channelId, parentMessageId, requestId, page) {
        if (!root.replyPagePending || requestId !== root.replyPageRequestId
                || workspaceId !== root.workspaceId || channelId !== root.channelId
                || parentMessageId !== root.messageId) {
            return
        }
        const kind = root.pendingReplyPage
        root.pendingReplyPage = ""
        if (!page || page.replies === undefined || page.replies === null) {
            root.failReplyPage(kind)
            return
        }
        const anchor = root.captureReplyViewport()
        const incoming = Array.from(page.replies)
        const byId = new Map(root.loadedReplies.map(function(reply) {
            return [reply.messageId, reply]
        }))
        const hasOverlap = incoming.some(function(reply) { return byId.has(reply.messageId) })
        for (const reply of incoming) {
            byId.set(reply.messageId, reply)
        }
        if (!page.hasOlder || kind === "older" || !hasOverlap) {
            root.nextBeforeId = page.hasOlder && incoming.length > 0 ? incoming[0].messageId : ""
        }
        root.fullReplyCount = Number(page.totalCount || 0)
        root.loadedReplies = Array.from(byId.values()).sort(function(a, b) {
            return Number(a.physicalMs) - Number(b.physicalMs) || Number(a.logical) - Number(b.logical)
                || String(a.eventId || "").localeCompare(String(b.eventId || ""))
        })
        if (anchor) {
            root.pendingReplyViewport = anchor
            replyViewportTimer.restart()
        }
        if (root.latestReplyRefreshNeeded) {
            latestReplyTimer.restart()
        }
    }

    function captureReplyViewport() {
        const viewport = root.replyViewport
        if (!viewport) {
            return null
        }
        const top = viewport.contentY
        for (let index = 0; index < replyRows.count; ++index) {
            const row = replyRows.itemAt(index)
            if (!row) {
                continue
            }
            const y = row.mapToItem(viewport.contentItem, 0, 0).y
            if (y + row.height > top && y < top + viewport.height) {
                return { messageId: row.replyMessageId, offset: y - top, key: root.activeDraftKey }
            }
        }
        return null
    }

    function restoreReplyViewport() {
        const anchor = root.pendingReplyViewport
        const viewport = root.replyViewport
        root.pendingReplyViewport = null
        if (!anchor || !viewport || root.activeDraftKey !== anchor.key || viewport.moving) {
            return
        }
        const index = root.visibleReplies.findIndex(function(reply) {
            return reply.messageId === anchor.messageId
        })
        const row = index >= 0 ? replyRows.itemAt(index) : null
        if (row) {
            const y = row.mapToItem(viewport.contentItem, 0, 0).y
            const bottom = viewport.originY + Math.max(0, viewport.contentHeight - viewport.height)
            viewport.contentY = Math.min(bottom, Math.max(viewport.originY, y - anchor.offset))
        }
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
            root.replyStatus = typeof root.replyDispatchErrorText === "function"
                ? root.replyDispatchErrorText() : "Couldn’t save this reply. Try again."
            return false
        }
        root.sendThreadReplyRequested(root.messageId, rawText)
        return true
    }

    Layout.fillWidth: true
    visible: messageId.length > 0 && !messageDeleted
    spacing: 8

    Accessible.name: "Thread"
    Accessible.description: root.replyCountLabel(root.totalReplyCount)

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
            visible: root.totalReplyCount > 0
            Layout.preferredWidth: Math.max(70, threadCountText.implicitWidth + 16)
            Layout.preferredHeight: 22
            radius: Tokens.radiusSm
            color: Tokens.accentSoft
            border.width: 1
            border.color: Tokens.accentBorder

            Text {
                id: threadCountText
                anchors.centerIn: parent
                text: root.replyCountLabel(root.totalReplyCount)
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
        visible: root.nextBeforeId.length > 0
        enabled: root.runtimeReady && !root.operationPending && !root.replyPagePending
        text: root.pendingReplyPage === "older" ? "Loading older replies…" : "Load older replies"
        onClicked: root.loadOlderReplies()
    }

    Text {
        Layout.fillWidth: true
        visible: root.hasReplies && root.visibleReplies.length === 0
            && root.replyPageError.length === 0
        text: "Opening replies…"
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeXs
    }

    RowLayout {
        Layout.fillWidth: true
        visible: root.replyPageError.length > 0
        Text {
            Layout.fillWidth: true
            text: root.replyPageError
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }
        Button {
            text: "Retry"
            flat: true
            onClicked: root.failedReplyPage === "older" ? root.loadOlderReplies() : root.queueLatestReplies()
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.hasReplies
        spacing: 6

        Repeater {
            id: replyRows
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
                            textFormat: Text.PlainText
                            color: replyRow.modelData.deleted ? Tokens.textMuted : Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            wrapMode: Text.Wrap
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
