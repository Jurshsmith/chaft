import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

RowLayout {
    id: root
    property string endpoint: ""
    property string stateLabel: ""
    property color stateColor: Tokens.textMuted
    property string statusText: ""
    property bool canBackUp: false
    readonly property string supportDetailText: endpoint.trim().length > 0
        ? "Support detail: " + endpoint
        : "No backup address"
    signal copyRequested(string endpoint)
    signal removeRequested(string endpoint)
    signal backupRequested(string endpoint)

    Layout.fillWidth: true
    spacing: 6

    Accessible.role: Accessible.ListItem
    Accessible.name: "Backup address"
    Accessible.description: [stateLabel, statusText, supportDetailText].filter(Boolean).join(". ")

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
            textFormat: Text.PlainText
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            elide: Text.ElideMiddle
        }

        Text {
            Layout.fillWidth: true
            visible: root.stateLabel.length > 0
            text: root.stateLabel
            color: root.stateColor
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.Medium
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: root.statusText.length > 0
            text: root.statusText
            textFormat: Text.PlainText
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    Button {
        objectName: "backupPeerRunButton"
        Layout.alignment: Qt.AlignTop
        text: "Back up now"
        enabled: root.canBackUp
        Accessible.name: "Back up now to " + root.shortEndpointLabel
        onClicked: root.backupRequested(root.endpoint)
    }

    Button {
        id: backupMoreButton
        text: "⋯"
        Layout.minimumWidth: 36
        Layout.alignment: Qt.AlignTop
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
