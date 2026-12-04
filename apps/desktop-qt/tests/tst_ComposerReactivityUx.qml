import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "ComposerReactivityUx"
    when: windowShown

    property var composer: null

    Component {
        id: composerComponent

        ComposerBar {
            width: 720
            channelName: "general"
            attachmentDraftContext: "wrk_one::room_one"
            inspectAttachmentFile: function(url) {
                var value = String(url)
                var name = value.slice(value.lastIndexOf("/") + 1)
                return value.indexOf("file:///") === 0
                    ? { name: name, path: value.slice(7) }
                    : { name: name, error: "Choose a local file." }
            }
        }
    }

    SignalSpy {
        id: sendSpy
        signalName: "sendRequested"
    }

    SignalSpy {
        id: blockedActionSpy
        signalName: "blockedActionRequested"
    }

    SignalSpy {
        id: cancelReplySpy
        signalName: "cancelReplyRequested"
    }

    SignalSpy {
        id: cancelEditSpy
        signalName: "cancelEditRequested"
    }

    function init() {
        composer = composerComponent.createObject(testCase)
        verify(composer !== null)
        sendSpy.target = composer
        blockedActionSpy.target = composer
        cancelReplySpy.target = composer
        cancelEditSpy.target = composer
    }

    function cleanup() {
        sendSpy.clear()
        sendSpy.target = null
        blockedActionSpy.clear()
        blockedActionSpy.target = null
        cancelReplySpy.clear()
        cancelReplySpy.target = null
        cancelEditSpy.clear()
        cancelEditSpy.target = null
        composer.destroy()
        composer = null
    }

    function test_pending_operation_preserves_draft_until_success() {
        composer.setDraft("Keep this visible")
        composer.operationPending = true

        compare(composer.submitDraft(), false)
        compare(composer.draftText(), "Keep this visible")
        compare(sendSpy.count, 0)

        composer.operationPending = false
        compare(composer.submitDraft(), true)
        compare(sendSpy.count, 1)
        compare(sendSpy.signalArguments[0][0], "Keep this visible")
        // The owner clears only after the durable completion signal.
        compare(composer.draftText(), "Keep this visible")
    }

    function test_missing_key_blocks_send_but_offers_recovery_action() {
        composer.setDraft("Send after access is ready")
        composer.blockedReason = "This private room is still preparing secure message access."
        composer.blockedActionLabel = "Check for key"
        wait(0)

        compare(composer.blocked, true)
        compare(composer.submitDraft(), false)
        compare(composer.draftText(), "Send after access is ready")
        compare(sendSpy.count, 0)

        var field = findChild(composer, "composerMessageField")
        verify(field !== null)
        compare(field.enabled, true)

        var reason = findChild(composer, "composerBlockedReason")
        verify(reason !== null)
        compare(reason.text, composer.blockedReason)

        var action = findChild(composer, "composerBlockedAction")
        verify(action !== null)
        compare(action.text, "Check for key")
        action.clicked()
        compare(blockedActionSpy.count, 1)
    }

    function test_escape_cancels_reply_or_edit_and_field_exposes_a11y_role() {
        var field = findChild(composer, "composerMessageField")
        verify(field !== null)
        compare(field.Accessible.role, Accessible.EditableText)

        composer.replyMode = true
        composer.focusDraft()
        wait(0)
        keyClick(Qt.Key_Escape)
        compare(cancelReplySpy.count, 1)

        composer.replyMode = false
        composer.editMode = true
        composer.focusDraft()
        wait(0)
        keyClick(Qt.Key_Escape)
        compare(cancelEditSpy.count, 1)
    }

    function test_opening_an_edit_keeps_the_text_and_places_the_caret_at_the_end() {
        var original = "A message to correct"
        composer.editMode = true
        composer.editOriginalText = original
        composer.setDraft(original)
        var field = findChild(composer, "composerMessageField")
        tryCompare(field, "activeFocus", true)
        compare(field.selectedText, "")
        compare(field.cursorPosition, original.length)
        verify(!composer.canSubmit)

        keyClick(Qt.Key_Period)
        compare(composer.draftText(), original + ".")
        verify(composer.canSubmit)
    }

    function test_add_files_waits_for_explicit_send_and_keeps_caption() {
        composer.restoreDraft("A caption")
        composer.replyMode = true
        verify(composer.stageAttachments(composer.attachmentDraftContext, [
            "file:///one.txt", "file:///two.txt", "file:///one.txt"
        ]))
        compare(composer.stagedAttachmentPaths, ["/one.txt", "/two.txt"])
        compare(composer.draftText(), "A caption")
        compare(composer.replyMode, true)
        compare(sendSpy.count, 0)

        verify(composer.submitDraft())
        compare(sendSpy.count, 1)
        compare(sendSpy.signalArguments[0][0], "A caption")
        compare(composer.stagedAttachmentPaths, ["/one.txt", "/two.txt"])

        composer.operationPending = true
        verify(!composer.submitDraft())
        composer.removeStagedAttachment(0)
        compare(composer.stagedAttachmentPaths, ["/one.txt", "/two.txt"])
        compare(sendSpy.count, 1)
    }

    function test_attachment_only_send_and_removing_rejected_file() {
        verify(composer.stageAttachments(composer.attachmentDraftContext, [
            "file:///one.txt", "https://example.invalid/no.txt"
        ]))
        compare(composer.attachmentSelectionInvalid, true)
        compare(composer.stagedAttachments[1].name, "no.txt")
        compare(composer.stagedAttachments[1].error, "Choose a local file.")
        verify(!composer.submitDraft())

        composer.removeStagedAttachment(1)
        verify(composer.submitDraft())
        compare(sendSpy.count, 1)
        compare(sendSpy.signalArguments[0][0], "")
    }

    function test_picker_context_and_partial_result_are_scoped_to_original_draft() {
        var original = composer.attachmentDraftContext
        verify(composer.stageAttachments(original, [
            "file:///one.txt", "file:///two.txt", "file:///three.txt"
        ]))
        composer.attachmentDraftContext = "wrk_two::room_one"
        compare(composer.stagedAttachmentPaths, [])
        verify(!composer.stageAttachments(original, ["file:///stale.txt"]))
        verify(composer.stageAttachments(composer.attachmentDraftContext, ["file:///other.txt"]))

        composer.reconcileAttachmentSend(original, ["/one.txt"], "/two.txt",
                                         "File is unavailable.")
        compare(composer.stagedAttachmentPaths, ["/other.txt"])
        composer.attachmentDraftContext = original
        compare(composer.stagedAttachmentPaths, ["/two.txt", "/three.txt"])
        compare(composer.stagedAttachments[0].error, "File is unavailable.")
        compare(composer.stagedAttachments[1].error, "")
        compare(composer.attachmentSelectionInvalid, false)
        verify(composer.submitDraft())
    }
}
