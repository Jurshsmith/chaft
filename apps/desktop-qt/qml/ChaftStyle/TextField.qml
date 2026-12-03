import QtQuick
import QtQuick.Templates as T
import Chaft

T.TextField {
    id: control

    property bool invalid: objectName === "invalid"
        || objectName.indexOf("invalid:") === 0

    implicitWidth: implicitBackgroundWidth + leftInset + rightInset
                   || Math.max(contentWidth, placeholder.implicitWidth) + leftPadding + rightPadding
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             contentHeight + topPadding + bottomPadding,
                             placeholder.implicitHeight + topPadding + bottomPadding)

    padding: 7
    leftPadding: 11
    rightPadding: 11

    font.pixelSize: Tokens.fontSizeSm
    color: control.enabled ? Tokens.textStrong : Tokens.textMuted
    placeholderTextColor: Tokens.textMuted
    selectionColor: Tokens.accent
    selectedTextColor: Tokens.textOnAccent
    verticalAlignment: TextInput.AlignVCenter
    hoverEnabled: true
    Accessible.role: Accessible.EditableText
    Accessible.name: control.placeholderText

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
        implicitHeight: Tokens.controlHeightMd
        radius: Tokens.radiusSm
        color: !control.enabled
            ? Tokens.controlFill
            : control.readOnly
                ? Qt.rgba(Tokens.surfaceRaised.r, Tokens.surfaceRaised.g, Tokens.surfaceRaised.b, 0.72)
                : (control.activeFocus ? Tokens.surfaceBase : Tokens.controlFill)
        border.width: control.activeFocus || control.invalid ? 2 : 1
        border.color: control.invalid
            ? Tokens.danger
            : !control.enabled
                ? Tokens.hairlineBorder
                : control.activeFocus
                    ? Tokens.accent
                    : (control.hovered ? Tokens.borderSubtle : Tokens.cardBorder)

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
