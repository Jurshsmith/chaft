import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    required property var root
    property alias channelDetailsPopup: channelDetailsPopup
    property alias composer: composer
    property alias peerEndpointField: peerEndpointField
    property alias setupPanel: setupPanel
    property alias timelineView: timelineView

    Layout.fillWidth: true
    Layout.fillHeight: true
    Layout.minimumWidth: 0
    Layout.minimumHeight: 0
    clip: true
    color: Tokens.surfaceBase

    ColumnLayout {
        id: conversationView
        anchors.fill: parent
        visible: root.conversationDestination
        spacing: 0

        EmptyWorkspaceView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !root.hasWorkspaceContent
            app: root
        }

        Rectangle {
            visible: root.demoTourActive
            Layout.fillWidth: true
            Layout.preferredHeight: visible
                ? Math.max(44, demoBannerRow.implicitHeight + Tokens.space2 * 2)
                : 0
            clip: true
            color: Tokens.accentSoft

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: Tokens.accentBorder
            }

            RowLayout {
                id: demoBannerRow
                anchors.fill: parent
                anchors.leftMargin: Tokens.space4
                anchors.rightMargin: Tokens.space3
                anchors.topMargin: Tokens.space1
                anchors.bottomMargin: Tokens.space1
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: "Read-only demo preview — nothing here is saved or shared."
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.Medium
                    wrapMode: Text.WordWrap
                }

                Button {
                    text: "Create workspace"
                    highlighted: true
                    Accessible.name: "Create workspace from demo"
                    onClicked: {
                        root.exitDemoTour()
                        root.openWorkspaceEntry("create")
                    }
                }

                Button {
                    text: "Exit demo"
                    Accessible.name: "Exit demo workspace preview"
                    onClicked: root.exitDemoTour()
                }
            }
        }

        Rectangle {
            id: channelHeaderPanel
            readonly property int syncControlsExpandedHeight: Math.max(
                46,
                syncControlsFlow.childrenRect.height + 18)

            visible: root.hasWorkspaceContent
            Layout.fillWidth: true
            Layout.preferredHeight: visible
                ? root.channelHeaderHeight
                    + (chaftController.hasRuntimeWorkspace && root.syncDrawerOpen
                        ? channelHeaderPanel.syncControlsExpandedHeight
                        : 0)
                : 0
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

            ColumnLayout {
                anchors.fill: parent
                spacing: 0

                RowLayout {
                    Layout.fillWidth: true
                    Layout.preferredHeight: root.channelHeaderHeight
                    Layout.leftMargin: 20
                    Layout.rightMargin: 20
                    spacing: 10

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 6

                            Text {
                                text: root.selectedChannelDirectMessage ? "@" : "#"
                                color: root.selectedChannelDirectMessage ? Tokens.accent : Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.Bold
                            }

                            Text {
                                Layout.fillWidth: true
                                text: root.selectedChannelDisplayName
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.Bold
                                elide: Text.ElideRight
                            }
                        }

                        Text {
                            visible: root.selectedChannelTopic.length > 0
                                && !root.selectedChannelDirectMessage
                            Layout.fillWidth: true
                            text: root.selectedChannelTopic
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeSm
                            elide: Text.ElideRight
                        }
                    }

                    Button {
                        id: channelDetailsButton
                        flat: true
                        visible: root.runtimeWorkReady
                            && root.selectedChannelKey.length > 0
                        text: root.selectedChannelDirectMessage ? "Chat" : "Room"
                        Layout.minimumWidth: implicitWidth
                        Accessible.name: root.selectedChannelDirectMessage
                            ? "Conversation actions"
                            : "Room actions"
                        onClicked: channelHeaderActionsMenu.open()
                        ToolTip.visible: hovered
                        ToolTip.text: root.selectedChannelDirectMessage
                            ? "Conversation actions"
                            : "Room actions"

                        Menu {
                            id: channelHeaderActionsMenu
                            y: channelDetailsButton.height

                            MenuItem {
                                visible: !root.selectedChannelDirectMessage
                                text: "Edit room"
                                onTriggered: Qt.callLater(function() {
                                    channelDetailsPopup.open()
                                })
                            }

                            MenuItem {
                                text: root.selectedChannelMuted ? "Unmute" : "Mute"
                                onTriggered: root.toggleSelectedChannelMuted()
                            }
                        }
                    }

                    Rectangle {
                        visible: root.channelCryptoExceptionCount > 0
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
                            text: String(root.channelCryptoExceptionCount)
                                + " message security notice"
                                + (root.channelCryptoExceptionCount === 1 ? "" : "s")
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
                        label: root.syncPillLabel
                        tone: root.syncPillTone
                        detail: root.syncPillDetail
                        expanded: root.syncDrawerOpen
                        onToggled: root.syncDrawerOpen = !root.syncDrawerOpen
                    }

                    Button {
                        id: inspectorToggleButton
                        flat: true
                        visible: root.hasWorkspaceContent && !root.pinnedInspectorAvailable
                        checkable: true
                        checked: root.compactInspectorOpen || root.inspectorItemKey.length > 0
                        text: "Info"
                        Layout.minimumWidth: implicitWidth
                        Accessible.name: checked ? "Hide details panel" : "Show details panel"
                        onClicked: {
                            if (root.inspectorItemKey.length > 0) {
                                root.inspectorItemKey = ""
                                root.compactInspectorOpen = false
                            } else {
                                root.compactInspectorOpen = !root.compactInspectorOpen
                            }
                        }
                        ToolTip.visible: hovered
                        ToolTip.text: checked ? "Hide room & media details" : "Show room & media details"
                    }
                }

                Popup {
                    id: channelDetailsPopup
                    property string viewMode: "details"
                    parent: channelDetailsButton
                    y: channelDetailsButton.height + 4
                    x: channelDetailsButton.width - width
                    width: Math.min(380, root.width - 48)
                    height: Math.min(
                        channelDetailsContent.implicitHeight + topPadding + bottomPadding,
                        Math.max(240, root.height - 96))
                    padding: Tokens.space3
                    modal: true
                    focus: true
                    closePolicy: Popup.CloseOnEscape
                    onOpened: {
                        channelDetailsPopup.viewMode = root.selectedChannelPrivate
                            && root.channelAccessToolsOpen
                            ? "access"
                            : "details"
                        channelDetailsNameField.text = root.selectedChannelDisplayName
                        channelDetailsTopicField.text = root.selectedChannelTopic
                        if (channelDetailsPopup.viewMode === "details") {
                            channelDetailsNameField.forceActiveFocus()
                        } else {
                            channelAccessModeButton.forceActiveFocus()
                        }
                    }
                    onClosed: {
                        channelDetailsNameField.text = ""
                        channelDetailsTopicField.text = ""
                        root.channelAccessToolsOpen = false
                        channelDetailsPopup.viewMode = "details"
                    }

                    function saveFromForm() {
                        var nextName = channelDetailsNameField.text.trim()
                        var nextTopic = channelDetailsTopicField.text.trim()
                        if (nextName.length === 0) {
                            return
                        }
                        if (nextName === root.selectedChannelDisplayName
                                && nextTopic === root.selectedChannelTopic) {
                            channelDetailsPopup.close()
                            return
                        }
                        if (root.runtimeWorkReady
                                && chaftController.updateChannelDetails(
                                    root.selectedChannelKey, nextName, nextTopic)) {
                            channelDetailsPopup.close()
                        }
                    }

                    background: Rectangle {
                        radius: Tokens.radiusMd
                        color: Tokens.surfaceRaised
                        border.width: 1
                        border.color: Tokens.borderSubtle
                    }

                    contentItem: ScrollView {
                        id: channelDetailsScroll
                        clip: true
                        contentWidth: availableWidth
                        contentHeight: channelDetailsContent.implicitHeight
                        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                        ColumnLayout {
                            id: channelDetailsContent
                            width: channelDetailsScroll.availableWidth
                            height: implicitHeight
                            spacing: Tokens.space2

                        Text {
                            text: "Room"
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            visible: root.selectedChannelPrivate
                                && !root.selectedChannelDirectMessage
                            spacing: Tokens.space1

                            Button {
                                Layout.fillWidth: true
                                text: "Details"
                                checkable: true
                                checked: channelDetailsPopup.viewMode === "details"
                                onClicked: channelDetailsPopup.viewMode = "details"
                            }

                            Button {
                                id: channelAccessModeButton
                                Layout.fillWidth: true
                                text: "Access & security"
                                checkable: true
                                checked: channelDetailsPopup.viewMode === "access"
                                onClicked: channelDetailsPopup.viewMode = "access"
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: channelDetailsPopup.viewMode === "access"
                            text: root.selectedChannelPeopleSummary()
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: channelDetailsPopup.viewMode === "details"
                            spacing: 4

                            Text {
                                Layout.fillWidth: true
                                text: "Name"
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXs
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            TextField {
                                id: channelDetailsNameField
                                Layout.fillWidth: true
                                placeholderText: "Room name"
                                placeholderTextColor: Tokens.textMuted
                                color: Tokens.textStrong
                                selectByMouse: true
                                Accessible.name: "Room name"
                                onAccepted: channelDetailsPopup.saveFromForm()
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: channelDetailsPopup.viewMode === "details"
                            spacing: 4

                            Text {
                                Layout.fillWidth: true
                                text: "Topic"
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXs
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            TextArea {
                                id: channelDetailsTopicField
                                Layout.fillWidth: true
                                Layout.preferredHeight: 82
                                placeholderText: "Add a topic"
                                placeholderTextColor: Tokens.textMuted
                                color: Tokens.textStrong
                                wrapMode: TextEdit.Wrap
                                selectByMouse: true
                                Accessible.name: "Room topic"
                                background: Rectangle {
                                    radius: Tokens.radiusSm
                                    color: Tokens.surfaceBase
                                    border.width: 1
                                    border.color: channelDetailsTopicField.activeFocus
                                        ? Tokens.accent
                                        : Tokens.borderSubtle
                                }
                            }
                        }

                        ColumnLayout {
                            visible: root.selectedChannelPrivate
                                && !root.selectedChannelDirectMessage
                                && channelDetailsPopup.viewMode === "access"
                            Layout.fillWidth: true
                            spacing: Tokens.space2

                            RowLayout {
                                Layout.fillWidth: true

                                Text {
                                    Layout.fillWidth: true
                                    text: "People with access"
                                    color: Tokens.textStrong
                                    font.pixelSize: Tokens.fontSizeSm
                                    font.weight: Font.DemiBold
                                }

                                Button {
                                    text: root.channelAccessToolsOpen
                                        ? "Hide history"
                                        : "History & security"
                                    checkable: true
                                    checked: root.channelAccessToolsOpen
                                    onToggled: root.channelAccessToolsOpen = checked
                                    Accessible.name: text
                                }
                            }

                            Rectangle {
                                visible: root.channelAccessToolsOpen
                                Layout.fillWidth: true
                                implicitHeight: privateRoomReadabilityLayout.implicitHeight
                                    + Tokens.space3 * 2
                                radius: Tokens.radiusSm
                                color: root.selectedChannelLockedMessageCount > 0
                                    ? Tokens.warningSurface
                                    : (root.selectedChannelLoadedMessageCount > 0
                                        ? Tokens.secureSurface
                                        : Tokens.surfaceBase)
                                border.width: 1
                                border.color: root.selectedChannelLockedMessageCount > 0
                                    ? Tokens.warning
                                    : (root.selectedChannelLoadedMessageCount > 0
                                        ? Tokens.secure
                                        : Tokens.borderSubtle)

                                Accessible.role: Accessible.StaticText
                                Accessible.name: root.privateRoomReadabilityTitle()
                                    + ". "
                                    + root.privateRoomReadabilityText()

                                ColumnLayout {
                                    id: privateRoomReadabilityLayout
                                    anchors.fill: parent
                                    anchors.margins: Tokens.space3
                                    spacing: Tokens.space1

                                    Text {
                                        Layout.fillWidth: true
                                        text: root.privateRoomReadabilityTitle()
                                        color: root.selectedChannelLockedMessageCount > 0
                                            ? Tokens.warningText
                                            : (root.selectedChannelLoadedMessageCount > 0
                                                ? Tokens.secure
                                                : Tokens.textStrong)
                                        font.pixelSize: Tokens.fontSizeXs
                                        font.weight: Font.DemiBold
                                        wrapMode: Text.WordWrap
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: root.privateRoomReadabilityText()
                                        color: root.selectedChannelLockedMessageCount > 0
                                            ? Tokens.warningText
                                            : Tokens.textMuted
                                        font.pixelSize: Tokens.fontSizeXs
                                        wrapMode: Text.WordWrap
                                    }

                                    RowLayout {
                                        visible: root.privateRoomHistoryRepairActionVisible()
                                        Layout.alignment: Qt.AlignRight
                                        Layout.topMargin: Tokens.space1
                                        spacing: Tokens.space2

                                        Button {
                                            visible: root.privateRoomHistoryRepairChangeAddressVisible()
                                            text: "Change address"
                                            Accessible.name: "Change teammate address for private room history"
                                            onClicked: root.focusPeerAddressField()
                                            ToolTip.visible: hovered
                                            ToolTip.text: "Paste a different teammate address"
                                        }

                                        Button {
                                            text: root.privateRoomHistoryRepairActionLabel()
                                            enabled: root.privateRoomHistoryRepairActionEnabled()
                                            Accessible.name: text + " for private room history"
                                            onClicked: root.handlePrivateRoomHistoryRepairAction()
                                            ToolTip.visible: hovered
                                            ToolTip.text: root.privateRoomHistoryRepairActionTooltip()
                                        }
                                    }

                                    Text {
                                        visible: root.privateRoomHistoryRepairFailedVisible()
                                        Layout.fillWidth: true
                                        text: root.privateRoomHistoryRepairFailedText()
                                        color: Tokens.warningText
                                        font.pixelSize: Tokens.fontSizeXs
                                        wrapMode: Text.WordWrap
                                    }

                                    RowLayout {
                                        visible: root.privateRoomHistoryRepairFailedVisible()
                                        Layout.alignment: Qt.AlignRight
                                        spacing: Tokens.space2

                                        Button {
                                            text: "Message someone"
                                            Accessible.name: "Open People & Access to message someone about private room history"
                                            onClicked: root.openPeopleAccessForPrivateRoomHelp()
                                            ToolTip.visible: hovered
                                            ToolTip.text: "Find someone who can help with this room"
                                        }

                                        Button {
                                            text: "Copy help"
                                            Accessible.name: "Copy private room repair help"
                                            onClicked: root.copyPrivateRoomHelpNote()
                                            ToolTip.visible: hovered
                                            ToolTip.text: "Copy what to send to someone who can help with this room"
                                        }
                                    }
                                }
                            }

                            ColumnLayout {
                                visible: root.channelAccessToolsOpen
                                Layout.fillWidth: true
                                spacing: 4

                                Text {
                                    Layout.fillWidth: true
                                    text: "Recent access"
                                    color: Tokens.textStrong
                                    font.pixelSize: Tokens.fontSizeXs
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                }

                                Repeater {
                                    model: root.channelAccessHistoryRows(
                                        3, root.channelAccessHistoryExpanded)

                                    delegate: ColumnLayout {
                                        id: channelAccessHistoryRow
                                        required property var modelData

                                        Layout.fillWidth: true
                                        spacing: 1

                                        Text {
                                            Layout.fillWidth: true
                                            text: String(channelAccessHistoryRow.modelData.title || "")
                                            color: Tokens.textStrong
                                            font.pixelSize: Tokens.fontSizeXs
                                            elide: Text.ElideRight
                                        }

                                        Text {
                                            Layout.fillWidth: true
                                            text: String(channelAccessHistoryRow.modelData.detail || "")
                                            color: Tokens.textMuted
                                            font.pixelSize: Tokens.fontSizeXs
                                            maximumLineCount: 2
                                            elide: Text.ElideRight
                                            wrapMode: Text.WordWrap
                                        }

                                        Text {
                                            Layout.fillWidth: true
                                            text: root.channelAccessHistoryActorText(channelAccessHistoryRow.modelData)
                                            color: Tokens.textMuted
                                            font.pixelSize: Tokens.fontSizeXs
                                            elide: Text.ElideRight
                                        }
                                    }
                                }

                                Button {
                                    visible: root.selectedChannelAccessHistory.length > 3
                                    Layout.alignment: Qt.AlignLeft
                                    text: root.channelAccessHistoryToggleText(
                                        3, root.channelAccessHistoryExpanded)
                                    Accessible.name: text + " room access history"
                                    onClicked: root.channelAccessHistoryExpanded =
                                        !root.channelAccessHistoryExpanded
                                }

                                Text {
                                    visible: root.selectedChannelAccessHistory.length === 0
                                    Layout.fillWidth: true
                                    text: "No access changes loaded on this device yet."
                                    color: Tokens.textMuted
                                    font.pixelSize: Tokens.fontSizeXs
                                    wrapMode: Text.WordWrap
                                }
                            }

                            RowLayout {
                                visible: root.channelAccessToolsOpen
                                    && !root.privateRoomHistoryRepairFailedVisible()
                                Layout.fillWidth: true
                                spacing: Tokens.space2

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2

                                    Text {
                                        Layout.fillWidth: true
                                        text: "History help"
                                        color: Tokens.textStrong
                                        font.pixelSize: Tokens.fontSizeXs
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: root.privateRoomHistoryHelpText()
                                        color: Tokens.textMuted
                                        font.pixelSize: Tokens.fontSizeXs
                                        maximumLineCount: 2
                                        elide: Text.ElideRight
                                        wrapMode: Text.WordWrap
                                    }
                                }

                                Button {
                                    text: "Copy help"
                                    Layout.preferredWidth: 96
                                    enabled: root.runtimeWorkReady
                                    Accessible.name: "Copy private room help"
                                    onClicked: root.copyPrivateRoomHelpNote()
                                    ToolTip.visible: hovered
                                    ToolTip.text: "Copy what to send to someone who can help with this room"
                                }
                            }

                            RowLayout {
                                visible: root.channelAccessToolsOpen
                                Layout.fillWidth: true
                                spacing: Tokens.space2

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2

                                    Text {
                                        Layout.fillWidth: true
                                        text: "Protect new messages"
                                        color: Tokens.textStrong
                                        font.pixelSize: Tokens.fontSizeXs
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: root.privateRoomKeyRefreshText()
                                        color: Tokens.textMuted
                                        font.pixelSize: Tokens.fontSizeXs
                                        wrapMode: Text.WordWrap
                                    }
                                }

                                Button {
                                    text: "Protect"
                                    Layout.preferredWidth: 82
                                    enabled: root.selectedChannelCanRefreshKey
                                    Accessible.name: "Protect new private-room messages"
                                    onClicked: root.confirmRefreshSelectedPrivateRoomKey()
                                    ToolTip.visible: hovered
                                    ToolTip.text: enabled
                                        ? "Protect future messages in this private room"
                                        : root.privateRoomKeyRefreshUnavailableReason()
                                }
                            }

                            ListView {
                                Layout.fillWidth: true
                                Layout.preferredHeight: Math.min(104, contentHeight)
                                clip: true
                                interactive: contentHeight > height
                                spacing: 4
                                model: root.selectedChannelAccessMembers

                                delegate: RowLayout {
                                    id: channelAccessMemberRow
                                    required property var modelData

                                    width: ListView.view.width
                                    height: 32
                                    spacing: Tokens.space2

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 0

                                        Text {
                                            Layout.fillWidth: true
                                            text: String(channelAccessMemberRow.modelData.displayLabel || "")
                                            color: Tokens.textStrong
                                            font.pixelSize: Tokens.fontSizeXs
                                            font.weight: Font.DemiBold
                                            elide: Text.ElideRight
                                        }

                                        Text {
                                            Layout.fillWidth: true
                                            text: String(channelAccessMemberRow.modelData.roleLabel || "")
                                            visible: text.length > 0
                                            color: Tokens.textMuted
                                            font.pixelSize: Tokens.fontSizeXs
                                            elide: Text.ElideRight
                                        }
                                    }

                                    Button {
                                        visible: root.canManageWorkspaceAccess()
                                            && String(channelAccessMemberRow.modelData.deviceId || "") !== String(chaftController.deviceId || "")
                                        text: "Remove"
                                        Layout.preferredWidth: 74
                                        enabled: root.runtimeWorkReady
                                            && root.selectedChannelKey.length > 0
                                        onClicked: root.confirmRevokeSelectedChannelMember(
                                            channelAccessMemberRow.modelData.deviceId,
                                            channelAccessMemberRow.modelData.displayLabel)
                                        ToolTip.visible: hovered
                                        ToolTip.text: "Remove private-room access"
                                    }
                                }
                            }

                            RowLayout {
                                visible: root.canManageWorkspaceAccess()
                                    && root.selectedChannelGrantCandidates.length > 0
                                Layout.fillWidth: true
                                spacing: Tokens.space2

                                ComboBox {
                                    id: channelAccessGrantCombo
                                    Layout.fillWidth: true
                                    model: root.selectedChannelGrantCandidates
                                    textRole: "grantDisplayLabel"
                                    enabled: root.runtimeWorkReady
                                    readonly property var selectedCandidate:
                                        currentIndex >= 0
                                            ? (root.selectedChannelGrantCandidates[currentIndex] || ({}))
                                            : ({})
                                    Accessible.name: "Person to add to private room"
                                    Accessible.description: String(
                                        selectedCandidate.supportLabel || "")
                                    ToolTip.visible: hovered
                                        && String(selectedCandidate.supportLabel || "").length > 0
                                    ToolTip.text: String(selectedCandidate.supportLabel || "")
                                }

                                Button {
                                    text: "Add"
                                    Layout.preferredWidth: 58
                                    enabled: root.runtimeWorkReady
                                        && channelAccessGrantCombo.currentIndex >= 0
                                    onClicked: root.grantSelectedPrivateRoomAccess(channelAccessGrantCombo)
                                    ToolTip.visible: hovered && !enabled
                                    ToolTip.text: "Choose a person first"
                                }
                            }

                            Text {
                                visible: root.canManageWorkspaceAccess()
                                    && root.selectedChannelGrantCandidates.length === 0
                                Layout.fillWidth: true
                                text: root.memberCount > root.members.length
                                    ? "Load more people to add someone else."
                                    : "Everyone shown here already has access."
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }

                            Button {
                                visible: root.canManageWorkspaceAccess()
                                    && root.memberCount > root.members.length
                                Layout.fillWidth: true
                                text: "Load more people"
                                enabled: root.runtimeWorkReady
                                onClicked: chaftController.loadMoreMembers()
                            }

                            Text {
                                visible: !root.canManageWorkspaceAccess()
                                Layout.fillWidth: true
                                text: root.workspaceAccessUnavailableReason()
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }
                        }

                        Button {
                            id: roomActionsButton
                            visible: !root.selectedChannelDirectMessage
                                && channelDetailsPopup.viewMode === "details"
                            Layout.alignment: Qt.AlignLeft
                            text: "Room actions"
                            Accessible.name: "Room actions"
                            onClicked: roomActionsMenu.open()

                            Menu {
                                id: roomActionsMenu
                                y: roomActionsButton.height

                                MenuItem {
                                    text: root.selectedChannelArchived
                                        ? "Restore room"
                                        : "Archive room"
                                    onTriggered: {
                                        if (root.toggleSelectedChannelArchived()) {
                                            channelDetailsPopup.close()
                                        }
                                    }
                                }

                                MenuSeparator {
                                    visible: root.selectedChannelCanLeave
                                }

                                MenuItem {
                                    visible: root.selectedChannelCanLeave
                                    text: "Leave room"
                                    onTriggered: {
                                        channelDetailsPopup.close()
                                        root.confirmLeaveSelectedPrivateRoom()
                                    }
                                }
                            }
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.space2

                            Item {
                                Layout.fillWidth: true
                            }

                            Button {
                                text: channelDetailsPopup.viewMode === "details"
                                    ? "Cancel"
                                    : "Close"
                                Layout.preferredWidth: 72
                                onClicked: channelDetailsPopup.close()
                            }

                            Button {
                                visible: channelDetailsPopup.viewMode === "details"
                                text: "Save"
                                Layout.preferredWidth: 72
                                enabled: channelDetailsNameField.text.trim().length > 0
                                onClicked: channelDetailsPopup.saveFromForm()
                            }
                        }
                    }
                }
                }

                Item {
                    id: syncControlsContainer
                    Layout.fillWidth: true
                    Layout.preferredHeight: channelHeaderPanel.syncControlsExpandedHeight
                    visible: chaftController.hasRuntimeWorkspace && root.syncDrawerOpen
                    clip: true

                    Flow {
                        id: syncControlsFlow
                        x: 18
                        y: 9
                        width: Math.max(0, syncControlsContainer.width - 36)
                        spacing: 8

                        Text {
                            width: syncControlsFlow.width
                            height: implicitHeight
                            text: root.syncDrawerSummaryText()
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeSm
                            wrapMode: Text.WordWrap
                        }

                        Button {
                            visible: root.syncAdvancedToolsOpen
                            enabled: !chaftController.peerHostingInFlight
                                && (chaftController.peerHosting || root.runtimeWorkReady)
                            text: chaftController.peerHosting ? "Stop" : "Host direct address"
                            onClicked: {
                                if (chaftController.peerHosting) {
                                    chaftController.stopLocalPeer()
                                } else {
                                    var listenAddress = localPeerListenField.text.trim()
                                    chaftController.startLocalPeer(
                                        listenAddress.length > 0
                                            ? listenAddress
                                            : "127.0.0.1:0")
                                }
                            }
                            ToolTip.visible: hovered
                            ToolTip.text: chaftController.peerHosting
                                ? "Stop hosting this address"
                                : "Start a local listener. The default loopback address works only on this device; enter a LAN address to share with another device."
                        }

                        Button {
                            visible: root.syncAdvancedToolsOpen
                                && !chaftController.peerHosting
                            text: "Use public relay"
                            enabled: root.runtimeWorkReady
                                && !chaftController.peerHostingInFlight
                            onClicked: chaftController.startLocalIrohPeer()
                            ToolTip.visible: hovered
                            ToolTip.text: "Use encrypted public relay for this hosted address. "
                                + "Discovery remains subject to operator policy."
                        }

                        Button {
                            visible: root.syncAdvancedToolsOpen
                                && !chaftController.peerHosting
                            text: root.customReachableAddressOpen
                                ? "Hide advanced"
                                : "Advanced address"
                            checkable: true
                            checked: root.customReachableAddressOpen
                            onToggled: root.customReachableAddressOpen = checked
                            ToolTip.visible: hovered
                            ToolTip.text: "Show manual connection address"
                        }

                        TextField {
                            id: localPeerListenField
                            visible: root.syncAdvancedToolsOpen
                                && root.customReachableAddressOpen
                                && !chaftController.peerHosting
                            width: 132
                            enabled: !chaftController.peerHostingInFlight
                            placeholderText: "Optional address"
                            Accessible.name: "Custom connection address"
                            color: Tokens.textStrong
                            placeholderTextColor: Tokens.textMuted
                            ToolTip.visible: hovered
                            ToolTip.text: "Blank uses 127.0.0.1:0 (this device only). Enter a LAN listen address to host for another device."
                            background: Rectangle {
                                radius: Tokens.radiusMd
                                color: Tokens.surfaceRaised
                                border.color: Tokens.borderSubtle
                            }
                        }

                        Text {
                            width: 132
                            height: 30
                            visible: root.syncAdvancedToolsOpen
                                && chaftController.peerHosting
                            text: chaftController.hostedPeerEndpoint
                            color: Tokens.textMuted
                            font.family: Tokens.fontMono
                            font.pixelSize: Tokens.fontSizeSm
                            elide: Text.ElideMiddle
                        }

                        Button {
                            visible: root.syncAdvancedToolsOpen
                                && chaftController.peerHosting
                                && chaftController.hostedPeerEndpoint.length > 0
                            text: "Copy"
                            width: 58
                            onClicked: root.copyTextToClipboard(
                                chaftController.hostedPeerEndpoint,
                                "sharing address"
                            )
                        }

                        StatusChip {
                            visible: root.publishQueueIssueCount > 0
                                || root.publishQueueError.length > 0
                                || root.syncAdvancedToolsOpen
                            text: root.publishQueueStatusText()
                            description: root.publishQueueDetailText()
                            warning: root.publishQueueIssueCount > 0 || root.publishQueueError.length > 0
                            secure: false
                            maxWidth: 260
                        }

                        StatusChip {
                            visible: root.storageHealthKnown
                                && (root.storageHealthHasIssue || root.syncAdvancedToolsOpen)
                            text: root.storageHealthStatusText()
                            description: root.storageHealthDetailText()
                            warning: root.storageHealthHasIssue
                        }

                        Button {
                            visible: root.storageMetadataRepairSuggested
                            enabled: root.runtimeWorkReady
                                && !root.workspaceOperationInFlight
                            text: "Fix history"
                            onClicked: root.repairStorageMetadata()
                        }

                        Text {
                            visible: root.syncAdvancedToolsOpen
                            width: 116
                            height: 30
                            text: "Teammate address"
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            verticalAlignment: Text.AlignVCenter
                        }

                        TextField {
                            id: peerEndpointField
                            width: 220
                            placeholderText: "Paste a teammate address"
                            color: Tokens.textStrong
                            placeholderTextColor: Tokens.textMuted
                            Component.onCompleted: text = chaftController.defaultPeerEndpoint
                            onTextEdited: root.peerEndpointFormError = ""
                            onAccepted: root.connectPeerEndpointFromField()
                            Accessible.name: "Teammate address"
                            Accessible.description: root.peerEndpointFormError
                            background: Rectangle {
                                radius: Tokens.radiusMd
                                color: Tokens.surfaceRaised
                                border.color: Tokens.borderSubtle
                            }

                            Connections {
                                target: chaftController
                                function onDefaultPeerEndpointChanged() {
                                    if (!peerEndpointField.activeFocus) {
                                        peerEndpointField.text = chaftController.defaultPeerEndpoint
                                    }
                                }
                            }
                        }

                        Button {
                            text: "Save address"
                            enabled: root.peerEndpointFormIsValid()
                                && root.peerEndpointFormValue()
                                    !== String(chaftController.defaultPeerEndpoint || "").trim()
                            onClicked: root.savePeerEndpointFromField()
                            ToolTip.visible: hovered && !enabled
                            ToolTip.text: root.peerEndpointFormIsValid()
                                ? "This address is already saved"
                                : "Enter a valid teammate address"
                        }

                        Text {
                            visible: root.peerEndpointFormError.length > 0
                            width: 220
                            height: visible ? 30 : 0
                            text: root.peerEndpointFormError
                            color: Tokens.warningText
                            font.pixelSize: Tokens.fontSizeXs
                            verticalAlignment: Text.AlignVCenter
                        }

                        PeerRouteChip {
                            visible: root.syncAdvancedToolsOpen
                                || root.activePeerRouteIsWarning()
                            label: root.activePeerRouteLabel()
                            detail: root.activePeerRouteDetail()
                            warning: root.activePeerRouteIsWarning()
                        }

                        CheckBox {
                            id: liveUpdatesCheckBox
                            enabled: root.autoSyncEnabled
                                || (root.runtimeWorkReady
                                    && root.peerEndpointFormIsValid())
                            text: "Automatic updates"
                            checked: root.autoSyncEnabled
                            onToggled: root.autoSyncEnabled = checked
                            ToolTip.visible: hovered
                            ToolTip.text: root.peerEndpointFormIsValid()
                                ? "Periodically update from the saved teammate address"
                                : root.autoSyncEnabled
                                    ? "Turn off automatic updates or enter a valid teammate address"
                                    : "Enter a valid teammate address before enabling automatic updates"
                        }

                        Button {
                            enabled: root.runtimeWorkReady
                                && !root.workspaceOperationInFlight
                                && root.peerEndpointFormIsValid()
                            text: chaftController.syncInFlight
                                ? "Updating..."
                                : "Update now"
                            onClicked: root.connectPeerEndpointFromField()
                        }

                        Button {
                            id: syncMaintenanceButton
                            visible: root.syncAdvancedToolsOpen
                            text: "Maintenance"
                            Accessible.name: "Sync maintenance actions"
                            onClicked: syncMaintenanceMenu.open()

                            Menu {
                                id: syncMaintenanceMenu
                                y: syncMaintenanceButton.height

                                MenuItem {
                                    text: "Share history"
                                    enabled: root.runtimeWorkReady
                                        && !root.workspaceOperationInFlight
                                        && root.preferredSyncPeerEndpoint().length > 0
                                    onTriggered: root.publishWorkspaceToPreferredPeer()
                                }

                                MenuItem {
                                    text: "Back up now"
                                    enabled: root.runtimeWorkReady
                                        && !root.workspaceOperationInFlight
                                        && root.preferredManualBackupPeerEndpoint().length > 0
                                    onTriggered: root.backupWorkspaceToPreferredPeer()
                                }

                                MenuItem {
                                    text: "Retry files"
                                    enabled: root.runtimeWorkReady
                                        && !root.workspaceOperationInFlight
                                        && (root.preferredRetryPeerEndpoint().length > 0
                                            || (chaftController.backupPeerEndpoints || []).length > 0)
                                    onTriggered: root.retryBlobTransfersWithPreferredPeers()
                                }

                                MenuItem {
                                    text: "Fetch history"
                                    enabled: root.runtimeWorkReady
                                        && !root.workspaceOperationInFlight
                                        && root.preferredSyncPeerEndpoint().length > 0
                                    onTriggered: root.pullWorkspaceFromPreferredPeer()
                                }

                                MenuSeparator {}

                                MenuItem {
                                    text: "Clean up local files"
                                    enabled: root.runtimeWorkReady
                                        && !root.workspaceOperationInFlight
                                    onTriggered: chaftController.pruneBlobs()
                                }
                            }
                        }

                        Button {
                            text: root.syncAdvancedToolsOpen
                                ? "Hide options"
                                : "More options"
                            checkable: true
                            checked: root.syncAdvancedToolsOpen
                            onToggled: {
                                root.syncAdvancedToolsOpen = checked
                                if (!checked) {
                                    root.customReachableAddressOpen = false
                                }
                            }
                            Accessible.name: text
                        }
                    }
                }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                visible: root.joinWaitingForPeerBannerVisible
                implicitHeight: firstSyncWaitingRow.implicitHeight + Tokens.space3 * 2
                radius: Tokens.radiusSm
                color: Tokens.surfaceRaised
                border.width: 1
                border.color: Tokens.borderSubtle

                RowLayout {
                    id: firstSyncWaitingRow
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Tokens.space3
                    spacing: Tokens.space3

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        Text {
                            Layout.fillWidth: true
                            text: root.firstSyncWaitingTitleText()
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: root.firstSyncWaitingDetailText()
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }
                    }

                    Button {
                        text: root.firstSyncWaitingActionLabel()
                        Layout.preferredWidth: 112
                        highlighted: true
                        enabled: root.runtimeWorkReady
                            && (root.preferredSyncPeerEndpoint().length === 0
                                || !root.workspaceOperationInFlight)
                        onClicked: root.handleFirstSyncWaitingAction()
                    }

                    Button {
                        id: firstSyncWaitingMoreButton
                        text: "More"
                        Layout.preferredWidth: 72
                        Accessible.name: "More history options"
                        onClicked: firstSyncWaitingMenu.open()

                        Menu {
                            id: firstSyncWaitingMenu
                            y: firstSyncWaitingMoreButton.height

                            MenuItem {
                                text: "Copy help note"
                                enabled: root.runtimeAccessReady
                                onTriggered: root.copyFirstSyncWaitingHelpNote()
                            }

                            MenuItem {
                                text: "Hide reminder"
                                onTriggered: root.confirmHideFirstSyncWaiting()
                            }
                        }
                    }
                }
            }

            Button {
                Layout.alignment: Qt.AlignHCenter
                visible: root.hasWorkspaceContent
                    && root.runtimeWorkReady
                    && !root.runtimeSearchReady
                    && Boolean(root.timelineWindow.hasMoreBefore)
                enabled: !root.workspaceOperationInFlight
                text: "Load older"
                onClicked: {
                    timelineView.prepareForPrepend()
                    var loaded = root.selectedChannelTimelineReady
                        ? chaftController.loadOlderChannelTimeline(root.selectedChannel.channelId)
                        : chaftController.loadOlderTimeline()
                    if (!loaded) {
                        timelineView.cancelPrepend()
                    }
                }
            }

            TimelineView {
            id: timelineView
            visible: root.hasWorkspaceContent
            Layout.fillWidth: true
            Layout.fillHeight: true
            timelineModel: root.visibleSelectedTimeline
            workspaceId: root.currentWorkspaceId()
            emptyText: root.selectedTimelineEmptyText()
            actionsEnabled: root.runtimeWorkReady
                && !root.composerOperationPending
            historyRepairEnabled: root.runtimeWorkReady
                && !root.workspaceOperationInFlight
                && root.preferredSyncPeerEndpoint().length > 0
            historyRepairHasAddress: root.preferredSyncPeerEndpoint().length > 0
            historyRepairBusy: chaftController.syncInFlight
            autoFollowLatest: root.normalizedSearchQuery.length === 0
            openReactionPickerOnLoad: String(chaftController.smokeUiState || "") === "reaction-picker"
            showChannelLabels: root.runtimeSearchReady
            selectedItemKey: root.inspectorItemKey
            pendingDeleteMessageIds: root.pendingDeleteIds
            onItemSelected: function(item) {
                root.selectInspectorItem(item)
            }
            onReactionRequested: function(messageId, reaction) {
                chaftController.addReaction(messageId, reaction)
            }
            onReactionRemoveRequested: function(messageId, reaction) {
                chaftController.removeReaction(messageId, reaction)
            }
            onReplyRequested: function(item) {
                root.beginReplyMessage(item)
            }
            onReplyParentRequested: function(messageId) {
                root.openTimelineMessageById(messageId)
            }
            onThreadRequested: function(item) {
                root.selectInspectorItem(item)
            }
            onEditRequested: function(messageId, body) {
                root.beginEditMessage(messageId, body)
            }
            onDeleteRequested: function(messageId) {
                root.queueMessageDelete(messageId)
            }
            onExternalLinkRequested: function(link) {
                root.requestExternalLink(link)
            }
            onAttachmentSaveRequested: function(messageId, attachmentSelector, displayName) {
                root.saveAttachmentDialog.messageId = messageId
                root.saveAttachmentDialog.attachmentSelector = attachmentSelector
                root.saveAttachmentDialog.displayName = displayName
                root.saveAttachmentDialog.open()
            }
            onProofPublishRequested: function(eventId) {
                root.publishEventWithTrustSnapshotToPreferredPeer(eventId)
            }
            onHistoryRepairRequested: {
                root.repairHistoryFromPeer()
            }
            onCryptoBadgeRequested: function (title, message) {
                root.showInfo(title, message)
            }
        }

        ComposerBar {
            id: composer
            visible: root.hasWorkspaceContent
            Layout.fillWidth: true
            channelName: root.selectedChannelDisplayName
            directMessage: root.selectedChannelDirectMessage
            editMode: root.editingMessageId.length > 0
            replyMode: root.replyTargetMessageId.length > 0
            replyLabel: root.replyTargetMessageId.length > 0
                ? root.replyTargetLabel(root.replyTarget)
                : ""
            replyAvatarId: String(root.replyTarget.authorAvatarId || "")
            replyWorkspaceId: root.currentWorkspaceId()
            replyIdentityId: String(root.replyTarget.authorDeviceId || "")
            replyDisplayName: root.itemAuthorLabel(root.replyTarget)
            operationPending: root.composerOperationPending
            enabled: root.runtimeWorkReady && root.selectedChannelKey.length > 0
            blockedReason: root.selectedChannelKeyPending
                ? "Waiting for this private room's message key. Your draft stays on this device."
                : ""
            blockedActionLabel: root.selectedChannelKeyPending
                ? "Check for key"
                : ""
            onBlockedActionRequested: root.checkSelectedPrivateRoomKey()
            onDraftChanged: function(text) {
                if (!root.suppressComposerDraftSave) {
                    root.saveSelectedDraftText(text)
                }
            }
            onSendRequested: function(text) {
                if (root.composerOperationPending) {
                    return
                }
                var workspaceId = root.currentWorkspaceId()
                var channelId = root.selectedChannelKey
                var replyToMessageId = root.replyTargetMessageId
                var sent = root.replyTargetMessageId.length > 0
                    ? chaftController.sendMessageReply(
                        channelId,
                        replyToMessageId,
                        text
                    )
                    : chaftController.sendMessage(channelId, text)
                if (sent) {
                    root.beginComposerOperation(
                        "message",
                        workspaceId,
                        channelId,
                        replyToMessageId,
                        "",
                        text,
                        "")
                }
            }
            onAttachRequested: function(text) {
                if (root.composerOperationPending) {
                    return
                }
                root.attachmentDialog.pendingText = text
                root.attachmentDialog.pendingWorkspaceId = root.currentWorkspaceId()
                root.attachmentDialog.pendingChannelId = root.selectedChannelKey
                root.attachmentDialog.pendingReplyToMessageId = root.replyTargetMessageId
                root.attachmentDialog.open()
            }
            onSaveEditRequested: function(text) {
                if (root.composerOperationPending) {
                    return
                }
                var workspaceId = root.currentWorkspaceId()
                var messageId = root.editingMessageId
                if (chaftController.editMessage(messageId, text)) {
                    root.beginComposerOperation(
                        "edit",
                        workspaceId,
                        root.selectedChannelKey,
                        "",
                        messageId,
                        text,
                        "")
                }
            }
            onCancelEditRequested: root.cancelEditMessage()
            onCancelReplyRequested: root.cancelReplyMessage()
        }
    }

    SettingsView {
        id: setupPanel
        anchors.fill: parent
        visible: !root.conversationDestination
            && (chaftController.deviceId.length > 0
                || chaftController.hasRuntimeWorkspace
                || (root.settingsDestination && root.settingsCategory === "backup"))
        app: root
        destination: root.mainDestination
        category: root.settingsCategory
        onCloseRequested: root.closeMainDestination(true)
        onCategoryRequested: function(categoryId) {
            root.openSettings(categoryId)
        }
        onPeopleAccessRequested: function(focusInvite) {
            root.openPeopleAccess(focusInvite)
        }
    }
}
