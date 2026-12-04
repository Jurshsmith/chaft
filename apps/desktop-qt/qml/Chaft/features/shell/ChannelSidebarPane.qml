import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    required property var root
    property alias newChannelPopup: newChannelPopup
    property alias searchField: searchField

    Layout.fillHeight: true
    Layout.minimumWidth: root.navigationSidebarWidth
    Layout.preferredWidth: root.navigationSidebarWidth
    Layout.maximumWidth: root.navigationSidebarWidth
    Layout.minimumHeight: 0
    clip: true
    color: Tokens.sidebar

    Rectangle {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        width: 1
        color: Tokens.hairlineBorder
        z: 2
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 14
        anchors.leftMargin: 14
        anchors.rightMargin: 14
        anchors.bottomMargin: 10
        spacing: 8

        ColumnLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: 2
            spacing: 2

            AbstractButton {
                id: workspaceHeaderButton
                Layout.fillWidth: true
                implicitHeight: workspaceHeaderRow.implicitHeight + 6
                enabled: root.hasWorkspaceContent && chaftController.hasRuntimeWorkspace
                Accessible.role: Accessible.ButtonMenu
                Accessible.name: (root.workspaceSnapshot.name || "Chaft") + " workspace menu"
                onClicked: {
                    if (enabled) {
                        workspaceHeaderMenu.open()
                    }
                }

                background: Rectangle {
                    radius: Tokens.radiusSm
                    color: workspaceHeaderButton.enabled && workspaceHeaderButton.hovered
                        ? Qt.rgba(Tokens.sidebarActive.r, Tokens.sidebarActive.g, Tokens.sidebarActive.b, 0.55)
                        : "transparent"
                    border.width: workspaceHeaderButton.visualFocus ? 2 : 0
                    border.color: Tokens.accent
                }

                contentItem: RowLayout {
                    id: workspaceHeaderRow
                    spacing: Tokens.space1

                    Text {
                        Layout.fillWidth: true
                        text: root.workspaceSnapshot.name || "Chaft"
                        color: Tokens.sidebarTextStrong
                        font.pixelSize: Tokens.fontSizeXl
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                    }

                    Text {
                        visible: workspaceHeaderButton.enabled
                        text: "▾"
                        color: Tokens.sidebarTextMuted
                        font.pixelSize: Tokens.fontSizeSm
                    }
                }

                Menu {
                    id: workspaceHeaderMenu
                    y: workspaceHeaderButton.height + 2

                    MenuItem {
                        text: "Invite people"
                        visible: chaftController.hasRuntimeWorkspace
                        onTriggered: root.openPeopleAccess(true)
                    }

                    MenuItem {
                        text: "People & Access"
                        visible: chaftController.hasRuntimeWorkspace
                        onTriggered: root.openPeopleAccess(false)
                    }

                    MenuItem {
                        text: "Workspace settings"
                        onTriggered: root.openSettings(root.settingsCategory)
                    }

                    MenuSeparator {}

                    MenuItem {
                        text: "Add or switch workspace"
                        onTriggered: {
                            if (!root.composerContextChangeBlocked()) {
                                root.addWorkspacePopup.open()
                            }
                        }
                    }
                }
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
            leftPadding: 11
            rightPadding: searchTrailingControls.width + 12
            Accessible.name: "Search or jump"
            Accessible.description: root.searchHasTerms
                ? root.searchStatusText()
                : "Find messages, rooms, DMs, or jump to a conversation"
            color: Tokens.sidebarTextStrong
            placeholderTextColor: Tokens.sidebarText
            Keys.onEscapePressed: function (event) {
                if (searchField.text.length > 0) {
                    searchField.text = ""
                    root.searchQuery = ""
                    event.accepted = true
                }
            }
            Keys.onDownPressed: function(event) {
                if (root.searchHasTerms) {
                    root.searchResultsPane.moveSelection(1)
                    event.accepted = true
                }
            }
            Keys.onUpPressed: function(event) {
                if (root.searchHasTerms) {
                    root.searchResultsPane.moveSelection(-1)
                    event.accepted = true
                }
            }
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
                implicitHeight: 34
                radius: Tokens.radiusMd
                color: Tokens.sidebarInput
                border.width: searchField.activeFocus ? 2 : 1
                border.color: searchField.activeFocus
                    ? Tokens.accent
                    : (searchField.hovered ? Tokens.borderSubtle : Tokens.sidebarDivider)

                Behavior on border.color {
                    enabled: Tokens.motionEnabled
                    ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
                }
            }

            Row {
                id: searchTrailingControls
                anchors.right: parent.right
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                Rectangle {
                    visible: root.searchDebounce && root.searchDebounce.running
                    width: 6
                    height: 6
                    radius: width / 2
                    anchors.verticalCenter: parent.verticalCenter
                    color: Tokens.accent
                }

                AbstractButton {
                    visible: searchField.text.length > 0
                    width: 22
                    height: 22
                    anchors.verticalCenter: parent.verticalCenter
                    Accessible.role: Accessible.Button
                    Accessible.name: "Clear search"
                    onClicked: {
                        searchField.text = ""
                        root.searchQuery = ""
                        searchField.forceActiveFocus()
                    }

                    background: Rectangle {
                        radius: width / 2
                        color: parent.hovered
                            ? Qt.rgba(Tokens.sidebarTextStrong.r, Tokens.sidebarTextStrong.g, Tokens.sidebarTextStrong.b, 0.12)
                            : "transparent"
                    }

                    contentItem: Text {
                        text: "×"
                        color: Tokens.sidebarTextMuted
                        font.pixelSize: Tokens.fontSizeSm
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                    }
                }

                Rectangle {
                    id: shortcutHintBadge
                    visible: searchField.text.length === 0 && !searchField.activeFocus
                    anchors.verticalCenter: parent.verticalCenter
                    width: shortcutHintText.implicitWidth + 10
                    height: 20
                    radius: Tokens.radiusXs
                    color: Tokens.sidebar
                    border.width: 1
                    border.color: Tokens.sidebarDivider

                    Text {
                        id: shortcutHintText
                        anchors.centerIn: parent
                        text: Qt.platform.os === "osx" ? "⌘F" : "Ctrl+F"
                        color: Tokens.sidebarTextMuted
                        font.family: Tokens.fontMono
                        font.pixelSize: Tokens.fontSizeXs
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 2
            visible: chaftController.hasRuntimeWorkspace
            spacing: 6

            Text {
                Layout.fillWidth: true
                text: "Rooms"
                color: Tokens.sidebarTextMuted
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
                font.capitalization: Font.AllUppercase
                font.letterSpacing: 0.7
            }

            Button {
                id: newChannelButton
                flat: true
                text: "+"
                Accessible.name: "New room"
                Accessible.description: "Open the room creation form"
                implicitWidth: 28
                implicitHeight: 26
                padding: 0
                horizontalPadding: 0
                enabled: root.runtimeWorkReady
                onClicked: newChannelPopup.open()
                ToolTip.visible: hovered
                ToolTip.text: "New room"
            }

            Popup {
                id: newChannelPopup
                property string validationError: ""
                property string savingWorkspaceId: ""
                readonly property bool saving: savingWorkspaceId.length > 0
                parent: newChannelButton
                y: newChannelButton.height + 4
                x: newChannelButton.width - width
                width: 276
                padding: Tokens.space3
                modal: true
                focus: true
                closePolicy: saving ? Popup.NoAutoClose
                    : Popup.CloseOnEscape | Popup.CloseOnPressOutside
                onOpened: {
                    newChannelPopup.validationError = ""
                    channelNameField.forceActiveFocus()
                }
                onClosed: {
                    newChannelPopup.savingWorkspaceId = ""
                    channelNameField.text = ""
                    privateChannelCheck.checked = false
                    newChannelPopup.validationError = ""
                }

                function createFromForm() {
                    var trimmed = channelNameField.text.trim()
                    if (trimmed.length === 0) {
                        newChannelPopup.validationError = "Enter a room name."
                        channelNameField.forceActiveFocus()
                        return
                    }
                    if (!root.runtimeWorkReady || newChannelPopup.saving) {
                        return
                    }
                    newChannelPopup.validationError = ""
                    var workspaceId = root.currentWorkspaceId()
                    if (chaftController.createChannel(trimmed, privateChannelCheck.checked)) {
                        newChannelPopup.savingWorkspaceId = workspaceId
                    } else {
                        newChannelPopup.validationError = String(chaftController.syncStatus || "Could not create room. Try again.")
                    }
                }

                Connections {
                    target: chaftController
                    function onChannelWriteFinished(operation, workspaceId, _channelId, success, message) {
                        if (operation !== "create" || workspaceId !== newChannelPopup.savingWorkspaceId) {
                            return
                        }
                        newChannelPopup.savingWorkspaceId = ""
                        if (success) {
                            newChannelPopup.close()
                        } else {
                            newChannelPopup.validationError = String(message || "Could not create room. Try again.")
                            channelNameField.forceActiveFocus()
                        }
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
                        text: "New room"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.DemiBold
                    }

                    Text {
                        text: "Room name"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }

                    TextField {
                        id: channelNameField
                        objectName: "newRoomNameField"
                        Layout.fillWidth: true
                        enabled: !newChannelPopup.saving
                        placeholderText: "e.g. launch-plan"
                        Accessible.name: "Room name"
                        onTextEdited: newChannelPopup.validationError = ""
                        onAccepted: newChannelPopup.createFromForm()
                    }

                    CheckBox {
                        id: privateChannelCheck
                        enabled: !newChannelPopup.saving
                        text: "Private room"
                        Accessible.name: "Private room"
                        Accessible.description: checked
                            ? "New room will require explicit member grants"
                            : "New room will be visible to workspace members"
                    }

                    Text {
                        Layout.fillWidth: true
                        text: privateChannelCheck.checked
                            ? "Only people you invite can read or join this room."
                            : "Anyone in this workspace can view and join open rooms."
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WordWrap
                    }

                    Text {
                        Layout.fillWidth: true
                        visible: newChannelPopup.validationError.length > 0
                        text: newChannelPopup.validationError
                        color: Tokens.warningText
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WordWrap
                        Accessible.role: Accessible.AlertMessage
                        Accessible.name: text
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.space2

                        Button {
                            Layout.fillWidth: true
                            text: "Cancel"
                            enabled: !newChannelPopup.saving
                            onClicked: newChannelPopup.close()
                        }

                        Button {
                            Layout.fillWidth: true
                            highlighted: true
                            text: newChannelPopup.saving ? "Creating…"
                                : (privateChannelCheck.checked ? "Create private" : "Create room")
                            enabled: root.runtimeWorkReady && !newChannelPopup.saving
                                && channelNameField.text.trim().length > 0
                            onClicked: newChannelPopup.createFromForm()
                        }
                    }
                }
            }
        }

        ScrollView {
            id: channelListScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            visible: root.hasWorkspaceContent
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
                        Layout.topMargin: 10
                        Layout.bottomMargin: 2
                        text: "Archived"
                        color: Tokens.sidebarTextMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                        font.capitalization: Font.AllUppercase
                        font.letterSpacing: 0.7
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

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 10
                        Layout.bottomMargin: 2
                        visible: chaftController.hasRuntimeWorkspace
                            && (root.filteredDirectMessageChannels.length > 0
                                || root.normalizedSearchQuery.length === 0)
                        spacing: 6

                        Text {
                            Layout.fillWidth: true
                            text: "Direct messages"
                            color: Tokens.sidebarTextMuted
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.DemiBold
                            font.capitalization: Font.AllUppercase
                            font.letterSpacing: 0.7
                        }

                        Button {
                            flat: true
                            text: "+"
                            implicitWidth: 28
                            implicitHeight: 26
                            padding: 0
                            horizontalPadding: 0
                            enabled: root.runtimeWorkReady
                            Accessible.name: "New direct message"
                            onClicked: root.commandPalette.openForPeople()
                            ToolTip.visible: hovered
                            ToolTip.text: "Message a teammate"
                        }
                    }

                    Text {
                        visible: chaftController.hasRuntimeWorkspace
                            && root.filteredDirectMessageChannels.length === 0
                            && root.normalizedSearchQuery.length === 0
                        Layout.fillWidth: true
                        text: "No direct messages yet"
                        color: Tokens.sidebarTextMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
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
                }
            }
        }

        Item {
            Layout.fillHeight: true
            visible: !root.hasWorkspaceContent
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.topMargin: 2
            spacing: Tokens.space1
            visible: chaftController.hasRuntimeWorkspace || chaftController.deviceId.length > 0

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                Layout.bottomMargin: 2
                color: Tokens.sidebarDivider
            }

            Button {
                id: peopleAccessButton
                objectName: "peopleAccessButton"
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                implicitHeight: 32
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

            background: Rectangle {
                radius: Tokens.radiusMd
                color: peopleAccessButton.checked
                    ? Tokens.sidebarActive
                    : peopleAccessButton.hovered
                        ? Qt.rgba(Tokens.sidebarActive.r, Tokens.sidebarActive.g, Tokens.sidebarActive.b, 0.55)
                        : "transparent"
                border.width: peopleAccessButton.visualFocus ? 2 : 0
                border.color: Tokens.accent

                Behavior on color {
                    enabled: Tokens.motionEnabled
                    ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
                }

                Rectangle {
                    visible: peopleAccessButton.checked
                    anchors.left: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    width: 3
                    height: 18
                    radius: 2
                    color: Tokens.accent
                }
            }

            contentItem: RowLayout {
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: peopleAccessButton.text
                    color: peopleAccessButton.checked
                        ? Tokens.sidebarTextStrong
                        : (peopleAccessButton.enabled ? Tokens.sidebarText : Tokens.sidebarTextMuted)
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: peopleAccessButton.checked ? Font.DemiBold : Font.Medium
                    horizontalAlignment: Text.AlignLeft
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideRight
                }

                Rectangle {
                    visible: root.waitingAccessRequestCount > 0
                    Layout.preferredWidth: Math.max(24, accessRequestBadgeText.implicitWidth + 12)
                    Layout.preferredHeight: 20
                    radius: Tokens.radiusPill
                    color: Tokens.accentSoft
                    border.width: 1
                    border.color: Tokens.accentBorder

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
                id: settingsNavButton
                objectName: "settingsNavButton"
                Layout.fillWidth: true
                Layout.preferredHeight: 32
                implicitHeight: 32
                visible: chaftController.deviceId.length > 0
                    || chaftController.hasRuntimeWorkspace
                text: "Settings"
                checkable: true
                checked: root.settingsDestination
                Accessible.name: "Settings"
                Accessible.description: "Open personal and workspace settings"
                onClicked: root.openSettings(root.settingsCategory)

                background: Rectangle {
                    radius: Tokens.radiusMd
                    color: settingsNavButton.checked
                        ? Tokens.sidebarActive
                        : settingsNavButton.hovered
                            ? Qt.rgba(Tokens.sidebarActive.r, Tokens.sidebarActive.g, Tokens.sidebarActive.b, 0.55)
                            : "transparent"
                    border.width: settingsNavButton.visualFocus ? 2 : 0
                    border.color: Tokens.accent

                    Behavior on color {
                        enabled: Tokens.motionEnabled
                        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
                    }

                    Rectangle {
                        visible: settingsNavButton.checked
                        anchors.left: parent.left
                        anchors.verticalCenter: parent.verticalCenter
                        width: 3
                        height: 18
                        radius: 2
                        color: Tokens.accent
                    }
                }

                contentItem: Text {
                    text: settingsNavButton.text
                    color: settingsNavButton.checked
                        ? Tokens.sidebarTextStrong
                        : (settingsNavButton.enabled ? Tokens.sidebarText : Tokens.sidebarTextMuted)
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: settingsNavButton.checked ? Font.DemiBold : Font.Medium
                    horizontalAlignment: Text.AlignLeft
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideRight
                }
            }
        }
    }
}
