pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Popup {
    id: root
    objectName: "composerTeammateSuggestions"

    required property TextEdit editor
    property string workspaceId: ""
    property string channelId: ""
    property string ownDeviceId: ""
    property var localMembers: []
    property var privateParticipantIds: null
    property var searchMembers: null
    property bool available: false

    property var token: null
    property var matches: []
    property int currentIndex: 0
    property int revision: 0
    property string requestToken: ""
    property bool applying: false

    parent: Overlay.overlay
    width: Math.min(340, parent ? parent.width - 24 : 340)
    height: Math.min(204, matches.length * 34 + 12)
    padding: 6
    focus: false
    modal: false
    closePolicy: Popup.NoAutoClose

    onAvailableChanged: root.clear()
    onWorkspaceIdChanged: root.clear()
    onChannelIdChanged: root.clear()
    onPrivateParticipantIdsChanged: root.clear()

    function clear() {
        debounce.stop()
        root.requestToken = ""
        root.token = null
        root.matches = []
        root.close()
    }

    function update() {
        if (root.applying) {
            return
        }
        if (!root.available || !root.editor.activeFocus || root.workspaceId.length === 0
                || root.channelId.length === 0 || root.editor.selectedText.length > 0) {
            root.clear()
            return
        }
        const end = root.editor.cursorPosition
        const match = /(?:^|\s)@([^\s@]*)$/.exec(root.editor.text.slice(0, end))
        if (!match) {
            root.clear()
            return
        }
        const query = match[1]
        const start = end - query.length - 1
        if (root.token && root.token.start === start && root.token.end === end
                && root.token.query === query) {
            return
        }
        root.clear()
        root.token = { start: start, end: end, query: query }
        debounce.restart()
    }

    function updatePosition() {
        if (!root.parent) {
            return
        }
        const field = root.editor.cursorRectangle
        const point = root.editor.mapToItem(root.parent, field.x, field.y)
        root.x = Math.min(Math.max(12, point.x), root.parent.width - root.width - 12)
        root.y = Math.max(12, point.y - root.height - 8)
    }

    function showMembers(rows) {
        if (!root.token || !root.editor.activeFocus) {
            return
        }
        const query = root.token.query.toLowerCase()
        const allowed = root.privateParticipantIds === null ? null
            : new Set(root.privateParticipantIds)
        const seen = new Set()
        const candidates = []
        for (const member of rows) {
            const id = String(member.deviceId || "")
            const name = String(member.displayName || "Unnamed teammate").replace(/\s+/g, " ").trim()
            if (id.length === 0 || id === root.ownDeviceId || seen.has(id)
                    || (allowed !== null && !allowed.has(id))) {
                continue
            }
            const excerpt = id.slice(-8)
            if (query.length > 0 && !name.toLowerCase().includes(query)
                    && !id.toLowerCase().includes(query)) {
                continue
            }
            seen.add(id)
            candidates.push({ name: name, code: excerpt, deviceId: id })
        }
        const codeCounts = new Map()
        for (const candidate of candidates) {
            codeCounts.set(candidate.code, (codeCounts.get(candidate.code) || 0) + 1)
        }
        for (const candidate of candidates) {
            if (codeCounts.get(candidate.code) > 1) {
                candidate.code = candidate.deviceId
            }
        }
        const previous = root.matches[root.currentIndex]
        root.matches = candidates.slice(0, 6)
        const previousIndex = previous ? root.matches.findIndex(function(item) {
            return item.deviceId === previous.deviceId
        }) : -1
        root.currentIndex = Math.max(0, previousIndex)
        if (root.matches.length > 0) {
            root.updatePosition()
            root.open()
        } else {
            root.close()
        }
    }

    function finishSearch(workspaceId, token, page) {
        if (workspaceId !== root.workspaceId || token !== root.requestToken || !root.token) {
            return
        }
        root.requestToken = ""
        root.showMembers(Array.from((page || {}).members || []).concat(root.localMembers))
    }

    function move(offset) {
        if (!root.visible || root.matches.length === 0) {
            return false
        }
        root.currentIndex = (root.currentIndex + offset + root.matches.length) % root.matches.length
        choices.positionViewAtIndex(root.currentIndex, ListView.Contain)
        return true
    }

    function accept(index) {
        const candidate = root.matches[index]
        if (!root.visible || !root.token || !candidate) {
            return false
        }
        const start = root.token.start
        const end = root.token.end
        const needsSpace = !/^\s/.test(root.editor.text.slice(end))
        const reference = "@" + candidate.name + " (" + candidate.code + ")" + (needsSpace ? " " : "")
        root.applying = true
        if (root.editor.text.slice(start, end) === "@" + root.token.query) {
            root.editor.remove(start, end)
            root.editor.insert(start, reference)
            root.editor.cursorPosition = start + reference.length
        }
        root.clear()
        root.applying = false
        return true
    }

    Connections {
        target: root.editor

        function onTextChanged() { root.update() }
        function onCursorPositionChanged() { root.update() }
        function onActiveFocusChanged() { root.update() }
        function onSelectedTextChanged() { root.update() }
    }

    Timer {
        id: debounce
        interval: 160
        onTriggered: {
            if (!root.token) {
                return
            }
            root.showMembers(root.localMembers)
            if (root.token.query.length > 0 && typeof root.searchMembers === "function") {
                root.requestToken = "mention:" + (++root.revision)
                if (!root.searchMembers(root.token.query, root.requestToken)) {
                    root.requestToken = ""
                }
            }
        }
    }

    background: Rectangle {
        color: Tokens.surfaceRaised
        radius: Tokens.radiusMd
        border.color: Tokens.cardBorder
    }

    contentItem: ListView {
        id: choices
        clip: true
        model: root.matches

        delegate: ItemDelegate {
            required property var modelData
            required property int index
            objectName: "composerTeammateSuggestion"
            width: ListView.view.width
            height: Math.max(34, implicitHeight)
            leftPadding: 9
            rightPadding: 9
            highlighted: index === root.currentIndex
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            text: modelData.name + " · " + modelData.code
            Accessible.name: modelData.name + ", device code " + modelData.code
            onClicked: root.accept(index)
        }
    }
}
