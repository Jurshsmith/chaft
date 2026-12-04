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
                text: "Save a backup to decrypt earlier messages on another authorized device."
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
                text: "Invite a teammate"
                enabled: root.runtimeWorkReady && root.canManageWorkspaceAccess()
                visible: root.canManageWorkspaceAccess()
                onClicked: root.openPeopleAccess(true)
            }

            Button {
                objectName: "postCreateKeyBackupButton"
                text: "Back up message keys"
                enabled: root.runtimeWorkReady
                onClicked: root.openPostCreateBackupPrompt()
            }
        }

        Button {
            objectName: "postCreateDismissButton"
            flat: true
            text: "✕"
            padding: 0
            horizontalPadding: 0
            implicitWidth: 28
            implicitHeight: 28
            Accessible.name: "Dismiss onboarding banner"
            ToolTip.visible: hovered
            ToolTip.text: "Find key backups in Settings → Devices & keys"
            onClicked: {
                var workspaceId = root.currentWorkspaceId()
                root.setKeyKitReminder(workspaceId, false)
                root.showMessageKeyBackupReminder(workspaceId)
            }
        }
    }
}
