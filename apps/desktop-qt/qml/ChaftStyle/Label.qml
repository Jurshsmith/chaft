import QtQuick
import QtQuick.Templates as T
import Chaft

T.Label {
    color: enabled ? Tokens.textStrong : Tokens.textMuted
    font.pixelSize: Tokens.fontSizeSm
}
