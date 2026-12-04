import QtQuick
import QtQuick.Templates as T
import Chaft

T.MenuItem {
    id: control

    property bool destructive: objectName === "destructive"
        || objectName.indexOf("destructive:") === 0

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: visible
        ? Math.max(implicitBackgroundHeight + topInset + bottomInset,
                   implicitContentHeight + topPadding + bottomPadding)
        : 0
    height: visible ? implicitHeight : 0

    padding: 6
    leftPadding: 10
    rightPadding: 10
    spacing: 8
    hoverEnabled: true
    Accessible.role: Accessible.MenuItem
    Accessible.name: control.text

    indicator: Text {
        x: control.leftPadding
        y: control.topPadding + (control.availableHeight - height) / 2
        width: control.checkable ? 14 : 0
        visible: control.checkable
        text: control.checked ? "✓" : ""
        font.pixelSize: Tokens.fontSizeXs
        font.weight: Font.Bold
        color: Tokens.accent
    }

    contentItem: Item {
        id: itemContentHost
        implicitWidth: (control.checkable ? 18 : 0) + itemContentRow.implicitWidth
        implicitHeight: itemContentRow.implicitHeight

        Row {
            id: itemContentRow
            x: control.checkable ? 18 : 0
            width: Math.max(0, itemContentHost.width - x)
            anchors.verticalCenter: parent.verticalCenter
            spacing: control.spacing

            Image {
                visible: control.icon.source.toString().length > 0
                anchors.verticalCenter: parent.verticalCenter
                source: control.icon.source
                sourceSize.width: control.icon.width > 0 ? control.icon.width : 14
                sourceSize.height: control.icon.height > 0 ? control.icon.height : 14
                opacity: control.enabled ? 1.0 : 0.55
            }

            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: control.icon.source.toString().length > 0
                    ? Math.max(0, itemContentRow.width - 14 - control.spacing)
                    : itemContentRow.width
                text: control.text
                font.pixelSize: Tokens.fontSizeSm
                color: !control.enabled
                    ? Tokens.textMuted
                    : control.destructive ? Tokens.dangerText : Tokens.textStrong
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
            }
        }
    }

    background: Rectangle {
        implicitWidth: 164
        implicitHeight: Tokens.controlHeightSm + 2
        radius: Tokens.radiusSm
        color: control.highlighted || (control.hovered && control.enabled)
            ? (control.destructive ? Tokens.dangerSurface : Tokens.accentSoft)
            : "transparent"

        Behavior on color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }
    }
}
