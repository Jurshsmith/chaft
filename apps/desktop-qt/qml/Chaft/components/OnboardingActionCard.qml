import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: root
    property string title: ""
    property string body: ""
    property string glyph: ""
    property bool primary: false
    property bool actionable: true
    enabled: root.actionable
    signal activated()

    implicitHeight: cardRow.implicitHeight + Tokens.space5 * 2
    radius: Tokens.radiusLg
    color: root.primary
        ? Qt.rgba(
            Tokens.accent.r,
            Tokens.accent.g,
            Tokens.accent.b,
            cardMouse.containsMouse && root.actionable ? 0.14 : 0.08)
        : cardMouse.containsMouse && root.actionable
            ? Tokens.hoverWash
            : Tokens.surfaceRaised
    border.width: root.activeFocus ? 2 : 1
    border.color: root.activeFocus
        ? Tokens.accent
        : (cardMouse.containsMouse && root.actionable) || root.primary
            ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b,
                      cardMouse.containsMouse && root.actionable ? 0.9 : 0.5)
            : Tokens.cardBorder
    opacity: root.actionable ? 1 : 0.55
    activeFocusOnTab: root.actionable

    Behavior on color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }
    Behavior on border.color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }

    Accessible.role: Accessible.Button
    Accessible.name: root.title
    Accessible.description: root.body
    Accessible.onPressAction: root.trigger()

    function trigger() {
        if (root.actionable) {
            root.activated()
        }
    }

    transform: Translate {
        y: cardMouse.containsMouse && root.actionable && Tokens.motionEnabled ? -2 : 0

        Behavior on y {
            enabled: Tokens.motionEnabled
            NumberAnimation {
                duration: Tokens.motionQuickMs
                easing.type: Easing.OutCubic
            }
        }
    }

    RowLayout {
        id: cardRow
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: Tokens.space5
        anchors.rightMargin: Tokens.space5
        spacing: Tokens.space4

        Rectangle {
            Layout.preferredWidth: 44
            Layout.preferredHeight: 44
            Layout.alignment: Qt.AlignVCenter
            radius: Tokens.radiusMd
            color: root.primary
                ? Tokens.accentSoft
                : Tokens.hoverWash
            border.width: 1
            border.color: root.primary
                ? Tokens.accentBorder
                : Tokens.cardBorder

            Text {
                anchors.centerIn: parent
                text: root.glyph
                color: root.primary ? Tokens.accent : Tokens.textStrong
                font.pixelSize: Tokens.fontSizeXl
                font.weight: Font.Bold
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.space1

            Text {
                Layout.fillWidth: true
                text: root.title
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeLg
                font.weight: Font.Bold
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                text: root.body
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                maximumLineCount: 3
                elide: Text.ElideRight
            }
        }

        Rectangle {
            Layout.preferredWidth: 32
            Layout.preferredHeight: 32
            Layout.alignment: Qt.AlignVCenter
            radius: Tokens.radiusPill
            color: root.primary ? Tokens.accent : Tokens.hoverWash

            Text {
                anchors.centerIn: parent
                text: "→"
                color: root.primary ? Tokens.textOnAccent : Tokens.textStrong
                font.pixelSize: Tokens.fontSizeMd
                font.weight: Font.Bold
            }
        }
    }

    MouseArea {
        id: cardMouse
        anchors.fill: parent
        enabled: root.actionable
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.trigger()
    }

    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            root.trigger();
            event.accepted = true;
        }
    }
}
