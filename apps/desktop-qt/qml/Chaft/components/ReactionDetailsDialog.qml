pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root
    objectName: "reactionDetailsDialog"
    property string activeWorkspaceId: ""
    property string activeChannelId: ""
    property bool roomAccessible: false
    property var requestPage: null
    property var requestReactionChange: null
    property bool reactionChangeAvailable: false
    property string pendingReaction: ""
    property bool pendingReactionAdd: false
    property string reactionChangeError: ""
    property string workspaceId: ""
    property string channelId: ""
    property string messageId: ""
    property string highlightedReaction: ""
    property Item returnFocusItem: null
    property var groups: []
    readonly property var displayedGroups: {
        var index = root.groups.findIndex(function(group) { return group.reaction === root.highlightedReaction })
        return index > 0 ? [root.groups[index]].concat(root.groups.slice(0, index), root.groups.slice(index + 1))
            : root.groups
    }
    property int totalGroups: 0
    property double totalReactions: 0
    property int nextOffset: 0
    property int requestRevision: 0
    property bool loading: false
    property bool loadFailed: false

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(440, parent ? parent.width - Tokens.space4 * 2 : 440)
    modal: true
    focus: true
    title: "Reactions"
    closePolicy: Popup.CloseOnEscape

    onActiveWorkspaceIdChanged: root.closeIfRouteChanged()
    onActiveChannelIdChanged: root.closeIfRouteChanged()
    onRoomAccessibleChanged: root.closeIfRouteChanged()
    onOpened: closeButton.forceActiveFocus()
    onClosed: {
        root.requestRevision += 1
        var previousFocus = root.returnFocusItem
        root.returnFocusItem = null
        root.groups = []
        root.loading = false
        root.pendingReaction = ""
        root.reactionChangeError = ""
        if (previousFocus) {
            Qt.callLater(function() {
                if (previousFocus && previousFocus.visible) {
                    previousFocus.forceActiveFocus()
                }
            })
        }
    }

    function present(item, reaction, source) {
        var targetChannel = String((item && item.channelId) || "")
        var targetMessage = String((item && item.messageId) || "")
        if (!root.roomAccessible || !item || item.deleted || targetChannel.length === 0
                || targetChannel !== root.activeChannelId || targetMessage.length === 0) {
            return false
        }
        root.workspaceId = root.activeWorkspaceId
        root.channelId = targetChannel
        root.messageId = targetMessage
        root.highlightedReaction = String(reaction || "")
        root.returnFocusItem = source
        root.groups = []
        root.totalGroups = 0
        root.totalReactions = 0
        root.nextOffset = 0
        root.open()
        root.loadPage()
        return true
    }

    function closeIfRouteChanged() {
        if (root.visible && (!root.roomAccessible || root.workspaceId !== root.activeWorkspaceId
                || root.channelId !== root.activeChannelId)) {
            root.returnFocusItem = null
            root.close()
        }
    }

    function loadPage() {
        if (root.loading || root.nextOffset < 0 || typeof root.requestPage !== "function") {
            return
        }
        root.requestRevision += 1
        root.loading = root.requestPage(root.workspaceId, root.channelId,
            root.messageId, root.nextOffset, root.requestRevision)
        root.loadFailed = !root.loading
    }

    function changeReaction(group, source) {
        if (!root.visible || !root.roomAccessible || !root.reactionChangeAvailable
                || root.pendingReaction.length > 0 || root.loading
                || root.workspaceId !== root.activeWorkspaceId || root.channelId !== root.activeChannelId
                || typeof root.requestReactionChange !== "function") {
            return false
        }
        const reaction = String(group.reaction || "")
        const current = root.groups.find(function(row) { return row.reaction === reaction })
        if (!current || reaction.length === 0) {
            return false
        }
        if (source && source.activeFocus) {
            closeButton.forceActiveFocus()
        }
        root.reactionChangeError = ""
        root.pendingReaction = reaction
        root.pendingReactionAdd = current.mine !== true
        if (!root.requestReactionChange(root.workspaceId, root.channelId, root.messageId,
                reaction, root.pendingReactionAdd)) {
            root.pendingReaction = ""
            root.reactionChangeError = "Couldn’t change your reaction. Try again."
            return false
        }
        return true
    }

    function finishReactionChange(workspaceId, messageId, reaction, added, success) {
        if (!root.visible || !root.roomAccessible || workspaceId !== root.workspaceId
                || workspaceId !== root.activeWorkspaceId || root.channelId !== root.activeChannelId
                || messageId !== root.messageId || reaction !== root.pendingReaction
                || added !== root.pendingReactionAdd) {
            return
        }
        root.pendingReaction = ""
        if (!success) {
            root.reactionChangeError = "Couldn’t change your reaction. Try again."
            return
        }
        root.groups = []
        root.nextOffset = 0
        root.highlightedReaction = reaction
        root.loadPage()
        closeButton.forceActiveFocus()
    }

    function finishPage(revision, page) {
        if (!root.visible || revision !== root.requestRevision || !root.loading) {
            return
        }
        root.loading = false
        root.loadFailed = !page || page.groups === undefined
        if (root.loadFailed) {
            return
        }
        var visibleGroups = new Set(root.groups.map(function(group) { return group.reaction }))
        root.groups = root.groups.concat(Array.from(page.groups).filter(function(group) {
            return !visibleGroups.has(group.reaction)
        }))
        root.nextOffset = page.nextOffset === null || page.nextOffset === undefined
            ? -1 : Number(page.nextOffset)
        root.totalGroups = Number(page.totalGroups || 0)
        root.totalReactions = Number(page.totalReactions || 0)
    }

    function namesFor(group) {
        var names = Array.from(group.names || [])
        if (Number(group.unlistedCount || 0) > 0) {
            names.push(String(group.unlistedCount) + " more")
        }
        return names.join(", ")
    }

    contentItem: ColumnLayout {
        spacing: Tokens.space3

        Label {
            objectName: "reactionDetailsSummary"
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            text: root.loadFailed ? "Couldn’t load reactions. Try again."
                : (root.groups.length === 0 && root.loading ? "Loading reactions…"
                    : (root.totalReactions === 0 ? "No reactions yet"
                        : String(root.totalReactions) + (root.totalReactions === 1 ? " reaction" : " reactions")
                            + " · " + String(root.totalGroups) + (root.totalGroups === 1 ? " kind" : " kinds")))
        }

        Label {
            Layout.fillWidth: true
            visible: root.reactionChangeError.length > 0
            text: root.reactionChangeError
            color: Tokens.warningText
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }

        ScrollView {
            id: reactionScroll
            objectName: "reactionDetailsList"
            visible: root.groups.length > 0
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(groupList.implicitHeight, root.parent
                ? Math.max(60, Math.min(300, root.parent.height - 220)) : 300)
            clip: true
            activeFocusOnTab: visible
            contentWidth: availableWidth
            contentHeight: groupList.implicitHeight
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

            Keys.onPressed: function(event) {
                if (event.key === Qt.Key_Up || event.key === Qt.Key_Down
                        || event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown) {
                    var area = reactionScroll.contentItem
                    var direction = event.key === Qt.Key_Up || event.key === Qt.Key_PageUp ? -1 : 1
                    var distance = event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown
                        ? reactionScroll.height : 34
                    area.contentY = Math.max(0, Math.min(area.contentHeight - area.height,
                        area.contentY + direction * distance))
                    event.accepted = true
                }
            }

            ColumnLayout {
                id: groupList
                width: reactionScroll.availableWidth
                spacing: Tokens.space1

                Repeater {
                    model: root.displayedGroups

                    delegate: Rectangle {
                        id: groupRow
                        required property var modelData
                        Layout.fillWidth: true
                        implicitHeight: groupContents.implicitHeight + Tokens.space2 * 2
                        radius: Tokens.radiusSm
                        color: root.highlightedReaction === groupRow.modelData.reaction
                            ? Tokens.accentSoft : "transparent"

                        RowLayout {
                            id: groupContents
                            anchors.fill: parent
                            anchors.margins: Tokens.space2
                            spacing: Tokens.space2

                            Label {
                                Layout.preferredWidth: 84
                                Layout.maximumWidth: 100
                                text: String(groupRow.modelData.reaction)
                                textFormat: Text.PlainText
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            Label {
                                Layout.preferredWidth: 30
                                text: String(groupRow.modelData.count)
                                color: Tokens.textMuted
                            }

                            Label {
                                Layout.fillWidth: true
                                text: root.namesFor(groupRow.modelData)
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                color: Tokens.textMuted
                            }

                            Button {
                                id: changeButton
                                objectName: "reactionDetailsChangeButton"
                                visible: typeof root.requestReactionChange === "function"
                                enabled: root.reactionChangeAvailable && !root.loading && root.pendingReaction.length === 0
                                flat: true
                                text: root.pendingReaction === groupRow.modelData.reaction
                                    ? (root.pendingReactionAdd ? "Adding…" : "Removing…")
                                    : (groupRow.modelData.mine ? "Remove" : "Add")
                                Accessible.name: (groupRow.modelData.mine ? "Remove your reaction " : "Add your reaction ")
                                    + String(groupRow.modelData.reaction)
                                onClicked: root.changeReaction(groupRow.modelData, changeButton)
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true

            Button {
                id: moreButton
                objectName: "reactionDetailsLoadMore"
                visible: root.loadFailed || (root.groups.length > 0 && root.nextOffset >= 0)
                enabled: !root.loading && root.pendingReaction.length === 0
                text: root.loadFailed ? "Retry" : (root.loading ? "Loading…" : "Load more")
                onClicked: root.loadPage()
            }

            Item { Layout.fillWidth: true }

            Button {
                id: closeButton
                text: "Done"
                onClicked: root.close()
            }
        }
    }
}
