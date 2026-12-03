import QtQuick
import QtQuick.Controls
import Chaft

Rectangle {
    id: root
    property string messageId: ""
    property string reaction: ""
    property int count: 0
    property bool mine: false
    property bool actionsEnabled: false
    property bool messageDeleted: false
    property bool warningRow: false
    readonly property bool canToggle: actionsEnabled && reaction.length > 0 && messageId.length > 0 && !messageDeleted && !warningRow
    signal removeRequested(string messageId, string reaction)
    signal addRequested(string messageId, string reaction)

    width: Math.max(48, reactionLabel.implicitWidth + countPill.width + 22)
    height: 26
    radius: Tokens.radiusPill
    color: mine
        ? (reactionMouse.containsMouse && canToggle ? Tokens.accentSoft : Tokens.secureSurface)
        : (reactionMouse.containsMouse && canToggle ? Tokens.hoverWash : Tokens.surfaceRaised)
    border.width: root.activeFocus ? 2 : 1
    border.color: root.activeFocus
        ? Tokens.accent
        : (mine ? Tokens.accentBorder : Tokens.cardBorder)
    activeFocusOnTab: canToggle

    Behavior on color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }

    Accessible.role: canToggle ? Accessible.Button : Accessible.StaticText
    Accessible.name: reaction + " " + String(count)
    Accessible.description: canToggle ? (mine ? "Remove reaction" : "Add reaction") : "Reaction count"
    Accessible.onPressAction: root.activate()

    function activate() {
        if (!root.canToggle) {
            return;
        }
        if (root.mine) {
            root.removeRequested(root.messageId, root.reaction);
        } else {
            root.addRequested(root.messageId, root.reaction);
        }
    }

    Text {
        id: reactionLabel
        anchors.left: parent.left
        anchors.leftMargin: 8
        anchors.verticalCenter: parent.verticalCenter
        text: root.reaction
        color: root.mine ? Tokens.secure : Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.DemiBold
    }

    Rectangle {
        id: countPill
        anchors.right: parent.right
        anchors.rightMargin: 4
        anchors.verticalCenter: parent.verticalCenter
        width: countLabel.implicitWidth + 10
        height: 18
        radius: Tokens.radiusPill
        color: root.mine
            ? Qt.rgba(Tokens.secure.r, Tokens.secure.g, Tokens.secure.b, 0.18)
            : Qt.rgba(Tokens.textMuted.r, Tokens.textMuted.g, Tokens.textMuted.b, 0.14)

        Text {
            id: countLabel
            anchors.centerIn: parent
            text: String(root.count)
            color: root.mine ? Tokens.secure : Tokens.textMuted
            font.family: Tokens.fontMono
            font.pixelSize: Tokens.fontSizeXs
            font.weight: Font.DemiBold
        }
    }

    MouseArea {
        id: reactionMouse
        anchors.fill: parent
        scrollGestureEnabled: false
        enabled: root.canToggle
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.activate()
    }

    ToolTip.visible: reactionMouse.containsMouse && reactionMouse.enabled
    ToolTip.text: (root.mine ? "Remove " : "Add ") + root.reaction

    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            root.activate();
            event.accepted = true;
        }
    }
}
