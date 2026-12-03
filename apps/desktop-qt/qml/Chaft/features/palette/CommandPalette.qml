pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Popup {
    id: palette

    // The App root window and its action registry. Both are set by App.qml.
    property var app
    property var actions: []
    property int maxChannelResults: 12
    property var previousFocusItem: null
    property bool activatedResult: false

    readonly property string trimmedQuery: queryField.text.trim()
    property int selectedIndex: 0

    width: Math.min(560, parent ? Math.max(240, parent.width - Tokens.space4 * 2) : 560)
    height: Math.min(implicitHeight, parent ? Math.max(200, parent.height - Tokens.space4 * 2) : implicitHeight)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.max(Tokens.space4, Math.round(parent.height * 0.12)) : 0
    modal: true
    focus: true
    padding: Tokens.space2
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    background: Rectangle {
        radius: Tokens.radiusLg
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.cardBorder
    }

    onOpened: {
        palette.previousFocusItem = palette.app ? palette.app.activeFocusItem : null
        palette.activatedResult = false
        queryField.text = ""
        palette.selectedIndex = palette.firstEnabledIndex(palette.results)
        queryField.forceActiveFocus()
    }

    onClosed: {
        // Restore the sidebar's channel-search worker state in case the
        // palette dispatched its own query while open.
        if (app && app.runtimeWorkReady) {
            chaftController.searchWorkspaceChannels(
                app.searchHasTerms ? app.trimmedSearchQuery : "")
        }
        if (!palette.activatedResult
                && palette.previousFocusItem
                && palette.previousFocusItem.forceActiveFocus) {
            var target = palette.previousFocusItem
            Qt.callLater(function() {
                target.forceActiveFocus()
            })
        }
        palette.previousFocusItem = null
    }

    Timer {
        id: channelSearchDebounce
        interval: 120
        repeat: false
        onTriggered: {
            if (palette.app
                    && palette.app.runtimeWorkReady
                    && chaftController.searchQueryHasTerms(palette.trimmedQuery)) {
                chaftController.searchWorkspaceChannels(palette.trimmedQuery)
            }
        }
    }

    function fuzzyScore(query, candidate) {
        var q = String(query || "").toLowerCase()
        var c = String(candidate || "").toLowerCase()
        if (q.length === 0) {
            return 0
        }
        var score = 0
        var searchFrom = 0
        var streak = 0
        for (var qi = 0; qi < q.length; qi++) {
            var found = c.indexOf(q.charAt(qi), searchFrom)
            if (found < 0) {
                return -1
            }
            streak = found === searchFrom && qi > 0 ? streak + 1 : 1
            score += streak
            if (found === 0) {
                score += 3
            } else {
                var previous = c.charAt(found - 1)
                if (previous === " " || previous === "-" || previous === "_" || previous === "#") {
                    score += 2
                }
            }
            searchFrom = found + 1
        }
        return score
    }

    function firstEnabledIndex(rows) {
        for (var i = 0; i < rows.length; i++) {
            if (rows[i].enabledNow) {
                return i
            }
        }
        return rows.length > 0 ? 0 : -1
    }

    function workspaceCandidates() {
        if (!palette.app) {
            return []
        }
        var items = palette.app.workspaceRailItems || []
        return items.length > 1 ? items : []
    }

    function workspaceRow(workspace) {
        var workspaceId = String((workspace && workspace.workspaceId) || "")
        var active = palette.app && workspaceId === String(palette.app.currentWorkspaceId() || "")
        return {
            kind: "workspace",
            rowId: "workspace:" + workspaceId,
            label: String((workspace && workspace.name) || "Workspace"),
            detail: active ? "Current workspace" : "Workspace",
            keys: "",
            enabledNow: !active,
            channelId: "",
            workspaceId: workspaceId,
            action: null
        }
    }

    function channelCandidates() {
        var rows = []
        var seen = ({})
        var loaded = (palette.app && palette.app.channels) || []
        for (var i = 0; i < loaded.length; i++) {
            var channelId = String(loaded[i].channelId || "")
            if (channelId.length === 0 || seen[channelId]) {
                continue
            }
            seen[channelId] = true
            rows.push(loaded[i])
        }
        if (palette.trimmedQuery.length > 0
                && chaftController.channelSearchQuery === palette.trimmedQuery) {
            var results = chaftController.channelSearchResults || []
            for (var j = 0; j < results.length; j++) {
                var resultChannelId = String(results[j].channelId || "")
                if (resultChannelId.length === 0 || seen[resultChannelId]) {
                    continue
                }
                seen[resultChannelId] = true
                rows.push(results[j])
            }
        }
        return rows
    }

    function channelRow(channel) {
        var directMessage = palette.app && palette.app.channelIsDirectMessage(channel)
        var archived = palette.app && palette.app.channelArchived(channel)
        var displayName = palette.app
            ? palette.app.channelDisplayName(channel)
            : String(channel.name || "")
        return {
            kind: "channel",
            rowId: "channel:" + String(channel.channelId || ""),
            label: (directMessage ? "@ " : "# ") + displayName,
            detail: directMessage
                ? "Direct message"
                : (archived ? "Archived room" : (Boolean(channel.isPrivate) ? "Private room" : "Room")),
            keys: "",
            enabledNow: true,
            channelId: String(channel.channelId || ""),
            workspaceId: "",
            action: null
        }
    }

    function actionRow(action) {
        return {
            kind: "action",
            rowId: "action:" + String(action.id || ""),
            label: String(action.label || ""),
            detail: palette.actionCategory(action),
            keys: String(action.shortcut || ""),
            enabledNow: Boolean(action.enabled === undefined || action.enabled()),
            channelId: "",
            workspaceId: "",
            action: action
        }
    }

    function actionCategory(action) {
        var actionId = String((action && action.id) || "")
        if (actionId === "toggle-setup" || actionId === "switch-theme") {
            return "Settings"
        }
        if (actionId === "join-workspace" || actionId === "create-workspace"
                || actionId === "switch-workspace") {
            return "Workspace"
        }
        if (actionId === "new-channel" || actionId === "toggle-mute-room") {
            return "Room"
        }
        if (actionId === "new-dm" || actionId === "invite-people") {
            return "People"
        }
        if (actionId === "focus-composer" || actionId === "attach-file") {
            return "Compose"
        }
        if (actionId === "focus-search" || actionId === "jump-latest"
                || actionId === "jump-oldest" || actionId === "toggle-inspector") {
            return "Navigation"
        }
        if (actionId === "toggle-sync-drawer" || actionId === "toggle-live-sync"
                || actionId === "sync-now" || actionId === "pull-peer"
                || actionId === "push-peer" || actionId === "reindex-search") {
            return "Sync"
        }
        if (actionId === "backup-now") {
            return "Backup"
        }
        if (actionId === "lock-runtime") {
            return "Security"
        }
        if (actionId === "shortcut-overlay") {
            return "Help"
        }
        return "Action"
    }

    function scoredRows(candidates, labelFor) {
        var scored = []
        for (var i = 0; i < candidates.length; i++) {
            var score = palette.fuzzyScore(palette.trimmedQuery, labelFor(candidates[i]))
            if (score >= 0) {
                scored.push({ entry: candidates[i], score: score, order: i })
            }
        }
        scored.sort(function (left, right) {
            return right.score !== left.score
                ? right.score - left.score
                : left.order - right.order
        })
        return scored
    }

    readonly property var results: {
        var rows = []
        var channels = palette.channelCandidates()
        var workspaces = palette.workspaceCandidates()
        var actionList = palette.actions || []
        var enabledActions = []
        var disabledActions = []
        var i
        if (palette.trimmedQuery.length === 0) {
            for (i = 0; i < channels.length && i < palette.maxChannelResults; i++) {
                rows.push(palette.channelRow(channels[i]))
            }
            for (i = 0; i < workspaces.length; i++) {
                var wsRow = palette.workspaceRow(workspaces[i])
                if (wsRow.enabledNow) {
                    rows.push(wsRow)
                }
            }
            for (i = 0; i < actionList.length; i++) {
                var r = palette.actionRow(actionList[i])
                if (r.enabledNow) {
                    enabledActions.push(r)
                }
            }
            return rows.concat(enabledActions)
        }

        var scoredChannels = palette.scoredRows(channels, function (channel) {
            var displayName = palette.app
                ? palette.app.channelDisplayName(channel)
                : String(channel.name || "")
            return displayName + " " + String(channel.name || "")
        })
        for (i = 0; i < scoredChannels.length && i < palette.maxChannelResults; i++) {
            rows.push(palette.channelRow(scoredChannels[i].entry))
        }
        var scoredWorkspaces = palette.scoredRows(workspaces, function (ws) {
            return String((ws && ws.name) || "")
        })
        for (i = 0; i < scoredWorkspaces.length; i++) {
            rows.push(palette.workspaceRow(scoredWorkspaces[i].entry))
        }
        var scoredActions = palette.scoredRows(actionList, function (action) {
            return String(action.label || "") + " "
                + String(action.keywords || "") + " "
                + palette.actionCategory(action)
        })
        for (i = 0; i < scoredActions.length; i++) {
            var ar = palette.actionRow(scoredActions[i].entry)
            if (ar.enabledNow) {
                enabledActions.push(ar)
            } else {
                disabledActions.push(ar)
            }
        }
        return rows.concat(enabledActions).concat(disabledActions)
    }

    onResultsChanged: {
        if (palette.selectedIndex >= palette.results.length
                || palette.selectedIndex < 0
                || (palette.results[palette.selectedIndex]
                    && !palette.results[palette.selectedIndex].enabledNow)) {
            palette.selectedIndex = palette.firstEnabledIndex(palette.results)
        }
    }

    function moveSelection(step) {
        var total = palette.results.length
        if (total === 0) {
            return
        }
        var next = palette.selectedIndex
        for (var attempt = 0; attempt < total; attempt++) {
            next = (next + step + total) % total
            if (palette.results[next].enabledNow) {
                break
            }
        }
        palette.selectedIndex = next
        resultsList.positionViewAtIndex(next, ListView.Contain)
    }

    function activateRow(row) {
        if (!row || !row.enabledNow) {
            return
        }
        palette.activatedResult = true
        palette.close()
        if (row.kind === "channel") {
            palette.app.selectChannelId(row.channelId, true)
        } else if (row.kind === "workspace") {
            palette.app.selectWorkspaceId(row.workspaceId)
        } else if (row.action && row.action.run) {
            row.action.run()
        }
    }

    function activateSelected() {
        if (palette.selectedIndex >= 0 && palette.selectedIndex < palette.results.length) {
            palette.activateRow(palette.results[palette.selectedIndex])
        }
    }

    contentItem: ColumnLayout {
        spacing: Tokens.space2

        TextField {
            id: queryField
            Layout.fillWidth: true
            placeholderText: "Jump to a room, teammate, workspace, or action"
            Accessible.name: "Command palette"
            Accessible.description: "Search rooms, DMs, workspaces, and actions; Up and Down move, Enter runs"
            onTextChanged: {
                palette.selectedIndex = palette.firstEnabledIndex(palette.results)
                channelSearchDebounce.restart()
            }
            Keys.onPressed: function (event) {
                if (event.key === Qt.Key_Down) {
                    palette.moveSelection(1)
                    event.accepted = true
                } else if (event.key === Qt.Key_Up) {
                    palette.moveSelection(-1)
                    event.accepted = true
                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                    palette.activateSelected()
                    event.accepted = true
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: palette.results.length === 0
            spacing: Tokens.space1

            Text {
                Layout.fillWidth: true
                text: "No results"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                text: "Try a room name, teammate, workspace, or action."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }
        }

        ListView {
            id: resultsList
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(
                contentHeight,
                palette.parent ? Math.max(120, palette.parent.height - 200) : 336)
            visible: palette.results.length > 0
            clip: true
            interactive: contentHeight > height
            model: palette.results
            spacing: 1
            Accessible.role: Accessible.List
            Accessible.name: "Command palette results"

            delegate: Rectangle {
                id: resultDelegate
                required property var modelData
                required property int index

                readonly property bool current: resultDelegate.index === palette.selectedIndex

                width: ListView.view.width
                implicitHeight: 34
                radius: Tokens.radiusSm
                color: resultDelegate.current
                    ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.18)
                    : (resultRowMouse.containsMouse
                        ? Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                        : "transparent")
                opacity: resultDelegate.modelData.enabledNow ? 1 : 0.45

                Accessible.role: Accessible.ListItem
                Accessible.name: resultDelegate.modelData.label
                Accessible.description: resultDelegate.modelData.detail
                    + (resultDelegate.modelData.enabledNow ? "" : ", unavailable")
                Accessible.onPressAction: palette.activateRow(resultDelegate.modelData)

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.space2
                    anchors.rightMargin: Tokens.space2
                    spacing: Tokens.space2

                    Text {
                        Layout.fillWidth: true
                        text: resultDelegate.modelData.label
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: resultDelegate.current ? Font.Medium : Font.Normal
                        elide: Text.ElideRight
                    }

                    Rectangle {
                        visible: resultDelegate.modelData.detail.length > 0
                        implicitWidth: categoryLabel.implicitWidth + 10
                        implicitHeight: 18
                        radius: Tokens.radiusXs
                        color: Tokens.surfaceBase
                        border.width: 1
                        border.color: Tokens.borderSubtle

                        Text {
                            id: categoryLabel
                            anchors.centerIn: parent
                            text: resultDelegate.modelData.detail
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                        }
                    }

                    Rectangle {
                        visible: resultDelegate.modelData.keys.length > 0
                        implicitWidth: keycapText.implicitWidth + 10
                        implicitHeight: 20
                        radius: Tokens.radiusXs
                        color: Tokens.surfaceBase
                        border.width: 1
                        border.color: Tokens.borderSubtle

                        Text {
                            id: keycapText
                            anchors.centerIn: parent
                            text: resultDelegate.modelData.keys
                            color: Tokens.textStrong
                            font.family: Tokens.fontMono
                            font.pixelSize: Tokens.fontSizeXs
                        }
                    }
                }

                MouseArea {
                    id: resultRowMouse
                    anchors.fill: parent
                    scrollGestureEnabled: false
                    hoverEnabled: true
                    cursorShape: resultDelegate.modelData.enabledNow
                        ? Qt.PointingHandCursor
                        : Qt.ArrowCursor
                    onPositionChanged: {
                        if (resultDelegate.modelData.enabledNow) {
                            palette.selectedIndex = resultDelegate.index
                        }
                    }
                    onClicked: palette.activateRow(resultDelegate.modelData)
                }
            }
        }

        Text {
            Layout.fillWidth: true
            text: "↑↓ select · Enter run · Esc close"
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            elide: Text.ElideRight
        }
    }
}
