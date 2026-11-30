import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    required property var root
    property alias newChannelPopup: newChannelPopup
    property alias searchField: searchField

    Layout.fillHeight: true
    Layout.preferredWidth: root.navigationSidebarWidth
    color: Tokens.sidebar

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 14
        spacing: 12

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                Layout.fillWidth: true
                text: root.workspaceSnapshot.name || "Chaft"
                color: Tokens.sidebarTextStrong
                font.pixelSize: Tokens.fontSizeXl
                font.weight: Font.Bold
                elide: Text.ElideRight
            }

            Text {
                visible: !root.hasWorkspaceContent
                text: "Private workspace chat"
                color: Tokens.sidebarTextMuted
                font.pixelSize: Tokens.fontSizeXs
            }
        }

        TextField {
            id: searchField
            Layout.fillWidth: true
            visible: root.hasWorkspaceContent
            placeholderText: "Search or jump"
            Accessible.name: "Search or jump"
            Accessible.description: root.searchHasTerms
                ? "Search messages, rooms, and DMs"
                : "Find messages, rooms, DMs, or jump to a conversation"
            color: Tokens.textStrong
            placeholderTextColor: Tokens.textMuted
            onTextChanged: {
                root.searchQuery = text
                if (root.runtimeWorkReady) {
                    if (!chaftController.searchQueryHasTerms(text)) {
                        root.searchDebounce.stop()
                        chaftController.searchWorkspaceMessages("")
                        chaftController.searchWorkspaceChannels("")
                    } else {
                        root.searchDebounce.restart()
                    }
                }
            }
            onAccepted: root.activateSearchResult()
            background: Rectangle {
                radius: Tokens.radiusMd
                color: Tokens.sidebarInput
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: root.searchHasTerms
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: root.searchStatusText()
                color: Tokens.sidebarTextMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
                Accessible.role: Accessible.StaticText
                Accessible.name: text
            }

            Button {
                text: "Clear"
                Layout.preferredWidth: 58
                Accessible.name: "Clear search"
                onClicked: {
                    searchField.text = ""
                    root.searchQuery = ""
                    searchField.forceActiveFocus()
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
            spacing: 6

            Text {
                Layout.fillWidth: true
                text: "Rooms"
                color: Tokens.sidebarTextMuted
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
            }

            Button {
                id: newChannelButton
                text: "+"
                Accessible.name: "New room"
                Accessible.description: "Open the room creation form"
                implicitWidth: 30
                enabled: root.runtimeWorkReady
                onClicked: newChannelPopup.open()
                ToolTip.visible: hovered
                ToolTip.text: "New room"
            }

            Popup {
                id: newChannelPopup
                parent: newChannelButton
                y: newChannelButton.height + 4
                x: newChannelButton.width - width
                width: 232
                padding: Tokens.space3
                modal: true
                focus: true
                closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
                onOpened: channelNameField.forceActiveFocus()
                onClosed: {
                    channelNameField.text = ""
                    privateChannelCheck.checked = false
                }

                function createFromForm() {
                    if (root.runtimeWorkReady
                            && chaftController.createChannel(channelNameField.text, privateChannelCheck.checked)) {
                        newChannelPopup.close()
                    }
                }

                background: Rectangle {
                    radius: Tokens.radiusMd
                    color: Tokens.surfaceRaised
                    border.width: 1
                    border.color: Tokens.borderSubtle
                }

                contentItem: ColumnLayout {
                    spacing: Tokens.space2

                    Text {
                        text: "Room name"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }

                    TextField {
                        id: channelNameField
                        Layout.fillWidth: true
                        placeholderText: "e.g. launch-plan"
                        Accessible.name: "Room name"
                        onAccepted: newChannelPopup.createFromForm()
                    }

                    CheckBox {
                        id: privateChannelCheck
                        text: "Private room"
                        Accessible.name: "Private room"
                        Accessible.description: checked
                            ? "New room will require explicit member grants"
                            : "New room will be visible to workspace members"
                    }

                    Button {
                        Layout.fillWidth: true
                        text: privateChannelCheck.checked ? "Create private room" : "Create room"
                        enabled: root.runtimeWorkReady
                            && channelNameField.text.trim().length > 0
                        onClicked: newChannelPopup.createFromForm()
                    }
                }
            }
        }

        ScrollView {
            id: channelListScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: root.hasWorkspaceContent
            Layout.preferredHeight: 1
            clip: true
            contentWidth: availableWidth
            contentHeight: channelListColumn.implicitHeight
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            Item {
                width: channelListScroll.availableWidth
                height: channelListColumn.implicitHeight

                ColumnLayout {
                    id: channelListColumn
                    width: parent.width
                    spacing: 2

                    Text {
                        visible: root.filteredRoomChannels.length === 0
                            && root.filteredArchivedChannels.length === 0
                            && root.filteredDirectMessageChannels.length === 0
                        Layout.fillWidth: true
                        text: root.channels.length === 0
                            && root.runtimeWorkReady
                            && root.normalizedSearchQuery.length === 0
                            ? "No rooms yet. Press + to create one."
                            : "No matching conversations"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeSm
                        wrapMode: Text.WordWrap
                    }

                    Repeater {
                        model: root.filteredRoomChannels
                        delegate: SidebarItem {
                            id: channelSidebarDelegate
                            required property var modelData

                            label: root.channelDisplayName(channelSidebarDelegate.modelData)
                            secondaryLabel: root.channelSidebarLabel(channelSidebarDelegate.modelData)
                            selected: channelSidebarDelegate.modelData.channelId === root.selectedChannel.channelId
                            unreadCount: channelSidebarDelegate.modelData.unreadCount
                            privateChannel: channelSidebarDelegate.modelData.isPrivate
                            hasDraft: root.draftTextForChannel(channelSidebarDelegate.modelData.channelId).trim().length > 0
                            muted: root.channelMuted(channelSidebarDelegate.modelData)
                            archived: root.channelArchived(channelSidebarDelegate.modelData)
                            onActivated: root.selectChannelId(channelSidebarDelegate.modelData.channelId, true)
                        }
                    }

                    Text {
                        visible: root.filteredArchivedChannels.length > 0
                        Layout.fillWidth: true
                        Layout.topMargin: 8
                        text: "Archived"
                        color: Tokens.sidebarTextMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }

                    Repeater {
                        model: root.filteredArchivedChannels
                        delegate: SidebarItem {
                            id: archivedChannelSidebarDelegate
                            required property var modelData

                            label: root.channelDisplayName(archivedChannelSidebarDelegate.modelData)
                            secondaryLabel: root.channelSidebarLabel(archivedChannelSidebarDelegate.modelData)
                            selected: archivedChannelSidebarDelegate.modelData.channelId === root.selectedChannel.channelId
                            unreadCount: archivedChannelSidebarDelegate.modelData.unreadCount
                            privateChannel: archivedChannelSidebarDelegate.modelData.isPrivate
                            hasDraft: root.draftTextForChannel(archivedChannelSidebarDelegate.modelData.channelId).trim().length > 0
                            muted: root.channelMuted(archivedChannelSidebarDelegate.modelData)
                            archived: true
                            onActivated: root.selectChannelId(archivedChannelSidebarDelegate.modelData.channelId, true)
                        }
                    }

                    Text {
                        visible: root.filteredDirectMessageChannels.length > 0
                        Layout.fillWidth: true
                        Layout.topMargin: 8
                        text: "Direct messages"
                        color: Tokens.sidebarTextMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }

                    Repeater {
                        model: root.filteredDirectMessageChannels
                        delegate: SidebarItem {
                            id: directMessageSidebarDelegate
                            required property var modelData

                            label: root.channelDisplayName(directMessageSidebarDelegate.modelData)
                            secondaryLabel: root.channelSidebarLabel(directMessageSidebarDelegate.modelData)
                            selected: directMessageSidebarDelegate.modelData.channelId === root.selectedChannel.channelId
                            unreadCount: directMessageSidebarDelegate.modelData.unreadCount
                            privateChannel: true
                            directMessage: true
                            avatarId: root.directMessageAvatarId(
                                directMessageSidebarDelegate.modelData)
                            avatarWorkspaceId: root.currentWorkspaceId()
                            avatarIdentityId: root.directMessageParticipantDeviceId(
                                directMessageSidebarDelegate.modelData)
                            hasDraft: root.draftTextForChannel(directMessageSidebarDelegate.modelData.channelId).trim().length > 0
                            muted: root.channelMuted(directMessageSidebarDelegate.modelData)
                            archived: false
                            onActivated: root.selectChannelId(directMessageSidebarDelegate.modelData.channelId, true)
                        }
                    }

                    Button {
                        Layout.fillWidth: true
                        visible: root.channelCount > root.channels.length
                        text: "Load more rooms"
                        enabled: root.runtimeWorkReady
                        onClicked: chaftController.loadMoreChannels()
                        ToolTip.visible: hovered
                        ToolTip.text: String(root.channels.length) + " of "
                            + String(root.channelCount)
                    }
                }
            }
        }

        Button {
            id: peopleAccessButton
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
            text: "People & Access"
            checkable: true
            checked: root.peopleAccessDestination
            Accessible.name: "People & Access"
            Accessible.description: root.waitingAccessRequestCount > 0
                ? root.accessRequestCountLabel(root.waitingAccessRequestCount) + " waiting"
                : "Manage members, invites, requests, and roles"
            onClicked: root.openPeopleAccess(false)
            ToolTip.visible: hovered && root.waitingAccessRequestCount > 0
            ToolTip.text: root.accessRequestCountLabel(root.waitingAccessRequestCount)
                + " waiting"

            contentItem: RowLayout {
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: peopleAccessButton.text
                    color: peopleAccessButton.enabled ? Tokens.textStrong : Tokens.textMuted
                    font: peopleAccessButton.font
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideRight
                }

                Rectangle {
                    visible: root.waitingAccessRequestCount > 0
                    Layout.preferredWidth: Math.max(22, accessRequestBadgeText.implicitWidth + 10)
                    Layout.preferredHeight: 20
                    radius: Tokens.radiusSm
                    color: Qt.rgba(
                        Tokens.accent.r,
                        Tokens.accent.g,
                        Tokens.accent.b,
                        0.14)
                    border.width: 1
                    border.color: Tokens.accent

                    Text {
                        id: accessRequestBadgeText
                        anchors.centerIn: parent
                        text: root.accessRequestBadgeLabel(root.waitingAccessRequestCount)
                        color: Tokens.accent
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }
                }
            }
        }

        Button {
            Layout.fillWidth: true
            visible: chaftController.deviceId.length > 0
                || chaftController.hasRuntimeWorkspace
            text: "Settings"
            checkable: true
            checked: root.settingsDestination
            Accessible.name: "Settings"
            Accessible.description: "Open personal and workspace settings"
            onClicked: root.openSettings(root.settingsCategory)
        }
    }
}
