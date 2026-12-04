import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Popup {
    id: popup
    required property var root
    property Item anchorTarget: null
    property string viewMode: "details"
    property string savingWorkspaceId: ""
    property string savingChannelId: ""
    property string saveError: ""
    readonly property bool saving: savingChannelId.length > 0

    parent: popup.anchorTarget ? popup.anchorTarget : Overlay.overlay
    y: popup.anchorTarget ? popup.anchorTarget.height + 4 : Math.max(16, Math.round((parent.height - height) / 2))
    x: popup.anchorTarget ? popup.anchorTarget.width - width : Math.round((parent.width - width) / 2)
    width: Math.min(380, popup.root.width - 48)
    height: Math.min(
        channelDetailsContent.implicitHeight + topPadding + bottomPadding,
        Math.max(240, popup.root.height - 96))
    padding: Tokens.space3
    modal: true
    focus: true
    closePolicy: saving ? Popup.NoAutoClose : Popup.CloseOnEscape

    onOpened: {
        popup.viewMode = popup.root.selectedChannelPrivate
            && popup.root.channelAccessToolsOpen
            ? "access"
            : "details"
        channelDetailsNameField.text = popup.root.selectedChannelDisplayName
        channelDetailsTopicField.text = popup.root.selectedChannelTopic
        if (popup.viewMode === "details") {
            channelDetailsNameField.forceActiveFocus()
        } else {
            channelAccessModeButton.forceActiveFocus()
        }
    }

    onClosed: {
        savingWorkspaceId = ""
        savingChannelId = ""
        saveError = ""
        channelDetailsNameField.text = ""
        channelDetailsTopicField.text = ""
        popup.root.channelAccessToolsOpen = false
        popup.viewMode = "details"
    }

    function saveFromForm() {
        if (popup.saving || !popup.root.runtimeWorkReady) {
            return
        }
        var nextName = channelDetailsNameField.text.trim()
        var nextTopic = channelDetailsTopicField.text.trim()
        if (nextName.length === 0) {
            return
        }
        if (nextName === popup.root.selectedChannelDisplayName
                && nextTopic === popup.root.selectedChannelTopic) {
            popup.close()
            return
        }
        var channelId = popup.root.selectedChannelKey
        popup.saveError = ""
        if (chaftController.updateChannelDetails(channelId, nextName, nextTopic)) {
            popup.savingWorkspaceId = popup.root.currentWorkspaceId()
            popup.savingChannelId = channelId
        } else {
            popup.saveError = String(chaftController.syncStatus || "Could not save room details. Try again.")
        }
    }

    Connections {
        target: chaftController
        function onChannelWriteFinished(operation, workspaceId, channelId, success, message) {
            if (operation !== "details" || workspaceId !== popup.savingWorkspaceId
                    || channelId !== popup.savingChannelId) {
                return
            }
            popup.savingWorkspaceId = ""
            popup.savingChannelId = ""
            if (success) {
                popup.close()
            } else {
                popup.saveError = String(message || "Could not save room details. Try again.")
            }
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
                text: popup.root.selectedChannelDirectMessage ? "Conversation details" : "Room details"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
            }

            RowLayout {
                Layout.fillWidth: true
                visible: popup.root.selectedChannelPrivate
                    && !popup.root.selectedChannelDirectMessage
                spacing: Tokens.space1

                Button {
                    Layout.fillWidth: true
                    text: "Details"
                    checkable: true
                    checked: popup.viewMode === "details"
                    onClicked: popup.viewMode = "details"
                }

                Button {
                    id: channelAccessModeButton
                    Layout.fillWidth: true
                    text: "Access & security"
                    checkable: true
                    checked: popup.viewMode === "access"
                    onClicked: popup.viewMode = "access"
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: popup.viewMode === "details"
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
                    objectName: "roomDetailsNameField"
                    Layout.fillWidth: true
                    enabled: !popup.saving
                    placeholderText: "Room name"
                    placeholderTextColor: Tokens.textMuted
                    color: Tokens.textStrong
                    selectByMouse: true
                    Accessible.name: "Room name"
                    onAccepted: popup.saveFromForm()
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: popup.viewMode === "details"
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
                    objectName: "roomDetailsTopicField"
                    Layout.fillWidth: true
                    enabled: !popup.saving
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
                visible: popup.root.selectedChannelPrivate
                    && !popup.root.selectedChannelDirectMessage
                    && popup.viewMode === "access"
                Layout.fillWidth: true
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: popup.root.selectedChannelPeopleSummary()
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: "People with access"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4

                    Repeater {
                        model: popup.root.selectedChannelAccessMembers

                        delegate: RowLayout {
                            id: channelAccessMemberRow
                            required property var modelData

                            Layout.fillWidth: true
                            Layout.minimumHeight: 32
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
                                visible: popup.root.canManageWorkspaceAccess()
                                    && String(channelAccessMemberRow.modelData.deviceId || "") !== String(chaftController.deviceId || "")
                                text: "Remove"
                                Layout.preferredWidth: 74
                                enabled: popup.root.runtimeWorkReady
                                    && popup.root.selectedChannelKey.length > 0
                                onClicked: popup.root.confirmRevokeSelectedChannelMember(
                                    channelAccessMemberRow.modelData.deviceId,
                                    channelAccessMemberRow.modelData.displayLabel)
                                ToolTip.visible: hovered
                                ToolTip.text: "Remove private-room access"
                            }
                        }
                    }
                }

                RowLayout {
                    visible: popup.root.canManageWorkspaceAccess()
                        && popup.root.selectedChannelGrantCandidates.length > 0
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    ComboBox {
                        id: channelAccessGrantCombo
                        Layout.fillWidth: true
                        model: popup.root.selectedChannelGrantCandidates
                        textRole: "grantDisplayLabel"
                        enabled: popup.root.runtimeWorkReady
                        readonly property var selectedCandidate:
                            currentIndex >= 0
                                ? (popup.root.selectedChannelGrantCandidates[currentIndex] || ({}))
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
                        enabled: popup.root.runtimeWorkReady
                            && channelAccessGrantCombo.currentIndex >= 0
                        onClicked: popup.root.grantSelectedPrivateRoomAccess(channelAccessGrantCombo)
                        ToolTip.visible: hovered && !enabled
                        ToolTip.text: "Choose a person first"
                    }
                }

                Text {
                    visible: popup.root.canManageWorkspaceAccess()
                        && popup.root.selectedChannelGrantCandidates.length === 0
                    Layout.fillWidth: true
                    text: popup.root.memberCount > popup.root.members.length
                        ? "Load more people to add someone else."
                        : "Everyone shown here already has access."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Button {
                    visible: popup.root.canManageWorkspaceAccess()
                        && popup.root.memberCount > popup.root.members.length
                    Layout.fillWidth: true
                    text: "Load more people"
                    enabled: popup.root.runtimeWorkReady
                    onClicked: chaftController.loadMoreMembers()
                }

                Text {
                    visible: !popup.root.canManageWorkspaceAccess()
                    Layout.fillWidth: true
                    text: popup.root.workspaceAccessUnavailableReason()
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.borderSubtle
                }

                Button {
                    Layout.alignment: Qt.AlignLeft
                    flat: true
                    text: (popup.root.channelAccessToolsOpen ? "▾ " : "▸ ")
                        + "History & key refresh"
                    onClicked: popup.root.channelAccessToolsOpen = !popup.root.channelAccessToolsOpen
                }

                ColumnLayout {
                    visible: popup.root.channelAccessToolsOpen
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: privateRoomReadabilityLayout.implicitHeight + Tokens.space3 * 2
                        radius: Tokens.radiusSm
                        color: popup.root.selectedChannelLockedMessageCount > 0
                            ? Tokens.warningSurface
                            : (popup.root.selectedChannelLoadedMessageCount > 0
                                ? Tokens.secureSurface
                                : Tokens.surfaceBase)
                        border.width: 1
                        border.color: popup.root.selectedChannelLockedMessageCount > 0
                            ? Tokens.warning
                            : (popup.root.selectedChannelLoadedMessageCount > 0
                                ? Tokens.secure
                                : Tokens.borderSubtle)

                        ColumnLayout {
                            id: privateRoomReadabilityLayout
                            anchors.fill: parent
                            anchors.margins: Tokens.space3
                            spacing: Tokens.space1

                            Text {
                                Layout.fillWidth: true
                                text: popup.root.privateRoomReadabilityTitle()
                                color: popup.root.selectedChannelLockedMessageCount > 0
                                    ? Tokens.warningText
                                    : (popup.root.selectedChannelLoadedMessageCount > 0
                                        ? Tokens.secure
                                        : Tokens.textStrong)
                                font.pixelSize: Tokens.fontSizeXs
                                font.weight: Font.DemiBold
                                wrapMode: Text.WordWrap
                            }

                            Text {
                                Layout.fillWidth: true
                                text: popup.root.privateRoomReadabilityText()
                                color: popup.root.selectedChannelLockedMessageCount > 0
                                    ? Tokens.warningText
                                    : Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }

                            RowLayout {
                                visible: popup.root.privateRoomHistoryRepairActionVisible()
                                Layout.alignment: Qt.AlignRight
                                Layout.topMargin: Tokens.space1
                                spacing: Tokens.space2

                                Button {
                                    visible: popup.root.privateRoomHistoryRepairChangeAddressVisible()
                                    text: "Change address"
                                    Accessible.name: "Change teammate address for private room history"
                                    onClicked: popup.root.focusPeerAddressField()
                                }

                                Button {
                                    text: popup.root.privateRoomHistoryRepairActionLabel()
                                    enabled: popup.root.privateRoomHistoryRepairActionEnabled()
                                    Accessible.name: text + " for private room history"
                                    onClicked: popup.root.handlePrivateRoomHistoryRepairAction()
                                }
                            }

                            Text {
                                visible: popup.root.privateRoomHistoryRepairFailedVisible()
                                Layout.fillWidth: true
                                text: popup.root.privateRoomHistoryRepairFailedText()
                                color: Tokens.warningText
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }

                            RowLayout {
                                visible: popup.root.privateRoomHistoryRepairFailedVisible()
                                Layout.alignment: Qt.AlignRight
                                spacing: Tokens.space2

                                Button {
                                    text: "Message someone"
                                    onClicked: popup.root.openPeopleAccessForPrivateRoomHelp()
                                }

                                Button {
                                    text: "Copy help"
                                    onClicked: popup.root.copyPrivateRoomHelpNote()
                                }
                            }
                        }
                    }

                    RowLayout {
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
                                text: popup.root.privateRoomKeyRefreshText()
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }
                        }

                        Button {
                            text: "Protect"
                            Layout.preferredWidth: 82
                            enabled: popup.root.selectedChannelCanRefreshKey
                            Accessible.name: "Protect new private-room messages"
                            onClicked: popup.root.confirmRefreshSelectedPrivateRoomKey()
                        }
                    }

                    Repeater {
                        model: popup.root.channelAccessHistoryRows(
                            3, popup.root.channelAccessHistoryExpanded)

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
                                text: popup.root.channelAccessHistoryActorText(channelAccessHistoryRow.modelData)
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                            }
                        }
                    }

                    Button {
                        flat: true
                        visible: popup.root.channelAccessHistoryToggleText(
                            3, popup.root.channelAccessHistoryExpanded).length > 0
                        text: popup.root.channelAccessHistoryToggleText(
                            3, popup.root.channelAccessHistoryExpanded)
                        onClicked: popup.root.channelAccessHistoryExpanded = !popup.root.channelAccessHistoryExpanded
                    }
                }
            }

            RowLayout {
                visible: !popup.root.selectedChannelDirectMessage
                    && popup.viewMode === "details"
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    text: popup.root.selectedChannelArchived ? "Restore room" : "Archive room"
                    flat: true
                    enabled: popup.root.selectedChannelCanArchive
                    onClicked: {
                        if (popup.root.toggleSelectedChannelArchived()) {
                            popup.close()
                        }
                    }
                }

                Button {
                    visible: popup.root.selectedChannelCanLeave
                    text: "Leave room"
                    flat: true
                    onClicked: {
                        popup.close()
                        popup.root.confirmLeaveSelectedPrivateRoom()
                    }
                }

                Item {
                    Layout.fillWidth: true
                }
            }

            Text {
                Layout.fillWidth: true
                visible: popup.saveError.length > 0
                text: popup.saveError
                textFormat: Text.PlainText
                color: Tokens.dangerText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Item {
                    Layout.fillWidth: true
                }

                Button {
                    text: popup.viewMode === "details" ? "Cancel" : "Close"
                    Layout.preferredWidth: 72
                    enabled: !popup.saving
                    onClicked: popup.close()
                }

                Button {
                    visible: popup.viewMode === "details"
                    highlighted: true
                    text: popup.saving ? "Saving…" : "Save"
                    Layout.preferredWidth: 72
                    enabled: !popup.saving && channelDetailsNameField.text.trim().length > 0
                    onClicked: popup.saveFromForm()
                }
            }
        }
    }
}
