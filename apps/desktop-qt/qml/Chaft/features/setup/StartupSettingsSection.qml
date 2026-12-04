import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

SetupSection {
    id: root
    required property var controller
    readonly property string loginState: controller.openAtLoginStatus || "system_settings"
    readonly property bool macStartup: loginState !== "system_settings"
    readonly property bool canChange: loginState === "on" || loginState === "off"
        || loginState === "approval_required"
    property string feedback: ""
    property bool pending: false
    property bool accessibilityReady: false

    title: macStartup ? "Open at Login" : "Startup"
    collapsible: false

    Component.onCompleted: {
        accessibilityReady = true
        if (visible) {
            controller.refreshOpenAtLoginStatus()
        }
    }

    onVisibleChanged: {
        if (visible && accessibilityReady) {
            controller.refreshOpenAtLoginStatus()
        }
    }

    onLoginStateChanged: {
        if (pending) {
            pending = false
            reviewTimer.stop()
        }
        feedback = ""
        if (accessibilityReady && visible && macStartup) {
            loginStatus.Accessible.announce("Open at Login. " + statusLabel(), Accessible.Polite)
        }
    }

    function statusLabel() {
        switch (loginState) {
        case "on": return "On"
        case "off": return "Off"
        case "approval_required": return "Needs approval"
        case "install_required": return "Install Chaft first"
        case "system_preferences": return "Managed in System Preferences"
        default: return "Unavailable"
        }
    }

    function detail() {
        switch (loginState) {
        case "on": return "Chaft is set to open when you sign in to this Mac."
        case "off": return "Turn this on to open Chaft when you sign in to this Mac."
        case "approval_required": return "Allow Chaft in Login Items so it can open when you sign in."
        case "install_required": return "Move Chaft to Applications and reopen it to use Open at Login."
        case "system_preferences": return "Manage startup in Users & Groups → Login Items."
        default: return "Check Login Items in System Settings for this app’s startup setting."
        }
    }

    function requestChange(enable) {
        feedback = ""
        const before = loginState
        if (!controller.setOpenAtLoginEnabled(enable)) {
            feedback = "macOS couldn’t change Open at Login. Check Login Items in System Settings."
            return
        }
        if (loginState === before) {
            pending = true
            reviewTimer.restart()
        }
    }

    Timer {
        id: reviewTimer
        interval: 1000
        onTriggered: {
            root.controller.refreshOpenAtLoginStatus()
            if (root.pending) {
                root.pending = false
                root.feedback = "Check Login Items to confirm the change."
            }
        }
    }

    Text {
        id: loginStatus
        objectName: "openAtLoginStatus"
        Layout.fillWidth: true
        visible: root.macStartup
        text: root.statusLabel()
        color: root.loginState === "approval_required" ? Tokens.warningText
            : (root.loginState === "on" ? Tokens.success : Tokens.textStrong)
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.DemiBold
        wrapMode: Text.WordWrap
        Accessible.role: Accessible.StatusBar
        Accessible.name: "Open at Login. " + text
    }

    Text {
        Layout.fillWidth: true
        visible: root.macStartup
        text: root.detail()
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
    }

    Flow {
        Layout.fillWidth: true
        spacing: Tokens.space2

        Button {
            objectName: "changeOpenAtLoginButton"
            visible: root.canChange
            enabled: !root.pending
            text: root.loginState === "approval_required" ? "Cancel request"
                : root.loginState === "off" ? "Turn on" : "Turn off"
            Accessible.name: root.loginState === "approval_required" ? "Cancel Open at Login request"
                : root.loginState === "off" ? "Turn on Open at Login" : "Turn off Open at Login"
            onClicked: root.requestChange(root.loginState === "off")
        }

        Button {
            objectName: "openLoginItemsButton"
            visible: root.loginState !== "install_required"
            text: root.macStartup ? "Open Login Items" : "Open startup settings"
            onClicked: {
                root.feedback = root.controller.openStartupSettings() ? ""
                    : (root.macStartup ? "Could not open Login Items. Open it from system settings."
                        : "Manage Chaft in your system’s startup settings.")
            }
        }
    }

    Text {
        objectName: "openAtLoginFeedback"
        Layout.fillWidth: true
        visible: root.pending || root.feedback.length > 0
        text: root.pending ? "Waiting for macOS…" : root.feedback
        color: root.pending ? Tokens.textMuted : Tokens.warningText
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
        Accessible.role: root.pending ? Accessible.StatusBar : Accessible.AlertMessage
    }
}
