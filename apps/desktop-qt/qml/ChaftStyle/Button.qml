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
    horizontalPadding: 12
    spacing: 6
    font.pixelSize: Tokens.fontSizeSm
    font.weight: primaryVariant ? Font.DemiBold : Font.Medium
    hoverEnabled: true
    Accessible.role: Accessible.Button
    Accessible.name: control.text

    contentItem: Item {
        id: contentHost
        readonly property bool showIcon: control.icon.source.toString().length > 0
            && control.display !== T.AbstractButton.TextOnly
        readonly property bool showText: control.text.length > 0
            && control.display !== T.AbstractButton.IconOnly
        implicitWidth: (showIcon ? 14 : 0)
            + (showIcon && showText ? control.spacing : 0)
            + (showText ? buttonLabel.implicitWidth : 0)
        implicitHeight: Math.max(showIcon ? 14 : 0, showText ? buttonLabel.implicitHeight : 0)

        Row {
            id: contentRow
            anchors.centerIn: parent
            width: Math.min(contentHost.width, contentHost.implicitWidth)
            spacing: control.spacing

            Image {
                visible: contentHost.showIcon
                anchors.verticalCenter: parent.verticalCenter
                source: control.icon.source
                sourceSize.width: control.icon.width > 0 ? control.icon.width : 14
                sourceSize.height: control.icon.height > 0 ? control.icon.height : 14
                opacity: control.enabled ? 1.0 : 0.55
            }

            Text {
                id: buttonLabel
                visible: contentHost.showText
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(0, contentRow.width - (contentHost.showIcon ? 14 + control.spacing : 0))
                text: control.text
                font: control.font
                color: !control.enabled
                    ? (control.primaryVariant
                        ? Qt.rgba(Tokens.textOnAccent.r, Tokens.textOnAccent.g, Tokens.textOnAccent.b, 0.72)
                        : Tokens.textMuted)
                    : (control.primaryVariant
                        ? Tokens.textOnAccent
                        : (control.destructiveVariant
                            ? Tokens.dangerText
                            : Tokens.textStrong))
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
            }
        }
    }

    background: Rectangle {
        implicitWidth: 56
        implicitHeight: Tokens.controlHeightMd
        radius: Tokens.radiusSm
        color: control.primaryVariant
            ? (!control.enabled
                ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.28)
                : control.down
                    ? Tokens.accentPressed
                    : (control.hovered
                        ? Tokens.accentHover
                        : Tokens.accent))
            : control.destructiveVariant
                ? (!control.enabled
                    ? Tokens.controlFill
                    : (control.down || control.hovered
                        ? Qt.rgba(Tokens.danger.r, Tokens.danger.g, Tokens.danger.b, Tokens.isDark ? 0.26 : 0.18)
                        : Tokens.dangerSurface))
                : control.quietVariant
                    ? (!control.enabled
                        ? "transparent"
                        : control.down
                            ? Tokens.controlFillPressed
                            : (control.checked
                                ? Tokens.accentSoft
                                : (control.hovered ? Tokens.hoverWash : "transparent")))
                    : (!control.enabled
                        ? Tokens.controlFill
                        : control.down
                            ? Tokens.controlFillPressed
                            : control.checked
                                ? Tokens.accentSoft
                                : (control.hovered ? Tokens.controlFillHover : Tokens.controlFill))
        border.width: 1
        border.color: control.primaryVariant
            ? (control.enabled ? Tokens.accent : Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.3))
            : control.destructiveVariant
                ? (control.enabled ? Tokens.danger : Tokens.hairlineBorder)
                : control.quietVariant
                    ? (control.checked ? Tokens.accentBorder : "transparent")
                    : (!control.enabled ? Tokens.hairlineBorder : (control.checked ? Tokens.accentBorder : Tokens.cardBorder))

        Rectangle {
            anchors.fill: parent
            anchors.margins: 2
            radius: Math.max(0, parent.radius - 2)
            color: "transparent"
            border.width: 2
            border.color: control.primaryVariant ? Tokens.textOnAccent : Tokens.textStrong
            visible: control.enabled && control.visualFocus
        }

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
