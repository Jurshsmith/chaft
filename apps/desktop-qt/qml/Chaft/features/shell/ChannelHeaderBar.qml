import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: headerBar
    required property var root
    property alias channelDetailsPopup: channelDetailsPopup
    readonly property bool compactActions: width < 700
    readonly property bool canInvite: headerBar.root.runtimeWorkReady
        && chaftController.hasRuntimeWorkspace
        && headerBar.root.canManageWorkspaceAccess()
        && !headerBar.root.selectedChannelDirectMessage
    readonly property bool canMute: headerBar.root.runtimeWorkReady
        && headerBar.root.selectedChannelKey.length > 0
    readonly property bool canEditRoom: headerBar.canMute
        && !headerBar.root.selectedChannelDirectMessage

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

            Button {
                id: channelDetailsButton
                objectName: "conversationTitleButton"
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                flat: true
                enabled: headerBar.canEditRoom || headerBar.root.selectedChannelDirectMessage
                topPadding: Tokens.space1
                bottomPadding: Tokens.space1
                leftPadding: Tokens.space1
                rightPadding: Tokens.space1
                text: headerBar.root.selectedChannelDisplayName
                Accessible.name: headerBar.root.selectedChannelDirectMessage
                    ? "Direct message with " + text : "Room details for " + text
                onClicked: {
                    if (headerBar.root.selectedChannelDirectMessage) {
                        headerBar.root.openConversationOverview()
                    } else {
                        channelDetailsPopup.open()
                    }
                }

                background: Rectangle {
                    radius: Tokens.radiusSm
                    color: channelDetailsButton.hovered ? Tokens.hoverWash : "transparent"
                    border.width: channelDetailsButton.visualFocus ? 2 : 0
                    border.color: Tokens.accent
                }

                contentItem: RowLayout {
                    spacing: Tokens.space1

                    Text {
                        text: headerBar.root.selectedChannelDirectMessage ? "@" : "#"
                        color: headerBar.root.selectedChannelDirectMessage ? Tokens.accent : Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeMd
                        Accessible.ignored: true
                    }

                    Text {
                        objectName: "conversationHeaderTitle"
                        Layout.maximumWidth: Math.max(
                            0, channelDetailsButton.availableWidth - Tokens.space5 - Tokens.space2)
                        text: channelDetailsButton.text
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXl
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                    }

                    Text {
                        visible: channelDetailsButton.enabled
                        text: "⌄"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeMd
                        Accessible.ignored: true
                    }

                    Item { Layout.fillWidth: true }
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
            visible: !headerBar.compactActions
            text: "Search"
            Accessible.name: "Search workspace"
            onClicked: headerBar.root.focusSearch()
            ToolTip.visible: hovered
            ToolTip.text: "Search messages and rooms (" + (Qt.platform.os === "osx" ? "⌘" : "Ctrl+") + "F)"
        }

        Button {
            id: moreButton
            objectName: "compactConversationActionsButton"
            flat: true
            text: "More"
            Accessible.name: "More conversation actions"
            onClicked: conversationActionsMenu.open()

            Menu {
                id: conversationActionsMenu
                x: moreButton.width - width
                y: moreButton.height + Tokens.space1

                MenuItem {
                    visible: headerBar.compactActions
                    enabled: visible
                    height: visible ? implicitHeight : 0
                    text: "Search workspace"
                    onTriggered: headerBar.root.focusSearch()
                }

                MenuItem {
                    visible: headerBar.canInvite
                    enabled: visible
                    height: visible ? implicitHeight : 0
                    text: "Invite to workspace"
                    onTriggered: headerBar.root.openPeopleAccess(true)
                }

                MenuItem {
                    visible: headerBar.canMute
                    enabled: visible
                    height: visible ? implicitHeight : 0
                    text: headerBar.root.selectedMuteAccessibleName()
                    onTriggered: headerBar.root.toggleSelectedChannelMuted()
                }

                MenuItem {
                    visible: headerBar.canMute && !headerBar.root.selectedChannelArchived
                    enabled: visible
                    height: visible ? implicitHeight : 0
                    text: headerBar.root.roomActivity(headerBar.root.selectedChannelId).favorite
                        ? "Remove from favorites" : "Add to favorites"
                    onTriggered: headerBar.root.toggleRoomActivityPreference("favorite")
                }

                MenuItem {
                    visible: headerBar.canMute && !headerBar.root.selectedChannelArchived
                    enabled: visible
                    height: visible ? implicitHeight : 0
                    text: headerBar.root.roomActivity(headerBar.root.selectedChannelId).markedUnread
                        ? "Clear unread reminder" : "Mark unread"
                    onTriggered: headerBar.root.toggleRoomActivityPreference("markedUnread")
                }

            }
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
                text: headerBar.compactActions
                    ? "Security · " + String(headerBar.root.channelCryptoExceptionCount)
                    : String(headerBar.root.channelCryptoExceptionCount)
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
            objectName: "conversationInspectorToggle"
            flat: true
            visible: headerBar.root.hasWorkspaceContent
            checkable: true
            checked: headerBar.root.inspectorVisible
            text: "Details"
            Layout.minimumWidth: implicitWidth
            Accessible.name: checked ? "Hide details panel" : "Show details panel"
            onClicked: headerBar.root.toggleConversationInspector()
            ToolTip.visible: hovered
            ToolTip.text: checked ? "Hide room & media details" : "Show room & media details"
        }

        ChannelDetailsPopup {
            id: channelDetailsPopup
            root: headerBar.root
            anchorTarget: channelDetailsButton
            alignToAnchorRight: false
        }
    }
}
