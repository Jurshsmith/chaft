import QtQuick
import QtQuick.Controls
import Chaft

Button {
    id: primaryButton

    background: Rectangle {
        radius: Tokens.radiusSm
        color: primaryButton.down
            ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.4)
            : Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b,
                      primaryButton.enabled ? 0.24 : 0.1)
        border.width: primaryButton.visualFocus ? 2 : 1
        border.color: primaryButton.enabled ? Tokens.accent : Tokens.borderSubtle
    }

    contentItem: Text {
        text: primaryButton.text
        color: primaryButton.enabled ? Tokens.textStrong : Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.Medium
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }
}
