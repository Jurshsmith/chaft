pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root
    objectName: "draftsSharingDialog"

    property string workspaceId: ""
    property bool available: false
    property bool draftSaveFailed: false
    property var draftRows: []
    property var sharingRows: []
    property string actionError: ""
    signal rowRequested(var row)

    parent: Overlay.overlay
    anchors.centerIn: parent
    title: "Drafts & sharing"
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape
    width: Math.min(480, parent ? parent.width - 24 : 480)
    contentHeight: draftContent.implicitHeight
    height: Math.min(implicitHeight, 520, parent ? parent.height - 24 : 520)

    onWorkspaceIdChanged: root.close()
    onAvailableChanged: {
        if (!root.available) {
            root.close()
        }
    }
    onOpened: {
        root.actionError = ""
        draftList.contentItem.contentY = 0
        closeButton.forceActiveFocus()
    }

    component Entry: RowLayout {
        id: entry
        required property var row
        spacing: Tokens.space2

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                Layout.fillWidth: true
                text: entry.row.title
                textFormat: Text.PlainText
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeMd
                font.weight: Font.Medium
                wrapMode: Text.Wrap
            }

            Text {
                Layout.fillWidth: true
                text: entry.row.detail
                textFormat: Text.PlainText
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.Wrap
            }
        }

        Button {
            visible: entry.row.action.length > 0
            text: entry.row.action
            Accessible.name: entry.row.action + " · " + entry.row.title + " · " + entry.row.detail
            onClicked: root.rowRequested(entry.row)
        }
    }

    contentItem: ScrollView {
        id: draftList
        clip: true
        contentWidth: availableWidth
        contentHeight: draftContent.implicitHeight
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ScrollBar.vertical.policy: contentHeight > availableHeight
            ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff

        ColumnLayout {
            id: draftContent
            width: draftList.availableWidth
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: root.draftSaveFailed
                    ? "Some draft changes are only here while Chaft is open."
                    : "Drafts stay on this device."
                color: root.draftSaveFailed ? Tokens.warningText : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.Wrap
            }

            Text {
                Layout.fillWidth: true
                visible: root.actionError.length > 0
                text: root.actionError
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.Wrap
                Accessible.role: Accessible.AlertMessage
            }

            Text {
                Layout.fillWidth: true
                text: "Drafts"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeMd
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            Text {
                Layout.fillWidth: true
                visible: root.draftRows.length === 0
                text: "No drafts in this workspace."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
            }

            Repeater {
                model: root.draftRows

                delegate: Entry {
                    required property var modelData
                    Layout.fillWidth: true
                    row: modelData
                }
            }

            Text {
                Layout.fillWidth: true
                Layout.topMargin: Tokens.space2
                text: "Recent messages"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeMd
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            Text {
                Layout.fillWidth: true
                visible: root.sharingRows.length === 0
                text: "No recent sharing activity in this workspace."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.Wrap
            }

            Repeater {
                model: root.sharingRows

                delegate: Entry {
                    required property var modelData
                    Layout.fillWidth: true
                    row: modelData
                }
            }
        }
    }

    footer: RowLayout {
        Item { Layout.fillWidth: true }

        Button {
            id: closeButton
            Layout.topMargin: Tokens.space1
            Layout.rightMargin: Tokens.space5
            Layout.bottomMargin: Tokens.space4
            text: "Done"
            onClicked: root.close()
        }
    }
}
