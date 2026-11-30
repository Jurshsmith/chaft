import QtQuick
import QtQuick.Templates as T
import Chaft

T.TextField {
    id: control

    implicitWidth: implicitBackgroundWidth + leftInset + rightInset
                   || Math.max(contentWidth, placeholder.implicitWidth) + leftPadding + rightPadding
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             contentHeight + topPadding + bottomPadding,
                             placeholder.implicitHeight + topPadding + bottomPadding)

    padding: 7
    leftPadding: 11
    rightPadding: 11

    font.pixelSize: Tokens.fontSizeSm
    color: Tokens.textStrong
    placeholderTextColor: Tokens.textMuted
    selectionColor: Tokens.accent
    selectedTextColor: Tokens.textOnAccent
    verticalAlignment: TextInput.AlignVCenter
    hoverEnabled: true

    Text {
        id: placeholder
        x: control.leftPadding
        y: control.topPadding
        width: control.width - control.leftPadding - control.rightPadding
        height: control.height - control.topPadding - control.bottomPadding
        text: control.placeholderText
        font: control.font
        color: control.placeholderTextColor
        verticalAlignment: control.verticalAlignment
        visible: !control.length && !control.preeditText
            && (!control.activeFocus || control.horizontalAlignment !== Qt.AlignHCenter)
        elide: Text.ElideRight
    }

    background: Rectangle {
        implicitWidth: 120
        implicitHeight: 34
        radius: Tokens.radiusSm
        color: control.activeFocus
            ? Tokens.surfaceBase
            : Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, Tokens.isDark ? 0.05 : 0.03)
        border.width: control.activeFocus ? 2 : 1
        border.color: control.activeFocus
            ? Tokens.accent
            : control.hovered ? Tokens.borderSubtle : Tokens.cardBorder

        Behavior on border.color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
        Behavior on color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
    }
}
