import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: dialog
    objectName: "updateBackupDialog"
    required property var app
    required property var controller

    parent: Overlay.overlay
    anchors.centerIn: parent
    modal: true
    closePolicy: Popup.NoAutoClose
    title: "Back up before updating"
    width: parent ? Math.min(500, parent.width - Tokens.space4 * 2) : 480
    height: parent ? Math.min(implicitHeight, parent.height - Tokens.space4 * 2) : implicitHeight

    onClosed: backup.clearPassphrases()

    contentItem: ScrollView {
        id: backupScroll
        contentWidth: availableWidth

        ColumnLayout {
            width: backupScroll.availableWidth

            EncryptedAppBackupSection {
                id: backup
                Layout.fillWidth: true
                app: dialog.app
                controller: dialog.controller
            }
        }
    }

    footer: RowLayout {
        Item { Layout.fillWidth: true }

        Button {
            objectName: "returnToRequiredUpdateButton"
            Layout.margins: Tokens.space3
            enabled: !backup.saving
            text: "Back to required update"
            onClicked: dialog.close()
        }
    }
}
