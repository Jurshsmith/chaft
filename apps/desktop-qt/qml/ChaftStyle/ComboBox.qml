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
    Accessible.role: Accessible.ComboBox
    Accessible.name: control.displayText

    delegate: T.ItemDelegate {
        id: delegateItem
        required property var model
        required property int index

        width: ListView.view ? ListView.view.width : control.width - 10
        implicitHeight: Math.max(Tokens.controlHeightMd,
                                 implicitContentHeight + topPadding + bottomPadding)
        text: model[control.textRole.length > 0 ? control.textRole : "modelData"]
        Accessible.name: text
        padding: 6
        leftPadding: 10
        rightPadding: 10
        highlighted: control.highlightedIndex === index
        hoverEnabled: true

        contentItem: Row {
            spacing: Tokens.space2

            Text {
                width: Math.max(0, delegateItem.width - delegateItem.leftPadding - delegateItem.rightPadding - 18)
                anchors.verticalCenter: parent.verticalCenter
                text: delegateItem.text
                textFormat: Text.PlainText
                font.pixelSize: Tokens.fontSizeSm
                font.weight: delegateItem.index === control.currentIndex ? Font.DemiBold : Font.Normal
                color: Tokens.textStrong
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
            }

            Text {
                width: 12
                anchors.verticalCenter: parent.verticalCenter
                text: delegateItem.index === control.currentIndex ? "✓" : ""
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.Bold
                color: Tokens.accent
                horizontalAlignment: Text.AlignRight
            }
        }

        background: Rectangle {
            radius: Tokens.radiusXs
            color: delegateItem.highlighted
                ? Tokens.accentSoft
                : "transparent"
        }
    }

    indicator: Text {
        x: control.width - width - 8
        y: control.topPadding + (control.availableHeight - height) / 2
        text: "▾"
        color: control.enabled ? Tokens.textMuted : Tokens.hairlineBorder
        font.pixelSize: Tokens.fontSizeSm
    }

    contentItem: Text {
        text: control.displayText
        textFormat: Text.PlainText
        font: control.font
        color: control.enabled ? Tokens.textStrong : Tokens.textMuted
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        implicitWidth: 100
        implicitHeight: Tokens.controlHeightMd
        radius: Tokens.radiusSm
        color: !control.enabled
            ? Tokens.controlFill
            : (control.down || control.popup.visible
                ? Tokens.controlFillPressed
                : (control.hovered ? Tokens.controlFillHover : Tokens.controlFill))
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus
            ? Tokens.accent
            : (!control.enabled ? Tokens.hairlineBorder : Tokens.cardBorder)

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
        implicitHeight: Math.min(260, contentItem.implicitHeight + topPadding + bottomPadding)
        padding: 5

        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: control.popup.visible ? control.delegateModel : null
            currentIndex: control.highlightedIndex
            T.ScrollBar.vertical: ScrollBar {
                policy: T.ScrollBar.AsNeeded
            }
        }

        background: Rectangle {
            radius: Tokens.radiusMd
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.cardBorder
        }
    }
}
