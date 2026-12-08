import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "WorkspaceAccessReceipt"

    readonly property string requestId: "request-one"
    readonly property string requestArtifact: JSON.stringify({
        kind: "chaft.workspace-invite-claim.v1",
        requestId: requestId,
        workspaceId: "workspace-one",
        deviceId: "local-device",
        inviteId: "invite-one"
    })
    property QtObject chaftController: QtObject {
        signal selectedWorkspaceChanged
        signal workspaceSyncRouteFinished(string workspaceId, string endpoint, bool reachedPeer)
        property string deviceId: "local-device"
        property var pendingJoinRequests: ({})
        property string keyTransferJson: ""
        property int writes: 0
        property bool accessEnvelopePullInFlight: false
        property var offeredEndpoints: []
        property var pulls: []
        property var requeues: []
        property var submits: []
        property bool joinRequestSubmitInFlight: false

        function submitWorkspaceJoinRequestDirect(endpoint, workspaceId, artifact) {
            submits = submits.concat([{endpoint: endpoint, workspaceId: workspaceId, artifact: artifact}])
            return true
        }

        function queueWorkspaceJoinRequestOutbox(endpoint, workspaceId, artifact, quiet) {
            requeues = requeues.concat([{endpoint: endpoint, workspaceId: workspaceId,
                                        artifact: artifact, quiet: quiet}])
            return true
        }

        function accessHandoffPeerEndpoints(_payload, _legacy) { return offeredEndpoints }

        function pullAccessResponsesFromPeer(endpoint, workspaceId, id, userInitiated) {
            pulls = pulls.concat([{endpoint: endpoint, workspaceId: workspaceId,
                                  id: id, userInitiated: userInitiated}])
            return true
        }

        function storePendingJoinRequests(requests) {
            writes += 1
            pendingJoinRequests = requests
            return true
        }

        function clearKeyTransferJson() { keyTransferJson = "" }
    }
    property QtObject entry: QtObject {
        property var app: testCase
        property bool visible: false
        property bool incomingAccessRequestForAnotherWorkspace: false
        property bool canReviewIncomingAccessRequest: false
        property bool requestAccessContext: false
        property bool secureInviteClaim: true
        property var claimableInvite: ({workspaceId: "workspace-one", inviteId: "invite-one"})
        property string joinRequestPreparedRequestId: testCase.requestId
        property string stagedJoinRequestId: testCase.requestId
        property string joinRequestPreparedAction: "sent"
        property var preparedAccessRequest: testCase.pendingAccessRequestRowByRequestId(
            joinRequestPreparedRequestId)
        property bool preparedAccessResponseReceived:
            preparedAccessRequest.status === "unverified_response"
        property bool closed: false

        function close() { closed = true }
    }
    property AppLifecycleLogic lifecycleLogic: AppLifecycleLogic { root: testCase }
    property WorkspaceEntryLogic entryLogic: WorkspaceEntryLogic { root: entry }
    property var toastHost: ({ show: function() {} })
    property bool approvalStaged: false
    property string pendingAccessRequestSendingKey: ""
    property var pendingAccessRequests: []
    property string pendingAccessRequestSentUnpersistedKey: ""

    function readyApprovalRequestIdForInvite(_invite) { return "" }

    function updatePendingAccessRequestStatus(row, status, error) {
        return lifecycleLogic.updatePendingAccessRequestStatus(row, status, error)
    }
    function copyMap(value) { return Object.assign({}, value) }
    function parsedCredentialObject(text) { return JSON.parse(text) }
    function pendingAccessRequestPayload(row) { return parsedCredentialObject(row.artifact) }
    function keyTransferFileText() { return chaftController.keyTransferJson }
    function keyTransferObject() { return JSON.parse(keyTransferFileText()) }
    function keyTransferIsJoinRequest() {
        return keyTransferFileText().length > 0
            && keyTransferObject().kind === "chaft.workspace-invite-claim.v1"
    }

    function pendingAccessRequestRowByKey(key) {
        var row = chaftController.pendingJoinRequests[key]
        if (!row) {
            return ({})
        }
        var result = Object.assign({key: key}, row)
        if (approvalStaged) {
            result.status = "approved"
        }
        return result
    }

    function pendingAccessRequestRowByRequestId(id) {
        return pendingAccessRequestRowByKey(id)
    }

    function init() {
        approvalStaged = false
        chaftController.pendingJoinRequests = ({})
        chaftController.keyTransferJson = requestArtifact
        chaftController.writes = 0
        chaftController.offeredEndpoints = []
        chaftController.pulls = []
        chaftController.requeues = []
        chaftController.submits = []
        pendingAccessRequestSendingKey = ""
        entry.requestAccessContext = false
        chaftController.joinRequestSubmitInFlight = false
        pendingAccessRequests = []
        lifecycleLogic.lastAccessResponseEndpointByRequest = ({})
        lifecycleLogic.lastPeerShareableRetryByRequest = ({})
        entry.closed = false
    }

    function trackRequest(status) {
        var requests = {}
        requests[requestId] = {
            requestId: requestId,
            artifact: requestArtifact,
            status: status,
            error: "Unverified closure notice",
            resolvedAt: "2026-03-01T12:00:00Z"
        }
        chaftController.pendingJoinRequests = requests
    }

    function test_reopeningInviteOnlyResumesItsOwnSavedClaim() {
        entry.requestAccessContext = true
        var row = {
            requestId: requestId, workspaceId: "workspace-one", sourceInviteId: "invite-one",
            sourceType: "invite_claim", status: "sent", artifact: requestArtifact
        }
        pendingAccessRequests = [Object.assign({}, row, {sourceInviteId: "other"})]
        compare(entryLogic.savedInviteRequest, null)
        pendingAccessRequests = [Object.assign({}, row, {artifact: JSON.stringify(
            Object.assign({}, JSON.parse(requestArtifact), {deviceId: "different-device"}))})]
        compare(entryLogic.savedInviteRequest, null)
        pendingAccessRequests = [row]
        compare(entryLogic.savedInviteRequest.requestId, requestId)
        compare(entryLogic.joinResponseRecoveryAction, "Resume join")
        compare(chaftController.writes, 0)
    }

    function test_manualSendUsesSignedRoutesWithoutAnOldAddress() {
        trackRequest("ready_to_send")
        var row = Object.assign(pendingAccessRequestRowByKey(requestId), {
            canSendDirect: true, deliveryPeerEndpoint: "", workspaceId: "workspace-one"
        })
        chaftController.offeredEndpoints = ["signed-teammate"]
        verify(lifecycleLogic.sendPendingAccessRequest(row))
        compare(chaftController.submits.length, 1)
        compare(chaftController.submits[0].workspaceId, row.workspaceId)
        compare(JSON.parse(chaftController.submits[0].artifact).requestId, requestId)
    }

    function test_releaseRequiresTheExactDurablyTrackedArtifact() {
        entryLogic.releaseTrackedJoinRequest()
        compare(chaftController.keyTransferJson, requestArtifact)

        trackRequest("sent")
        var anotherArtifact = JSON.stringify(Object.assign({}, keyTransferObject(), {
            requestId: "another-request"
        }))
        chaftController.keyTransferJson = anotherArtifact
        entryLogic.releaseTrackedJoinRequest()
        compare(chaftController.keyTransferJson, anotherArtifact)

        chaftController.keyTransferJson = requestArtifact
        entryLogic.releaseTrackedJoinRequest()
        compare(chaftController.keyTransferJson, "")
        compare(chaftController.pendingJoinRequests[requestId].artifact, requestArtifact)
        compare(chaftController.writes, 0)
    }

    function test_closeAndLateTransportWritesPreserveAReceivedNotice() {
        trackRequest("unverified_response")
        entryLogic.finishPreparedJoinRequest()
        verify(entry.closed)
        verify(lifecycleLogic.updatePendingAccessRequestStatus(
            pendingAccessRequestRowByKey(requestId), "sent", ""))
        verify(lifecycleLogic.recordPendingAccessRequestFromArtifact("copied", requestArtifact))
        compare(chaftController.writes, 0)
        var row = chaftController.pendingJoinRequests[requestId]
        compare(row.status, "unverified_response")
        compare(row.error, "Unverified closure notice")
        compare(row.resolvedAt, "2026-03-01T12:00:00Z")
    }

    function test_peerShareableResponseChecksRotateAndKeepTheExactScope() {
        var row = {
            canCheckResponse: true,
            peerShareableHandoff: true,
            requestId: requestId,
            workspaceId: "workspace-one",
            deliveryPeerEndpoint: "old-route",
            artifact: requestArtifact
        }
        pendingAccessRequests = [row]
        chaftController.offeredEndpoints = ["peer-one", "peer-two"]
        verify(lifecycleLogic.pullPendingAccessRequestResponse(row, false))
        verify(lifecycleLogic.pullPendingAccessRequestResponse(row, true))
        chaftController.offeredEndpoints = ["peer-one"]
        verify(lifecycleLogic.pullPendingAccessRequestResponse(row, false))
        compare(chaftController.pulls.length, 3)
        compare(chaftController.pulls[0].endpoint, "peer-one")
        compare(chaftController.pulls[1].endpoint, "peer-two")
        compare(chaftController.pulls[2].endpoint, "peer-one")
        compare(chaftController.pulls[1].workspaceId, row.workspaceId)
        compare(chaftController.pulls[1].id, requestId)
        compare(chaftController.pulls[0].userInitiated, false)
        compare(chaftController.pulls[1].userInitiated, true)
    }

    function test_peerShareableRetriesTheExactSavedClaimAfterReopening() {
        var row = {
            autoJoin: true,
            peerShareableHandoff: true,
            requestId: requestId,
            workspaceId: "workspace-one",
            status: "ready_to_send",
            createdAt: "2026-03-01T12:00:00Z",
            artifact: requestArtifact
        }
        pendingAccessRequests = [row]
        var now = Date.parse("2026-03-01T12:01:00Z")
        verify(!lifecycleLogic.retryPeerShareableAccessRequest(row, now))
        chaftController.offeredEndpoints = ["peer-one", "peer-two"]
        verify(lifecycleLogic.retryPeerShareableAccessRequest(row, now))
        compare(chaftController.requeues[0].endpoint, "peer-one")
        compare(chaftController.requeues[0].artifact, requestArtifact)
        compare(chaftController.requeues[0].workspaceId, row.workspaceId)
        verify(chaftController.requeues[0].quiet)
        verify(!lifecycleLogic.retryPeerShareableAccessRequest(row, now + 1))
        row.status = "approved"
        verify(!lifecycleLogic.retryPeerShareableAccessRequest(row, now + 31_000))
        row.status = "unverified_response"
        verify(!lifecycleLogic.retryPeerShareableAccessRequest(row, now + 31_000))
        row.status = "sent"
        row.autoJoin = false
        verify(!lifecycleLogic.retryPeerShareableAccessRequest(row, now + 31_000))
        row.autoJoin = true
        row.workspaceId = "another-workspace"
        verify(!lifecycleLogic.retryPeerShareableAccessRequest(row, now + 31_000))
        compare(chaftController.requeues.length, 1)
    }

    function test_approvalArrivingWhileDismissIsOpenKeepsTheRequestTracked() {
        trackRequest("sent")
        var capturedRow = pendingAccessRequestRowByKey(requestId)
        approvalStaged = true
        verify(!lifecycleLogic.dismissPendingAccessRequest(capturedRow))
        compare(chaftController.writes, 0)
        compare(chaftController.pendingJoinRequests[requestId].artifact, requestArtifact)
    }
}
