import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "StartupSettingsUx"
    when: windowShown

    property var panel: null
    property QtObject mockController: QtObject {
        property string openAtLoginStatus: "off"
        property string nextStatus: ""
        property bool accepted: true
        property int changes: 0
        property int refreshes: 0
        property int settingsRequests: 0
        property bool receivedEnabled: false

        function refreshOpenAtLoginStatus() {
            refreshes++
        }

        function setOpenAtLoginEnabled(enabled) {
            changes++
            receivedEnabled = enabled
            if (accepted && nextStatus.length > 0) {
                openAtLoginStatus = nextStatus
            }
            return accepted
        }

        function openStartupSettings() {
            settingsRequests++
            return true
        }
    }

    Component {
        id: startupComponent
        StartupSettingsSection { controller: testCase.mockController }
    }

    function init() {
        mockController.openAtLoginStatus = "off"
        mockController.nextStatus = ""
        mockController.accepted = true
        mockController.changes = 0
        mockController.refreshes = 0
        mockController.settingsRequests = 0
        panel = createTemporaryObject(startupComponent, testCase)
        verify(panel)
    }

    function test_explicit_turn_on_approval_and_turn_off() {
        const receipt = findChild(panel, "openAtLoginStatus")
        const action = findChild(panel, "changeOpenAtLoginButton")
        const systemSettings = findChild(panel, "openLoginItemsButton")
        compare(receipt.text, "Off")
        compare(action.text, "Turn on")
        compare(mockController.changes, 0)

        mockController.nextStatus = "approval_required"
        action.clicked()
        tryCompare(receipt, "text", "Needs approval")
        compare(mockController.receivedEnabled, true)
        compare(action.text, "Cancel request")
        systemSettings.clicked()
        compare(mockController.settingsRequests, 1)
        compare(receipt.text, "Needs approval")

        mockController.openAtLoginStatus = "on"
        tryCompare(receipt, "text", "On")
        mockController.nextStatus = "off"
        action.clicked()
        tryCompare(receipt, "text", "Off")
        compare(mockController.receivedEnabled, false)
        compare(mockController.changes, 2)
    }

    function test_unsettled_change_waits_for_a_system_receipt() {
        const receipt = findChild(panel, "openAtLoginStatus")
        const action = findChild(panel, "changeOpenAtLoginButton")
        action.clicked()
        compare(panel.pending, true)
        compare(action.enabled, false)
        compare(receipt.text, "Off")
        mockController.openAtLoginStatus = "on"
        tryCompare(receipt, "text", "On")
        compare(panel.pending, false)
        compare(action.enabled, true)
    }

    function test_read_only_install_hides_login_item_controls() {
        mockController.openAtLoginStatus = "install_required"
        compare(findChild(panel, "openAtLoginStatus").text, "Install Chaft first")
        compare(findChild(panel, "changeOpenAtLoginButton").visible, false)
        compare(findChild(panel, "openLoginItemsButton").visible, false)
        compare(mockController.changes, 0)
    }

    function test_failed_change_preserves_observed_system_state() {
        mockController.accepted = false
        const action = findChild(panel, "changeOpenAtLoginButton")
        action.clicked()
        compare(findChild(panel, "openAtLoginStatus").text, "Off")
        verify(findChild(panel, "openAtLoginFeedback").text.includes("couldn’t change"))
        compare(panel.pending, false)
    }

    function test_legacy_and_unavailable_keep_system_management_visible() {
        const receipt = findChild(panel, "openAtLoginStatus")
        const action = findChild(panel, "changeOpenAtLoginButton")
        const systemSettings = findChild(panel, "openLoginItemsButton")
        mockController.openAtLoginStatus = "system_preferences"
        tryCompare(receipt, "text", "Managed in System Preferences")
        compare(action.visible, false)
        compare(systemSettings.text, "Open Login Items")
        mockController.openAtLoginStatus = "unavailable"
        tryCompare(receipt, "text", "Unavailable")
        compare(action.visible, false)
        verify(systemSettings.enabled)
        systemSettings.clicked()
        compare(mockController.settingsRequests, 1)
        compare(mockController.changes, 0)
    }
}
