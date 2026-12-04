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
                objectName: "newRoomPopup"
                property string validationError: ""
                property string accessNotice: ""
                property string formWorkspaceId: ""
                property string savingWorkspaceId: ""
                property string createdChannelId: ""
                property var selectedDevices: []
                readonly property string activeWorkspaceId: root.currentWorkspaceId()
                readonly property bool saving: savingWorkspaceId.length > 0
                readonly property bool roomCreated: createdChannelId.length > 0
                readonly property bool choosingDevices: privateChannelCheck.checked
                    && root.canManageWorkspaceAccess() && !roomCreated
                readonly property var eligibleDevices: choosingDevices
                    ? root.members.filter(function(member) {
                        var deviceId = String(member.deviceId || "")
                        return deviceId.length > 0 && deviceId !== String(chaftController.deviceId || "")
                    }) : []
                readonly property var matchingDevices: {
                    const query = roomDeviceFilter.text.trim().toLowerCase()
                    return query.length === 0 ? eligibleDevices : eligibleDevices.filter(function(member) {
                        return String(member.displayName || "").toLowerCase().includes(query)
                            || String(member.deviceId || "").toLowerCase().includes(query)
                    })
                }
                parent: Overlay.overlay
                x: Math.round((parent.width - width) / 2)
                y: Math.max(16, Math.round((parent.height - height) / 2))
                width: Math.min(400, parent.width - 32)
                height: Math.min(implicitHeight, parent.height - 32)
                padding: Tokens.space3
                modal: true
                focus: true
                closePolicy: saving ? Popup.NoAutoClose
                    : Popup.CloseOnEscape | (channelNameField.text.length === 0
                        && !privateChannelCheck.checked && !roomCreated ? Popup.CloseOnPressOutside : 0)
                onOpened: {
                    newChannelPopup.formWorkspaceId = newChannelPopup.activeWorkspaceId
                    roomFormScroll.contentItem.contentY = 0
                    channelNameField.forceActiveFocus()
                }
                onClosed: {
                    channelNameField.text = ""
                    privateChannelCheck.checked = false
                    roomDeviceFilter.clear()
                    newChannelPopup.selectedDevices = []
                    newChannelPopup.createdChannelId = ""
                    newChannelPopup.validationError = ""
                    newChannelPopup.accessNotice = ""
                }
                onActiveWorkspaceIdChanged: {
                    if (visible && !saving && activeWorkspaceId !== formWorkspaceId) {
                        close()
                    }
                }

                function createFromForm() {
                    var trimmed = channelNameField.text.trim()
                    if (trimmed.length === 0) {
                        newChannelPopup.validationError = "Enter a room name."
                        channelNameField.forceActiveFocus()
                        return
                    }
                    if (!root.runtimeWorkReady || newChannelPopup.saving || newChannelPopup.roomCreated
                            || newChannelPopup.formWorkspaceId !== newChannelPopup.activeWorkspaceId) {
                        return
                    }
                    var members = newChannelPopup.choosingDevices
                        ? newChannelPopup.selectedDevices : []
                    newChannelPopup.validationError = ""
                    var eligibleIds = newChannelPopup.eligibleDevices.map(function(device) {
                        return String(device.deviceId)
                    })
                    var availableMembers = members.filter(function(deviceId) {
                        return eligibleIds.indexOf(deviceId) !== -1
                    })
                    if (members.length !== availableMembers.length) {
                        newChannelPopup.validationError = "A selected device is no longer in this workspace. Review the selection and try again."
                        newChannelPopup.selectedDevices = availableMembers
                        return
                    }
                    if (chaftController.createChannel(trimmed, privateChannelCheck.checked, members)) {
                        newChannelPopup.savingWorkspaceId = newChannelPopup.formWorkspaceId
                    } else {
                        newChannelPopup.validationError = String(chaftController.syncStatus || "Could not create room. Try again.")
                    }
                }

                function openCreatedRoomAccess() {
                    var workspaceId = newChannelPopup.formWorkspaceId
                    var channelId = newChannelPopup.createdChannelId
                    if (workspaceId !== newChannelPopup.activeWorkspaceId
                            || !root.selectChannelId(channelId, false)) {
                        newChannelPopup.validationError = "Open the new room from the sidebar to review access."
                        return
                    }
                    newChannelPopup.close()
                    Qt.callLater(function() {
                        if (workspaceId === root.currentWorkspaceId() && channelId === root.selectedChannelKey) {
                            root.channelAccessToolsOpen = true
                            root.channelDetailsPopup.open()
                        }
                    })
                }

                Connections {
                    target: chaftController
                    function onChannelWriteFinished(operation, workspaceId, channelId, success, message) {
                        if (operation !== "create" || workspaceId !== newChannelPopup.savingWorkspaceId) {
                            return
                        }
                        newChannelPopup.savingWorkspaceId = ""
                        if (workspaceId !== newChannelPopup.activeWorkspaceId) {
                            newChannelPopup.close()
                        } else if (!success) {
                            newChannelPopup.validationError = String(message || "Could not create room. Try again.")
                            channelNameField.forceActiveFocus()
                        } else if (String(message || "").length > 0) {
                            newChannelPopup.accessNotice = message
                            newChannelPopup.createdChannelId = channelId
                            reviewRoomAccessButton.forceActiveFocus()
                        } else {
                            newChannelPopup.close()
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
                        Layout.fillWidth: true
                        text: newChannelPopup.roomCreated ? channelNameField.text.trim() : "New room"
                        textFormat: Text.PlainText
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.DemiBold
                        wrapMode: Text.Wrap
                    }

                    ScrollView {
                        id: roomFormScroll
                        objectName: "newRoomFormScroll"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.minimumHeight: 0
                        Layout.preferredHeight: roomFormFields.implicitHeight
                        contentWidth: availableWidth
                        contentHeight: roomFormFields.implicitHeight
                        clip: true
                        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                        ScrollBar.vertical.policy: ScrollBar.AsNeeded

                        function reveal(item) {
                            const view = roomFormScroll.contentItem
                            const y = item.mapToItem(view.contentItem, 0, 0).y
                            if (y < view.contentY) {
                                view.contentY = y
                            } else if (y + item.height > view.contentY + view.height) {
                                view.contentY = y + item.height - view.height
                            }
                        }

                        ColumnLayout {
                            id: roomFormFields
                            width: roomFormScroll.availableWidth
                            spacing: Tokens.space2

                            Text {
                                visible: !newChannelPopup.roomCreated
                                text: "Room name"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                font.weight: Font.DemiBold
                            }

                            TextField {
                                id: channelNameField
                                objectName: "newRoomNameField"
                                Layout.fillWidth: true
                                visible: !newChannelPopup.roomCreated
                                enabled: !newChannelPopup.saving
                                placeholderText: "e.g. launch-plan"
                                Accessible.name: "Room name"
                                onTextEdited: newChannelPopup.validationError = ""
                                onAccepted: newChannelPopup.createFromForm()
                                onActiveFocusChanged: {
                                    if (activeFocus) roomFormScroll.reveal(channelNameField)
                                }
                            }

                            CheckBox {
                                id: privateChannelCheck
                                objectName: "newRoomPrivateCheckBox"
                                visible: !newChannelPopup.roomCreated
                                enabled: !newChannelPopup.saving
                                text: "Private room"
                                onActiveFocusChanged: {
                                    if (activeFocus) roomFormScroll.reveal(privateChannelCheck)
                                }
                                onToggled: {
                                    if (!checked) {
                                        newChannelPopup.selectedDevices = []
                                        roomDeviceFilter.clear()
                                    }
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: !newChannelPopup.roomCreated
                                text: privateChannelCheck.checked
                                    ? "New messages are private to devices with room access. Earlier history requires its original message keys."
                                    : "Anyone in this workspace can view and join open rooms."
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: newChannelPopup.choosingDevices
                                text: newChannelPopup.selectedDevices.length > 0
                                    ? "Add people · " + newChannelPopup.selectedDevices.length + " selected"
                                    : "Add people (optional)"
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeSm
                                font.weight: Font.DemiBold
                            }

                            TextField {
                                id: roomDeviceFilter
                                objectName: "newRoomMemberFilter"
                                Layout.fillWidth: true
                                visible: newChannelPopup.choosingDevices
                                    && (newChannelPopup.eligibleDevices.length > 10 || text.length > 0)
                                enabled: !newChannelPopup.saving
                                placeholderText: "Filter loaded people"
                                Accessible.name: placeholderText
                                onActiveFocusChanged: {
                                    if (activeFocus) roomFormScroll.reveal(roomDeviceFilter)
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: newChannelPopup.eligibleDevices.length > 0
                                    && newChannelPopup.matchingDevices.length === 0
                                text: "No matches in the loaded list."
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeSm
                                wrapMode: Text.WordWrap
                            }

                            Repeater {
                                model: newChannelPopup.matchingDevices
                                delegate: CheckBox {
                                    id: memberOption
                                    required property var modelData
                                    readonly property string deviceId: String(modelData.deviceId)
                                    readonly property var member: root.memberAccessRow(modelData, deviceId)
                                    objectName: "newRoomMemberOption"
                                    Layout.fillWidth: true
                                    enabled: !newChannelPopup.saving
                                    checked: newChannelPopup.selectedDevices.indexOf(deviceId) !== -1
                                    text: member.grantDisplayLabel + " · " + root.shortDeviceId(deviceId)
                                    Accessible.description: "Device " + deviceId
                                    contentItem: Text {
                                        leftPadding: memberOption.indicator.width + memberOption.spacing
                                        verticalAlignment: Text.AlignVCenter
                                        text: memberOption.text
                                        textFormat: Text.PlainText
                                        color: memberOption.enabled ? Tokens.textStrong : Tokens.textMuted
                                        font: memberOption.font
                                        wrapMode: Text.Wrap
                                    }
                                    onActiveFocusChanged: {
                                        if (activeFocus) roomFormScroll.reveal(memberOption)
                                    }
                                    onToggled: {
                                        var remaining = newChannelPopup.selectedDevices.filter(function(value) {
                                            return value !== memberOption.deviceId
                                        })
                                        newChannelPopup.selectedDevices = checked
                                            ? remaining.concat([memberOption.deviceId]) : remaining
                                    }
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: !newChannelPopup.roomCreated && privateChannelCheck.checked
                                    && newChannelPopup.eligibleDevices.length === 0
                                text: newChannelPopup.choosingDevices
                                    ? "Your device has access. Add others later from the room’s access settings."
                                    : "Ask a workspace owner or admin to add people after creation."
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }

                            Button {
                                id: loadMoreRoomPeople
                                visible: newChannelPopup.choosingDevices && root.memberCount > root.members.length
                                flat: true
                                text: "Load more people"
                                enabled: !newChannelPopup.saving
                                onClicked: chaftController.loadMoreMembers()
                                onActiveFocusChanged: {
                                    if (activeFocus) roomFormScroll.reveal(loadMoreRoomPeople)
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: newChannelPopup.roomCreated
                                text: newChannelPopup.accessNotice
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeSm
                                wrapMode: Text.WordWrap
                            }
                        }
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
                            objectName: "newRoomCancelButton"
                            Layout.fillWidth: true
                            text: newChannelPopup.roomCreated ? "Done" : "Cancel"
                            enabled: !newChannelPopup.saving
                            onClicked: newChannelPopup.close()
                        }

                        Button {
                            objectName: "newRoomCreateButton"
                            visible: !newChannelPopup.roomCreated
                            Layout.fillWidth: true
                            highlighted: true
                            text: newChannelPopup.saving ? "Creating…"
                                : (privateChannelCheck.checked ? "Create private room" : "Create room")
                            enabled: root.runtimeWorkReady && !root.workspaceOperationInFlight
                                && !newChannelPopup.saving && channelNameField.text.trim().length > 0
                            onClicked: newChannelPopup.createFromForm()
                        }

                        Button {
                            id: reviewRoomAccessButton
                            visible: newChannelPopup.roomCreated
                            Layout.fillWidth: true
                            highlighted: true
                            text: "Review room access"
                            onClicked: newChannelPopup.openCreatedRoomAccess()
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: root.hasWorkspaceContent
            spacing: Tokens.space1

            Button {
                flat: true
                objectName: "sidebarUnreadFilter"
                checkable: true
                checked: root.unreadFilterActive
                text: "Unread" + (root.unreadConversations.length > 0
                    ? " · " + String(root.unreadConversations.length) : "")
                Accessible.name: "Show unread conversations"
                onClicked: {
                    root.unreadFilterWorkspaceId = root.unreadFilterActive
                        ? "" : root.currentWorkspaceId()
                    checked = Qt.binding(function() { return root.unreadFilterActive })
                }
            }

            Item { Layout.fillWidth: true }

            Button {
                flat: true
                text: "Next unread"
                visible: root.unreadFilterActive && root.unreadConversations.length > 0
                enabled: root.runtimeWorkReady
                onClicked: root.openNextUnreadConversation()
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
                        text: root.unreadFilterActive && root.unreadConversations.length === 0
                            ? "You’re caught up in the rooms shown."
                            : root.channels.length === 0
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
                            markedUnread: Boolean(root.roomActivity(channelSidebarDelegate.modelData.channelId).markedUnread)
                            favorite: Boolean(root.roomActivity(channelSidebarDelegate.modelData.channelId).favorite)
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
                            markedUnread: Boolean(root.roomActivity(directMessageSidebarDelegate.modelData.channelId).markedUnread)
                            favorite: Boolean(root.roomActivity(directMessageSidebarDelegate.modelData.channelId).favorite)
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
