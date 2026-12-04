import QtQuick
import Chaft

Rectangle {
    id: root
    property string label: ""
    property int minimumWidth: 78
    property int maximumWidth: 160
    property bool clickable: false
    signal activated

    visible: label.length > 0
    width: Math.min(maximumWidth, Math.max(minimumWidth, overflowText.implicitWidth + 18))
    height: 24
    radius: Tokens.radiusSm
    color: overflowMouse.containsMouse && clickable ? Tokens.hoverWash : Tokens.surfaceRaised
    border.width: activeFocus ? 2 : 1
    border.color: activeFocus ? Tokens.accent : Tokens.borderSubtle
    activeFocusOnTab: visible && clickable

    Accessible.role: clickable ? Accessible.Button : Accessible.StaticText
    Accessible.name: label
    Accessible.onPressAction: {
        if (root.clickable) {
            root.activated()
        }
    }

    Text {
        id: overflowText
        anchors.centerIn: parent
        width: parent.width - 14
        text: root.label
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.DemiBold
        elide: Text.ElideRight
    }

    MouseArea {
        id: overflowMouse
        anchors.fill: parent
        enabled: root.clickable
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.activated()
    }

    Keys.onPressed: function (event) {
        if (root.clickable
                && (event.key === Qt.Key_Return
                    || event.key === Qt.Key_Enter
                    || event.key === Qt.Key_Space)) {
            root.activated()
            event.accepted = true
        }
    }
}
