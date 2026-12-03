import QtQuick
import QtQuick.Controls
import Chaft

Rectangle {
    id: root
    property bool encrypted: false
    property string kind: ""
    property bool warningRow: false
    property bool bodyDecrypted: false
    property bool messageDeleted: false
    signal activated(string title, string message)

    // Encryption is the norm: badge only the exceptions. Locked rows are
    // sealed ciphertext this device could not decrypt (no content key);
    // decrypted sealed rows and tombstones carry no badge. Plaintext rows
    // are development-only events.
    readonly property bool locked: kind === "encrypted_message" && !bodyDecrypted && !messageDeleted
    readonly property bool plaintext: kind === "message" && !encrypted && !messageDeleted
    readonly property string explainerTitle: locked ? "Message locked on this device" : "Unencrypted notice"
    readonly property string explainerText: locked
        ? "This device needs missing access keys to read this message. Import an updated recovery key backup or ask a teammate to sync."
        : "This message was stored without normal workspace encryption (for development or imported data)."

    function activate() {
        root.activated(root.explainerTitle, root.explainerText)
    }

    implicitWidth: Math.max(64, badgeText.implicitWidth + 16)
    implicitHeight: 22
    visible: !warningRow && (locked || plaintext)
    activeFocusOnTab: visible
    radius: Tokens.radiusSm
    color: Tokens.warningSurface
    border.color: activeFocus ? Tokens.accent : Tokens.warning
    border.width: activeFocus ? 2 : 1

    Accessible.role: Accessible.Button
    Accessible.name: locked
        ? "Locked message. Missing access keys on this device."
        : "Unencrypted message notice"
    Accessible.onPressAction: root.activate()

    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter
                || event.key === Qt.Key_Space) {
            root.activate()
            event.accepted = true
        }
    }

    Text {
        id: badgeText
        anchors.centerIn: parent
        text: root.locked ? "Locked" : "Unencrypted"
        color: Tokens.warningText
        font.pixelSize: Tokens.fontSizeXs
        font.weight: Font.DemiBold
    }

    MouseArea {
        id: badgeMouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.activate()
    }

    ToolTip.visible: visible && (badgeMouse.containsMouse || root.activeFocus)
    ToolTip.text: root.explainerText
}
