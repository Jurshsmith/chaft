import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "ReactionDetailsUx"
    when: windowShown

    TimelineReactionChip {
        id: countChip
        messageId: "msg_one"
        reaction: "✅"
        count: 3
        mine: true
        actionsEnabled: true
    }

    ReactionPicker {
        id: picker
        messageId: "msg_one"
        myReactions: ["custom"]
        existingReactions: ({ custom: 2 })
        choices: [{ emoji: "✅", label: "Check", keywords: "yes" }]
        actionsEnabled: true
    }

    ReactionDetailsDialog {
        id: details
        activeWorkspaceId: "wrk_one"
        activeChannelId: "chn_one"
        roomAccessible: true
        requestPage: function(workspace, channel, message, offset, revision) {
            testCase.compare(workspace, "wrk_one")
            testCase.compare(channel, "chn_one")
            testCase.compare(message, "msg_one")
            testCase.verify(revision > 0)
            testCase.requestedOffset = offset
            return true
        }
    }

    property int requestedOffset: -1
    SignalSpy { id: detailsSpy; target: countChip; signalName: "detailsRequested" }
    SignalSpy { id: addSpy; target: picker; signalName: "reactionRequested" }
    SignalSpy { id: removeSpy; target: picker; signalName: "reactionRemoveRequested" }

    function test_keyboard_count_and_explicit_picker_actions_are_separate() {
        countChip.forceActiveFocus()
        tryCompare(countChip, "activeFocus", true)
        keyClick(Qt.Key_Return)
        compare(detailsSpy.count, 1)
        compare(addSpy.count, 0)
        compare(removeSpy.count, 0)

        var choices = picker.filteredChoices("custom")
        compare(choices.length, 1)
        picker.activateChoice(choices[0])
        compare(removeSpy.count, 1)
        compare(Array.from(removeSpy.signalArguments[0]), ["msg_one", "custom"])
        picker.activateChoice(picker.filteredChoices("Check")[0])
        compare(addSpy.count, 1)
        compare(Array.from(addSpy.signalArguments[0]), ["msg_one", "✅"])
    }

    function test_details_pages_preserve_names_and_ignore_other_requests() {
        countChip.forceActiveFocus()
        verify(details.present({ channelId: "chn_one", messageId: "msg_one" }, "✅", countChip))
        tryCompare(details, "opened", true)
        compare(requestedOffset, 0)
        var revision = details.requestRevision
        details.finishPage(revision + 1, { groups: [] })
        verify(details.loading)
        details.finishPage(revision, {
            groups: [{ reaction: "✅", count: 3, names: ["You", "Ada"], unlistedCount: 1 }],
            nextOffset: 24, totalGroups: 25, totalReactions: 30
        })
        compare(details.namesFor(details.groups[0]), "You, Ada, 1 more")
        compare(details.totalReactions, 30)
        compare(details.groups.length, 1)

        details.loadPage()
        compare(requestedOffset, 24)
        details.finishPage(details.requestRevision, {
            groups: [{ reaction: "⭐", count: 1, names: ["Ada"] }],
            nextOffset: null, totalGroups: 25, totalReactions: 30
        })
        compare(details.groups.length, 2)
        compare(details.nextOffset, -1)
        details.close()
        tryCompare(details, "visible", false)
        tryCompare(countChip, "activeFocus", true)
    }
}
