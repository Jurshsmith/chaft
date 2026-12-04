import QtQuick
import QtQuick.Controls.Basic as Basic
import Chaft

Basic.ItemDelegate {
    id: control

    font.pixelSize: Tokens.fontSizeSm
    hoverEnabled: true
    palette.text: control.enabled ? Tokens.textStrong : Tokens.textMuted
    palette.highlightedText: control.enabled ? Tokens.textStrong : Tokens.textMuted

    background: Rectangle {
        implicitHeight: Tokens.controlHeightMd
        radius: Tokens.radiusSm
        color: control.down ? Tokens.controlFillPressed
            : control.highlighted ? Tokens.accentSoft
            : control.hovered ? Tokens.controlFillHover : "transparent"
        border.width: control.visualFocus ? 2 : 0
        border.color: Tokens.accentBorder
    }
}
