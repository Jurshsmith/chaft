import QtQuick
import QtQuick.Templates as T
import Chaft

T.ToolTip {
    id: control

    property real anchorX: 0
    property real anchorY: 0

    function reposition() {
        if (!parent) {
            anchorX = 0
            anchorY = 0
            return
        }
        var pt = parent.mapToItem(null, 0, 0)
        var desiredX = (parent.width - implicitWidth) / 2
        var minX = Tokens.space2 - pt.x
        var window = parent.Window.window
        var maxX = window
            ? window.width - Tokens.space2 - implicitWidth - pt.x
            : desiredX
        if (maxX < minX) {
            maxX = minX
        }
        anchorX = Math.max(minX, Math.min(maxX, desiredX))
        var flipBelow = (pt.y - implicitHeight - 8) < Tokens.space2
        anchorY = flipBelow ? (parent.height + 6) : (-implicitHeight - 6)
    }

    x: anchorX
    y: anchorY

    implicitWidth: Math.min(320, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: implicitContentHeight + topPadding + bottomPadding

    padding: 6
    horizontalPadding: 10
    delay: 400
    timeout: 7000

    onAboutToShow: control.reposition()
    onVisibleChanged: {
        if (visible) {
            control.reposition()
        }
    }
    onImplicitWidthChanged: {
        if (visible) {
            control.reposition()
        }
    }
    onImplicitHeightChanged: {
        if (visible) {
            control.reposition()
        }
    }
    onTextChanged: {
        if (visible) {
            control.reposition()
        }
    }

    contentItem: Text {
        text: control.text
        font.pixelSize: Tokens.fontSizeXs
        color: Tokens.textStrong
        wrapMode: Text.Wrap
        Accessible.role: Accessible.ToolTip
        Accessible.name: control.text
    }

    background: Rectangle {
        radius: Tokens.radiusSm
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.borderSubtle
    }
}
