import QtQuick
import QtQuick.Templates as T
import Chaft

T.CheckBox {
    id: control

    property bool wrapText: false

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding,
                             implicitIndicatorHeight + topPadding + bottomPadding)

    padding: 4
    spacing: 6
    font.pixelSize: Tokens.fontSizeSm
    hoverEnabled: true
    Accessible.role: Accessible.CheckBox
    Accessible.name: control.text
    Accessible.checked: control.checked

    indicator: Rectangle {
        implicitWidth: 18
        implicitHeight: 18
        x: control.leftPadding
        y: control.topPadding + (control.availableHeight - height) / 2
        radius: Tokens.radiusXs
        opacity: control.enabled ? 1.0 : 0.58
        color: control.checkState !== Qt.Unchecked
            ? (control.enabled ? Tokens.accent : Tokens.borderSubtle)
            : control.hovered && control.enabled ? Tokens.hoverWash : "transparent"
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus
            ? Tokens.accent
            : control.checkState !== Qt.Unchecked
                ? (control.enabled ? Tokens.accent : Tokens.borderSubtle)
                : (!control.enabled
                    ? Tokens.hairlineBorder
                    : (control.hovered ? Tokens.borderSubtle : Tokens.cardBorder))

        Behavior on color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
        Behavior on border.color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }

        Text {
            anchors.centerIn: parent
            visible: control.checkState !== Qt.Unchecked
            text: control.checkState === Qt.PartiallyChecked ? "–" : "✓"
            color: control.enabled ? Tokens.textOnAccent : Tokens.textStrong
            font.pixelSize: Tokens.fontSizeXs
            font.weight: Font.Bold
        }
    }

    contentItem: Text {
        leftPadding: control.indicator.width + control.spacing
        text: control.text
        font: control.font
        color: control.enabled ? Tokens.textStrong : Tokens.textMuted
        verticalAlignment: Text.AlignVCenter
        wrapMode: control.wrapText ? Text.WordWrap : Text.NoWrap
        elide: control.wrapText ? Text.ElideNone : Text.ElideRight
    }
}
