import QtQuick
import QtQuick.Controls.Basic as Basic
import Chaft

Basic.TextArea {
    id: control

    color: enabled ? Tokens.textStrong : Tokens.textMuted
    placeholderTextColor: Tokens.textMuted
    selectionColor: Tokens.accent
    selectedTextColor: Tokens.textOnAccent
    font.pixelSize: Tokens.fontSizeSm
    palette.base: Tokens.controlFill
    palette.text: Tokens.textStrong
    palette.window: Tokens.surfaceRaised
    palette.windowText: Tokens.textStrong

    background: Rectangle {
        color: control.readOnly ? Tokens.surfaceBase : Tokens.controlFill
        radius: Tokens.radiusSm
        border.width: control.activeFocus ? 2 : 1
        border.color: control.activeFocus ? Tokens.accentBorder : Tokens.cardBorder
    }
}
