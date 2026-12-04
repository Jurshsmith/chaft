import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

RowLayout {
    id: root
    property string endpoint: ""
    property string statusText: ""
    readonly property string supportDetailText: endpoint.trim().length > 0
        ? "Support detail: " + endpoint
        : "No backup address"
    signal copyRequested(string endpoint)
    signal removeRequested(string endpoint)

    Layout.fillWidth: true
    spacing: 6

    Accessible.role: Accessible.ListItem
    Accessible.name: "Backup address"
    Accessible.description: statusText + ". " + supportDetailText

    readonly property string shortEndpointLabel: {
        var trimmed = String(endpoint || "").trim()
        if (trimmed.length <= 36) {
            return trimmed
        }
        return trimmed.slice(0, 18) + "..." + trimmed.slice(trimmed.length - 12)
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 2

        Text {
            Layout.fillWidth: true
            text: root.shortEndpointLabel.length > 0
                ? root.shortEndpointLabel
                : "Backup destination"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            elide: Text.ElideMiddle
        }

        Text {
            Layout.fillWidth: true
            visible: root.statusText.length > 0
            text: root.statusText.length > 0
                ? root.statusText.charAt(0).toUpperCase() + root.statusText.slice(1)
                : ""
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            elide: Text.ElideRight
        }
    }

    Button {
        id: backupMoreButton
        text: "⋯"
        Layout.minimumWidth: 36
        Accessible.name: "More backup destination actions"
        onClicked: backupActionsMenu.open()

        Menu {
            id: backupActionsMenu
            x: backupMoreButton.width - width
            y: backupMoreButton.height

            MenuItem {
                text: "Copy support address"
                onTriggered: root.copyRequested(root.endpoint)
            }

            MenuItem {
                text: "Remove destination"
                onTriggered: root.removeRequested(root.endpoint)
            }
        }
    }
}
