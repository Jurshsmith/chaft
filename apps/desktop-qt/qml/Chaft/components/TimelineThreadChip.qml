import QtQuick
import QtQuick.Controls
import Chaft

Rectangle {
    id: root
    property string label: ""
    property string latestReplyLabel: ""
    readonly property string displayText: latestReplyLabel.length > 0
        ? label + " · " + latestReplyLabel
        : label
    readonly property string tooltip: latestReplyLabel.length > 0 ? "Latest: " + latestReplyLabel : "Thread replies"
    signal openRequested

    width: Math.min(340, Math.max(76, threadReplyText.implicitWidth + 22))
    height: 26
    radius: Tokens.radiusPill
    color: threadReplyMouse.containsMouse ? Tokens.accentSoft : Tokens.surfaceRaised
    border.width: root.activeFocus ? 2 : 1
    border.color: root.activeFocus
        ? Tokens.accent
        : (threadReplyMouse.containsMouse ? Tokens.accentBorder : Tokens.cardBorder)
    activeFocusOnTab: visible

    Behavior on color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }

    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.description: tooltip
    Accessible.onPressAction: root.activate()

    function activate() {
        if (root.visible) {
            root.openRequested();
        }
    }

    Text {
        id: threadReplyText
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: 11
        anchors.rightMargin: 11
        anchors.verticalCenter: parent.verticalCenter
        horizontalAlignment: Text.AlignHCenter
        elide: Text.ElideRight
        text: root.displayText
        color: threadReplyMouse.containsMouse || root.activeFocus ? Tokens.accent : Tokens.textStrong
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.DemiBold
    }

    MouseArea {
        id: threadReplyMouse
        anchors.fill: parent
        scrollGestureEnabled: false
        enabled: root.visible
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.activate()
    }

    ToolTip.visible: threadReplyMouse.containsMouse && threadReplyMouse.enabled
    ToolTip.text: root.tooltip

    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            root.activate();
            event.accepted = true;
        }
    }
}
