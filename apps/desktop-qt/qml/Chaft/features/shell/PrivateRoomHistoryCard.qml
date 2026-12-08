import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: card
    required property var recovery
    objectName: "privateRoomHistoryRecovery"
    visible: recovery.showInConversation
    Layout.fillWidth: true
    implicitHeight: recoveryContent.implicitHeight + Tokens.space3 * 2
    color: Tokens.surfaceRaised
    border.width: 1
    border.color: Tokens.borderSubtle
    radius: Tokens.radiusSm

    ColumnLayout {
        id: recoveryContent
        anchors.fill: parent
        anchors.margins: Tokens.space3
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            text: card.recovery.title()
            textFormat: Text.PlainText
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            wrapMode: Text.Wrap
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }

        Text {
            Layout.fillWidth: true
            text: card.recovery.detail()
            textFormat: Text.PlainText
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.Wrap
        }

        Text {
            Layout.fillWidth: true
            visible: addressField.visible && card.recovery.enteredAddress.trim().length > 0
                && !chaftController.peerAddressAvailableForSync(card.recovery.enteredAddress.trim(), false)
            text: "Enter a Chaft address this device can use."
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        Flow {
            Layout.fillWidth: true
            visible: alternativeTeammate.visible || alternativeAddress.visible
            spacing: Tokens.space2

            Button {
                id: alternativeTeammate
                visible: card.recovery.canChooseTeammate
                text: "Try another teammate"
                onClicked: card.recovery.chooseTeammate()
            }

            Button {
                id: alternativeAddress
                visible: card.recovery.choosingRoute && !card.recovery.askingForAddress
                text: "Use a new address"
                onClicked: {
                    card.recovery.chooseAddress()
                    addressField.forceActiveFocus()
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: card.recovery.showAction
            spacing: Tokens.space2

            TextField {
                id: addressField
                objectName: "privateRoomRecoveryAddress"
                Layout.fillWidth: true
                visible: card.recovery.askingForAddress
                enabled: !card.recovery.isCurrentAttempt
                text: card.recovery.enteredAddress
                placeholderText: "Paste a Chaft address"
                onTextEdited: card.recovery.updateAddress(text)
                onAccepted: card.recovery.runAction()
                Accessible.name: "Teammate address for this room"
            }

            Item {
                Layout.fillWidth: true
                visible: !addressField.visible
            }

            Button {
                objectName: "privateRoomRecoveryAction"
                highlighted: true
                text: card.recovery.actionLabel()
                enabled: card.recovery.actionEnabled
                onClicked: {
                    if (card.recovery.runAction() && card.recovery.askingForAddress) {
                        addressField.forceActiveFocus()
                    }
                }
            }
        }
    }
}
