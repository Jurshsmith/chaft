import QtQuick
import QtQuick.Controls
import Chaft

Item {
    id: root
    property string primaryLabel: ""
    property string channelLabel: ""
    property string timeLabel: ""
    property string timeDescription: timeLabel

    implicitWidth: authorText.implicitWidth + timeText.implicitWidth + channelText.implicitWidth
        + Tokens.space2 * 2
    implicitHeight: labels.implicitHeight

    Accessible.role: Accessible.StaticText
    Accessible.name: root.accessibleLabel()

    function accessibleLabel() {
        var parts = []
        if (primaryLabel.length > 0) {
            parts.push(primaryLabel)
        }
        if (channelLabel.length > 0) {
            parts.push(channelLabel)
        }
        if (timeDescription.length > 0) {
            parts.push(timeDescription)
        }
        return parts.join(", ")
    }

    Row {
        id: labels
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.space2

        Text {
            id: authorText
            anchors.verticalCenter: parent.verticalCenter
            width: Math.max(0, Math.min(implicitWidth, root.width
                - (timeText.visible ? timeText.width + labels.spacing : 0)
                - (channelText.visible ? channelText.width + labels.spacing : 0)))
            text: root.primaryLabel
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeMd
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }

        Text {
            id: timeText
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(root.width * 0.36, implicitWidth)
            text: root.timeLabel
            visible: text.length > 0
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            elide: Text.ElideRight
            ToolTip.visible: timeHover.hovered && root.timeDescription !== root.timeLabel
            ToolTip.text: root.timeDescription
            HoverHandler { id: timeHover }
        }

        Text {
            id: channelText
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(root.width * 0.28, implicitWidth)
            text: root.channelLabel
            visible: text.length > 0
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            elide: Text.ElideRight
        }
    }
}
