import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    required property var root
    property alias inspectorPeopleSectionHeader: inspectorPeopleSectionHeader

    Layout.fillHeight: true
    Layout.preferredWidth: root.inspectorPanelWidth
    Layout.minimumWidth: visible ? root.inspectorPanelWidth : 0
    visible: root.conversationDestination
        && root.hasWorkspaceContent
        && ((root.pinnedInspectorAvailable && chaftController.inspectorPinned)
            || (!root.pinnedInspectorAvailable && root.compactInspectorOpen)
            || root.inspectorItemKey.length > 0)
    color: Tokens.surfaceRaised
    border.color: Tokens.borderSubtle

    ScrollView {
        id: inspectorScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth
        contentHeight: inspectorColumn.implicitHeight + 28
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ScrollBar.vertical.policy: ScrollBar.AsNeeded

        Item {
            id: inspectorContentItem
            width: inspectorScroll.availableWidth
            height: inspectorColumn.implicitHeight + 28

            ColumnLayout {
                id: inspectorColumn
                x: 14
                y: 14 - root.inspectorSmokeScrollOffsetY
                width: Math.max(0, parent.width - 28)
                spacing: 14

                ColumnLayout {
                    id: inspectorPeopleSectionHeader
                    Layout.fillWidth: true
                    spacing: 8

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.space2

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2

                            Text {
                                Layout.fillWidth: true
                                text: root.selectedChannelDisplayName.length > 0
                                    ? (root.selectedChannelDirectMessage ? "@ " : "# ")
                                        + root.selectedChannelDisplayName
                                    : "Details"
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            Text {
                                Layout.fillWidth: true
                                text: root.workspaceSnapshot.name || "Chaft"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                            }

                            Text {
                                visible: root.selectedChannelTopic.length > 0
                                    && !root.selectedChannelDirectMessage
                                Layout.fillWidth: true
                                text: root.selectedChannelTopic
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                                maximumLineCount: 2
                                wrapMode: Text.WordWrap
                            }
                        }

                        Button {
                            visible: root.pinnedInspectorAvailable
                            text: chaftController.inspectorPinned ? "Unpin" : "Pin"
                            Layout.preferredWidth: 64
                            Accessible.name: chaftController.inspectorPinned
                                ? "Unpin inspector"
                                : "Pin inspector"
                            onClicked: chaftController.inspectorPinned = !chaftController.inspectorPinned
                            ToolTip.visible: hovered
                            ToolTip.text: chaftController.inspectorPinned
                                ? "Inspector stays open; unpin to open only on selection"
                                : "Keep the inspector open even with nothing selected"
                        }

                        Button {
                            visible: root.inspectorItemKey.length > 0
                                || (!root.pinnedInspectorAvailable && root.compactInspectorOpen)
                            text: "Close"
                            Layout.minimumWidth: implicitWidth
                            Accessible.name: root.inspectorItemKey.length > 0
                                ? "Close message details"
                                : "Close inspector"
                            onClicked: {
                                if (root.inspectorItemKey.length > 0) {
                                    root.inspectorItemKey = ""
                                } else {
                                    root.compactInspectorOpen = false
                                }
                            }
                        }
                    }

                    Flow {
                        Layout.fillWidth: true
                        spacing: Tokens.space2

                        Button {
                            visible: root.runtimeWorkReady
                                && root.selectedChannelKey.length > 0
                                && !root.selectedChannelDirectMessage
                            text: "Edit"
                            Accessible.name: "Edit room details"
                            onClicked: root.channelDetailsPopup.open()
                            ToolTip.visible: hovered
                            ToolTip.text: "Edit room name and topic"
                        }

                        Button {
                            visible: root.runtimeWorkReady
                                && root.selectedChannelKey.length > 0
                            text: root.selectedChannelMuted ? "Unmute" : "Mute"
                            Accessible.name: root.selectedMuteAccessibleName()
                            onClicked: root.toggleSelectedChannelMuted()
                            ToolTip.visible: hovered
                            ToolTip.text: root.selectedMuteTooltip()
                        }

                        Rectangle {
                            width: Math.max(72, channelKindText.implicitWidth + 18)
                            height: 32
                            radius: Tokens.radiusSm
                            color: root.selectedChannelArchived
                                ? Tokens.surfaceRaised
                                : (root.selectedChannelPrivate ? Tokens.secureSurface : Tokens.surfaceBase)
                            border.color: Tokens.borderSubtle

                            Text {
                                id: channelKindText
                                anchors.centerIn: parent
                                text: root.selectedChannelArchived
                                    ? "Archived"
                                    : (root.selectedChannelDirectMessage
                                        ? "Direct"
                                        : (root.selectedChannelPrivate ? "Private" : "Open"))
                                color: root.selectedChannelPrivate && !root.selectedChannelArchived
                                    ? Tokens.secure
                                    : Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                font.weight: Font.DemiBold
                            }
                        }
                    }
                }

                GridLayout {
                    Layout.fillWidth: true
                    visible: root.inspectorItemKey.length === 0
                    columns: 2
                    columnSpacing: 8
                    rowSpacing: 8

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 58
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 2

                            Text {
                                text: "Loaded messages"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: String(root.channelTimeline.length)
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.DemiBold
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 58
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 2

                            Text {
                                text: "People"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: String(root.selectedChannelMemberCount)
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.DemiBold
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 58
                        radius: Tokens.radiusSm
                        color: root.selectedChannelIssueCount > 0 ? Tokens.warningSurface : Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 2

                            Text {
                                text: "Needs review"
                                color: root.selectedChannelIssueCount > 0 ? Tokens.warningText : Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: String(root.selectedChannelIssueCount)
                                color: root.selectedChannelIssueCount > 0 ? Tokens.warningText : Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.DemiBold
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 58
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 2

                            Text {
                                text: "Recent files"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: String(root.channelAttachments.length)
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.DemiBold
                            }
                        }
                    }
                }

                Rectangle {
                    visible: root.selectedChannelPrivate
                        && !root.selectedChannelDirectMessage
                    Layout.fillWidth: true
                    implicitHeight: inspectorPrivateRoomReadabilityLayout.implicitHeight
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
                        id: inspectorPrivateRoomReadabilityLayout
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

                        Flow {
                            visible: root.privateRoomHistoryRepairActionVisible()
                            Layout.fillWidth: true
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

                        Flow {
                            visible: root.privateRoomHistoryRepairFailedVisible()
                            Layout.fillWidth: true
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
                    visible: root.selectedChannelPrivate
                        && !root.selectedChannelDirectMessage
                    Layout.fillWidth: true
                    spacing: 4

                    Text {
                        Layout.fillWidth: true
                        text: "Recent access"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }

                    Repeater {
                        model: root.channelAccessHistoryRows(
                            2, root.inspectorAccessHistoryExpanded)

                        delegate: ColumnLayout {
                            id: inspectorAccessHistoryRow
                            required property var modelData

                            Layout.fillWidth: true
                            spacing: 1

                            Text {
                                Layout.fillWidth: true
                                text: String(inspectorAccessHistoryRow.modelData.title || "")
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                            }

                            Text {
                                Layout.fillWidth: true
                                text: String(inspectorAccessHistoryRow.modelData.detail || "")
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                maximumLineCount: 2
                                elide: Text.ElideRight
                                wrapMode: Text.WordWrap
                            }

                            Text {
                                Layout.fillWidth: true
                                text: root.channelAccessHistoryActorText(inspectorAccessHistoryRow.modelData)
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                            }
                        }
                    }

                    Button {
                        visible: root.selectedChannelAccessHistory.length > 2
                        Layout.alignment: Qt.AlignLeft
                        text: root.channelAccessHistoryToggleText(
                            2, root.inspectorAccessHistoryExpanded)
                        Accessible.name: text + " room access history"
                        onClicked: root.inspectorAccessHistoryExpanded =
                            !root.inspectorAccessHistoryExpanded
                    }

                    Text {
                        visible: root.selectedChannelAccessHistory.length === 0
                        Layout.fillWidth: true
                        text: "No access changes loaded here yet."
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WordWrap
                    }
                }

                RowLayout {
                    visible: root.selectedChannelPrivate
                        && !root.selectedChannelDirectMessage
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
                            font.pixelSize: Tokens.fontSizeSm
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
                        text: "Copy"
                        Layout.preferredWidth: 82
                        enabled: root.runtimeWorkReady
                        Accessible.name: "Copy private room help"
                        onClicked: root.copyPrivateRoomHelpNote()
                        ToolTip.visible: hovered
                        ToolTip.text: "Copy what to send to someone who can help with this room"
                    }
                }

                RowLayout {
                    visible: root.selectedChannelPrivate
                        && !root.selectedChannelDirectMessage
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        Text {
                            Layout.fillWidth: true
                            text: "Protect new messages"
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: root.privateRoomKeyRefreshText()
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            maximumLineCount: 2
                            elide: Text.ElideRight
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

                RowLayout {
                    visible: root.runtimeWorkReady
                        && root.selectedChannelKey.length > 0
                        && !root.selectedChannelDirectMessage
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        Text {
                            Layout.fillWidth: true
                            text: root.selectedChannelArchived
                                ? "Archived room"
                                : "Active room"
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: root.selectedChannelArchived
                                ? "Kept under Archived until restored."
                                : "Visible in the Rooms list."
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            elide: Text.ElideRight
                        }
                    }

                    Button {
                        text: root.selectedChannelArchived ? "Restore" : "Archive"
                        Layout.preferredWidth: 82
                        Accessible.name: root.selectedChannelArchived
                            ? "Restore room"
                            : "Archive room"
                        onClicked: root.toggleSelectedChannelArchived()
                        ToolTip.visible: hovered
                        ToolTip.text: root.selectedChannelArchived
                            ? "Move this room back to Rooms"
                            : "Move this room out of the active Rooms list"
                    }
                }

                RowLayout {
                    visible: root.selectedChannelCanLeave
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        Text {
                            Layout.fillWidth: true
                            text: "Room access"
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: "Leave this room here."
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            elide: Text.ElideRight
                        }
                    }

                    Button {
                        text: "Leave"
                        Layout.preferredWidth: 82
                        Accessible.name: "Leave private room"
                        onClicked: root.confirmLeaveSelectedPrivateRoom()
                        ToolTip.visible: hovered
                        ToolTip.text: "Remove your access to this private room"
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.borderSubtle
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Text {
                        Layout.fillWidth: true
                        text: "Message"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeLg
                        font.weight: Font.DemiBold
                    }

                    Rectangle {
                        Layout.preferredWidth: Math.max(58, messageModeText.implicitWidth + 16)
                        Layout.preferredHeight: 22
                        radius: Tokens.radiusSm
                        color: root.inspectorItemIsSelected
                            ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.16)
                            : Tokens.surfaceBase
                        border.color: root.inspectorItemIsSelected
                            ? Tokens.accent
                            : Tokens.borderSubtle

                        Text {
                            id: messageModeText
                            anchors.centerIn: parent
                            text: root.inspectorItemIsSelected ? "Selected" : "Latest"
                            color: root.inspectorItemIsSelected ? Tokens.accent : Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.DemiBold
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.timelineItemKey(root.inspectorItem).length === 0
                    text: "No messages yet"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    elide: Text.ElideRight
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: inspectorCardContent.implicitHeight + 20
                    visible: root.timelineItemKey(root.inspectorItem).length > 0
                    radius: Tokens.radiusSm
                    color: Tokens.surfaceBase
                    border.color: Tokens.borderSubtle

                    ColumnLayout {
                        id: inspectorCardContent
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            AvatarMark {
                                Layout.preferredWidth: 32
                                Layout.preferredHeight: 32
                                warning: root.inspectorItem.kind === "missing_history_gap"
                                    || root.inspectorItem.kind === "invalid_signature"
                                avatarId: String(root.inspectorItem.authorAvatarId || "")
                                workspaceId: root.currentWorkspaceId()
                                identityId: String(root.inspectorItem.authorDeviceId || "")
                                displayName: root.itemAuthorLabel(root.inspectorItem)
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                Text {
                                    Layout.fillWidth: true
                                    text: root.inspectorItem.kind === "missing_history_gap"
                                        ? "History missing"
                                        : root.inspectorItem.kind === "invalid_signature"
                                            ? "Security check failed"
                                        : root.itemAuthorLabel(root.inspectorItem)
                                    color: Tokens.textStrong
                                    font.pixelSize: Tokens.fontSizeSm
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                }

                                Text {
                                    Layout.fillWidth: true
                                    text: root.timelineKindLabel(root.inspectorItem)
                                    color: (root.inspectorItem.kind === "missing_history_gap" || root.inspectorItem.kind === "invalid_signature")
                                        ? Tokens.warningText
                                        : Tokens.textMuted
                                    font.pixelSize: Tokens.fontSizeXs
                                    elide: Text.ElideRight
                                }
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            Layout.preferredHeight: 58
                            text: root.inspectorItem.body || ""
                            color: (root.inspectorItem.kind === "missing_history_gap" || root.inspectorItem.kind === "invalid_signature")
                                ? Tokens.warningText
                                : Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            wrapMode: Text.Wrap
                            maximumLineCount: 3
                            elide: Text.ElideRight
                        }

                        GridLayout {
                            Layout.fillWidth: true
                            columns: 2
                            columnSpacing: 6
                            rowSpacing: 6

                            Button {
                                text: root.inspectorItem.bodyTruncated ? "Copy preview" : "Copy text"
                                Layout.fillWidth: true
                                Layout.columnSpan: 2
                                enabled: root.inspectorBodyCopyText().length > 0
                                onClicked: root.copyInspectorBody()
                            }

                            Button {
                                text: "Copy support ID"
                                Layout.fillWidth: true
                                Layout.columnSpan: 2
                                visible: root.inspectorDetailsOpen
                                enabled: String(root.inspectorItem.eventId || "").length > 0
                                onClicked: root.copyInspectorEventId()
                            }

                            Button {
                                text: "Copy message support ID"
                                Layout.fillWidth: true
                                Layout.columnSpan: 2
                                visible: root.inspectorDetailsOpen
                                    && String(root.inspectorItem.messageId || "").length > 0
                                enabled: String(root.inspectorItem.messageId || "").length > 0
                                onClicked: root.copyInspectorMessageId()
                            }
                        }

                        Button {
                            text: root.inspectorDetailsOpen
                                ? "Hide support details"
                                : "Support details"
                            Layout.preferredWidth: 142
                            onClicked: root.inspectorDetailsOpen = !root.inspectorDetailsOpen
                            ToolTip.visible: hovered
                            ToolTip.text: "Technical message identifiers and counts"
                        }

                        GridLayout {
                            Layout.fillWidth: true
                            visible: root.inspectorDetailsOpen
                            columns: 2
                            columnSpacing: 10
                            rowSpacing: 4

                            Text {
                                text: "Support ID"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                Layout.fillWidth: true
                                text: String(root.inspectorItem.eventId || "")
                                color: Tokens.textMuted
                                font.family: Tokens.fontMono
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideMiddle
                            }

                            Text {
                                visible: String(root.inspectorItem.messageId || "").length > 0
                                text: "Message"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: String(root.inspectorItem.messageId || "").length > 0
                                text: String(root.inspectorItem.messageId || "")
                                color: Tokens.textMuted
                                font.family: Tokens.fontMono
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideMiddle
                            }

                            Text {
                                text: "Files"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                Layout.fillWidth: true
                                text: String((root.inspectorItem.attachments || []).length)
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: "Reactions"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                Layout.fillWidth: true
                                text: String(root.reactionDistinctCountForItem(root.inspectorItem))
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: root.inspectorAttachmentCount > 0
                            spacing: 6

                            Repeater {
                                model: root.inspectorAttachmentPreviews

                                delegate: AttachmentRow {
                                    Layout.fillWidth: true
                                    attachment: modelData
                                    detailText: root.attachmentDetailLabel(modelData)
                                    messageId: String(root.inspectorItem.messageId || "")
                                    selector: root.attachmentSelectorFor(modelData)
                                    runtimeReady: root.runtimeWorkReady
                                    onSaveRequested: function(messageId, attachment) {
                                        root.openSaveAttachmentDialog(messageId, attachment)
                                    }
                                    onCopyRequested: function(attachment) {
                                        root.copyAttachmentSelector(attachment)
                                    }
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: root.inspectorAttachmentOverflowLabel.length > 0
                                text: root.inspectorAttachmentOverflowLabel
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                            }
                        }
                    }
                }

                InspectorThreadPanel {
                    Layout.fillWidth: true
                    workspaceId: root.currentWorkspaceId()
                    replyCount: root.inspectorThreadReplyCount
                    replyPreviews: root.inspectorThreadReplyPreviews
                    runtimeReady: root.runtimeWorkReady
                    messageId: String(root.inspectorItem.messageId || "")
                    messageDeleted: Boolean(root.inspectorItem.deleted)
                    onReplyRequested: root.beginReplyMessage(root.inspectorItem)
                    onReplySelected: function(messageId) {
                        root.openTimelineMessageById(messageId)
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.borderSubtle
                }

                ChannelMediaPanel {
                    Layout.fillWidth: true
                    attachments: root.channelAttachments
                    recentAttachments: root.recentChannelAttachments
                    runtimeReady: root.runtimeWorkReady
                    onSaveRequested: function(messageId, attachment) {
                        root.openSaveAttachmentDialog(messageId, attachment)
                    }
                    onCopyRequested: function(attachment) {
                        root.copyAttachmentSelector(attachment)
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.borderSubtle
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Text {
                        Layout.fillWidth: true
                        text: "Backup"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeLg
                        font.weight: Font.DemiBold
                    }

                    Rectangle {
                        Layout.preferredWidth: Math.max(50, backupAutoText.implicitWidth + 16)
                        Layout.preferredHeight: 22
                        radius: Tokens.radiusSm
                        color: root.autoBackupEnabled
                            ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.14)
                            : Tokens.surfaceBase
                        border.color: root.autoBackupEnabled
                            ? Tokens.accent
                            : Tokens.borderSubtle

                        Text {
                            id: backupAutoText
                            anchors.centerIn: parent
                            text: root.autoBackupEnabled ? "Auto" : "Manual"
                            color: root.autoBackupEnabled ? Tokens.accent : Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.DemiBold
                        }
                    }
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    columnSpacing: 8
                    rowSpacing: 8

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 50
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 1

                            Text {
                                text: "Backup addresses"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: String((chaftController.backupPeerEndpoints || []).length)
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeLg
                                font.weight: Font.DemiBold
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 50
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 1

                            Text {
                                text: "This device"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: chaftController.peerHosting
                                    ? "Sharing address"
                                    : (chaftController.peerHostingInFlight ? "Updating" : "Not sharing")
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeLg
                                font.weight: Font.DemiBold
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 50
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 1

                            Text {
                                text: "Local events"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: String(root.queuedPublishableEventCount)
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeLg
                                font.weight: Font.DemiBold
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 50
                        radius: Tokens.radiusSm
                        color: root.publishQueueIssueCount > 0 ? Tokens.warningSurface : Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 1

                            Text {
                                text: "Needs retry"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: String(root.publishQueueIssueCount)
                                color: root.publishQueueIssueCount > 0 ? Tokens.warningText : Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeLg
                                font.weight: Font.DemiBold
                            }
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 50
                        radius: Tokens.radiusSm
                        color: root.storageHealthHasIssue ? Tokens.warningSurface : Tokens.surfaceBase
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 8
                            spacing: 1

                            Text {
                                text: "History"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                            }

                            Text {
                                text: root.storageHealthKnown
                                    ? String(root.storageHealthAttentionCount)
                                    : "-"
                                color: root.storageHealthHasIssue ? Tokens.warningText : Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeLg
                                font.weight: Font.DemiBold
                            }
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: chaftController.hasRuntimeWorkspace
                    text: root.publishQueueStatusText()
                    color: root.publishQueueIssueCount > 0 || root.publishQueueError.length > 0
                        ? Tokens.warningText
                        : Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    elide: Text.ElideRight
                }

                Text {
                    Layout.fillWidth: true
                    visible: chaftController.hasRuntimeWorkspace
                        && root.storageHealthKnown
                    text: root.storageHealthStatusText()
                    color: root.storageHealthHasIssue
                        ? Tokens.warningText
                        : Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    elide: Text.ElideRight
                }

                Button {
                    Layout.fillWidth: true
                    visible: chaftController.hasRuntimeWorkspace
                        && root.storageMetadataRepairSuggested
                    enabled: root.runtimeWorkReady
                        && !root.workspaceOperationInFlight
                    text: "Fix history"
                    onClicked: root.repairStorageMetadata()
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: root.peerEndpointHints.length > 0
                    spacing: 8

                    Text {
                        Layout.fillWidth: true
                        text: "Shared addresses"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                    }

                    Text {
                        text: String(root.peerEndpointCount)
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(174, contentHeight)
                    visible: root.peerEndpointHints.length > 0
                    clip: true
                    interactive: contentHeight > height
                    spacing: 6
                    model: root.peerEndpointHints

                    delegate: PeerEndpointHintRow {
                        id: peerEndpointHintDelegate
                        required property var modelData

                        width: ListView.view.width
                        endpoint: String(peerEndpointHintDelegate.modelData.endpoint || "")
                        kindLabel: root.peerEndpointKindLabel(peerEndpointHintDelegate.modelData)
                        detailLabel: root.peerEndpointDetailLabel(peerEndpointHintDelegate.modelData)
                        backupPeer: Boolean(peerEndpointHintDelegate.modelData.isBackupPeer)
                        expired: root.isPeerEndpointExpired(peerEndpointHintDelegate.modelData)
                        runtimeReady: root.runtimeWorkReady
                        syncInFlight: root.workspaceOperationInFlight
                        savedAsBackup: root.isBackupPeerSaved(peerEndpointHintDelegate.endpoint)
                        onUseRequested: function (endpoint) {
                            root.usePeerEndpoint(endpoint)
                        }
                        onSyncRequested: function (endpoint) {
                            chaftController.syncWorkspace(endpoint)
                        }
                        onSaveRequested: function (endpoint) {
                            chaftController.addBackupPeerEndpoint(endpoint)
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: (chaftController.backupPeerEndpoints || []).length === 0
                    text: "No backup addresses"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    elide: Text.ElideRight
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(150, contentHeight)
                    visible: (chaftController.backupPeerEndpoints || []).length > 0
                    clip: true
                    interactive: contentHeight > height
                    spacing: 6
                    model: chaftController.backupPeerEndpoints

                    delegate: BackupPeerStatusRow {
                        id: backupPeerStatusDelegate
                        required property string modelData

                        width: ListView.view.width
                        endpoint: backupPeerStatusDelegate.modelData
                        statusText: root.backupPeerStatusText(backupPeerStatusDelegate.modelData)
                        stateLabel: root.backupPeerStateLabel(backupPeerStatusDelegate.modelData)
                        stateColor: root.backupPeerStateColor(backupPeerStatusDelegate.modelData)
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.borderSubtle
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Text {
                        Layout.fillWidth: true
                        text: "People"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeLg
                        font.weight: Font.DemiBold
                    }

                    Text {
                        text: String(root.memberCount)
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                    }
                }

                Button {
                    Layout.fillWidth: true
                    text: "Manage people"
                    onClicked: root.openPeopleAccess(false)
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(320, contentHeight)
                    visible: false
                    clip: true
                    interactive: contentHeight > height
                    spacing: 6
                    model: root.members

                    delegate: MemberRow {
                        id: memberRowDelegate
                        required property var modelData

                        width: ListView.view.width
                        deviceId: String(memberRowDelegate.modelData.deviceId || "")
                        avatarId: root.memberAvatarId(memberRowDelegate.modelData)
                        workspaceId: root.currentWorkspaceId()
                        displayLabel: root.memberLabel(memberRowDelegate.modelData)
                        initial: root.memberInitial(memberRowDelegate.modelData)
                        roleLabel: root.roleLabel(memberRowDelegate.modelData.role)
                        roleValue: root.normalizedRole(memberRowDelegate.modelData.role)
                        roleOptions: root.memberRoleOptions(memberRowDelegate.modelData)
                        owner: memberRowDelegate.modelData.role === "owner"
                        localDevice: memberRowDelegate.deviceId === chaftController.deviceId
                        canMessage: root.runtimeWorkReady
                        showRoleEditor: chaftController.hasRuntimeWorkspace
                            && root.canManageWorkspaceAccess()
                            && memberRowDelegate.deviceId !== chaftController.deviceId
                        canChangeRole: root.canChangeMemberRole(memberRowDelegate.modelData)
                        roleUnavailableReason: root.memberRoleUnavailableReason(memberRowDelegate.modelData)
                        showRemoveAction: chaftController.hasRuntimeWorkspace
                            && memberRowDelegate.deviceId !== chaftController.deviceId
                        canRemove: root.canRemoveMember(memberRowDelegate.modelData)
                        removeUnavailableReason: root.memberRemovalUnavailableReason(
                            memberRowDelegate.modelData)
                        onCopyDeviceRequested: function (deviceId) {
                            root.copyTextToClipboard(deviceId, "support code")
                        }
                        onMessageRequested: function (deviceId, displayLabel) {
                            root.startDirectMessage(deviceId, displayLabel)
                        }
                        onRoleChangeRequested: function (deviceId, role) {
                            root.confirmMemberRoleChange(
                                deviceId,
                                memberRowDelegate.displayLabel,
                                role)
                        }
                        onRemoveRequested: function (deviceId, displayLabel) {
                            root.confirmMemberRemoval(deviceId, displayLabel)
                        }
                    }
                }

                Button {
                    Layout.fillWidth: true
                    visible: false
                    text: "Load more"
                    enabled: root.runtimeWorkReady
                    onClicked: chaftController.loadMoreMembers()
                    ToolTip.visible: hovered
                    ToolTip.text: String(root.members.length) + " of "
                        + String(root.memberCount)
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.borderSubtle
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Text {
                        Layout.fillWidth: true
                        text: "Access changes"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeLg
                        font.weight: Font.DemiBold
                    }

                    Text {
                        text: String(root.keyPackageCount)
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.keyPackages.length === 0
                    text: "No access changes waiting"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    elide: Text.ElideRight
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(240, contentHeight)
                    visible: root.keyPackages.length > 0
                    clip: true
                    interactive: contentHeight > height
                    spacing: 6
                    model: root.keyPackages

                    delegate: KeyPackageRow {
                        id: keyPackageRowDelegate
                        required property var modelData

                        width: ListView.view.width
                        deviceId: String(keyPackageRowDelegate.modelData.deviceId || "")
                        keyPackageId: String(keyPackageRowDelegate.modelData.keyPackageId || "")
                        openMls: root.isOpenMlsKeyPackage(keyPackageRowDelegate.modelData)
                        runtimeReady: root.runtimeWorkReady
                        canManageAccess: root.canManageWorkspaceAccess()
                        accessUnavailableReason: root.workspaceAccessUnavailableReason()
                        privateChannelSelected: root.selectedChannelPrivate
                        selectedChannelId: root.selectedChannelKey
                        onWorkspaceMlsRequested: function (keyPackageId) {
                            chaftController.addOpenMlsWorkspaceGroupMember(keyPackageId)
                        }
                        onChannelMlsRequested: function (channelId, keyPackageId) {
                            chaftController.addOpenMlsChannelGroupMember(channelId, keyPackageId)
                        }
                    }
                }
            }
        }
    }
}
