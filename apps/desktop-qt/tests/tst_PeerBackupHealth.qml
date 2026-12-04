import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "PeerBackupHealth"

    readonly property string savedPeer: "direct+tcp://192.0.2.30:4000"
    readonly property string otherPeer: "direct+tcp://192.0.2.30:4001"
    readonly property string pastConfirmation: "2025-02-12T11:20:00.000Z"
    property string workspaceId: "wrk_one"
    property QtObject chaftController: QtObject {
        property var backupPeerStatuses: ({})
        property var backupOperation: ({})
    }
    property AppPeerLogic logic: AppPeerLogic { root: testCase }

    function currentWorkspaceId() {
        return workspaceId
    }

    function backupPeerSuspectScore(status) {
        return logic.backupPeerSuspectScore(status)
    }

    function init() {
        workspaceId = "wrk_one"
        chaftController.backupOperation = ({})
        chaftController.backupPeerStatuses = ({})
    }

    function setEvidence(observation) {
        var statuses = {}
        statuses[savedPeer] = { workspaceEvidence: { wrk_one: observation } }
        chaftController.backupPeerStatuses = statuses
    }

    function test_legacy_and_another_workspaces_evidence_do_not_confirm_the_copy() {
        var statuses = {}
        statuses[savedPeer] = { lastSuccessAt: pastConfirmation }
        chaftController.backupPeerStatuses = statuses
        compare(logic.backupPeerStateLabel(savedPeer), "No confirmed copy")
        setEvidence({
            lastAttemptAt: pastConfirmation,
            lastCheckedAt: pastConfirmation,
            lastSuccessAt: pastConfirmation
        })
        compare(logic.backupPeerStateLabel(savedPeer), "Copy confirmed")
        verify(logic.backupPeerStatusText(savedPeer).indexOf("2025") >= 0)
        workspaceId = "wrk_two"
        compare(logic.backupPeerStateLabel(savedPeer), "No confirmed copy")
        workspaceId = "wrk_one"
        compare(logic.backupPeerStateLabel(savedPeer), "Copy confirmed")
    }

    function test_progress_is_scoped_to_the_workspace_and_destination() {
        chaftController.backupOperation = ({ workspaceId: "wrk_one", peerEndpoint: savedPeer })
        compare(logic.backupPeerStateLabel(savedPeer), "Backing up…")
        compare(logic.backupPeerStateLabel(otherPeer), "No confirmed copy")
        workspaceId = "wrk_two"
        compare(logic.backupPeerStateLabel(savedPeer), "No confirmed copy")
    }

    function test_partial_failed_and_interrupted_checks_keep_historical_confirmation() {
        var evidence = {
            lastAttemptAt: "2026-03-10T08:00:00.000Z",
            lastCheckedAt: "2026-03-10T08:02:00.000Z",
            lastSuccessAt: pastConfirmation,
            lastPartial: true,
            lastMissingBlobCount: 2,
            lastSkippedGapCount: 1
        }
        setEvidence(evidence)
        compare(logic.backupPeerStateLabel(savedPeer), "Incomplete copy")
        var detail = logic.backupPeerStatusText(savedPeer)
        verify(detail.indexOf("2 files still needed") >= 0)
        verify(detail.indexOf("1 history item still needed") >= 0)
        verify(detail.indexOf("Last confirmed ") >= 0 && detail.indexOf("2025") >= 0)
        setEvidence(Object.assign({}, evidence, { failureCount: 1 }))
        compare(logic.backupPeerStateLabel(savedPeer), "Check failed")
        verify(logic.backupPeerStatusText(savedPeer).indexOf("2025") >= 0)
        setEvidence(Object.assign({}, evidence, { lastAttemptAt: "2026-04-10T08:00:00.000Z" }))
        compare(logic.backupPeerStateLabel(savedPeer), "Check interrupted")
    }
}
