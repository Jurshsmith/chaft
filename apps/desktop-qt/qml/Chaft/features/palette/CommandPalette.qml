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
    property bool peopleOnly: false
    property string selectedRowId: ""
    property string activationError: ""
    property var directMessageTarget: ({})
    readonly property var directMessageAttempt: {
        var attempt = app && app.workspaceStatus ? app.workspaceStatus.directMessageAttempt : ({})
        return attempt.source === "palette" && attempt.workspaceId === directMessageTarget.workspaceId
            && attempt.deviceId === directMessageTarget.deviceId ? attempt : ({})
    }
    onDirectMessageAttemptChanged: if (opened && directMessageAttempt.outcome === "opened") finishActivation()

    function finishActivation() {
        activatedResult = true
        close()
    }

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

    onAboutToShow: {
        palette.previousFocusItem = palette.app ? palette.app.activeFocusItem : null
        palette.activatedResult = false
        palette.activationError = ""
        palette.directMessageTarget = ({})
        palette.selectedRowId = ""
        queryField.text = ""
    }

    onOpened: {
        palette.selectedIndex = palette.firstEnabledIndex(palette.results)
        queryField.forceActiveFocus()
    }

    onClosed: {
        // Restore the sidebar's channel-search worker state in case the
        // palette dispatched its own query while open.
        channelSearchDebounce.stop()
        if (!palette.peopleOnly && app && app.runtimeWorkReady) {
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
        palette.peopleOnly = false
    }

    function openForPeople() {
        if (palette.opened && !palette.peopleOnly && app && app.runtimeWorkReady) {
            chaftController.searchWorkspaceChannels(
                app.searchHasTerms ? app.trimmedSearchQuery : "")
        }
        palette.peopleOnly = true
        if (palette.opened) {
            channelSearchDebounce.stop()
            queryField.text = ""
            palette.selectedIndex = palette.firstEnabledIndex(palette.results)
            queryField.forceActiveFocus()
            return
        }
        palette.open()
    }

    Timer {
        id: channelSearchDebounce
        interval: 120
        repeat: false
        onTriggered: {
            if (!palette.peopleOnly && palette.app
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

    function peopleRows() {
        if (!palette.app || !chaftController.hasRuntimeWorkspace) {
            return []
        }
        var names = Object.create(null)
        var workspaceId = String(palette.app.currentWorkspaceId() || "")
        var localDeviceId = String(chaftController.deviceId || "")
        var rows = (palette.app.members || []).filter(function(member) {
            return String(member.deviceId || "").length > 0
        }).map(function(member) {
            var deviceId = String(member.deviceId)
            var personal = deviceId === localDeviceId
            var name = personal ? "You" : palette.app.memberLabel(member)
            var nameKey = name.toLocaleLowerCase()
            names[nameKey] = (names[nameKey] || 0) + 1
            return {
                kind: "person",
                rowId: "person:" + workspaceId + ":" + deviceId,
                label: name,
                displayName: name,
                deviceId: deviceId,
                workspaceId: workspaceId,
                detail: personal ? "Personal notes" : "Message",
                keys: "",
                enabledNow: palette.app.runtimeWorkReady,
                personal: personal,
                nameKey: nameKey
            }
        })
        rows.forEach(function(row) {
            if (!row.personal && (names[row.nameKey] > 1
                    || row.label === palette.app.unnamedPersonLabel(row.deviceId))) {
                row.label += " · " + row.deviceId.slice(-8)
            }
        })
        return rows.sort(function(left, right) {
            return left.label.localeCompare(right.label)
        })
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
        if (actionId === "focus-search" || actionId === "next-unread" || actionId === "jump-latest"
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

    function rankMatches(records) {
        return records.sort(function(left, right) {
            if (left.row.enabledNow !== right.row.enabledNow) {
                return left.row.enabledNow ? -1 : 1
            }
            if (left.exact !== right.exact) {
                return left.exact ? -1 : 1
            }
            return right.score - left.score || left.order - right.order
        }).map(function(match) { return match.row })
    }

    readonly property var results: {
        var people = palette.peopleOnly || palette.trimmedQuery.length > 0
            ? palette.peopleRows() : []
        if (palette.peopleOnly && palette.trimmedQuery.length === 0) {
            return people
        }
        var scoredPeople = palette.scoredRows(people, function(person) {
            return person.label + " " + person.deviceId
        })
        if (palette.peopleOnly) {
            return scoredPeople.map(function(match) { return match.entry })
        }
        var rows = []
        var channels = palette.channelCandidates()
        var workspaces = palette.workspaceCandidates()
        var actionList = palette.actions || []
        var enabledActions = []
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
        var matches = []
        var query = palette.trimmedQuery.toLocaleLowerCase()
        function appendMatch(match, row, name) {
            matches.push({
                row: row, score: match.score, order: matches.length,
                exact: name.toLocaleLowerCase() === query
            })
        }
        for (i = 0; i < scoredChannels.length && i < palette.maxChannelResults; i++) {
            var channel = scoredChannels[i].entry
            appendMatch(scoredChannels[i], palette.channelRow(channel),
                        palette.app.channelDisplayName(channel))
        }
        for (i = 0; i < scoredPeople.length; i++) {
            var person = scoredPeople[i].entry
            appendMatch(scoredPeople[i], person, person.displayName)
        }
        var scoredWorkspaces = palette.scoredRows(workspaces, function (ws) {
            return String((ws && ws.name) || "")
        })
        for (i = 0; i < scoredWorkspaces.length; i++) {
            var ws = palette.workspaceRow(scoredWorkspaces[i].entry)
            appendMatch(scoredWorkspaces[i], ws, ws.label)
        }
        var scoredActions = palette.scoredRows(actionList, function (action) {
            return String(action.label || "") + " "
                + String(action.keywords || "") + " "
                + palette.actionCategory(action)
        })
        for (i = 0; i < scoredActions.length; i++) {
            var ar = palette.actionRow(scoredActions[i].entry)
            appendMatch(scoredActions[i], ar, ar.label)
        }
        return palette.rankMatches(matches)
    }

    onResultsChanged: {
        var retainedIndex = palette.results.findIndex(function(row) {
            return row.enabledNow && row.rowId === palette.selectedRowId
        })
        palette.selectedIndex = retainedIndex >= 0
            ? retainedIndex : palette.firstEnabledIndex(palette.results)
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
        palette.selectedRowId = palette.results[next].rowId
        resultsList.positionViewAtIndex(next, ListView.Contain)
    }

    function activateRow(row) {
        if (!row || !row.enabledNow) {
            return
        }
        if (row.kind === "person") {
            if (palette.directMessageAttempt.outcome === "opening") return
            if (row.workspaceId !== String(palette.app.currentWorkspaceId() || "")
                    || !palette.app.memberByDeviceId(row.deviceId)) {
                palette.activationError = "This teammate is no longer available in this workspace."
                return
            }
            var existing = palette.app.existingDirectMessageChannel(row.deviceId)
            palette.directMessageTarget = row
            if (!palette.app.startDirectMessage(row.deviceId, row.displayName, "palette")) {
                if (palette.directMessageAttempt.outcome === "failed") return
                palette.activationError = palette.app.workspaceOperationInFlight
                    ? "A workspace update is in progress. Try again when it finishes."
                    : "Couldn’t open this conversation. Try again."
                return
            }
            if (!existing.channelId) return
            Qt.callLater(palette.app.focusComposer)
        } else if (row.action && row.action.id === "new-dm") {
            palette.openForPeople()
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
            objectName: "paletteQueryField"
            Layout.fillWidth: true
            placeholderText: palette.peopleOnly
                ? "Search teammates by name or device code"
                : "Jump to a room, teammate, workspace, or action"
            Accessible.name: palette.peopleOnly ? "Message a teammate" : "Command palette"
            Accessible.description: "Use Up and Down to move, Return to select"
            onTextChanged: {
                palette.activationError = ""
                palette.selectedRowId = ""
                palette.selectedIndex = palette.firstEnabledIndex(palette.results)
                if (!palette.peopleOnly) {
                    channelSearchDebounce.restart()
                }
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
                text: palette.peopleOnly
                    ? "Try another name or use a teammate’s device code."
                    : "Try a room name, teammate, workspace, or action."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }
        }

        Text {
            Layout.fillWidth: true
            visible: palette.activationError.length > 0
            text: palette.activationError
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }

        RowLayout {
            Layout.fillWidth: true
            visible: ["opening", "failed", "saved"].includes(palette.directMessageAttempt.outcome)
            Text {
                Layout.fillWidth: true
                text: palette.directMessageAttempt.outcome === "opening" ? "Opening conversation…"
                    : palette.directMessageAttempt.outcome === "saved" ? "Conversation saved. Open it when ready."
                    : "Couldn’t start this conversation."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.StatusBar
            }
            Button {
                visible: palette.directMessageAttempt.outcome !== "opening"
                enabled: palette.app && !palette.app.workspaceOperationInFlight
                text: palette.directMessageAttempt.outcome === "saved" ? "Open conversation" : "Try again"
                onClicked: {
                    palette.activationError = ""
                    var attempt = palette.directMessageAttempt
                    if (palette.app.workspaceStatus.retryDirectMessage(attempt) && attempt.outcome === "saved") {
                        palette.finishActivation()
                    } else if (attempt.outcome === "saved") {
                        palette.activationError = "The conversation list is still updating. Try opening it again."
                    }
                }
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
            Accessible.name: palette.peopleOnly ? "Teammates" : "Command palette results"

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

        Button {
            Layout.fillWidth: true
            visible: palette.app && (palette.peopleOnly || palette.trimmedQuery.length > 0)
                && palette.app.memberCount > palette.app.members.length
            text: "Load more teammates"
            enabled: palette.app && palette.app.runtimeWorkReady
            onClicked: chaftController.loadMoreMembers()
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
