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
        inviteId: "original-invite",
        workspaceId: "join-target"
    })
    property string selectedWorkspace: ""
    property string pendingWorkspace: "join-target"
    property string loadedCredential: ""
    property int importCount: 0
    property bool autoJoinRequested: true
    property bool peerShareable: false
    property int acknowledgedReplies: 0
    property bool pendingWorkspaceImportActive: false
    property bool pendingWorkspaceImportUsesRuntimeProfile: false
    property string pendingWorkspaceImportWorkspaceId: ""
    property string pendingWorkspaceImportRequestId: ""
    property string pendingWorkspaceImportPeerEndpoint: ""
    property string pendingWorkspaceImportSource: ""
    property string pendingWorkspaceImportInboxArtifact: ""
    property string pendingEntryDisplayName: ""
    property string pendingEntryAvatarId: ""
    property string pendingEntryDisplayNameWorkspaceId: ""
    property string pendingEntryDisplayNameRequestId: ""
    property string persistedProfileState: ""
    property string clearedRequestId: ""
    property bool runtimeAccessReady: true
    property bool composerContextBusy: false

    property QtObject chaftController: QtObject {
        property string keyTransferJson: testCase.responseText
        property bool keyTransferFromJoinResponseInbox: true
        property bool joinRequestSubmitInFlight: false
        property bool runtimeLocked: false
        property bool runtimeUnlockRequired: false

        function importWorkspaceInviteResponse(_response) { return true }
        function deviceDisplayNameValidationError(_displayName) { return "" }
        function avatarIdValidationError(_avatarId) { return "" }

        function acknowledgeCurrentJoinResponseInboxEntry() {
            testCase.acknowledgedReplies += 1
            return true
        }
    }
    property QtObject workspaceEntryDialog: QtObject {
        property bool visible: true
        property bool joinRequestPrepared: true
        property bool requestAccessContext: false
        property var claimableInvite: null
        property bool credentialImportPending: false
        property bool joinIdentityVisible: true
        property string credentialsText: testCase.responseText
        property string displayNameText: "Teammate"
        property string avatarIdText: ""
        property string recoveryPassphraseText: ""
        property string peerEndpointText: ""
        property string importFailure: ""
        property bool createOperationPending: false
        property string joinRequestPreparedRequestId: testCase.requestId
        property string presentedRequestId: ""
        property string retryingPeerShareableRequestId: ""

        function clearCredentialImportFailure() { importFailure = "" }
        function showCredentialImportFailure(_source, message) { importFailure = message }
        function close() { visible = false }

        function showPeerShareableResponseRetry(id) {
            retryingPeerShareableRequestId = id
        }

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
    property AppActionsLogic actionsLogic: AppActionsLogic { root: testCase }

    function credentialRecoveryBundleObject(_credential) { return null }
    function credentialCanSubmit(_credentials, _passphrase) { return true }
    function credentialWorkspaceId(credentials) { return JSON.parse(credentials).workspaceId }
    function credentialPeerEndpoint(_credentials) { return "" }
    function credentialJsonForImport(credentials, _passphrase) { return credentials }
    function workspaceCredentialApprovalContext(credentials) {
        return credentialLogic.workspaceCredentialApprovalContext(credentials)
    }
    function rebindWorkspaceEntryIdentity(_credentials) {}
    function clearPendingWorkspaceImport() { credentialLogic.clearPendingWorkspaceImport() }
    function rememberJoinWaitingForPeer(_id, _waiting, _source, _privateRoomCount) {}
    function clearPendingAccessRequestForRequestId(id) { clearedRequestId = id }
    function persistPendingEntryDisplayNameState(status) { persistedProfileState = status }
    function clearPendingEntryDisplayName() {
        pendingEntryDisplayName = ""
        pendingEntryAvatarId = ""
        pendingEntryDisplayNameWorkspaceId = ""
        pendingEntryDisplayNameRequestId = ""
    }

    function canOpenNotificationTarget() { return true }
    function currentWorkspaceId() { return selectedWorkspace }
    function parsedCredentialObject(text) { return JSON.parse(text) }
    function keyTransferIsInvitePackage() { return false }
    function keyTransferIsInviteResponse() { return true }

    function pendingAccessRequestRowByRequestId(id) {
        return id === requestId
            ? { requestId: id, status: "approved", displayName: "Teammate",
                workspaceId: pendingWorkspace, sourceType: "invite_claim",
                autoJoin: autoJoinRequested, peerShareableHandoff: peerShareable }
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
        peerShareable = false
        acknowledgedReplies = 0
        clearPendingWorkspaceImport()
        clearPendingEntryDisplayName()
        persistedProfileState = ""
        clearedRequestId = ""
        workspaceEntryDialog.credentialsText = responseText
        workspaceEntryDialog.importFailure = ""
        chaftController.keyTransferJson = responseText
        chaftController.keyTransferFromJoinResponseInbox = true
        workspaceEntryDialog.requestAccessContext = false
        workspaceEntryDialog.claimableInvite = null
        workspaceEntryDialog.retryingPeerShareableRequestId = ""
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

    function test_reopened_invite_can_review_its_saved_approval_in_place() {
        workspaceEntryDialog.joinRequestPrepared = false
        workspaceEntryDialog.requestAccessContext = true
        workspaceEntryDialog.claimableInvite = {inviteId: "original-invite", workspaceId: "join-target"}
        compare(credentialLogic.readyApprovalRequestIdForInvite(workspaceEntryDialog.claimableInvite), requestId)
        verify(!credentialLogic.openReceivedApprovalInvite(false, requestId))
        verify(credentialLogic.openReceivedApprovalInvite(true, requestId, true))
        compare(workspaceEntryDialog.presentedRequestId, requestId)
        compare(loadedCredential, responseText)
        compare(importCount, 0)
        compare(acknowledgedReplies, 0)
    }

    function test_reopened_invite_cannot_review_another_approval_in_place() {
        workspaceEntryDialog.joinRequestPrepared = false
        workspaceEntryDialog.requestAccessContext = true
        workspaceEntryDialog.claimableInvite = {inviteId: "another-invite", workspaceId: "join-target"}
        compare(credentialLogic.readyApprovalRequestIdForInvite(workspaceEntryDialog.claimableInvite), "")
        verify(!credentialLogic.openReceivedApprovalInvite(true, requestId, true))
        workspaceEntryDialog.claimableInvite = {inviteId: "original-invite", workspaceId: "another-workspace"}
        verify(!credentialLogic.openReceivedApprovalInvite(true, requestId, true))
        workspaceEntryDialog.claimableInvite.workspaceId = "join-target"
        chaftController.keyTransferFromJoinResponseInbox = false
        compare(credentialLogic.readyApprovalRequestIdForInvite(workspaceEntryDialog.claimableInvite), "")
        compare(loadedCredential, "")
        compare(acknowledgedReplies, 0)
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

    function test_invalid_peer_reply_retires_only_the_exact_candidate() {
        peerShareable = true
        var invalid = "workspace_invite_response_invalid"
        verify(!credentialLogic.recoverRejectedPeerShareableResponse(
            "runtime_import_workspace_invite_response_failed", requestId, responseText))
        verify(!credentialLogic.recoverRejectedPeerShareableResponse(
            invalid, "unrelated", responseText))
        verify(!credentialLogic.recoverRejectedPeerShareableResponse(
            invalid, requestId, "different inbox item"))
        compare(acknowledgedReplies, 0)
        verify(credentialLogic.recoverRejectedPeerShareableResponse(
            invalid, requestId, responseText))
        compare(acknowledgedReplies, 1)
        compare(workspaceEntryDialog.retryingPeerShareableRequestId, requestId)

        selectedWorkspace = "previously-opened-workspace"
        workspaceEntryDialog.joinRequestPrepared = false
        verify(credentialLogic.openReceivedApprovalInvite(false, requestId))
        compare(importCount, 1)
    }

    function test_peer_shareable_profile_uses_the_exact_runtime_receipt() {
        peerShareable = true
        verify(actionsLogic.submitWorkspaceJoin())
        verify(pendingWorkspaceImportUsesRuntimeProfile)
        compare(pendingEntryDisplayName, "")

        credentialLogic.handleWorkspaceCredentialImportFinished(
            "access", pendingWorkspace, true, "", [], "", {
                profileManagedByRuntime: true, requestId: "another-request"
            })
        compare(clearedRequestId, "")
        compare(persistedProfileState, "")
        compare(acknowledgedReplies, 0)
        verify(workspaceEntryDialog.importFailure.length > 0)

        verify(actionsLogic.submitWorkspaceJoin())
        credentialLogic.handleWorkspaceCredentialImportFinished(
            "access", pendingWorkspace, true, "", [], "", {
                profileManagedByRuntime: true, requestId: requestId
            })
        compare(clearedRequestId, requestId)
        compare(persistedProfileState, "")
        compare(acknowledgedReplies, 1)
    }

    function test_legacy_response_keeps_the_desktop_profile_recovery() {
        verify(actionsLogic.submitWorkspaceJoin())
        verify(!pendingWorkspaceImportUsesRuntimeProfile)
        compare(pendingEntryDisplayName, "Teammate")
        credentialLogic.handleWorkspaceCredentialImportFinished(
            "access", pendingWorkspace, true, "", [], "", {})
        compare(clearedRequestId, "")
        compare(persistedProfileState, "profile_pending")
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
