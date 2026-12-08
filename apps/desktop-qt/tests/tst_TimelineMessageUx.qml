import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "TimelineMessageUx"
    when: windowShown
    visible: true

    property var timelineView: null
    property var inspectorPanel: null

    Component {
        id: timelineComponent

        TimelineView {
            width: 720
            height: 520
            actionsEnabled: true
            autoFollowLatest: false
        }
    }

    Component {
        id: inspectorComponent

        InspectorThreadPanel {
            width: 320
            workspaceId: "workspace-1"
            messageId: "parent-msg-1"
            runtimeReady: true
            replyCount: 1
            replyPreviews: [{
                messageId: "thread-reply",
                authorDeviceId: "device-3",
                authorDisplayName: "Lin",
                body: "A thread reply",
                deleted: false
            }]
        }
    }

    SignalSpy {
        id: parentReplySpy
        signalName: "replyParentRequested"
    }

    SignalSpy {
        id: threadReplySpy
        signalName: "replySelected"
    }

    SignalSpy {
        id: reactionAddSpy
        signalName: "reactionRequested"
    }

    SignalSpy {
        id: reactionRemoveSpy
        signalName: "reactionRemoveRequested"
    }

    SignalSpy {
        id: threadReplySendSpy
        signalName: "sendThreadReplyRequested"
    }

    SignalSpy {
        id: messageDetailsSpy
        signalName: "itemSelected"
    }

    SignalSpy {
        id: conversationReplySpy
        signalName: "replyRequested"
    }

    TextEdit {
        id: clipboardReader
        visible: false
    }

    Component {
        id: replyFocusComponent
        Item {}
    }

    SignalSpy {
        id: fileFetchSpy
        signalName: "attachmentFetchRequested"
    }

    SignalSpy {
        id: fileSaveSpy
        signalName: "attachmentSaveRequested"
    }

    function init() {
        timelineView = timelineComponent.createObject(testCase)
        verify(timelineView !== null)
        parentReplySpy.target = timelineView
        reactionAddSpy.target = timelineView
        reactionRemoveSpy.target = timelineView
        messageDetailsSpy.target = timelineView
        conversationReplySpy.target = timelineView
        fileFetchSpy.target = timelineView
        fileSaveSpy.target = timelineView
        inspectorPanel = inspectorComponent.createObject(testCase)
        verify(inspectorPanel !== null)
        threadReplySpy.target = inspectorPanel
        threadReplySendSpy.target = inspectorPanel
    }

    function cleanup() {
        parentReplySpy.clear()
        parentReplySpy.target = null
        reactionAddSpy.clear()
        reactionAddSpy.target = null
        reactionRemoveSpy.clear()
        reactionRemoveSpy.target = null
        messageDetailsSpy.clear()
        messageDetailsSpy.target = null
        conversationReplySpy.clear()
        conversationReplySpy.target = null
        fileFetchSpy.clear()
        fileFetchSpy.target = null
        fileSaveSpy.clear()
        fileSaveSpy.target = null
        threadReplySpy.clear()
        threadReplySpy.target = null
        threadReplySendSpy.clear()
        threadReplySendSpy.target = null
        timelineView.destroy()
        timelineView = null
        inspectorPanel.destroy()
        inspectorPanel = null
    }

    function message(body, replyPreview) {
        return {
            kind: "message",
            eventId: "event-1",
            messageId: "message-1",
            authorDeviceId: "device-1",
            authorDisplayName: "Ada",
            physicalMs: Date.now(),
            body: body,
            encrypted: true,
            bodyDecrypted: true,
            deleted: false,
            attachments: [],
            reactions: {},
            myReactions: [],
            threadReplyCount: 0,
            replyPreview: replyPreview || null
        }
    }

    function test_calendar_labels_cover_daylight_saving_boundaries() {
        var spring = new Date(2026, 2, 8, 12)
        var springNext = new Date(2026, 2, 9, 12)
        var autumn = new Date(2026, 10, 1, 12)
        var autumnNext = new Date(2026, 10, 2, 12)
        compare(timelineView.dayLabel(spring.getTime(), springNext), "Yesterday")
        compare(timelineView.dayLabel(autumn.getTime(), autumnNext), "Yesterday")
        compare(timelineView.dayLabel(autumn.getTime(), autumn), "Today")
        compare(timelineView.shortTimeLabel(spring.getTime()),
                Qt.formatTime(spring, Qt.locale().timeFormat(Locale.ShortFormat)))
    }

    function test_grouped_time_fits_and_quiet_actions_remain_keyboard_reachable() {
        const previousScale = Tokens.textScale
        try {
            Tokens.textScale = 1.25
            timelineView.width = 420
            const first = message("First in this group", null)
            const second = message("Next in this group", null)
            second.messageId = "message-2"
            second.groupedWithPrevious = true
            second.physicalMs = new Date(2026, 1, 4, 23, 45).getTime()
            timelineView.timelineModel = [first, second]
            timelineView.forceLayout()
            wait(0)
            const row = timelineView.itemAtIndex(1)
            verify(row)
            row.forceActiveFocus()
            const timestamp = findChild(row, "timelineGroupedTimestamp")
            const actions = findChild(row, "timelineMessageActionsButton")
            tryCompare(timestamp, "visible", true)
            verify(timestamp.width >= timestamp.implicitWidth)
            compare(timestamp.truncated, false)
            verify(row.Accessible.description.includes(timelineView.fullTimeLabel(second.physicalMs)))
            compare(actions.border.width, 0)
            compare(actions.Accessible.name, "Message actions")
            actions.forceActiveFocus()
            tryCompare(actions, "activeFocus", true)
            compare(actions.border.width, 2)
        } finally {
            Tokens.textScale = previousScale
        }
    }

    function test_untrusted_resource_markup_falls_back_to_plain_text() {
        var source = "**Bold** ![tracker](https://tracker.invalid/pixel.png)"
            + " <img src=\"file:///tmp/private.png\"> [link](https://example.com)"

        compare(timelineView.messageCanUseMarkdown(source), false)
        compare(timelineView.messageCanUseMarkdown(
            "**Bold** `code` [link](https://example.com)"
        ), true)
        compare(timelineView.messageCanUseMarkdown("Two is < three **with emphasis**"), true)
        compare(timelineView.messageCanUseMarkdown("<b>Raw HTML</b>"), false)

        timelineView.timelineModel = [message(source, null)]
        timelineView.forceLayout()
        wait(0)

        var row = timelineView.itemAtIndex(0)
        verify(row !== null)
        var body = findChild(row, "timelineMessageBody")
        verify(body !== null)
        compare(body.textFormat, TextEdit.PlainText)
        compare(body.text, source)
        compare(body.readOnly, true)
        compare(body.selectByMouse, true)
        compare(body.selectByKeyboard, true)
        body.selectAll()
        verify(body.selectedText.length > 0)
    }

    function test_keyboard_shortcuts_match_message_row_instructions() {
        timelineView.timelineModel = [message("A keyboard-accessible message", null)]
        timelineView.forceLayout()
        wait(0)
        var row = timelineView.itemAtIndex(0)
        verify(row !== null)
        verify(row.Accessible.description.indexOf("Enter for message details") !== -1)
        verify(row.Accessible.description.indexOf("Shift+F10 for message actions") !== -1)

        row.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Return)
        compare(messageDetailsSpy.count, 1)
        var actions = findChild(row, "timelineMessageActionsMenu")
        verify(actions !== null)
        verify(!actions.opened)

        keyClick(Qt.Key_F10, Qt.ShiftModifier)
        tryCompare(actions, "opened", true)
        compare(messageDetailsSpy.count, 1)
        actions.close()
    }

    function test_keyboard_read_select_copy_and_reply_without_hover() {
        var text = "A message you can select and copy from the keyboard"
        timelineView.conversationLabel = "Messages in general"
        var second = message("The next message", null)
        second.messageId = "message-2"
        timelineView.timelineModel = [message(text, null), second]
        timelineView.forceLayout()
        wait(0)
        var row = timelineView.itemAtIndex(0)
        verify(row !== null)
        var body = findChild(row, "timelineMessageBody")
        var actionsButton = findChild(row, "timelineMessageActionsButton")
        var actions = findChild(row, "timelineMessageActionsMenu")
        compare(row.Accessible.name, "Message from Ada")
        verify(body.Accessible.readOnly)
        compare(actionsButton.Accessible.name, "Message actions")
        verify(actionsButton.visible)

        row.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Down)
        tryCompare(timelineView.itemAtIndex(1), "activeFocus", true)
        keyClick(Qt.Key_Up)
        tryCompare(row, "activeFocus", true)
        keyClick(Qt.Key_Tab)
        tryCompare(body, "activeFocus", true)
        keyClick(Qt.Key_A, Qt.ControlModifier)
        compare(body.selectedText.trim(), text)
        keyClick(Qt.Key_C, Qt.ControlModifier)
        clipboardReader.clear()
        clipboardReader.paste()
        compare(clipboardReader.text.trim(), text)

        keyClick(Qt.Key_Tab)
        tryCompare(actionsButton, "activeFocus", true)
        keyClick(Qt.Key_Return)
        tryCompare(actions, "opened", true)
        keyClick(Qt.Key_Escape)
        tryCompare(actions, "visible", false)
        tryCompare(actionsButton, "activeFocus", true)

        keyClick(Qt.Key_Return)
        tryCompare(actions, "opened", true)
        if (actions.currentIndex < 0) {
            keyClick(Qt.Key_Down)
        }
        compare(actions.itemAt(actions.currentIndex).objectName, "timelineReplyInConversationAction")
        keyClick(Qt.Key_Return)
        compare(conversationReplySpy.count, 1)
        compare(conversationReplySpy.signalArguments[0][0].messageId, "message-1")
        compare(messageDetailsSpy.count, 0)
    }

    function test_message_actions_restore_focus_on_cancel_and_keep_reply_focus() {
        timelineView.timelineModel = [message("Keyboard-owned action menu", null)]
        timelineView.forceLayout()
        const row = timelineView.itemAtIndex(0)
        verify(row !== null)
        const button = findChild(row, "timelineMessageActionsButton")
        const menu = findChild(row, "timelineMessageActionsMenu")
        const replyFocusItem = createTemporaryObject(replyFocusComponent, testCase)
        verify(replyFocusItem !== null)
        timelineView.replyRequested.connect(function() { replyFocusItem.forceActiveFocus(Qt.TabFocusReason) })

        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Return)
        tryCompare(menu, "opened", true)
        keyClick(Qt.Key_Escape)
        tryCompare(menu, "visible", false)
        tryCompare(button, "activeFocus", true)

        keyClick(Qt.Key_Return)
        tryCompare(menu, "opened", true)
        if (menu.currentIndex < 0) keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Return)
        tryCompare(replyFocusItem, "activeFocus", true)
    }

    function test_file_action_changes_from_fetch_to_save_after_arrival() {
        var withFile = message("A shared file", null)
        withFile.attachments = [{
            attachmentId: "file-1",
            displayName: "Notes #1.txt",
            localBlobAvailable: false
        }]
        timelineView.timelineModel = [withFile]
        timelineView.forceLayout()
        wait(0)

        var chip = findChild(timelineView.itemAtIndex(0), "timelineAttachmentChip")
        verify(chip !== null)
        compare(chip.Accessible.name, "Fetch Notes #1.txt")
        chip.activate()
        compare(fileFetchSpy.count, 1)
        compare(fileFetchSpy.signalArguments[0][0], "message-1")
        compare(fileFetchSpy.signalArguments[0][1].attachmentId, "file-1")
        compare(fileSaveSpy.count, 0)

        timelineView.attachmentFetchStatus = function() { return "fetching" }
        compare(chip.actionable, false)
        chip.activate()
        compare(fileFetchSpy.count, 1)
        timelineView.attachmentFetchStatus = function() { return "retry" }
        compare(chip.Accessible.name, "Retry Notes #1.txt")

        withFile.attachments[0].localBlobAvailable = true
        timelineView.timelineModel = [withFile]
        timelineView.forceLayout()
        wait(0)
        chip = findChild(timelineView.itemAtIndex(0), "timelineAttachmentChip")
        compare(chip.Accessible.name, "Save Notes #1.txt")
        chip.activate()
        compare(fileSaveSpy.count, 1)
        compare(fileSaveSpy.signalArguments[0][1], "file-1")
    }

    function test_copy_focused_row_or_the_context_menu_selection() {
        const messageText = "Text before the selected phrase and after"
        timelineView.timelineModel = [message(messageText, null)]
        timelineView.forceLayout()
        wait(0)
        const row = timelineView.itemAtIndex(0)
        const body = findChild(row, "timelineMessageBody")
        const copyAction = findChild(row, "timelineCopyMessageAction")
        verify(row && body && copyAction)

        row.forceActiveFocus(Qt.TabFocusReason)
        body.cursorPosition = 5
        verify(row.copy()) // Mac Edit > Copy dispatches to the focused item's copy().
        clipboardReader.clear()
        clipboardReader.paste()
        compare(clipboardReader.text.trim(), messageText)
        compare(body.selectedText, "")
        compare(body.cursorPosition, 5)

        body.forceActiveFocus(Qt.TabFocusReason)
        const start = messageText.indexOf("selected phrase")
        body.select(start, start + "selected phrase".length)
        compare(copyAction.text, "Copy selection")
        copyAction.triggered()
        clipboardReader.clear()
        clipboardReader.paste()
        compare(clipboardReader.text, "selected phrase")
        compare(body.selectedText, "selected phrase")
        compare(body.selectionStart, start)

        body.deselect()
        row.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_C, Qt.ControlModifier)
        clipboardReader.clear()
        clipboardReader.paste()
        compare(clipboardReader.text.trim(), messageText)
    }

    function test_long_message_can_expand_and_collapse() {
        var lines = []
        for (var i = 0; i < 40; i += 1) {
            lines.push("Line " + String(i) + " with enough text to remain readable.")
        }
        timelineView.timelineModel = [message(lines.join("\n\n"), null)]
        timelineView.forceLayout()
        wait(0)

        var row = timelineView.itemAtIndex(0)
        verify(row !== null)
        tryCompare(row, "bodyOverflowing", true)
        compare(row.bodyExpanded, false)

        var expansionButton = findChild(row, "messageExpansionButton")
        verify(expansionButton !== null)
        compare(expansionButton.label, "Show more")

        expansionButton.activated()
        compare(row.bodyExpanded, true)
        compare(expansionButton.label, "Show less")

        timelineView.timelineModel = [message(lines.join("\n\n"), null)]
        timelineView.forceLayout()
        wait(0)
        row = timelineView.itemAtIndex(0)
        verify(row !== null)
        compare(row.bodyExpanded, true)
        expansionButton = findChild(row, "messageExpansionButton")
        verify(expansionButton !== null)

        expansionButton.activated()
        compare(row.bodyExpanded, false)
        compare(expansionButton.label, "Show more")
    }

    function test_pending_message_is_visible_without_destructive_actions() {
        var pending = message("A message that is still being saved", null)
        pending.eventId = "pending-event-1"
        pending.messageId = ""
        pending.pendingLocal = true
        pending.deliveryState = "Saving on this device..."
        timelineView.timelineModel = [pending]
        timelineView.forceLayout()
        wait(0)

        var row = timelineView.itemAtIndex(0)
        verify(row !== null)
        compare(row.pendingLocal, true)
        var deliveryStatus = findChild(row, "pendingDeliveryStatus")
        verify(deliveryStatus !== null)
        compare(deliveryStatus.text, "Saving on this device...")
        var body = findChild(row, "timelineMessageBody")
        verify(body !== null)
        compare(body.text.trim(), pending.body)
    }

    function test_parent_reply_preview_emits_navigation_request() {
        timelineView.timelineModel = [message("Reply body", {
            messageId: "parent-message",
            authorDeviceId: "device-2",
            authorDisplayName: "Grace",
            body: "Parent body",
            deleted: false
        })]
        timelineView.forceLayout()
        wait(0)

        var row = timelineView.itemAtIndex(0)
        verify(row !== null)
        var preview = findChild(row, "replyParentPreview")
        verify(preview !== null)
        compare(preview.parentMessageId, "parent-message")

        preview.activate()
        compare(parentReplySpy.count, 1)
        compare(parentReplySpy.signalArguments[0][0], "parent-message")
    }

    function test_full_thread_replies_keep_older_pages_when_new_replies_arrive() {
        var requests = []
        inspectorPanel.channelId = "room-one"
        inspectorPanel.replyCount = 3
        inspectorPanel.requestReplyPage = function(room, parent, beforeId, requestId) {
            requests.push({ beforeId: beforeId, requestId: requestId })
            return true
        }

        function reply(id, timestamp, body) {
            return { messageId: id, eventId: "event-" + id, physicalMs: timestamp, logical: 0, body: body }
        }
        function complete(rows, hasOlder, totalCount) {
            var request = requests[requests.length - 1]
            inspectorPanel.completeReplyPage("workspace-1", "room-one", "parent-msg-1",
                request.requestId, { replies: rows, hasOlder: hasOlder, totalCount: totalCount })
        }
        var longBody = "Start here\n\n" + "Complete line. ".repeat(15)
        var oldest = reply("reply-one", 1, longBody)
        var middle = reply("reply-two", 2, "Second reply")
        var latest = reply("reply-three", 3, "Third reply")

        tryVerify(function() { return requests.length === 1 })
        compare(requests[0].beforeId, "")
        complete([middle, latest], true, 3)
        compare(inspectorPanel.nextBeforeId, "reply-two")
        inspectorPanel.loadOlderReplies()
        compare(requests[1].beforeId, "reply-two")
        complete([oldest], false, 3)
        compare(inspectorPanel.visibleReplies.length, 3)
        compare(inspectorPanel.visibleReplies[0].body, longBody)

        inspectorPanel.replyCount = 4
        tryVerify(function() { return requests.length === 3 })
        complete([latest, reply("reply-four", 4, "New reply")], true, 4)
        compare(inspectorPanel.visibleReplies.map(function(row) { return row.messageId }),
            ["reply-one", "reply-two", "reply-three", "reply-four"])
        compare(inspectorPanel.visibleReplies[0].body, longBody)
        compare(inspectorPanel.nextBeforeId, "")
    }

    function test_thread_reply_preview_emits_navigation_request() {
        wait(0)
        var replyRow = findChild(inspectorPanel, "threadReplyRow")
        verify(replyRow !== null)
        compare(replyRow.replyMessageId, "thread-reply")

        replyRow.activate()
        compare(threadReplySpy.count, 1)
        compare(threadReplySpy.signalArguments[0][0], "thread-reply")
    }

    function test_narrow_width_and_zero_reply_thread_panel_and_reaction_toggle() {
        timelineView.width = 360
        var msg = message("Narrow viewport wrapping check for timeline rows.", null)
        msg.reactions = ({ "👍": 2, "🎉": 1 })
        msg.myReactions = ["👍"]
        timelineView.timelineModel = [msg]
        timelineView.forceLayout()
        wait(0)

        var row = timelineView.itemAtIndex(0)
        verify(row !== null)
        verify(row.height > 0)

        inspectorPanel.replyCount = 0
        inspectorPanel.replyPreviews = []
        wait(0)
        verify(inspectorPanel.implicitHeight > 0)
        inspectorPanel.sendThreadReplyRequested("parent-msg-1", "Following up in thread")
        compare(threadReplySendSpy.count, 1)
        compare(threadReplySendSpy.signalArguments[0][1], "Following up in thread")

        timelineView.reactionRemoveRequested("message-1", "👍")
        timelineView.reactionRequested("message-1", "🎉")
        compare(reactionRemoveSpy.count, 1)
        compare(reactionAddSpy.count, 1)
    }

    function test_inline_thread_reply_preserves_draft_on_failure_and_blocked_state() {
        inspectorPanel.messageId = "parent-msg-2"
        inspectorPanel.messageDeleted = false
        inspectorPanel.runtimeReady = true
        inspectorPanel.operationPending = false
        inspectorPanel.replyBlocked = false
        var allowSend = false
        inspectorPanel.sendThreadReplyHandler = function(_messageId, _text) {
            return allowSend
        }
        wait(0)

        var replyField = findChild(inspectorPanel, "inspectorInlineReplyField")
        verify(replyField !== null)

        inspectorPanel.setDraft(inspectorPanel.activeDraftKey, "Keep my draft")
        compare(inspectorPanel.submitInlineReply(), false)
        compare(replyField.text, "Keep my draft")
        compare(inspectorPanel.replyStatus, "Couldn’t save this reply. Try again.")

        inspectorPanel.replyBlocked = true
        compare(replyField.enabled, false)
        compare(inspectorPanel.submitInlineReply(), false)
        compare(replyField.text, "Keep my draft")

        inspectorPanel.replyBlocked = false
        allowSend = true
        compare(inspectorPanel.submitInlineReply(), true)
        compare(replyField.text, "Keep my draft")
        inspectorPanel.completeReply("workspace-1", "parent-msg-2", "Keep my draft",
                                     false, "Could not save reply")
        compare(replyField.text, "Keep my draft")
        compare(inspectorPanel.replyStatus, "Could not save reply")

        inspectorPanel.messageId = "parent-msg-3"
        compare(replyField.text, "")
        inspectorPanel.setDraft(inspectorPanel.activeDraftKey, "Different reply")
        inspectorPanel.completeReply("workspace-1", "parent-msg-2", "Keep my draft", true, "")
        compare(replyField.text, "Different reply")
        inspectorPanel.messageId = "parent-msg-2"
        compare(replyField.text, "")
        inspectorPanel.sendThreadReplyHandler = null
    }
}
