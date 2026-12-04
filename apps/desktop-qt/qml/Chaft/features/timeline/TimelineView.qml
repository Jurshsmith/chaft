pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Item {
    id: root
    property var timelineModel: []
    property string emptyText: "No messages yet"
    property string conversationLabel: "Messages"
    property string workspaceId: ""
    property var recentMessageSharing: ({})
    property bool actionsEnabled: false
    property var attachmentFetchStatus: null
    property var supportsAttachmentPreview: null
    property bool historyRepairEnabled: false
    property bool historyRepairHasAddress: false
    property bool historyRepairBusy: false
    property bool autoFollowLatest: true
    property bool hasNewerHistory: false
    property bool latestRequestAvailable: true
    property bool showChannelLabels: false
    property string selectedItemKey: ""
    property bool followLatest: true
    property bool pendingInitialScroll: true
    property bool pendingUnreadScroll: false
    property bool preservingPrepend: false
    property real preservedContentHeight: 0
    property real preservedContentY: 0
    readonly property alias count: timelineList.count
    readonly property alias contentHeight: timelineList.contentHeight
    property alias contentY: timelineList.contentY
    function forceLayout() { return timelineList.forceLayout() }
    function itemAtIndex(index) { return timelineList.itemAtIndex(index) }
    function positionViewAtIndex(index, mode) { return timelineList.positionViewAtIndex(index, mode) }
    function positionViewAtBeginning() { return timelineList.positionViewAtBeginning() }
    function positionViewAtEnd() { return timelineList.positionViewAtEnd() }
    function focusAdjacentMessage(index, step) {
        for (var next = index + step; next >= 0 && next < timelineList.count; next += step) {
            timelineList.positionViewAtIndex(next, ListView.Contain)
            timelineList.forceLayout()
            var item = timelineList.itemAtIndex(next)
            if (item && item.visible && !item.pendingDelete) {
                item.forceActiveFocus(Qt.OtherFocusReason)
                return true
            }
        }
        return false
    }
    property var quickReactions: ["👍", "🚀", "👀", "✅"]
    property var expandedMessageIds: ({})
    readonly property real readingWidth: Math.min(800, Math.max(0, root.width - 36))
    readonly property real authorGutterWidth: Math.max(36, Math.ceil(
        Math.max(morningStamp.advanceWidth, eveningStamp.advanceWidth)) + 4)

    TextMetrics {
        id: morningStamp
        text: root.shortTimeLabel(new Date(2000, 0, 1, 10, 58).getTime())
        font.pixelSize: Tokens.fontSizeXs
    }

    TextMetrics {
        id: eveningStamp
        text: root.shortTimeLabel(new Date(2000, 0, 1, 22, 58).getTime())
        font: morningStamp.font
    }
    property var reactionChoices: [
        { emoji: "👍", label: "Thumbs up", keywords: "yes agree approve like" },
        { emoji: "👎", label: "Thumbs down", keywords: "no disagree dislike" },
        { emoji: "❤️", label: "Heart", keywords: "love favorite thanks" },
        { emoji: "😂", label: "Laugh", keywords: "funny haha lol" },
        { emoji: "🎉", label: "Celebrate", keywords: "party congrats win" },
        { emoji: "🚀", label: "Rocket", keywords: "ship launch go fast" },
        { emoji: "👀", label: "Eyes", keywords: "looking seen watch" },
        { emoji: "✅", label: "Done", keywords: "check complete approved" },
        { emoji: "🙌", label: "Raised hands", keywords: "praise hooray great" },
        { emoji: "🔥", label: "Fire", keywords: "hot strong great" },
        { emoji: "💯", label: "Hundred", keywords: "perfect exactly agree" },
        { emoji: "👏", label: "Clap", keywords: "applause nice" },
        { emoji: "🙏", label: "Thanks", keywords: "please thank grateful" },
        { emoji: "😄", label: "Smile", keywords: "happy glad" },
        { emoji: "😮", label: "Surprised", keywords: "wow unexpected" },
        { emoji: "😢", label: "Sad", keywords: "sorry upset" },
        { emoji: "😡", label: "Angry", keywords: "mad blocked bad" },
        { emoji: "🤔", label: "Thinking", keywords: "question maybe consider" },
        { emoji: "💡", label: "Idea", keywords: "lightbulb thought insight" },
        { emoji: "⭐", label: "Star", keywords: "important favorite" },
        { emoji: "📌", label: "Pin", keywords: "save remember" },
        { emoji: "⚠️", label: "Warning", keywords: "alert caution risk" },
        { emoji: "❓", label: "Question", keywords: "help ask unsure" },
        { emoji: "➕", label: "Plus one", keywords: "add support plus" },
        { emoji: "🥳", label: "Party", keywords: "celebrate birthday hooray" },
        { emoji: "🤯", label: "Mind blown", keywords: "wow amazed shock" },
        { emoji: "😅", label: "Sweat smile", keywords: "whew relief awkward" },
        { emoji: "💪", label: "Strong", keywords: "muscle power effort" },
        { emoji: "🛠️", label: "Tools", keywords: "fix build patch" },
        { emoji: "📦", label: "Package", keywords: "ship release bundle" },
        { emoji: "🔒", label: "Locked", keywords: "secure private encrypt" },
        { emoji: "📄", label: "Document", keywords: "note file doc" },
        { emoji: "👋", label: "Wave", keywords: "hello hi bye welcome" },
        { emoji: "✨", label: "Sparkles", keywords: "polish clean shine" },
        { emoji: "🎯", label: "Bullseye", keywords: "target exact goal" },
        { emoji: "🔍", label: "Search", keywords: "inspect check look" }
    ]
    property bool openReactionPickerOnLoad: false
    property var pendingDeleteMessageIds: []
    property var deleteErrors: ({})
    readonly property bool showJumpToLatest: root.autoFollowLatest
        && root.count > 0
        && (root.hasNewerHistory || (root.contentHeight > root.height + 48 && !root.followLatest))
        && !root.pendingInitialScroll
        && !root.pendingUnreadScroll
        && !root.preservingPrepend
    signal itemSelected(var item)
    signal latestRequested()
    signal reactionRequested(string messageId, string reaction)
    signal reactionRemoveRequested(string messageId, string reaction)
    signal reactionDetailsRequested(var item, string reaction, Item source)
    signal replyRequested(var item)
    signal replyParentRequested(string messageId)
    signal threadRequested(var item)
    signal editRequested(string messageId, string body)
    signal deleteRequested(string messageId)
    signal externalLinkRequested(string link)
    signal attachmentSaveRequested(string messageId, string attachmentSelector, string displayName)
    signal attachmentFetchRequested(string messageId, var attachment)
    signal attachmentPreviewRequested(string messageId, var attachment)
    signal proofPublishRequested(string eventId)
    signal messageReferenceCopyRequested(string eventId)
    signal historyRepairRequested(string eventId)
    signal cryptoBadgeRequested(string title, string message)
    signal movementEnded()

    function messageSharingLabel(item) {
        if (!item || !item.messageId || item.deleted) {
            return ""
        }
        var state = (root.recentMessageSharing || ({}))[String(item.eventId || "")]
        if (!state || state.workspaceId !== root.workspaceId) {
            return ""
        }
        if (state.sharedWithPeer) {
            return Number(item.attachmentCount || (item.attachments || []).length) > 0
                ? "Message shared with a peer"
                : "Shared with a peer"
        }
        return Qt.platform.os === "osx" ? "Saved on this Mac" : "Saved on this device"
    }

    function authorLabel(authorDisplayName, authorDeviceId) {
        var displayName = String(authorDisplayName || "").trim()
        if (displayName.length > 0) {
            return displayName
        }
        var deviceId = String(authorDeviceId || "")
        return deviceId.length > 0 ? "Unnamed teammate" : ""
    }

    function shortDeviceId(deviceId) {
        var value = String(deviceId || "")
        return value.length > 14 ? value.slice(0, 7) + "..." + value.slice(value.length - 4) : value
    }

    function authorInitial(authorDisplayName, authorDeviceId) {
        var value = root.authorLabel(authorDisplayName, authorDeviceId)
        if (value.length === 0) {
            return "?"
        }
        var words = value.split(/[\s_-]+/).filter(function (word) { return word.length > 0 })
        if (words.length >= 2) {
            return String(words[0].slice(0, 1) + words[1].slice(0, 1)).toUpperCase()
        }
        return value.slice(0, 1).toUpperCase()
    }

    function exceptionLabel(kind) {
        if (kind === "missing_history_gap") {
            return "History missing"
        }
        if (kind === "invalid_signature") {
            return "Security check failed"
        }
        return ""
    }

    function dayLabel(physicalMs, relativeTo) {
        var value = Number(physicalMs || 0)
        if (!isFinite(value) || value <= 0) {
            return ""
        }
        var date = new Date(value)
        if (isNaN(date.getTime())) {
            return ""
        }
        var now = relativeTo === undefined ? new Date() : new Date(relativeTo)
        var todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()
        var yesterdayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1).getTime()
        var targetStart = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()
        if (targetStart === todayStart) {
            return "Today"
        }
        if (targetStart === yesterdayStart) {
            return "Yesterday"
        }
        return Qt.formatDate(date, Qt.locale().dateFormat(Locale.ShortFormat))
    }

    function timeLabel(physicalMs) {
        if (physicalMs === undefined || physicalMs === null) {
            return ""
        }
        var value = Number(physicalMs || 0)
        if (!isFinite(value) || value <= 0) {
            return ""
        }

        var date = new Date(value)
        if (isNaN(date.getTime())) {
            return ""
        }

        var now = new Date()
        if (date.getFullYear() === now.getFullYear()
                && date.getMonth() === now.getMonth()
                && date.getDate() === now.getDate()) {
            return root.shortTimeLabel(physicalMs)
        }
        return Qt.formatDate(date, Qt.locale().dateFormat(Locale.ShortFormat))
            + " · " + root.shortTimeLabel(physicalMs)
    }

    function shortTimeLabel(physicalMs) {
        if (physicalMs === undefined || physicalMs === null) {
            return ""
        }
        var value = Number(physicalMs || 0)
        if (!isFinite(value) || value <= 0) {
            return ""
        }
        var date = new Date(value)
        if (isNaN(date.getTime())) {
            return ""
        }
        return Qt.formatTime(date, Qt.locale().timeFormat(Locale.ShortFormat))
    }

    function fullTimeLabel(physicalMs) {
        const milliseconds = Number(physicalMs || 0)
        const date = new Date(milliseconds)
        return milliseconds > 0 && !isNaN(date.getTime())
            ? Qt.formatDateTime(date, Qt.locale().dateTimeFormat(Locale.LongFormat)) : ""
    }

    function channelLabel(channelName, channelId) {
        if (!root.showChannelLabels) {
            return ""
        }
        var name = String(channelName || "").trim()
        if (name.length > 0) {
            return "#" + name
        }

        var id = String(channelId || "").trim()
        return id.length > 0 ? "#" + id : ""
    }

    function compactInlineText(value, fallback) {
        var text = String(value || "").replace(/\s+/g, " ").trim()
        if (text.length === 0) {
            return fallback || ""
        }
        return text.length > 96 ? text.slice(0, 93) + "..." : text
    }

    function messageCanUseMarkdown(value) {
        // QTextDocument can fetch resources referenced by Markdown images or raw
        // HTML. Render messages containing either outside backtick code spans
        // as plain text; safe Markdown still retains headings, emphasis, lists,
        // code, quotes, and normal links without rewriting message content.
        var source = String(value === undefined || value === null ? "" : value)
        var withoutCode = source
            .replace(/```[\s\S]*?```/g, "")
            .replace(/`[^`\n]*`/g, "")
        var hasMarkdownImage = withoutCode.indexOf("![") !== -1
        var hasRawHtmlTag = /<\/?[A-Za-z][^>]*>/.test(withoutCode)
        return !hasMarkdownImage && !hasRawHtmlTag
    }

    function accessibleMessageLabel(item) {
        var source = item || {}
        var exception = root.exceptionLabel(String(source.kind || ""))
        if (exception.length > 0) {
            return exception
        }
        var author = root.authorLabel(source.authorDisplayName, source.authorDeviceId)
        return author.length > 0 ? "Message from " + author : "Message"
    }

    function setMessageExpanded(itemKey, expanded) {
        var key = String(itemKey || "")
        if (key.length === 0) {
            return
        }
        var next = Object.assign({}, root.expandedMessageIds || {})
        if (expanded) {
            next[key] = true
        } else {
            delete next[key]
        }
        root.expandedMessageIds = next
    }

    function replyPreviewLabel(replyPreview) {
        var preview = replyPreview || {}
        var author = root.authorLabel(preview.authorDisplayName, preview.authorDeviceId)
        var body = root.compactInlineText(preview.body, "message")
        return author.length > 0 ? author + ": " + body : body
    }

    function threadReplyLabel(count) {
        var value = Number(count || 0)
        return value === 1 ? "1 reply" : String(value) + " replies"
    }

    function localReactionSet(myReactions) {
        var set = {}
        var source = myReactions || []
        for (var i = 0; i < source.length; i += 1) {
            var reaction = String(source[i] || "").trim()
            if (reaction.length > 0) {
                set[reaction] = true
            }
        }
        return set
    }

    function reactionEntries(reactions, myReactions) {
        var entries = []
        var source = reactions || {}
        var mine = root.localReactionSet(myReactions)
        for (var key in source) {
            if (Object.prototype.hasOwnProperty.call(source, key)) {
                entries.push({
                    reaction: key,
                    count: source[key],
                    mine: mine[key] === true
                })
            }
        }
        entries.sort(function(left, right) {
            return Number(right.mine) - Number(left.mine) || right.count - left.count
                || left.reaction.localeCompare(right.reaction)
        })
        return entries.slice(0, 4)
    }

    function reactionKeyCount(reactions) {
        var count = 0
        var source = reactions || {}
        for (var key in source) {
            if (Object.prototype.hasOwnProperty.call(source, key)) {
                count += 1
            }
        }
        return count
    }

    function reactionTotalCount(item) {
        var reactions = (item && item.reactions) || {}
        var visible = root.reactionKeyCount(reactions)
        var count = Number((item && item.reactionCount) === undefined
            ? visible
            : item.reactionCount)
        if (!isFinite(count)) {
            count = visible
        }
        return Math.max(visible, Math.max(0, count))
    }

    function reactionOverflowLabel(item) {
        var reactions = (item && item.reactions) || {}
        var visible = root.reactionEntries(reactions, (item && item.myReactions) || []).length
        return root.reactionTotalCount(item) > visible ? "See all reactions" : ""
    }

    function quickReactionEntries(myReactions) {
        var entries = []
        var existing = root.localReactionSet(myReactions)
        for (var i = 0; i < root.quickReactions.length && entries.length < 2; i += 1) {
            var reaction = String(root.quickReactions[i] || "").trim()
            if (reaction.length > 0
                    && !Object.prototype.hasOwnProperty.call(existing, reaction)) {
                entries.push(reaction)
            }
        }
        return entries
    }

    function attachmentEntries(attachments) {
        return attachments || []
    }

    function attachmentTotalCount(item) {
        var attachments = (item && item.attachments) || []
        var count = Number((item && item.attachmentCount) === undefined
            ? attachments.length
            : item.attachmentCount)
        if (!isFinite(count)) {
            count = attachments.length
        }
        return Math.max(attachments.length, Math.max(0, count))
    }

    function attachmentOverflowLabel(item) {
        var attachments = (item && item.attachments) || []
        var hidden = root.attachmentTotalCount(item) - attachments.length
        if (hidden <= 0) {
            return ""
        }
        return String(hidden) + (hidden === 1 ? " more file" : " more files")
    }

    function scrollToLatest() {
        if (root.hasNewerHistory) {
            return
        }
        if (root.count > 0) {
            root.positionViewAtEnd()
        }
        root.followLatest = true
        root.pendingInitialScroll = false
        root.pendingUnreadScroll = false
    }

    function jumpToLatest() {
        if (root.hasNewerHistory) {
            if (root.latestRequestAvailable) {
                root.latestRequested()
            }
        } else {
            root.scrollToLatest()
        }
    }

    function scrollToOldest() {
        if (root.count > 0) {
            root.positionViewAtBeginning()
        }
        root.followLatest = false
        root.pendingInitialScroll = false
        root.pendingUnreadScroll = false
    }

    function isNearLatest() {
        return root.contentHeight <= root.height
            || root.contentY >= root.contentHeight - root.height - 48
    }

    function updateFollowLatestFromPosition() {
        if (root.autoFollowLatest
                && !root.hasNewerHistory
                && !root.pendingInitialScroll
                && !root.pendingUnreadScroll
                && !root.preservingPrepend) {
            root.followLatest = root.isNearLatest()
        }
    }

    function resetToLatestOnNextModel() {
        root.followLatest = true
        root.pendingInitialScroll = true
        root.pendingUnreadScroll = false
        if (root.autoFollowLatest) {
            Qt.callLater(function() {
                root.scrollToLatest()
            })
        }
    }

    function resetToBeginningOnNextModel() {
        root.followLatest = false
        root.pendingInitialScroll = false
        root.pendingUnreadScroll = false
        Qt.callLater(function() {
            root.positionViewAtBeginning()
        })
    }

    function unreadStartIndex() {
        var items = root.timelineModel || []
        for (var i = 0; i < items.length; i += 1) {
            if (Boolean(items[i].unreadDividerBefore)) {
                return i
            }
        }
        return -1
    }

    function scrollToUnreadStartOrLatest() {
        if (root.count === 0) {
            return
        }
        var unreadIndex = root.unreadStartIndex()
        if (unreadIndex >= 0 && unreadIndex < root.count) {
            root.positionViewAtIndex(unreadIndex, ListView.Beginning)
            root.followLatest = false
            root.pendingInitialScroll = false
            root.pendingUnreadScroll = false
            return
        }
        root.scrollToLatest()
    }

    function resetToUnreadOnNextModel() {
        root.followLatest = false
        root.pendingInitialScroll = false
        root.pendingUnreadScroll = true
        Qt.callLater(function() {
            root.scrollToUnreadStartOrLatest()
        })
    }

    function prepareForPrepend() {
        root.preservingPrepend = true
        root.preservedContentHeight = root.contentHeight
        root.preservedContentY = root.contentY
        root.followLatest = false
        root.pendingUnreadScroll = false
    }

    function cancelPrepend() {
        root.preservingPrepend = false
    }

    onAutoFollowLatestChanged: {
        if (autoFollowLatest) {
            root.resetToLatestOnNextModel()
        } else {
            root.resetToBeginningOnNextModel()
        }
    }

    onHasNewerHistoryChanged: {
        if (root.hasNewerHistory) {
            root.followLatest = false
            root.pendingInitialScroll = false
            root.pendingUnreadScroll = false
        } else if (root.pendingInitialScroll) {
            Qt.callLater(root.scrollToLatest)
        }
    }

    Column {
        anchors.centerIn: parent
        z: 10
        visible: root.timelineModel.length === 0
        width: Math.min(420, Math.max(0, root.width - 48))
        spacing: Tokens.space2

        Text {
            width: parent.width
            text: root.emptyText
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeLg
            font.weight: Font.DemiBold
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
        }

        Text {
            width: parent.width
            text: root.emptyText.indexOf("No matching") === 0
                ? "Try another search or clear the current terms."
                : "Send the first message to start the conversation."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
        }
    }

    AbstractButton {
        id: latestJump
        objectName: "jumpToLatestButton"
        visible: root.showJumpToLatest
        z: 20
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.rightMargin: 22
        anchors.bottomMargin: 18
        width: Math.max(132, latestJumpLabel.implicitWidth + 32)
        height: 34
        text: "Jump to latest"
        enabled: !root.hasNewerHistory || root.latestRequestAvailable
        activeFocusOnTab: visible

        Accessible.name: text
        Accessible.description: "Scroll to newest messages"

        background: Rectangle {
            radius: Tokens.radiusPill
            color: latestJump.hovered || latestJump.activeFocus
                ? Tokens.accentSoft
                : Tokens.surfaceRaised
            border.color: Tokens.accentBorder
            border.width: latestJump.activeFocus ? 2 : 1

            Behavior on color {
                enabled: Tokens.motionEnabled
                ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
            }
        }

        contentItem: Text {
            id: latestJumpLabel
            text: latestJump.text
            color: Tokens.accent
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }

        onClicked: root.jumpToLatest()
        ToolTip.visible: hovered
        ToolTip.text: "Scroll to newest messages"
    }

    ListView {
        id: timelineList
        anchors.fill: parent
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        spacing: 0
        model: root.timelineModel
        Accessible.role: Accessible.List
        Accessible.name: root.conversationLabel
        ScrollBar.vertical: ScrollBar {
            policy: ScrollBar.AsNeeded
        }

        Component.onCompleted: {
            if (root.autoFollowLatest) {
                Qt.callLater(function() {
                    root.scrollToLatest()
                })
            }
        }

        onCountChanged: {
            if (root.pendingUnreadScroll) {
                Qt.callLater(function() {
                    root.scrollToUnreadStartOrLatest()
                })
            } else if (root.count > 0 && root.autoFollowLatest
                    && !root.preservingPrepend
                    && (root.pendingInitialScroll || root.followLatest)) {
                Qt.callLater(function() {
                    root.scrollToLatest()
                })
            }
        }

        onContentHeightChanged: {
            if (root.preservingPrepend) {
                var delta = root.contentHeight - root.preservedContentHeight
                if (delta > 0) {
                    root.contentY = root.preservedContentY + delta
                }
                root.preservingPrepend = false
            } else if (root.pendingUnreadScroll) {
                Qt.callLater(function() {
                    root.scrollToUnreadStartOrLatest()
                })
            } else if (root.count > 0 && root.autoFollowLatest
                    && (root.pendingInitialScroll || root.followLatest)) {
                Qt.callLater(function() {
                    root.scrollToLatest()
                })
            }
        }

        onContentYChanged: root.updateFollowLatestFromPosition()

        onMovementEnded: {
            root.updateFollowLatestFromPosition()
            root.movementEnded()
        }

        delegate: Rectangle {
        id: row
        objectName: "timelineMessageRow"
        required property int index
        required property var modelData
        width: root.width
        readonly property string rowMessageId: String(row.modelData.messageId || "")
        readonly property string rowEventId: String(row.modelData.eventId || "")
        readonly property string rowItemKey: row.rowMessageId.length > 0 ? row.rowMessageId : row.rowEventId
        readonly property bool selectedRow: row.rowItemKey.length > 0 && row.rowItemKey === root.selectedItemKey
        readonly property bool historyGapRow: row.modelData.kind === "missing_history_gap"
        readonly property bool invalidSignatureRow: row.modelData.kind === "invalid_signature"
        readonly property bool warningRow: row.historyGapRow || row.invalidSignatureRow
        readonly property bool unreadDividerBefore: Boolean(row.modelData.unreadDividerBefore)
        readonly property bool messageDeleted: Boolean(row.modelData.deleted)
        readonly property bool pendingLocal: Boolean(row.modelData.pendingLocal)
        readonly property bool dayBoundary: Boolean(row.modelData.dayBoundary)
            && root.dayLabel(row.modelData.physicalMs).length > 0
        readonly property bool grouped: Boolean(row.modelData.groupedWithPrevious)
            && !row.warningRow && !row.unreadDividerBefore && !row.dayBoundary
        readonly property bool pendingDelete: row.rowMessageId.length > 0
            && root.pendingDeleteMessageIds.indexOf(row.rowMessageId) !== -1
        readonly property bool hasMessageActions: !row.pendingLocal && !row.pendingDelete
            && (row.rowMessageId.length > 0 || row.rowEventId.length > 0)
        readonly property bool canReply: root.actionsEnabled && row.rowMessageId.length > 0
            && !row.messageDeleted && !row.warningRow && !row.pendingDelete
        readonly property bool rowHovered: rowHover.hovered
        readonly property int dayOffset: row.dayBoundary ? 34 : 0
        readonly property int unreadOffset: (row.unreadDividerBefore ? 34 : 0) + row.dayOffset
        readonly property int bodyLineLimit: row.warningRow ? 4 : 8
        readonly property real bodyCollapsedMaxHeight: Math.ceil(
            bodyText.font.pixelSize * 1.35 * row.bodyLineLimit
        )
        readonly property bool bodyExpanded: root.expandedMessageIds[row.rowItemKey] === true
        readonly property bool bodyOverflowing:
            bodyText.contentHeight > row.bodyCollapsedMaxHeight + 1
        readonly property real contentAreaHeight: Math.max(
            row.warningRow ? 52 : (row.grouped ? 28 : 64),
            contentColumn.implicitHeight + (row.grouped ? Tokens.space2 : Tokens.space6)
        )
        activeFocusOnTab: !row.pendingDelete
        visible: !row.pendingDelete
        color: Tokens.surfaceBase
        height: row.pendingDelete ? 0 : row.unreadOffset + row.contentAreaHeight

        Rectangle {
            id: rowBackdrop
            anchors.horizontalCenter: parent.horizontalCenter
            y: row.unreadOffset + 2
            width: Math.min(root.width - 16, root.readingWidth + 28)
            height: Math.max(0, row.contentAreaHeight - 4)
            radius: Tokens.radiusMd
            color: row.warningRow
                ? Tokens.warningSurface
                : row.pendingLocal
                    ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.08)
                : row.selectedRow
                    ? Tokens.accentSoft
                    : row.rowHovered
                        ? Tokens.hoverWash
                        : "transparent"
            border.color: row.selectedRow || row.activeFocus
                ? Tokens.accentBorder
                : (row.warningRow ? Tokens.warning : "transparent")
            border.width: row.activeFocus ? 2 : (row.selectedRow || row.warningRow ? 1 : 0)

            Behavior on color {
                enabled: Tokens.motionEnabled
                ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
            }
        }

        Accessible.role: Accessible.ListItem
        Accessible.name: root.accessibleMessageLabel(row.modelData)
        Accessible.description: row.warningRow
            ? "Timeline warning"
            : row.pendingLocal
                ? String(row.modelData.deliveryState || "Saving on this device")
                : (root.messageSharingLabel(row.modelData).length > 0
                    ? root.messageSharingLabel(row.modelData) + ". " : "")
                    + (row.grouped && root.fullTimeLabel(row.modelData.physicalMs).length > 0
                        ? root.fullTimeLabel(row.modelData.physicalMs) + ". " : "")
                    + (row.hasMessageActions
                        ? "Enter for message details. Tab to select text. Shift+F10 for message actions."
                        : "Enter opens message details.")
        Accessible.onPressAction: root.itemSelected(row.modelData)

        function openMessageActions() {
            if (!row.hasMessageActions) {
                return false
            }
            rowMenu.popup(messageActionsButton, 0, messageActionsButton.height)
            return true
        }

        function copy() {
            if (bodyText.length === 0 || row.pendingDelete) {
                return false
            }
            if (bodyText.selectedText.length > 0) {
                bodyText.copy()
            } else {
                const cursor = bodyText.cursorPosition
                bodyText.selectAll()
                bodyText.copy()
                bodyText.cursorPosition = cursor
                bodyText.deselect()
            }
            return true
        }

        HoverHandler {
            id: rowHover
            enabled: !row.pendingDelete
        }

        Timer {
            id: smokeReactionPickerTimer
            interval: 850
            repeat: false
            onTriggered: {
                if (root.openReactionPickerOnLoad
                        && row.index === 0
                        && row.rowMessageId.length > 0
                        && !reactionPicker.visible) {
                    reactionPicker.open()
                }
            }
        }

        Component.onCompleted: {
            if (root.openReactionPickerOnLoad && row.index === 0) {
                smokeReactionPickerTimer.restart()
            }
        }

        Keys.onPressed: function (event) {
            if (event.key === Qt.Key_Menu || (event.key === Qt.Key_F10
                    && (event.modifiers & Qt.ShiftModifier))) {
                event.accepted = row.openMessageActions()
            } else if (!row.activeFocus) {
                return
            } else if (event.matches(StandardKey.Copy)) {
                event.accepted = row.copy()
            } else if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
                event.accepted = root.focusAdjacentMessage(row.index, event.key === Qt.Key_Up ? -1 : 1)
            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter
                    || event.key === Qt.Key_Space) {
                root.itemSelected(row.modelData)
                event.accepted = true
            } else if (event.key === Qt.Key_R && event.modifiers === Qt.NoModifier
                    && row.canReply) {
                root.replyRequested(row.modelData)
                event.accepted = true
            }
        }

        Item {
            visible: row.dayBoundary
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: 34

            RowLayout {
                width: root.readingWidth
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.verticalCenter: parent.verticalCenter
                spacing: 10

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.hairlineBorder
                }

                Rectangle {
                    implicitWidth: dayDividerText.implicitWidth + 20
                    implicitHeight: 22
                    radius: Tokens.radiusPill
                    color: Tokens.surfaceRaised
                    border.width: 1
                    border.color: Tokens.hairlineBorder

                    Text {
                        id: dayDividerText
                        anchors.centerIn: parent
                        text: root.dayLabel(row.modelData.physicalMs)
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.hairlineBorder
                }
            }
        }

        Item {
            visible: row.unreadDividerBefore
            anchors.top: parent.top
            anchors.topMargin: row.dayOffset
            anchors.left: parent.left
            anchors.right: parent.right
            height: 34

            RowLayout {
                width: root.readingWidth
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.verticalCenter: parent.verticalCenter
                spacing: 10

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.accent
                    opacity: 0.45
                }

                Rectangle {
                    implicitWidth: unreadDividerText.implicitWidth + 18
                    implicitHeight: 22
                    radius: Tokens.radiusPill
                    color: Tokens.accentSoft
                    border.width: 1
                    border.color: Tokens.accentBorder

                    Text {
                        id: unreadDividerText
                        anchors.centerIn: parent
                        text: "New messages"
                        color: Tokens.accent
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.accent
                    opacity: 0.45
                }
            }
        }

        MouseArea {
            anchors.fill: parent
            scrollGestureEnabled: false
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            hoverEnabled: true
            cursorShape: Qt.ArrowCursor
            onClicked: function (mouse) {
                if (mouse.button === Qt.RightButton
                        && !row.warningRow && !row.pendingLocal
                        && (row.rowMessageId.length > 0 || row.rowEventId.length > 0)) {
                    rowMenu.popup()
                } else {
                    root.itemSelected(row.modelData)
                }
            }
        }

        RowLayout {
            id: contentRow
            anchors.top: parent.top
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.topMargin: row.unreadOffset + (row.grouped ? 4 : 10)
            width: root.readingWidth
            height: Math.max(row.grouped ? 20 : 36, contentColumn.implicitHeight)
            spacing: Tokens.space3

            Item {
                Layout.preferredWidth: root.authorGutterWidth
                Layout.preferredHeight: row.grouped ? 18 : 36
                Layout.alignment: Qt.AlignTop

                TimelineAuthorMark {
                    anchors.left: parent.left
                    anchors.top: parent.top
                    width: 36
                    height: 36
                    visible: !row.grouped
                    Accessible.ignored: true
                    warning: row.warningRow
                    encrypted: row.modelData.encrypted
                    authorDeviceId: String(row.modelData.authorDeviceId || "")
                    authorAvatarId: String(row.modelData.authorAvatarId || "")
                    workspaceId: root.workspaceId
                    label: row.warningRow
                        ? ""
                        : root.authorInitial(row.modelData.authorDisplayName, row.modelData.authorDeviceId)
                }

                Text {
                    id: groupedStamp
                    objectName: "timelineGroupedTimestamp"
                    width: parent.width
                    anchors.verticalCenter: parent.verticalCenter
                    visible: row.grouped && (row.rowHovered || row.activeFocus || bodyText.activeFocus)
                    text: root.shortTimeLabel(row.modelData.physicalMs)
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    horizontalAlignment: Text.AlignRight
                    elide: Text.ElideRight
                    ToolTip.visible: stampHover.hovered && groupedStamp.text.length > 0
                    ToolTip.text: root.fullTimeLabel(row.modelData.physicalMs)
                    HoverHandler { id: stampHover }
                }
            }

            ColumnLayout {
                id: contentColumn
                Layout.fillWidth: true
                spacing: Tokens.space1

                TimelineHeaderRow {
                    Layout.fillWidth: true
                    visible: !row.grouped
                    primaryLabel: row.historyGapRow
                        ? root.exceptionLabel(row.modelData.kind)
                        : row.invalidSignatureRow
                            ? root.exceptionLabel(row.modelData.kind)
                            : root.authorLabel(row.modelData.authorDisplayName, row.modelData.authorDeviceId)
                    channelLabel: root.channelLabel(row.modelData.channelName, row.modelData.channelId)
                    timeLabel: root.showChannelLabels ? root.timeLabel(row.modelData.physicalMs)
                        : root.shortTimeLabel(row.modelData.physicalMs)
                    timeDescription: root.fullTimeLabel(row.modelData.physicalMs)
                }

                Item {
                    id: parentReplyPreview
                    objectName: "replyParentPreview"
                    Layout.fillWidth: true
                    Layout.preferredHeight: visible ? replyPreviewSurface.implicitHeight : 0
                    readonly property var preview: row.modelData.replyPreview || null
                    readonly property string parentMessageId: parentReplyPreview.preview
                        ? String(parentReplyPreview.preview.messageId || "")
                        : ""
                    readonly property string previewLabel: parentReplyPreview.preview
                        ? root.replyPreviewLabel(parentReplyPreview.preview)
                        : ""
                    visible: parentReplyPreview.previewLabel.length > 0
                    activeFocusOnTab: visible && parentMessageId.length > 0

                    Accessible.role: Accessible.Button
                    Accessible.name: "Go to replied message"
                    Accessible.description: previewLabel
                    Accessible.onPressAction: parentReplyPreview.activate()

                    function activate() {
                        if (parentReplyPreview.parentMessageId.length > 0) {
                            root.replyParentRequested(parentReplyPreview.parentMessageId)
                        }
                    }

                    TimelineReplyPreview {
                        id: replyPreviewSurface
                        anchors.fill: parent
                        Accessible.ignored: true
                        label: parentReplyPreview.previewLabel
                        highlighted: parentReplyPreview.activeFocus || replyPreviewMouse.containsMouse
                        avatarId: parentReplyPreview.preview
                            ? String(parentReplyPreview.preview.authorAvatarId || "")
                            : ""
                        authorDeviceId: parentReplyPreview.preview
                            ? String(parentReplyPreview.preview.authorDeviceId || "")
                            : ""
                        authorDisplayName: parentReplyPreview.preview
                            ? String(parentReplyPreview.preview.authorDisplayName || "")
                            : ""
                        workspaceId: root.workspaceId
                    }

                    Rectangle {
                        anchors.fill: parent
                        radius: Tokens.radiusSm
                        color: "transparent"
                        border.color: parentReplyPreview.activeFocus ? Tokens.accent : "transparent"
                        border.width: parentReplyPreview.activeFocus ? 2 : 0
                    }

                    MouseArea {
                        id: replyPreviewMouse
                        anchors.fill: parent
                        scrollGestureEnabled: false
                        enabled: parentReplyPreview.parentMessageId.length > 0
                        hoverEnabled: true
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: parentReplyPreview.activate()
                    }

                    Keys.onPressed: function (event) {
                        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter
                                || event.key === Qt.Key_Space) {
                            parentReplyPreview.activate()
                            event.accepted = true
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    TextEdit {
                        id: bodyText
                        objectName: "timelineMessageBody"
                        Layout.fillWidth: true
                        Layout.preferredHeight: row.bodyExpanded
                            ? bodyText.contentHeight
                            : Math.min(bodyText.contentHeight, row.bodyCollapsedMaxHeight)
                        text: String(row.modelData.body || "")
                        textFormat: row.warningRow
                                || !root.messageCanUseMarkdown(row.modelData.body)
                            ? TextEdit.PlainText
                            : TextEdit.MarkdownText
                        color: row.warningRow
                            ? Tokens.warningText
                            : (row.messageDeleted ? Tokens.textMuted : Tokens.textStrong)
                        font.pixelSize: row.warningRow ? Tokens.fontSizeMd : Tokens.fontSizeLg
                        font.italic: row.messageDeleted
                        wrapMode: TextEdit.Wrap
                        readOnly: true
                        selectByMouse: true
                        selectByKeyboard: true
                        persistentSelection: true
                        activeFocusOnTab: text.length > 0 && !row.pendingDelete
                        cursorVisible: activeFocus
                        clip: !row.bodyExpanded

                        Accessible.role: Accessible.EditableText
                        Accessible.name: "Message text"
                        Accessible.description: "Read-only text. Select and copy as needed."
                        Accessible.readOnly: true

                        Rectangle {
                            anchors.fill: parent
                            visible: bodyText.activeFocus
                            radius: Tokens.radiusSm
                            border.color: Tokens.accentBorder
                            color: "transparent"
                        }

                        Keys.onEscapePressed: function(event) {
                            if (bodyText.selectedText.length > 0) {
                                bodyText.deselect()
                            } else {
                                row.forceActiveFocus()
                            }
                            event.accepted = true
                        }

                        onLinkActivated: function(link) {
                            root.externalLinkRequested(link)
                        }
                    }

                    TimelineEncryptedBadge {
                        Layout.preferredHeight: visible ? implicitHeight : 0
                        Layout.preferredWidth: visible ? implicitWidth : 0
                        encrypted: row.modelData.encrypted
                        kind: String(row.modelData.kind || "")
                        warningRow: row.warningRow
                        bodyDecrypted: Boolean(row.modelData.bodyDecrypted)
                        messageDeleted: row.messageDeleted
                        onActivated: function (title, message) {
                            root.cryptoBadgeRequested(title, message)
                        }
                    }

                    TimelineRepairChip {
                        visible: row.historyGapRow
                        Layout.preferredHeight: visible ? implicitHeight : 0
                        Layout.preferredWidth: visible ? implicitWidth : 0
                        repairEnabled: root.historyRepairEnabled
                        addressAvailable: root.historyRepairHasAddress
                        busy: root.historyRepairBusy
                        onRepairRequested: root.historyRepairRequested(row.rowEventId)
                    }

                    TimelineActionChip {
                        id: messageActionsButton
                        objectName: "timelineMessageActionsButton"
                        visible: row.hasMessageActions
                        label: "⋯"
                        accessibleLabel: "Message actions"
                        tooltip: "Open actions for this message"
                        minimumWidth: 30
                        quiet: true
                        onActivated: row.openMessageActions()
                    }
                }

                Text {
                    objectName: "pendingDeliveryStatus"
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: row.pendingLocal
                        ? String(row.modelData.deliveryState || "Saving on this device...")
                        : root.messageSharingLabel(row.modelData)
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                }

                TimelineActionChip {
                    id: bodyExpansionAction
                    objectName: "messageExpansionButton"
                    Layout.preferredWidth: 90
                    Layout.preferredHeight: 24
                    visible: row.bodyOverflowing || row.bodyExpanded
                    label: row.bodyExpanded ? "Show less" : "Show more"
                    tooltip: row.bodyExpanded
                        ? "Collapse message"
                        : "Read full message"
                    minimumWidth: 90
                    onActivated: {
                        root.followLatest = false
                        root.setMessageExpanded(row.rowItemKey, !row.bodyExpanded)
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: text.length > 0 && !row.messageDeleted
                    text: String(root.deleteErrors[row.rowMessageId] || "")
                    textFormat: Text.PlainText
                    color: Tokens.dangerText
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.AlertMessage
                }

                Flow {
                    id: actionFlow
                    Layout.fillWidth: true
                    Layout.preferredHeight: visible && implicitHeight > 0 ? implicitHeight : 0
                    visible: !row.warningRow && !row.pendingLocal
                    spacing: 6

                    Repeater {
                        model: root.attachmentEntries(row.modelData.attachments)

                        delegate: TimelineAttachmentChip {
                            id: attachmentChip
                            objectName: "timelineAttachmentChip"
                            required property var modelData
                            readonly property string attachmentBlobHash: String(attachmentChip.modelData.blobHash || "")

                            messageId: row.rowMessageId
                            selector: String(attachmentChip.modelData.attachmentId || "").length > 0
                                ? String(attachmentChip.modelData.attachmentId)
                                : attachmentBlobHash
                            displayName: String(attachmentChip.modelData.displayName || "attachment")
                            mediaType: String(attachmentChip.modelData.mediaType || "application/octet-stream")
                            byteLen: Number(attachmentChip.modelData.byteLen || 0)
                            available: attachmentChip.modelData.localBlobAvailable !== false
                            previewAvailable: root.supportsAttachmentPreview
                                ? root.supportsAttachmentPreview(attachmentChip.modelData) : false
                            actionsEnabled: root.actionsEnabled
                            fetchState: root.attachmentFetchStatus
                                ? root.attachmentFetchStatus(attachmentChip.messageId, attachmentChip.selector)
                                : ""
                            onSaveRequested: function (messageId, selector, displayName) {
                                root.attachmentSaveRequested(messageId, selector, displayName)
                            }
                            onFetchRequested: function (messageId) {
                                root.attachmentFetchRequested(messageId, attachmentChip.modelData)
                            }
                            onPreviewRequested: function (messageId) {
                                root.attachmentPreviewRequested(messageId, attachmentChip.modelData)
                            }
                        }
                    }

                    TimelineOverflowChip {
                        label: root.attachmentOverflowLabel(row.modelData)
                        minimumWidth: 78
                        maximumWidth: 160
                    }

                    Repeater {
                        model: root.reactionEntries(row.modelData.reactions, row.modelData.myReactions)

                        delegate: TimelineReactionChip {
                            id: reactionChip
                            objectName: "timelineReactionCount"
                            required property var modelData

                            messageId: row.rowMessageId
                            reaction: String(reactionChip.modelData.reaction || "")
                            count: Number(reactionChip.modelData.count || 0)
                            mine: Boolean(reactionChip.modelData.mine)
                            actionsEnabled: root.actionsEnabled
                            messageDeleted: row.messageDeleted
                            warningRow: row.warningRow
                            onDetailsRequested: root.reactionDetailsRequested(
                                row.modelData, reactionChip.reaction, reactionChip)
                        }
                    }

                    TimelineOverflowChip {
                        id: reactionOverflowChip
                        objectName: "timelineAllReactions"
                        label: root.reactionOverflowLabel(row.modelData)
                        clickable: root.actionsEnabled && row.rowMessageId.length > 0
                            && !row.messageDeleted && !row.warningRow
                        minimumWidth: 92
                        maximumWidth: 170
                        onActivated: root.reactionDetailsRequested(row.modelData, "", reactionOverflowChip)
                    }

                    TimelineThreadChip {
                        label: root.threadReplyLabel(row.modelData.threadReplyCount)
                        latestReplyLabel: row.modelData.threadLatestReply
                            ? root.replyPreviewLabel(row.modelData.threadLatestReply)
                            : ""
                        visible: Number(row.modelData.threadReplyCount || 0) > 0
                            && !row.warningRow
                        onOpenRequested: root.threadRequested(row.modelData)
                    }

                }
            }
        }

        FocusScope {
            id: hoverActions
            anchors.right: contentRow.right
            anchors.rightMargin: messageActionsButton.visible ? messageActionsButton.width + 6 : 0
            y: Math.max(2, row.unreadOffset - 10)
            width: hoverActionsRow.implicitWidth + 12
            height: 32
            readonly property bool shown: !row.warningRow && !row.pendingLocal
                && root.actionsEnabled && !row.pendingDelete
                && (row.rowHovered || row.activeFocus || hoverActions.activeFocus
                    || reactionPicker.visible) && !rowMenu.visible
            opacity: shown ? 1 : 0
            visible: opacity > 0.01

            Behavior on opacity {
                enabled: Tokens.motionEnabled
                NumberAnimation {
                    duration: Tokens.motionQuickMs
                    easing.type: Easing.OutCubic
                }
            }

            Rectangle {
                anchors.fill: parent
                radius: Tokens.radiusMd
                color: Tokens.surfaceRaised
                border.width: 1
                border.color: Tokens.cardBorder
            }

            Row {
                id: hoverActionsRow
                anchors.centerIn: parent
                spacing: 4

                Repeater {
                    model: root.quickReactionEntries(row.modelData.myReactions)

                    delegate: TimelineQuickReactionChip {
                        id: quickReactionChip
                        required property var modelData
                        readonly property string reactionText: String(quickReactionChip.modelData || "")

                        anchors.verticalCenter: hoverActionsRow.verticalCenter
                        messageId: row.rowMessageId
                        reaction: quickReactionChip.reactionText
                        actionsEnabled: root.actionsEnabled
                        messageDeleted: row.messageDeleted
                        warningRow: row.warningRow
                        onAddRequested: function (messageId, reaction) {
                            root.reactionRequested(messageId, reaction)
                        }
                    }
                }

                TimelineActionChip {
                    anchors.verticalCenter: hoverActionsRow.verticalCenter
                    objectName: "timelineAddReaction"
                    label: "+"
                    accessibleLabel: "Add reaction"
                    tooltip: "Add reaction"
                    minimumWidth: 30
                    visible: Boolean(row.modelData.messageId) && !row.modelData.deleted
                    onActivated: reactionPicker.open()
                }

                TimelineActionChip {
                    anchors.verticalCenter: parent.verticalCenter
                    label: "Reply"
                    tooltip: "Reply in conversation"
                    minimumWidth: 52
                    visible: Boolean(row.modelData.messageId) && !row.modelData.deleted
                    onActivated: root.replyRequested(row.modelData)
                }

            }
        }

        ReactionPicker {
            id: reactionPicker

            anchorItem: hoverActions
            choices: root.reactionChoices
            existingReactions: row.modelData.reactions || ({})
            myReactions: row.modelData.myReactions || []
            messageId: row.rowMessageId
            actionsEnabled: root.actionsEnabled
            messageDeleted: row.messageDeleted
            warningRow: row.warningRow
            onReactionRequested: function (messageId, reaction) {
                root.reactionRequested(messageId, reaction)
            }
            onReactionRemoveRequested: function (messageId, reaction) {
                root.reactionRemoveRequested(messageId, reaction)
            }
        }

        Menu {
            id: rowMenu
            objectName: "timelineMessageActionsMenu"

            MenuItem {
                objectName: "timelineReplyInConversationAction"
                text: "Reply in conversation"
                visible: row.canReply
                onTriggered: root.replyRequested(row.modelData)
            }

            MenuItem {
                text: "See reactions"
                visible: root.reactionTotalCount(row.modelData) > 0 && !row.messageDeleted && !row.warningRow
                onTriggered: root.reactionDetailsRequested(row.modelData, "", row)
            }

            MenuItem {
                text: "Add reaction"
                visible: root.actionsEnabled && row.rowMessageId.length > 0 && !row.messageDeleted && !row.warningRow
                onTriggered: reactionPicker.open()
            }

            MenuItem {
                text: "Reply in thread"
                visible: Boolean(row.modelData.messageId) && !row.modelData.deleted && !row.warningRow
                onTriggered: root.threadRequested(row.modelData)
            }

            MenuItem {
                objectName: "timelineCopyMessageAction"
                text: bodyText.selectedText.length > 0 ? "Copy selection" : "Copy message"
                visible: String(row.modelData.body || "").length > 0
                onTriggered: row.copy()
            }

            MenuItem {
                text: "Edit message"
                enabled: root.actionsEnabled && Boolean(row.modelData.canEdit)
                    && Boolean(row.modelData.messageId)
                    && !row.modelData.deleted && !Boolean(row.modelData.bodyTruncated)
                onTriggered: root.editRequested(row.modelData.messageId || "", row.modelData.body || "")
            }

            MenuItem {
                objectName: "destructive"
                text: "Delete message"
                enabled: root.actionsEnabled && Boolean(row.modelData.canDelete)
                    && Boolean(row.modelData.messageId)
                    && !row.modelData.deleted
                onTriggered: root.deleteRequested(row.modelData.messageId || "")
            }

            MenuSeparator {
                visible: root.actionsEnabled && row.rowEventId.length > 0
            }

            MenuItem {
                text: "Copy message reference"
                visible: row.rowEventId.length > 0
                onTriggered: root.messageReferenceCopyRequested(row.rowEventId)
            }

            MenuItem {
                text: "Share message with a peer…"
                visible: root.actionsEnabled && row.rowEventId.length > 0
                enabled: root.historyRepairEnabled
                onTriggered: root.proofPublishRequested(row.rowEventId)
            }
        }
    }
    }
}
