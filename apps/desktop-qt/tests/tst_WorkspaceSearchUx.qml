import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "WorkspaceSearchUx"

    property QtObject model: QtObject {
        property bool searchHasTerms: true
        property bool loadedSearchAvailable: true
        property bool runtimeWorkReady: true
        property bool runtimeSearchReady: false
        property bool indexedSearchHasTerms: true
        property bool searchResultsLoading: !runtimeSearchReady
        property string trimmedSearchQuery: "planning"
        property string selectedChannelKey: ""
        property string openedMessageId: ""
        property bool composerFocused: false
        property var filteredChannels: [{channelId: "planning-room", name: "Planning"}]
        property var runtimeSearchTimeline: []
        property var localSearchTimeline: []

        function channelIsDirectMessage(_channel) { return false }
        function channelDisplayName(channel) { return channel.name }
        function channelById(_id) { return ({}) }
        function itemAuthorLabel(_message) { return "Teammate" }
        function searchStatusText() { return "Search local history" }
        function selectChannelId(channelId, _focus) {
            selectedChannelKey = channelId
            return true
        }
        function selectInspectorItem(message) { openedMessageId = message.messageId }
        function positionTimelineMessageById(_messageId) {}
        function focusComposer() { composerFocused = true }
    }

    WorkspaceSearchPane {
        id: pane
        app: testCase.model
        width: 580
        height: 430
    }

    function init() {
        model.runtimeSearchReady = false
        model.runtimeSearchTimeline = []
        model.loadedSearchAvailable = true
        model.selectedChannelKey = ""
        model.openedMessageId = ""
        model.composerFocused = false
        pane.selectedKey = ""
    }

    function completeSearch() {
        model.runtimeSearchTimeline = [{
            messageId: "planning-message",
            channelId: "another-room",
            channelName: "Another room",
            body: "Planning a review"
        }]
        model.runtimeSearchReady = true
    }

    function test_return_selects_then_opens_the_same_result_as_search_finishes() {
        verify(pane.activateSelection())
        compare(pane.selectedKey, "conversation/planning-room")
        compare(model.selectedChannelKey, "")
        completeSearch()
        compare(pane.selectedKey, "conversation/planning-room")
        verify(pane.activateSelection())
        compare(model.selectedChannelKey, "planning-room")
        compare(model.openedMessageId, "")
    }

    function test_message_result_opens_its_conversation_without_focusing_the_composer() {
        completeSearch()
        verify(pane.moveSelection(-1))
        compare(pane.selectedKey, "message/planning-message")
        verify(pane.activateSelection())
        compare(model.selectedChannelKey, "another-room")
        compare(model.openedMessageId, "planning-message")
        verify(!model.composerFocused)
    }

    function test_locked_workspace_hides_existing_results() {
        completeSearch()
        model.loadedSearchAvailable = false
        compare(pane.rows.length, 0)
        verify(!pane.activateSelection())
    }
}
