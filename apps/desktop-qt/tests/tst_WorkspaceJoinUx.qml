import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "WorkspaceJoinUx"

    readonly property string requestId: "matching-join"
    readonly property string responseText: JSON.stringify({
        kind: "chaft.workspace-invite-response.v1",
        requestId: requestId,
        workspaceId: "join-target"
    })
    property string selectedWorkspace: ""
    property string pendingWorkspace: "join-target"
    property string loadedCredential: ""
    property int importCount: 0
    property bool autoJoinRequested: true
    property bool runtimeAccessReady: true
    property bool composerContextBusy: false

    property QtObject chaftController: QtObject {
        property string keyTransferJson: testCase.responseText
        property bool keyTransferFromJoinResponseInbox: true
        property bool joinRequestSubmitInFlight: false
        property bool runtimeLocked: false
        property bool runtimeUnlockRequired: false
    }
    property QtObject workspaceEntryDialog: QtObject {
        property bool visible: true
        property bool joinRequestPrepared: true
        property bool credentialImportPending: false
        property bool createOperationPending: false
        property string joinRequestPreparedRequestId: testCase.requestId
        property string presentedRequestId: ""

        function beginReceivedApproval(_displayName, id) {
            joinRequestPrepared = false
            presentedRequestId = id
        }
    }
    property QtObject workspaceRequestsDialog: QtObject { property bool visible: false }
    property QtObject confirmDialog: QtObject { property bool visible: false }
    property QtObject toastHost: QtObject {
        property string lastActionId: ""
        function show(_level, _message, _label, actionId, _timeout) {
            lastActionId = actionId
        }
    }
    property AppCredentialLogic credentialLogic: AppCredentialLogic { root: testCase }

    function canOpenNotificationTarget() { return true }
    function currentWorkspaceId() { return selectedWorkspace }
    function parsedCredentialObject(text) { return JSON.parse(text) }
    function keyTransferIsInvitePackage() { return false }
    function keyTransferIsInviteResponse() { return true }

    function pendingAccessRequestRowByRequestId(id) {
        return id === requestId
            ? { requestId: id, status: "approved", displayName: "Teammate",
                workspaceId: pendingWorkspace, sourceType: "invite_claim",
                autoJoin: autoJoinRequested }
            : ({})
    }

    function openWorkspaceEntry(_mode, _intent) { workspaceEntryDialog.visible = true }
    function loadWorkspaceCredentialText(text) { loadedCredential = text }
    function submitWorkspaceJoin() { importCount += 1 }

    function init() {
        selectedWorkspace = ""
        pendingWorkspace = "join-target"
        loadedCredential = ""
        importCount = 0
        autoJoinRequested = true
        workspaceEntryDialog.visible = true
        workspaceEntryDialog.joinRequestPrepared = true
        workspaceEntryDialog.joinRequestPreparedRequestId = requestId
        workspaceEntryDialog.presentedRequestId = ""
        toastHost.lastActionId = ""
    }

    function test_matching_preapproved_request_imports_automatically() {
        verify(credentialLogic.openReceivedApprovalInvite(false))
        compare(workspaceEntryDialog.presentedRequestId, requestId)
        compare(loadedCredential, responseText)
        compare(importCount, 1)
        verify(!credentialLogic.openReceivedApprovalInvite(false))
        compare(importCount, 1)
    }

    function test_pending_first_workspace_can_finish_after_dismissal() {
        workspaceEntryDialog.visible = false
        verify(credentialLogic.openReceivedApprovalInvite(false))
        compare(importCount, 1)
    }

    function test_approval_does_not_interrupt_another_form() {
        workspaceEntryDialog.joinRequestPreparedRequestId = "unrelated"
        verify(!credentialLogic.openReceivedApprovalInvite(false))
        verify(!credentialLogic.openReceivedApprovalInvite(true, requestId))
        compare(workspaceEntryDialog.joinRequestPreparedRequestId, "unrelated")
        compare(loadedCredential, "")
        compare(importCount, 0)
    }

    function test_response_for_another_workspace_cannot_auto_join() {
        pendingWorkspace = "another-workspace"
        verify(!credentialLogic.openReceivedApprovalInvite(false, requestId))
        compare(loadedCredential, "")
        compare(importCount, 0)
    }

    function test_stale_action_cannot_open_another_response() {
        verify(!credentialLogic.openReceivedApprovalInvite(true, "stale"))
        compare(loadedCredential, "")
    }

    function test_manual_approval_still_waits_for_review() {
        autoJoinRequested = false
        verify(!credentialLogic.openReceivedApprovalInvite(false))
        compare(toastHost.lastActionId, "open-received-approval:" + requestId)
        verify(credentialLogic.openReceivedApprovalInvite(true, requestId))
        compare(loadedCredential, responseText)
        compare(importCount, 0)
    }
}
