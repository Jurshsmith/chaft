import QtQuick
import QtQuick.Controls
import Chaft

Rectangle {
    id: root
    property string messageId: ""
    property string selector: ""
    property string displayName: "attachment"
    property string mediaType: "application/octet-stream"
    property int byteLen: 0
    property bool available: true
    property bool actionsEnabled: false
    readonly property bool actionable: actionsEnabled && available && selector.length > 0 && messageId.length > 0
    readonly property string detailText: mediaType + " - " + String(byteLen) + " bytes" + (available ? "" : " - missing on this device")
    signal saveRequested(string messageId, string selector, string displayName)

    width: Math.min(256, Math.max(108, attachmentGlyph.implicitWidth + attachmentLabel.implicitWidth + 28))
    height: 28
    radius: Tokens.radiusSm
    color: available
        ? (attachmentMouse.containsMouse && actionable ? Tokens.accentSoft : Tokens.surfaceRaised)
        : Tokens.warningSurface
    border.width: 1
    border.color: available
        ? (attachmentMouse.containsMouse && actionable ? Tokens.accentBorder : Tokens.cardBorder)
        : Tokens.warning
    activeFocusOnTab: actionable

    Behavior on color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }
    Behavior on border.color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }

    Accessible.role: actionable ? Accessible.Button : Accessible.StaticText
    Accessible.name: displayName
    Accessible.description: detailText
    Accessible.onPressAction: root.activate()

    function activate() {
        if (root.actionable) {
            root.saveRequested(root.messageId, root.selector, root.displayName);
        }
    }

    Text {
        id: attachmentGlyph
        anchors.left: parent.left
        anchors.leftMargin: 9
        anchors.verticalCenter: parent.verticalCenter
        text: root.available ? "↓" : "!"
        color: root.available ? Tokens.accent : Tokens.warningText
        font.pixelSize: Tokens.fontSizeXs
        font.weight: Font.Bold
    }

    Text {
        id: attachmentLabel
        anchors.left: attachmentGlyph.right
        anchors.leftMargin: 6
        anchors.right: parent.right
        anchors.rightMargin: 9
        anchors.verticalCenter: parent.verticalCenter
        text: root.displayName
        color: root.available ? Tokens.textStrong : Tokens.warningText
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.Medium
        elide: Text.ElideMiddle
    }

    ToolTip.visible: attachmentMouse.containsMouse
    ToolTip.text: root.detailText

    MouseArea {
        id: attachmentMouse
        anchors.fill: parent
        scrollGestureEnabled: false
        hoverEnabled: true
        cursorShape: root.actionable ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.activate()
    }

    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            root.activate();
            event.accepted = true;
        }
    }
}
