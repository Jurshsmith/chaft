import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "PendingAccessResponse"

    readonly property string response: JSON.stringify({
        kind: "chaft.workspace-invite-response.v1", requestId: "first-request"
    })
    readonly property string replacement: JSON.stringify({
        kind: "chaft.workspace-invite-response.v1", requestId: "second-request"
    })
    property string outgoingAccessResponseToFinish: ""
    property string manualInviteClaimError: ""
    property string confirmationAction: ""
    property var app: testCase
    property QtObject chaftController: QtObject {
        property string keyTransferJson: ""
        property bool keyTransferFromJoinResponseInbox: false

        function clearKeyTransferJson() { keyTransferJson = "" }
    }
    property SetupPanelLogic panelLogic: SetupPanelLogic { setupScroll: testCase }

    function keyTransferObject() { return panelLogic.keyTransferObject() }
    function keyTransferIsInviteResponse() { return panelLogic.keyTransferIsInviteResponse() }
    function hasUnreturnedInviteResponse() { return panelLogic.hasUnreturnedInviteResponse() }
    function confirmSetupAction(_title, _body, _label, action) { confirmationAction = action }

    function init() {
        chaftController.keyTransferFromJoinResponseInbox = false
        chaftController.keyTransferJson = response
        outgoingAccessResponseToFinish = ""
        confirmationAction = ""
    }

    function test_outgoingResponseRemainsUntilFinishIsConfirmed() {
        verify(!panelLogic.finishAccessResponse())
        verify(panelLogic.confirmFinishAccessResponse())
        compare(confirmationAction, "finish-access-response")
        compare(chaftController.keyTransferJson, response)
        verify(panelLogic.finishAccessResponse())
        compare(chaftController.keyTransferJson, "")
    }

    function test_confirmationCannotClearAReplacement() {
        verify(panelLogic.confirmFinishAccessResponse())
        chaftController.keyTransferJson = replacement
        verify(!panelLogic.finishAccessResponse())
        compare(chaftController.keyTransferJson, replacement)
    }

    function test_confirmationCannotClearAReceivedResponse() {
        verify(panelLogic.confirmFinishAccessResponse())
        chaftController.keyTransferFromJoinResponseInbox = true
        verify(!panelLogic.finishAccessResponse())
        verify(!panelLogic.confirmFinishAccessResponse())
        compare(chaftController.keyTransferJson, response)
    }
}
