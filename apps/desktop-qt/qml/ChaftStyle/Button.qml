import QtQuick
import QtQuick.Templates as T
import Chaft

T.Button {
    id: control

    property string variant: "secondary"
    readonly property bool primaryVariant: variant === "primary" || control.highlighted
    readonly property bool quietVariant: variant === "quiet" || control.flat
    readonly property bool destructiveVariant: variant === "destructive"

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 6
    horizontalPadding: 11
    font.pixelSize: Tokens.fontSizeSm
    font.weight: primaryVariant ? Font.DemiBold : Font.Medium
    hoverEnabled: true

    contentItem: Text {
        text: control.text
        font: control.font
        color: control.enabled
            ? (control.primaryVariant
                ? Tokens.textOnAccent
                : (control.destructiveVariant
                    ? Tokens.warningText
                    : Tokens.textStrong))
            : Tokens.textMuted
        opacity: control.enabled ? 1 : 0.56
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        implicitWidth: 56
        implicitHeight: 32
        radius: Tokens.radiusSm
        color: control.primaryVariant
            ? (!control.enabled
                ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.24)
                : control.down
                    ? Qt.darker(Tokens.accent, 1.12)
                    : (control.hovered
                        ? Qt.lighter(Tokens.accent, 1.07)
                        : Tokens.accent))
            : control.destructiveVariant
                ? (control.down || (control.hovered && control.enabled)
                    ? Qt.rgba(Tokens.warning.r, Tokens.warning.g, Tokens.warning.b, 0.24)
                    : Tokens.warningSurface)
                : control.quietVariant
                    ? (control.down
                        ? Tokens.pressedWash
                        : (control.checked
                            ? Tokens.accentSoft
                            : (control.hovered && control.enabled
                                ? Tokens.hoverWash
                                : "transparent")))
                    : control.down
                        ? Tokens.pressedWash
                        : control.checked
                            ? Tokens.accentSoft
                            : control.hovered && control.enabled
                                ? Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, Tokens.isDark ? 0.12 : 0.08)
                                : Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, Tokens.isDark ? 0.06 : 0.04)
        border.width: control.visualFocus ? 2 : (control.quietVariant ? 0 : 1)
        border.color: control.visualFocus
            ? Tokens.accent
            : control.primaryVariant
                ? (control.enabled ? Tokens.accent : Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.35))
                : control.destructiveVariant
                    ? Tokens.warning
                    : control.checked ? Tokens.accentBorder : Tokens.cardBorder

        Behavior on color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
        Behavior on border.color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
    }
}
