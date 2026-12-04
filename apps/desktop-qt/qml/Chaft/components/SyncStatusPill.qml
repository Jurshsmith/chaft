import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: root
    property string label: ""
    property color tone: Tokens.textMuted
    property string detail: ""
    property bool expanded: false
    signal toggled()

    implicitHeight: 28
    implicitWidth: pillRow.implicitWidth + 22
    clip: true
    radius: Tokens.radiusPill
    color: pillMouse.containsMouse
        ? Qt.rgba(tone.r, tone.g, tone.b, 0.22)
        : Qt.rgba(tone.r, tone.g, tone.b, 0.13)
    border.width: 1
    border.color: pillMouse.containsMouse
        ? Qt.rgba(tone.r, tone.g, tone.b, 0.65)
        : Qt.rgba(tone.r, tone.g, tone.b, 0.42)
    activeFocusOnTab: true

    Behavior on color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }
    Behavior on border.color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }

    Accessible.role: Accessible.Button
    Accessible.name: "Update status: " + label
    Accessible.description: (expanded ? "Hide" : "Show") + " sharing controls. " + detail
    Accessible.onPressAction: root.toggled()

    RowLayout {
        id: pillRow
        anchors.fill: parent
        anchors.leftMargin: 11
        anchors.rightMargin: 11
        spacing: 6

        Rectangle {
            Layout.alignment: Qt.AlignVCenter
            Layout.preferredWidth: 8
            Layout.preferredHeight: 8
            radius: width / 2
            color: root.tone
        }

        Text {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            text: root.label
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.Medium
            elide: Text.ElideRight
        }

        Text {
            Layout.alignment: Qt.AlignVCenter
            text: root.expanded ? "▴" : "▾"
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        color: "transparent"
        border.color: Tokens.accent
        border.width: root.activeFocus ? 2 : 0
    }

    MouseArea {
        id: pillMouse
        anchors.fill: parent
        scrollGestureEnabled: false
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.toggled()
    }

    ToolTip.visible: pillMouse.containsMouse && root.detail.length > 0
    ToolTip.text: root.detail

    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            root.toggled();
            event.accepted = true;
        }
    }
}
