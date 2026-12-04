import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root
    property string message: ""
    property string confirmLabel: "Confirm"
    property bool destructive: false
    property bool cancelFirst: false
    property string contextId: ""
    signal confirmed(string contextId)

    parent: Overlay.overlay
    modal: true
    anchors.centerIn: parent
    width: Math.min(420, parent ? parent.width - Tokens.space4 * 2 : 420)
    height: Math.min(implicitHeight, parent ? Math.max(180, parent.height - Tokens.space6) : implicitHeight)
    closePolicy: root.destructive
        ? Popup.CloseOnEscape
        : (Popup.CloseOnEscape | Popup.CloseOnPressOutside)

    onOpened: {
        Qt.callLater(function() {
            if (root.destructive || root.cancelFirst) {
                cancelButton.forceActiveFocus()
            } else {
                confirmButton.forceActiveFocus()
            }
        })
    }

    function ask(title, message, confirmLabel, contextId, destructive) {
        root.title = String(title || "Are you sure?")
        root.message = String(message || "")
        root.confirmLabel = String(confirmLabel || "Confirm")
        root.contextId = String(contextId || "")
        root.destructive = Boolean(destructive)
        root.open()
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: Tokens.space3

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: messageText.implicitHeight
            visible: root.message.length > 0
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            Text {
                id: messageText
                width: parent.width
                text: root.message
                textFormat: Text.PlainText
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.Wrap
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Item {
                Layout.fillWidth: true
            }

            Button {
                id: cancelButton
                text: "Cancel"
                onClicked: root.close()
            }

            Button {
                id: confirmButton
                text: root.confirmLabel
                Accessible.name: root.confirmLabel
                onClicked: {
                    var ctx = root.contextId
                    root.close()
                    root.confirmed(ctx)
                }

                background: Rectangle {
                    radius: Tokens.radiusSm
                    color: root.destructive
                        ? (confirmButton.down || confirmButton.hovered
                            ? Qt.rgba(Tokens.danger.r, Tokens.danger.g, Tokens.danger.b, Tokens.isDark ? 0.28 : 0.20)
                            : Tokens.dangerSurface)
                        : (confirmButton.down
                            ? Tokens.accentPressed
                            : (confirmButton.hovered
                                ? Tokens.accentHover
                                : Tokens.accent))
                    border.width: confirmButton.visualFocus ? 2 : 1
                    border.color: confirmButton.visualFocus
                        ? Tokens.accent
                        : (root.destructive ? Tokens.danger : Tokens.accent)
                }

                contentItem: Text {
                    text: confirmButton.text
                    color: root.destructive ? Tokens.dangerText : Tokens.textOnAccent
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                }
            }
        }
    }
}
