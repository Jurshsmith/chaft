import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "WorkspaceDeletion"

    property var workspaceSnapshot: ({})
    property QtObject chaftController: QtObject {
        property string selectedWorkspaceId: ""
        property var hiddenWorkspaceIds: []
        property var workspaceSummaries: []
    }

    property AppStatusLogic workspaceStatus: AppStatusLogic { root: testCase }
    property AppCredentialLogic credentialLogic: AppCredentialLogic { root: testCase }

    function init() {
        workspaceSnapshot = ({})
        chaftController.selectedWorkspaceId = ""
        chaftController.hiddenWorkspaceIds = []
        chaftController.workspaceSummaries = []
    }

    function test_selectedDeletedSnapshotCannotReenterTheActiveSwitcher() {
        workspaceSnapshot = { workspaceId: "closed", name: "Retained", deleted: true }
        chaftController.selectedWorkspaceId = "closed"
        var summaries = [
            { workspaceId: "closed", name: "Retained" },
            { workspaceId: "open", name: "Active" }
        ]
        var active = credentialLogic.workspaceRailItemsForSummaries(summaries)
        verify(workspaceStatus.workspaceIsDeleted("closed"))
        compare(active.length, 1)
        compare(active[0].workspaceId, "open")
        compare(summaries[0].name, "Retained")
    }

    function test_closedSummaryWinsDuringReopenBeforeSnapshotAndIsNotRestoredAsFallback() {
        chaftController.selectedWorkspaceId = "closed"
        workspaceSnapshot = { workspaceId: "closed", name: "Retained" }
        chaftController.hiddenWorkspaceIds = ["closed", "hidden"]
        chaftController.workspaceSummaries = [
            { workspaceId: "closed", name: "Retained", deleted: true },
            { workspaceId: "hidden", name: "Hidden on this Mac" },
            { workspaceId: "open", name: "Active" }
        ]
        var active = credentialLogic.workspaceRailItemsForSummaries(chaftController.workspaceSummaries)
        verify(workspaceStatus.workspaceIsDeleted("closed"))
        compare(active.length, 1)
        compare(active[0].workspaceId, "open")
        compare(chaftController.workspaceSummaries.length, 3)
    }

    function test_deletionIsScopedToItsWorkspace() {
        chaftController.selectedWorkspaceId = "open"
        workspaceSnapshot = { workspaceId: "closed", name: "Retained", deleted: true }
        verify(!workspaceStatus.workspaceIsDeleted("open"))
        var active = credentialLogic.workspaceRailItemsForSummaries([])
        compare(active.length, 1)
        compare(active[0].workspaceId, "open")
    }
}
