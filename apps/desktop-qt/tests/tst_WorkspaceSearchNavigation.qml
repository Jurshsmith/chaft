import QtQuick
import QtTest
import Chaft

TestCase {
    id: tests
    name: "WorkspaceSearchNavigation"
    when: windowShown
    visible: true

    QtObject {
        id: app
        property string trimmedSearchQuery: "archival lantern"
        property string normalizedSearchQuery: trimmedSearchQuery.toLowerCase()
        property bool searchHasTerms: trimmedSearchQuery.length > 0
        property bool searchResultsLoading: false
        property bool loadedSearchAvailable: true
        property bool runtimeWorkReady: true
        property bool indexedSearchHasTerms: true
        property bool runtimeSearchReady: !searchResultsLoading
        property var filteredChannels: []
        property var localSearchTimeline: []
        property var runtimeSearchTimeline: [{
            messageId: "old-message",
            channelId: "archive",
            body: "An <archival lantern> & old note",
            physicalMs: 1760000000000
        }]
        property string selectedChannelId: ""
        property string openedMessageId: ""
        function currentWorkspaceId() { return "workspace" }
        function channelById(id) { return { channelId: id, name: "Archive" } }
        function hasChannelId(id) { return id === "archive" }
        function channelDisplayName(room) { return room.name }
        function channelIsDirectMessage(room) { return false }
        function itemAuthorLabel(item) { return "Morgan" }
        function selectChannelId(id, focusDraft) { selectedChannelId = id; return true }
        function openTimelineMessageById(id) { openedMessageId = id; return true }
        function focusComposer() {}
        function searchStatusText() { return "" }
    }

    WorkspaceSearchPane {
        id: search
        width: 680
        height: 400
        app: app
    }

    function init() {
        app.trimmedSearchQuery = "archival lantern"
        app.searchResultsLoading = false
        app.selectedChannelId = ""
        app.openedMessageId = ""
        search.selectedKey = ""
        search.pendingActivationQuery = ""
        search.clearSearchErrors()
    }

    function test_first_return_opens_the_top_exact_message() {
        verify(search.activateSelection())
        compare(app.selectedChannelId, "archive")
        compare(app.openedMessageId, "old-message")
    }

    function test_return_during_search_waits_for_current_results() {
        app.searchResultsLoading = true
        verify(search.activateSelection())
        compare(app.openedMessageId, "")
        app.searchResultsLoading = false
        tryCompare(app, "openedMessageId", "old-message")
    }

    function test_editing_query_cancels_deferred_return() {
        app.searchResultsLoading = true
        verify(search.activateSelection())
        app.trimmedSearchQuery = "other"
        app.searchResultsLoading = false
        wait(20)
        compare(app.openedMessageId, "")
        compare(search.pendingActivationQuery, "")
    }

    function test_search_error_keeps_partial_matches_and_cancels_deferred_open() {
        app.searchResultsLoading = true
        verify(search.activateSelection())
        search.reportSearchError("other-workspace", app.trimmedSearchQuery, true, "stale")
        search.reportSearchError("workspace", "old query", true, "stale")
        verify(!search.channelSearchFailed)
        search.reportSearchError("workspace", app.trimmedSearchQuery, true, "query failed")
        verify(search.channelSearchFailed)
        verify(search.searchFailureText.includes("Couldn’t search all rooms"))
        app.searchResultsLoading = false
        compare(search.rows.length, 1)
        compare(app.openedMessageId, "")
    }

    function test_invalid_query_explains_how_to_continue() {
        search.reportSearchError("workspace", app.trimmedSearchQuery, false, "search query exceeds 512 bytes")
        verify(search.queryTooLong)
        compare(search.searchFailureText, "That search is too long. Shorten it to continue.")
        app.trimmedSearchQuery = "shorter"
        verify(!search.queryTooLong)
        compare(search.searchFailureText, "")
    }

    function test_match_highlighting_escapes_message_markup_and_retains_timestamp() {
        compare(search.rows.length, 1)
        verify(search.rows[0].timestamp.length > 0)
        const text = search.highlightedText(search.rows[0].detail)
        verify(text.includes("&lt;"))
        verify(text.includes("&gt; &amp;"))
        verify(text.includes('">archival</font></b>'))
        verify(text.includes('">lantern</font></b>'))
        verify(!text.includes("<archival"))
    }
}
