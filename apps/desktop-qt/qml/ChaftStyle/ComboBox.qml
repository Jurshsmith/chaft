import QtQuick
import QtQuick.Templates as T
import Chaft

T.ComboBox {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding,
                             implicitIndicatorHeight + topPadding + bottomPadding)

    padding: 5
    leftPadding: 10
    rightPadding: 26
    font.pixelSize: Tokens.fontSizeSm
    hoverEnabled: true

    delegate: T.ItemDelegate {
        id: delegateItem
        required property var model
        required property int index

        width: ListView.view.width
        padding: 6
        leftPadding: 10
        highlighted: control.highlightedIndex === index
        hoverEnabled: true

        contentItem: Text {
            text: model[control.textRole.length > 0 ? control.textRole : "modelData"]
            font.pixelSize: Tokens.fontSizeSm
            color: Tokens.textStrong
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
        }

        background: Rectangle {
            radius: Tokens.radiusXs
            color: delegateItem.highlighted
                ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.22)
                : "transparent"
        }
    }

    indicator: Text {
        x: control.width - width - 8
        y: control.topPadding + (control.availableHeight - height) / 2
        text: "▾"
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
    }

    contentItem: Text {
        text: control.displayText
        font: control.font
        color: control.enabled ? Tokens.textStrong : Tokens.textMuted
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        implicitWidth: 100
        implicitHeight: 34
        radius: Tokens.radiusSm
        color: control.down || control.popup.visible
            ? Tokens.pressedWash
            : control.hovered
                ? Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, Tokens.isDark ? 0.11 : 0.07)
                : Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, Tokens.isDark ? 0.06 : 0.04)
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? Tokens.accent : Tokens.cardBorder

        Behavior on color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
        Behavior on border.color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
    }

    popup: T.Popup {
        y: control.height + 4
        width: control.width
        implicitHeight: contentItem.implicitHeight + topPadding + bottomPadding
        padding: 5

        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: control.popup.visible ? control.delegateModel : null
            currentIndex: control.highlightedIndex
        }

        background: Rectangle {
            radius: Tokens.radiusMd
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.cardBorder
        }
    }
}
