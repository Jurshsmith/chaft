pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "ToastHostUx"
    when: windowShown

    ToastHost {
        id: toastHost
        width: 340

        onActionTriggered: function(actionId) {
            if (actionId === "review-workspace-export:wrk_previous") {
                toastHost.show(
                    "warning",
                    "Couldn’t switch workspaces. Try again.",
                    "Try again",
                    actionId,
                    8000)
            }
        }
    }

    function init() {
        toastHost.entries = []
    }

    function test_action_can_replace_its_toast_before_original_is_dismissed() {
        toastHost.show(
            "warning",
            "Workspace export failed.",
            "Review",
            "review-workspace-export:wrk_previous",
            8000)
        wait(0)

        var actionButton = findChild(toastHost, "toastActionButton")
        verify(actionButton !== null)
        actionButton.clicked()
        wait(0)

        compare(toastHost.entries.length, 1)
        compare(toastHost.entries[0].message,
                "Couldn’t switch workspaces. Try again.")
        compare(toastHost.entries[0].actionLabel, "Try again")
        compare(toastHost.entries[0].actionId,
                "review-workspace-export:wrk_previous")
    }

    function test_evicts_oldest_toast_when_max_visible_exceeded_and_wraps_narrow() {
        toastHost.width = 240
        for (var i = 1; i <= toastHost.maxVisible + 2; ++i) {
            toastHost.show("info", "Toast item number " + i + " with longer descriptive copy that wraps cleanly", "", "", 5000)
        }
        wait(0)
        compare(toastHost.entries.length, toastHost.maxVisible)
        compare(toastHost.entries[0].message.indexOf("Toast item number 3") >= 0, true)
        tryVerify(function() { return toastHost.implicitHeight > 0 }, 2000,
                  "The remaining toast delegates should lay out at the narrow width")
    }
}
