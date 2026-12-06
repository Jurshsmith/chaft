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
        workspaceId: "workspace-one"
    })
    property QtObject chaftController: QtObject {
        property var pendingJoinRequests: ({})
        property string keyTransferJson: ""
        property int writes: 0
        property bool accessEnvelopePullInFlight: false
        property bool keyTransferFromJoinResponseInbox: false
        property string deviceId: "this-device"
        property var offeredEndpoints: []
        property var pulls: []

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
        property string joinRequestPreparedRequestId: testCase.requestId
        property string stagedJoinRequestId: testCase.requestId
        property string joinRequestPreparedAction: "sent"
        property var preparedAccessRequest: testCase.pendingAccessRequestRowByRequestId(
            joinRequestPreparedRequestId)
        property bool preparedAccessResponseReceived:
            preparedAccessRequest.status === "unverified_response"
            || preparedAccessRequest.isTerminalStatus === true
        property bool closed: false

        function close() { closed = true }
    }
    property AppLifecycleLogic lifecycleLogic: AppLifecycleLogic { root: testCase }
    property AppActionsLogic actionsLogic: AppActionsLogic { root: testCase }
    property AppPeerLogic peerLogic: AppPeerLogic { root: testCase }
    property WorkspaceEntryLogic entryLogic: WorkspaceEntryLogic { root: entry }
    property var toastHost: ({ show: function() {} })
    property var pendingAccessRequests: []
    property string pendingAccessRequestSentUnpersistedKey: ""
    property string pendingAccessRequestSendingKey: ""
    property bool runtimeAccessReady: true

    function copyMap(value) { return Object.assign({}, value) }
    function shortAccessIdentifier(value) { return value }
    function localDeviceDisplayName() { return "Teammate" }
    function joinRequestSourceLabel(_row) { return "Invite" }
    function backupPeerTimeLabel(value) { return String(value || "") }
    function pendingAccessRequestStatusMessage(row) { return peerLogic.pendingAccessRequestStatusMessage(row) }
    function pendingAccessRequestReceiptLabel(row) { return peerLogic.pendingAccessRequestReceiptLabel(row) }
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
        var rows = actionsLogic.pendingAccessRequestRows(chaftController.pendingJoinRequests)
        return rows.find(candidate => candidate.key === key) || ({})
    }

    function pendingAccessRequestRowByRequestId(id) {
        return pendingAccessRequestRowByKey(id)
    }

    function init() {
        chaftController.keyTransferFromJoinResponseInbox = false
        chaftController.pendingJoinRequests = ({})
        chaftController.keyTransferJson = requestArtifact
        chaftController.writes = 0
        chaftController.offeredEndpoints = []
        chaftController.pulls = []
        pendingAccessRequests = []
        lifecycleLogic.lastAccessResponseEndpointByRequest = ({})
        entry.closed = false
    }

    function trackRequest(status) {
        var requests = {}
        requests[requestId] = {
            requestId: requestId,
            workspaceId: "workspace-one",
            sourceType: "invite_claim",
            deliveryPeerEndpoint: "peer-address",
            artifact: requestArtifact,
            status: status,
            error: "Unverified closure notice",
            resolvedAt: "2026-03-01T12:00:00Z"
        }
        chaftController.pendingJoinRequests = requests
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

    function test_coordinatedResponseChecksRotateAndKeepTheExactScope() {
        var row = {
            canCheckResponse: true,
            coordinatedHandoff: true,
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

    function stageMatchingApproval() {
        chaftController.keyTransferJson = JSON.stringify({
            kind: "chaft.workspace-invite-response.v1",
            workspaceId: "workspace-one",
            requestId: requestId,
            inviteeDeviceId: chaftController.deviceId
        })
        chaftController.keyTransferFromJoinResponseInbox = true
    }

    function test_verifiedDenialDisplaysSpecificRecoveryAndCanBeRemoved_data() {
        return [
            {tag: "revoked", status: "invite_denied_revoked", title: "Invite revoked", detail: "revoked"},
            {tag: "expired", status: "invite_denied_expired", title: "Invite expired", detail: "expired"},
            {tag: "full", status: "invite_denied_exhausted", title: "Invite limit reached", detail: "join limit"}
        ]
    }

    function test_verifiedDenialDisplaysSpecificRecoveryAndCanBeRemoved(testRow) {
        trackRequest(testRow.status)
        stageMatchingApproval()
        var row = pendingAccessRequestRowByRequestId(requestId)
        compare(row.status, testRow.status)
        verify(row.isVerifiedInviteDenial)
        verify(!row.canSendDirect && !row.canShareRequest && !row.canCheckResponse && !row.canOpenInvite)
        compare(entryLogic.joinRequestPreparedTitle(), testRow.title)
        verify(entryLogic.joinRequestPreparedMessage().includes(testRow.detail))
        verify(entryLogic.joinRequestPreparedMessage().includes("fresh one"))
        compare(entryLogic.preparedAccessActionLabel(), "Close")
        verify(lifecycleLogic.updatePendingAccessRequestStatus(row, "sent", ""))
        compare(chaftController.writes, 0)
        verify(lifecycleLogic.dismissPendingAccessRequest(row))
        compare(pendingAccessRequestRowByRequestId(requestId), ({}))
    }

    function test_unsignedClosureRemainsRetryable() {
        trackRequest("unverified_response")
        var row = pendingAccessRequestRowByRequestId(requestId)
        verify(!row.isVerifiedInviteDenial && !row.isTerminalStatus)
        verify(row.canCheckResponse)
        compare(row.statusTitle, "Unverified response")
    }

    function test_approvalArrivingWhileDismissIsOpenKeepsTheRequestTracked() {
        trackRequest("sent")
        var capturedRow = pendingAccessRequestRowByKey(requestId)
        stageMatchingApproval()
        verify(!lifecycleLogic.dismissPendingAccessRequest(capturedRow))
        compare(chaftController.writes, 0)
        compare(chaftController.pendingJoinRequests[requestId].artifact, requestArtifact)
    }
}
