import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: root
    property string deviceId: ""
    property string avatarId: ""
    property string workspaceId: ""
    property string displayLabel: ""
    property string initial: "?"
    property string roleLabel: ""
    property string roleValue: ""
    property var roleOptions: []
    property bool owner: false
    property bool localDevice: false
    property bool canRemove: false
    property bool showRemoveAction: false
    property bool showRoleEditor: false
    property bool canChangeRole: false
    property bool canMessage: false
    property string removeUnavailableReason: "Only owners and admins can remove devices."
    property string roleUnavailableReason: "Only owners and admins can change roles."
    property bool distinguishDevice: false
    signal removeRequested(string deviceId, string displayLabel)
    signal copyDeviceRequested(string deviceId)
    signal messageRequested(string deviceId, string displayLabel)
    signal roleChangeRequested(string deviceId, string role)
    readonly property string shortDeviceLabel: {
        var value = String(root.deviceId || "")
        return value.length > 14 ? value.slice(0, 7) + "..." + value.slice(value.length - 4) : value
    }
    readonly property string friendlyDisplayLabel: {
        var value = String(root.displayLabel || "").trim()
        return value.toLowerCase().indexOf("unnamed person") === 0
            ? "Unnamed teammate"
            : (value.length > 0 ? value : "Unnamed teammate")
    }
    readonly property string metadataLabel: {
        var details = []
        if (!root.showRoleEditor && String(root.roleLabel || "").trim().length > 0) {
            details.push(String(root.roleLabel).trim())
        }
        if (root.distinguishDevice && root.deviceId.length > 0) {
            details.push("Device " + root.deviceId.slice(-8))
        }
        return details.join(" · ")
    }

    function roleOptionIndex(role) {
        var normalized = String(role || "").trim().toLowerCase()
        for (var i = 0; i < root.roleOptions.length; i += 1) {
            if (String(root.roleOptions[i].role || "").trim().toLowerCase() === normalized) {
                return i
            }
        }
        return -1
    }

    width: parent ? parent.width : 320
    height: 68
    radius: Tokens.radiusSm
    color: localDevice
        ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.10)
        : Tokens.surfaceBase
    border.color: localDevice ? Tokens.accent : Tokens.borderSubtle

    Accessible.role: Accessible.ListItem
    Accessible.name: root.friendlyDisplayLabel
    Accessible.description: (localDevice ? "This is you. " : "")
        + root.metadataLabel

    RowLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 10

        AvatarMark {
            Layout.preferredWidth: 34
            Layout.preferredHeight: 34
            avatarId: root.avatarId
            workspaceId: root.workspaceId
            identityId: root.deviceId
            displayName: root.friendlyDisplayLabel
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            spacing: 3

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                Text {
                    Layout.fillWidth: true
                    text: root.friendlyDisplayLabel
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Rectangle {
                    visible: root.localDevice
                    Layout.preferredWidth: youLabel.implicitWidth + 12
                    Layout.preferredHeight: 20
                    radius: Tokens.radiusMd
                    color: Tokens.surfaceRaised
                    border.width: 1
                    border.color: Tokens.borderSubtle

                    Text {
                        id: youLabel
                        anchors.centerIn: parent
                        text: "You"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                visible: root.metadataLabel.length > 0
                text: root.metadataLabel
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }
        }

        ComboBox {
            visible: root.showRoleEditor && root.canChangeRole
            enabled: root.canChangeRole
            Layout.preferredWidth: 104
            Layout.preferredHeight: 30
            model: root.roleOptions
            textRole: "label"
            valueRole: "role"
            currentIndex: root.roleOptionIndex(root.roleValue)
            Accessible.name: "Role for " + root.friendlyDisplayLabel
            Accessible.description: enabled
                ? root.friendlyDisplayLabel
                : root.roleUnavailableReason
            onActivated: function (index) {
                var row = root.roleOptions[index] || ({})
                var nextRole = String(row.role || "").trim().toLowerCase()
                if (nextRole.length > 0 && nextRole !== String(root.roleValue || "").trim().toLowerCase()) {
                    root.roleChangeRequested(root.deviceId, nextRole)
                }
                currentIndex = Qt.binding(function () {
                    return root.roleOptionIndex(root.roleValue)
                })
            }
            ToolTip.visible: hovered && !enabled
            ToolTip.text: root.roleUnavailableReason
        }

        Rectangle {
            visible: (!root.showRoleEditor || !root.canChangeRole)
                && String(root.roleLabel || "").trim().length > 0
            Layout.preferredWidth: Math.max(64, rolePillText.implicitWidth + 16)
            Layout.preferredHeight: 26
            radius: Tokens.radiusSm
            color: root.owner ? Tokens.accentSoft : Tokens.surfaceRaised
            border.width: 1
            border.color: root.owner ? Tokens.accentBorder : Tokens.borderSubtle

            Accessible.role: Accessible.StaticText
            Accessible.name: root.roleLabel
            Accessible.description: root.showRoleEditor && !root.canChangeRole
                ? root.roleUnavailableReason
                : root.roleLabel

            HoverHandler {
                id: rolePillHover
            }

            ToolTip.visible: rolePillHover.hovered && root.showRoleEditor && !root.canChangeRole
            ToolTip.text: root.roleUnavailableReason

            Text {
                id: rolePillText
                anchors.centerIn: parent
                text: String(root.roleLabel || "").trim()
                color: root.owner ? Tokens.accent : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
            }
        }

        Button {
            visible: root.canMessage
            text: root.localDevice ? "Notes" : "Message"
            flat: true
            Layout.preferredHeight: 30
            Accessible.name: root.localDevice
                ? "Message yourself (" + root.friendlyDisplayLabel + ")"
                : "Message " + root.friendlyDisplayLabel
                    + (root.distinguishDevice ? ", device " + root.deviceId.slice(-8) : "")
            onClicked: root.messageRequested(root.deviceId, root.displayLabel)
        }

        Button {
            id: actionsButton
            visible: root.deviceId.length > 0 || root.showRemoveAction
            text: "⋯"
            Layout.preferredWidth: 34
            Layout.preferredHeight: 30
            Accessible.name: "Actions for " + root.friendlyDisplayLabel
            onClicked: memberActions.open()
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name

            Menu {
                id: memberActions
                y: actionsButton.height

                MenuItem {
                    text: "Copy device ID"
                    visible: root.deviceId.length > 0
                    onTriggered: root.copyDeviceRequested(root.deviceId)
                }

                MenuSeparator {
                    visible: root.deviceId.length > 0 && root.showRemoveAction
                }

                MenuItem {
                    text: "Remove device"
                    visible: root.showRemoveAction
                    enabled: root.canRemove
                    Accessible.description: root.canRemove
                        ? "Remove device " + root.shortDeviceLabel + " for " + root.friendlyDisplayLabel
                        : root.removeUnavailableReason
                    ToolTip.visible: hovered && !enabled && root.removeUnavailableReason.length > 0
                    ToolTip.text: root.removeUnavailableReason
                    onTriggered: root.removeRequested(root.deviceId, root.displayLabel)
                }
            }
        }
    }
}
