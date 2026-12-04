import QtQuick
import QtTest
import Chaft

TestCase {
    name: "MessageSharingUx"

    TimelineView {
        id: timeline
        width: 720
        height: 320
        workspaceId: "wrk_local"
    }

    QtObject {
        id: composeRoot
        property string editingMessageId: ""
        property string selectedChannelId: "chn_next"
        property var selectedChannel: ({ channelId: "chn_previous" })
        property var composerReplyDrafts: ({
            "wrk_local::chn_next": { messageId: "msg_next", channelId: "chn_next" },
            "wrk_local::chn_previous": { messageId: "msg_previous", channelId: "chn_previous" }
        })
        property var replyTarget: ({})
        property bool suppressComposerDraftSave: false
        property string visibleDraft: ""
        property int draftWrites: 0
        property QtObject composer: QtObject {
            function restoreDraft(text) {
                composeRoot.visibleDraft = text
                if (!composeRoot.suppressComposerDraftSave) {
                    composeRoot.draftWrites += 1
                }
            }
        }
        function draftTextForChannel(channel) {
            return channel === selectedChannelId ? "Next room draft" : "Previous room draft"
        }
        function currentWorkspaceId() { return "wrk_local" }
        function composerDraftKey(workspace, channel) { return workspace + "::" + channel }
    }

    AppProjectionLogic {
        id: projection
        root: composeRoot
    }

    function test_restoring_a_room_draft_uses_the_destination_and_does_not_write_it_back() {
        projection.restoreSelectedDraft(false)
        compare(composeRoot.visibleDraft, "Next room draft")
        compare(composeRoot.replyTarget.messageId, "msg_next")
        compare(composeRoot.draftWrites, 0)
        compare(composeRoot.suppressComposerDraftSave, false)
    }

    function test_labels_require_the_exact_event_and_workspace() {
        timeline.recentMessageSharing = {
            evt_local: { workspaceId: "wrk_local", sharedWithPeer: false },
            evt_confirmed: { workspaceId: "wrk_local", sharedWithPeer: true },
            evt_other: { workspaceId: "wrk_other", sharedWithPeer: true }
        }
        var deviceLabel = Qt.platform.os === "osx" ? "Saved on this Mac" : "Saved on this device"
        compare(timeline.messageSharingLabel({
            eventId: "evt_local", messageId: "msg_local"
        }), deviceLabel)
        compare(timeline.messageSharingLabel({
            eventId: "evt_confirmed", messageId: "msg_confirmed"
        }), "Shared with a peer")
        compare(timeline.messageSharingLabel({
            eventId: "evt_other", messageId: "msg_other"
        }), "")
        compare(timeline.messageSharingLabel({
            eventId: "evt_unknown", messageId: "msg_confirmed"
        }), "")
        compare(timeline.messageSharingLabel({
            eventId: "evt_confirmed", messageId: "msg_confirmed", deleted: true
        }), "")
    }

    function test_file_message_label_scopes_the_confirmation_to_the_message() {
        timeline.recentMessageSharing = {
            evt_file: { workspaceId: "wrk_local", sharedWithPeer: true }
        }
        compare(timeline.messageSharingLabel({
            eventId: "evt_file", messageId: "msg_file", attachmentCount: 1
        }), "Message shared with a peer")
    }

    function test_an_edit_needs_its_own_receipt_even_when_an_earlier_revision_was_shared() {
        const row = {
            eventId: "evt_sent", editEventId: "evt_current", messageId: "msg_local",
            attachmentCount: 1
        }
        timeline.recentMessageSharing = {
            evt_sent: { workspaceId: "wrk_local", sharedWithPeer: true },
            evt_earlierEdit: { workspaceId: "wrk_local", sharedWithPeer: true },
            evt_current: { workspaceId: "wrk_other", sharedWithPeer: true }
        }
        compare(timeline.messageSharingLabel(row), "")

        timeline.recentMessageSharing = {
            evt_sent: { workspaceId: "wrk_local", sharedWithPeer: true },
            evt_earlierEdit: { workspaceId: "wrk_local", sharedWithPeer: true },
            evt_current: { workspaceId: "wrk_local", sharedWithPeer: false }
        }
        compare(timeline.messageSharingLabel(row),
            Qt.platform.os === "osx" ? "Edit saved on this Mac" : "Edit saved on this device")
        timeline.recentMessageSharing = {
            evt_current: { workspaceId: "wrk_local", sharedWithPeer: true }
        }
        compare(timeline.messageSharingLabel(row), "Edit shared with a peer")
    }
}
