import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: pane
    objectName: "workspaceSearchResults"
    required property var app
    readonly property var rows: pane.searchRows()
    property string selectedKey: ""
    color: Tokens.surfaceBase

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
            : ((!app.runtimeWorkReady || !app.indexedSearchHasTerms) ? app.localSearchTimeline : [])
        for (var i = 0; i < messages.length; ++i) {
            var message = messages[i]
            if (!message.messageId || !message.channelId || message.deleted) {
                continue
            }
            var channel = app.channelById(message.channelId)
            var conversation = channel.channelId ? app.channelDisplayName(channel)
                : String(message.channelName || "Conversation")
            var author = app.itemAuthorLabel(message)
            rows.push({
                key: "message/" + message.messageId,
                channelId: message.channelId,
                label: conversation + (author ? " · " + author : ""),
                detail: String(message.body || "Message"),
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
        return index < 0 ? pane.moveSelection(1) : pane.openResult(pane.rows[index])
    }

    function openResult(result) {
        if (!pane.app.selectChannelId(result.channelId, false)) {
            return false
        }
        if (result.message) {
            pane.app.selectInspectorItem(result.message)
            Qt.callLater(function() {
                if (pane.app.selectedChannelKey === result.channelId) {
                    pane.app.positionTimelineMessageById(result.message.messageId)
                }
            })
        } else {
            pane.app.focusComposer()
        }
        return true
    }

    Connections {
        target: pane.app
        function onTrimmedSearchQueryChanged() { pane.selectedKey = "" }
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

        Text {
            Layout.fillWidth: true
            visible: pane.app.loadedSearchAvailable && pane.rows.length === 0
                && !pane.app.searchResultsLoading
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
                required property var modelData
                width: ListView.view.width
                flat: true
                highlighted: modelData.key === pane.selectedKey
                Accessible.name: modelData.label + ", " + modelData.detail
                Accessible.description: modelData.message ? "Open in conversation" : "Open conversation"
                onClicked: pane.openResult(modelData)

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
                        text: modelData.detail
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeSm
                    }
                }
            }
        }
    }
}
