import QtQuick
import QtQuick.Templates as T
import Chaft

T.ToolTip {
    id: control

    readonly property real desiredX: parent ? (parent.width - implicitWidth) / 2 : 0
    readonly property real mappedParentX: parent ? parent.mapToItem(null, 0, 0).x : 0
    readonly property real minX: parent ? Tokens.space2 - mappedParentX : 0
    readonly property real maxX: parent && Window.window
        ? Window.window.width - Tokens.space2 - implicitWidth - mappedParentX
        : desiredX
    readonly property real mappedParentY: parent ? parent.mapToItem(null, 0, 0).y : 0
    readonly property bool flipBelow: parent ? (mappedParentY - implicitHeight - 8 < Tokens.space2) : false

    x: parent ? Math.max(minX, Math.min(maxX, desiredX)) : 0
    y: flipBelow && parent ? (parent.height + 6) : (-implicitHeight - 6)

    implicitWidth: Math.min(320, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: implicitContentHeight + topPadding + bottomPadding

    padding: 6
    horizontalPadding: 10
    delay: 400
    timeout: 7000
    Accessible.role: Accessible.ToolTip
    Accessible.name: control.text

    contentItem: Text {
        text: control.text
        font.pixelSize: Tokens.fontSizeXs
        color: Tokens.textStrong
        wrapMode: Text.Wrap
    }

    background: Rectangle {
        radius: Tokens.radiusSm
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.borderSubtle
    }
}
