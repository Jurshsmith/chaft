import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: banner
    required property var root

    visible: root.hasWorkspaceContent
        && !root.demoTourActive
        && root.keyKitReminderPending(root.currentWorkspaceId())
    Layout.fillWidth: true
    Layout.preferredHeight: visible ? bannerRow.implicitHeight + Tokens.space3 * 2 : 0
    clip: true
    color: Tokens.surfaceRaised

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 1
        color: Tokens.hairlineBorder
    }

    Rectangle {
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: 3
        color: Tokens.accent
    }

    RowLayout {
        id: bannerRow
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: Tokens.space4
        anchors.rightMargin: Tokens.space3
        spacing: Tokens.space3

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                Layout.fillWidth: true
                text: (root.workspaceSnapshot.name || "Your workspace") + " is ready"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                text: "Invite teammates when you're ready, or save a recovery key backup so you can restore saved message keys on another device."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        Flow {
            Layout.maximumWidth: 360
            spacing: Tokens.space2

            Button {
                highlighted: true
                text: "Invite teammates"
                enabled: root.runtimeWorkReady && root.canManageWorkspaceAccess()
                visible: root.canManageWorkspaceAccess()
                onClicked: root.openPeopleAccess(true)
            }

            Button {
                text: "Back up recovery keys"
                enabled: root.runtimeWorkReady
                onClicked: root.openPostCreateBackupPrompt()
            }
        }

        Button {
            flat: true
            text: "✕"
            padding: 0
            horizontalPadding: 0
            implicitWidth: 28
            implicitHeight: 28
            Accessible.name: "Dismiss onboarding banner"
            ToolTip.visible: hovered
            ToolTip.text: "Dismiss (you can back up anytime in Settings → Safety)"
            onClicked: {
                root.setKeyKitReminder(root.currentWorkspaceId(), false)
                root.toastHost.show(
                    "info",
                    "You can save a recovery key backup anytime in Settings → Safety.",
                    "Open Safety",
                    "open-safety-settings",
                    5000)
            }
        }
    }
}
