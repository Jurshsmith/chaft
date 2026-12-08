import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: pane
    objectName: "workspaceSearchResults"
    required property var app
    readonly property var rows: pane.searchRows()
    readonly property var highlightTerms: String(app.normalizedSearchQuery || "").split(/\s+/)
        .filter(function(term) { return term.length > 0 })
        .sort(function(a, b) { return b.length - a.length })
        .slice(0, 20)
    property string selectedKey: ""
    property string pendingActivationQuery: ""
    property string messageSearchError: ""
    property string channelSearchError: ""
    readonly property bool messageSearchFailed: messageSearchError.length > 0
    readonly property bool channelSearchFailed: channelSearchError.length > 0
    readonly property bool queryTooLong: (typeof chaftController !== "undefined"
            && typeof chaftController.searchQueryWithinLimit === "function"
            && !chaftController.searchQueryWithinLimit(app.trimmedSearchQuery))
        || messageSearchError.includes("512 bytes") || channelSearchError.includes("512 bytes")
    readonly property string searchFailureText: {
        if (queryTooLong) {
            return "That search is too long. Shorten it to continue."
        }
        if (messageSearchFailed && channelSearchFailed) {
            return "Couldn’t search local history. Showing matches from this view."
        }
        if (messageSearchFailed) {
            return "Couldn’t search all messages. Showing matches from this view."
        }
        return channelSearchFailed ? "Couldn’t search all rooms. Showing available matches." : ""
    }
    color: Tokens.surfaceBase

    function clearSearchErrors() {
        messageSearchError = ""
        channelSearchError = ""
    }

    function reportSearchError(workspaceId, query, channelSearch, detail) {
        if (query !== app.trimmedSearchQuery || workspaceId !== app.currentWorkspaceId()) {
            return
        }
        pendingActivationQuery = ""
        var error = String(detail || "Search failed")
        if (channelSearch) {
            channelSearchError = error
        } else {
            messageSearchError = error
        }
    }

    function runSearch() {
        clearSearchErrors()
        var query = app.trimmedSearchQuery
        var workspaceId = app.currentWorkspaceId()
        if (!chaftController.searchWorkspaceMessages(query)) {
            reportSearchError(workspaceId, query, false, chaftController.syncStatus)
        }
        if (!chaftController.searchWorkspaceChannels(query)) {
            reportSearchError(workspaceId, query, true, chaftController.syncStatus)
        }
    }

    function matchPattern() {
        const escaped = pane.highlightTerms.map(function(term) {
            return term.replace(/[.*+?^$\{\}()|[\]\\]/g, "\\$&")
        })
        return escaped.length > 0 ? new RegExp(escaped.join("|"), "gi") : null
    }

    function escapeSnippet(text) {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    }

    function messageSnippet(value) {
        const source = String(value || "Message").replace(/\s+/g, " ").trim()
        const match = pane.matchPattern()
        const first = match ? source.search(match) : -1
        const start = Math.max(0, first - 48)
        return (start > 0 ? "…" : "") + source.slice(start, start + 240)
            + (source.length > start + 240 ? "…" : "")
    }

    function highlightedText(text) {
        const pattern = pane.matchPattern()
        if (!pattern) {
            return pane.escapeSnippet(text)
        }
        let cursor = 0
        let result = ""
        let match
        while ((match = pattern.exec(text)) !== null) {
            result += pane.escapeSnippet(text.slice(cursor, match.index))
                + '<b><font color="' + Tokens.textStrong + '">'
                + pane.escapeSnippet(match[0]) + '</font></b>'
            cursor = pattern.lastIndex
        }
        return result + pane.escapeSnippet(text.slice(cursor))
    }

    function messageDate(physicalMs) {
        const milliseconds = Number(physicalMs || 0)
        const date = new Date(milliseconds)
        return milliseconds > 0 && !isNaN(date.getTime())
            ? date.toLocaleString(Qt.locale(), Locale.ShortFormat) : ""
    }

    function searchRows() {
        if (!app.searchHasTerms || !app.loadedSearchAvailable) {
            return []
        }
        var rows = app.filteredChannels.map(function(channel) {
            return {
                key: "conversation/" + channel.channelId,
                channelId: channel.channelId,
                label: app.channelDisplayName(channel),
                detail: app.channelIsDirectMessage(channel) ? "Direct message" : "Room"
            }
        })
        var messages = app.runtimeSearchReady ? app.runtimeSearchTimeline
            : ((!app.runtimeWorkReady || !app.indexedSearchHasTerms || messageSearchFailed)
                ? app.localSearchTimeline : [])
        for (var i = 0; i < messages.length; ++i) {
            var message = messages[i]
            if (!message.messageId || !message.channelId || message.deleted) {
                continue
            }
            var channel = app.channelById(message.channelId)
            var conversation = channel.channelId === message.channelId && app.hasChannelId(message.channelId)
                ? app.channelDisplayName(channel)
                : String(message.channelName || "Conversation")
            var author = app.itemAuthorLabel(message)
            rows.push({
                key: "message/" + message.messageId,
                channelId: message.channelId,
                label: conversation + (author ? " · " + author : ""),
                detail: pane.messageSnippet(message.body),
                timestamp: pane.messageDate(message.physicalMs),
                message: message
            })
        }
        return rows
    }

    function indexOfSelection() {
        return pane.rows.findIndex(function(row) { return row.key === pane.selectedKey })
    }

    function moveSelection(direction) {
        if (pane.rows.length === 0) {
            return false
        }
        var current = pane.indexOfSelection()
        var next = current < 0 ? (direction < 0 ? pane.rows.length - 1 : 0)
            : Math.min(pane.rows.length - 1, Math.max(0, current + direction))
        pane.selectedKey = pane.rows[next].key
        resultsList.positionViewAtIndex(next, ListView.Contain)
        return true
    }

    function activateSelection() {
        var index = pane.indexOfSelection()
        if (index >= 0) {
            return pane.openResult(pane.rows[index])
        }
        if (pane.app.searchResultsLoading) {
            pane.pendingActivationQuery = pane.app.trimmedSearchQuery
            return true
        }
        return pane.rows.length > 0 && pane.openResult(pane.rows[0])
    }

    function activateWhenReady() {
        if (!pane.visible || pane.pendingActivationQuery.length === 0 || pane.app.searchResultsLoading) {
            return
        }
        const query = pane.pendingActivationQuery
        pane.pendingActivationQuery = ""
        if (query === pane.app.trimmedSearchQuery) {
            pane.activateSelection()
        }
    }

    function openResult(result) {
        if (!pane.app.selectChannelId(result.channelId, false)) {
            return false
        }
        if (result.message) {
            return pane.app.openTimelineMessageById(result.message.messageId)
        } else {
            pane.app.focusComposer()
        }
        return true
    }

    Connections {
        target: typeof chaftController !== "undefined" ? chaftController : null
        function onWorkspaceSearchFailed(workspaceId, query, channelSearch, error) {
            pane.reportSearchError(workspaceId, query, channelSearch, error)
        }
    }

    Connections {
        target: pane.app
        function onTrimmedSearchQueryChanged() {
            pane.selectedKey = ""
            pane.pendingActivationQuery = ""
            pane.clearSearchErrors()
        }
        function onSearchResultsLoadingChanged() { Qt.callLater(pane.activateWhenReady) }
    }

    onVisibleChanged: {
        if (!visible) {
            pendingActivationQuery = ""
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Tokens.space4
        spacing: Tokens.space3

        RowLayout {
            Layout.fillWidth: true

            Text {
                Layout.fillWidth: true
                text: "Search results"
                font.pixelSize: Tokens.fontSizeLg
                font.weight: Font.DemiBold
                color: Tokens.textStrong
                Accessible.role: Accessible.Heading
            }

            Button {
                text: "Close search"
                flat: true
                onClicked: pane.app.focusComposer()
            }
        }

        Text {
            Layout.fillWidth: true
            text: pane.app.searchStatusText()
            textFormat: Text.PlainText
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        Button {
            objectName: "retryWorkspaceSearch"
            visible: pane.searchFailureText.length > 0 && !pane.queryTooLong
                && !pane.app.searchResultsLoading
            text: "Retry search"
            onClicked: pane.runSearch()
        }

        Text {
            Layout.fillWidth: true
            visible: pane.app.loadedSearchAvailable && pane.rows.length === 0
                && pane.searchFailureText.length === 0 && !pane.app.searchResultsLoading
            text: "No matches in the available history. Try another search."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        ListView {
            id: resultsList
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: Tokens.space1
            model: pane.rows
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

            delegate: Button {
                id: resultButton
                required property var modelData
                width: ListView.view.width
                flat: true
                hoverEnabled: true
                highlighted: modelData.key === pane.selectedKey
                Accessible.name: modelData.label + ", " + modelData.detail
                    + (modelData.timestamp ? ", " + modelData.timestamp : "")
                Accessible.description: modelData.message ? "Open in conversation" : "Open conversation"
                onClicked: pane.openResult(modelData)

                background: Rectangle {
                    radius: Tokens.radiusMd
                    color: resultButton.highlighted || resultButton.activeFocus
                        ? Tokens.accentSoft : (resultButton.hovered ? Tokens.hoverWash : "transparent")
                    border.color: resultButton.highlighted || resultButton.activeFocus
                        ? Tokens.accentBorder : "transparent"
                }

                contentItem: ColumnLayout {
                    spacing: Tokens.space1
                    Text {
                        Layout.fillWidth: true
                        text: modelData.label
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                    }
                    Text {
                        Layout.fillWidth: true
                        text: pane.highlightedText(modelData.detail)
                        textFormat: Text.StyledText
                        elide: Text.ElideRight
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeSm
                    }
                    Text {
                        visible: Boolean(modelData.timestamp)
                        text: modelData.timestamp || ""
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                    }
                }
            }
        }
    }
}
