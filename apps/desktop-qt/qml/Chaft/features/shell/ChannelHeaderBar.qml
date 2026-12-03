import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: headerBar
    required property var root
    property alias channelDetailsPopup: channelDetailsPopup

    visible: headerBar.root.hasWorkspaceContent
    Layout.fillWidth: true
    Layout.preferredHeight: visible ? headerBar.root.channelHeaderHeight : 0
    clip: true
    color: Tokens.surfaceBase

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 1
        color: Tokens.hairlineBorder
        z: 2
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 20
        anchors.rightMargin: 20
        spacing: 8

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                Text {
                    text: headerBar.root.selectedChannelDirectMessage ? "@" : "#"
                    color: headerBar.root.selectedChannelDirectMessage ? Tokens.accent : Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXl
                    font.weight: Font.Bold
                }

                Text {
                    Layout.fillWidth: true
                    text: headerBar.root.selectedChannelDisplayName
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXl
                    font.weight: Font.Bold
                    elide: Text.ElideRight
                }
            }

            Text {
                visible: headerBar.root.selectedChannelTopic.length > 0
                    && !headerBar.root.selectedChannelDirectMessage
                Layout.fillWidth: true
                text: headerBar.root.selectedChannelTopic
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                elide: Text.ElideRight
            }
        }

        Button {
            flat: true
            visible: headerBar.root.hasWorkspaceContent
            text: "Search"
            Accessible.name: "Search workspace"
            onClicked: headerBar.root.focusSearch()
            ToolTip.visible: hovered
            ToolTip.text: "Search messages and rooms (" + (Qt.platform.os === "osx" ? "⌘" : "Ctrl+") + "F)"
        }

        Button {
            flat: true
            visible: headerBar.root.runtimeWorkReady
                && chaftController.hasRuntimeWorkspace
                && headerBar.root.canManageWorkspaceAccess()
                && !headerBar.root.selectedChannelDirectMessage
            text: "Invite"
            Accessible.name: "Invite people to workspace"
            onClicked: headerBar.root.openPeopleAccess(true)
            ToolTip.visible: hovered
            ToolTip.text: "Invite teammates to this workspace"
        }

        Button {
            flat: true
            visible: headerBar.root.runtimeWorkReady
                && headerBar.root.selectedChannelKey.length > 0
            text: headerBar.root.selectedChannelMuted ? "Unmute" : "Mute"
            Accessible.name: headerBar.root.selectedMuteAccessibleName()
            onClicked: headerBar.root.toggleSelectedChannelMuted()
            ToolTip.visible: hovered
            ToolTip.text: headerBar.root.selectedMuteTooltip()
        }

        Button {
            id: channelDetailsButton
            flat: true
            visible: headerBar.root.runtimeWorkReady
                && headerBar.root.selectedChannelKey.length > 0
                && !headerBar.root.selectedChannelDirectMessage
            text: "Room"
            Layout.minimumWidth: implicitWidth
            Accessible.name: "Edit room details and access"
            onClicked: channelDetailsPopup.open()
            ToolTip.visible: hovered
            ToolTip.text: "Room details, topic, and access"
        }

        Rectangle {
            visible: headerBar.root.channelCryptoExceptionCount > 0
            implicitHeight: 24
            implicitWidth: Math.min(200, cryptoExceptionLabel.implicitWidth + 16)
            Layout.maximumWidth: 200
            clip: true
            radius: Tokens.radiusSm
            color: Tokens.warningSurface
            border.width: 1
            border.color: Tokens.warning

            Accessible.role: Accessible.StaticText
            Accessible.name: cryptoExceptionLabel.text

            Text {
                id: cryptoExceptionLabel
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                elide: Text.ElideRight
                horizontalAlignment: Text.AlignHCenter
                text: String(headerBar.root.channelCryptoExceptionCount)
                    + " message security notice"
                    + (headerBar.root.channelCryptoExceptionCount === 1 ? "" : "s")
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
            }
        }

        SyncStatusPill {
            objectName: "syncStatusPill"
            visible: chaftController.hasRuntimeWorkspace || chaftController.rawEventStoreMode
            Layout.minimumWidth: Math.min(implicitWidth, 110)
            Layout.maximumWidth: 200
            label: headerBar.root.syncPillLabel
            tone: headerBar.root.syncPillTone
            detail: headerBar.root.syncPillDetail
            expanded: headerBar.root.syncDrawerOpen
            onToggled: headerBar.root.syncDrawerOpen = !headerBar.root.syncDrawerOpen
        }

        Button {
            id: inspectorToggleButton
            flat: true
            visible: headerBar.root.hasWorkspaceContent
            checkable: true
            checked: headerBar.root.pinnedInspectorAvailable
                ? chaftController.inspectorPinned
                : (headerBar.root.compactInspectorOpen
                    || headerBar.root.inspectorItemKey.length > 0)
            text: "Info"
            Layout.minimumWidth: implicitWidth
            Accessible.name: checked ? "Hide details panel" : "Show details panel"
            onClicked: {
                if (headerBar.root.pinnedInspectorAvailable) {
                    if (headerBar.root.inspectorItemKey.length > 0 && chaftController.inspectorPinned) {
                        headerBar.root.inspectorItemKey = ""
                    } else {
                        chaftController.inspectorPinned = !chaftController.inspectorPinned
                    }
                } else if (headerBar.root.inspectorItemKey.length > 0) {
                    headerBar.root.inspectorItemKey = ""
                    headerBar.root.compactInspectorOpen = false
                } else {
                    headerBar.root.compactInspectorOpen = !headerBar.root.compactInspectorOpen
                }
            }
            ToolTip.visible: hovered
            ToolTip.text: checked ? "Hide room & media details" : "Show room & media details"
        }

        ChannelDetailsPopup {
            id: channelDetailsPopup
            root: headerBar.root
            anchorTarget: channelDetailsButton
        }
    }
}
