import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: banner
    required property var root

    Layout.fillWidth: true
    visible: banner.root.joinWaitingForPeerBannerVisible
    implicitHeight: firstSyncWaitingRow.implicitHeight + Tokens.space3 * 2
    radius: Tokens.radiusSm
    color: Tokens.surfaceRaised
    border.width: 1
    border.color: Tokens.borderSubtle

    RowLayout {
        id: firstSyncWaitingRow
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Tokens.space3
        spacing: Tokens.space3

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                Layout.fillWidth: true
                text: banner.root.firstSyncWaitingTitleText()
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                text: banner.root.firstSyncWaitingDetailText()
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        Button {
            text: banner.root.firstSyncWaitingActionLabel()
            Layout.preferredWidth: Math.max(112, implicitWidth)
            highlighted: true
            enabled: banner.root.runtimeWorkReady
                && !banner.root.workspaceOperationInFlight
            onClicked: banner.root.handleFirstSyncWaitingAction()
        }

        Button {
            id: firstSyncWaitingMoreButton
            text: "More"
            Layout.preferredWidth: 72
            Accessible.name: "More history options"
            onClicked: firstSyncWaitingMenu.open()

            Menu {
                id: firstSyncWaitingMenu
                y: firstSyncWaitingMoreButton.height

                MenuItem {
                    text: "Use a different address"
                    onTriggered: banner.root.focusPeerAddressField()
                }

                MenuItem {
                    text: "Copy help note"
                    enabled: banner.root.runtimeAccessReady
                    onTriggered: banner.root.copyFirstSyncWaitingHelpNote()
                }

                MenuItem {
                    text: "Hide reminder"
                    onTriggered: banner.root.confirmHideFirstSyncWaiting()
                }
            }
        }
    }
}
