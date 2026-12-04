import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: inspectorRoot
    required property var root
    Keys.onEscapePressed: function(event) {
        event.accepted = root.compactInspectorVisible
        if (event.accepted) {
            root.closeInspectorDetails()
        }
    }
    property alias inspectorColumn: inspectorColumn
    property alias inspectorPeopleSectionHeader: roomInfoPanel.peopleActionsSection
    property string activeSection: "room"

    readonly property bool hasSelectedMessage:
        inspectorRoot.root.timelineItemKey(inspectorRoot.root.inspectorItem).length > 0
            && inspectorRoot.root.inspectorItemKey.length > 0

    onHasSelectedMessageChanged: {
        if (hasSelectedMessage) {
            activeSection = "message"
        } else if (activeSection === "message") {
            activeSection = "room"
        }
    }

    function focusCloseButton() {
        closeButton.forceActiveFocus(Qt.TabFocusReason)
    }

    visible: inspectorRoot.root.inspectorVisible
    radius: inspectorRoot.root.compactInspectorVisible ? Tokens.radiusMd : 0
    color: Tokens.surfaceRaised
    border.width: 1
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
                y: 14 - inspectorRoot.root.inspectorSmokeScrollOffsetY
                width: Math.max(0, parent.width - 28)
                spacing: 12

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
                                text: inspectorRoot.root.selectedChannelDisplayName.length > 0
                                    ? (inspectorRoot.root.selectedChannelDirectMessage ? "@ " : "# ")
                                        + inspectorRoot.root.selectedChannelDisplayName
                                    : "Details"
                                color: Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeXl
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            Text {
                                Layout.fillWidth: true
                                text: inspectorRoot.root.workspaceSnapshot.name || "Chaft"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                            }

                            Text {
                                visible: inspectorRoot.root.selectedChannelTopic.length > 0
                                    && !inspectorRoot.root.selectedChannelDirectMessage
                                Layout.fillWidth: true
                                text: inspectorRoot.root.selectedChannelTopic
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                                maximumLineCount: 2
                                wrapMode: Text.WordWrap
                            }
                        }

                        Button {
                            visible: inspectorRoot.root.pinnedInspectorAvailable
                            text: chaftController.inspectorPinned ? "Unpin" : "Pin"
                            Layout.preferredWidth: 64
                            Accessible.name: chaftController.inspectorPinned
                                ? "Unpin inspector"
                                : "Pin inspector"
                            onClicked: chaftController.inspectorPinned = !chaftController.inspectorPinned
                        }

                        Button {
                            id: closeButton
                            objectName: "inspectorCloseButton"
                            visible: inspectorRoot.root.compactInspectorOpen
                                || inspectorRoot.root.inspectorItemKey.length > 0
                            text: "Close"
                            Layout.minimumWidth: implicitWidth
                            Accessible.name: inspectorRoot.root.pinnedInspectorAvailable
                                && inspectorRoot.root.inspectorItemKey.length > 0
                                ? "Close message details"
                                : "Close details panel"
                            onClicked: inspectorRoot.root.closeInspectorDetails()
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.space1

                        Button {
                            Layout.fillWidth: true
                            text: "Room"
                            selected: inspectorRoot.activeSection === "room"
                            Accessible.role: Accessible.PageTab
                            onClicked: inspectorRoot.activeSection = "room"
                        }

                        Button {
                            Layout.fillWidth: true
                            text: "Recent files"
                            selected: inspectorRoot.activeSection === "files"
                            Accessible.role: Accessible.PageTab
                            onClicked: inspectorRoot.activeSection = "files"
                        }

                        Button {
                            visible: inspectorRoot.hasSelectedMessage
                            Layout.fillWidth: true
                            text: "Thread"
                            selected: inspectorRoot.activeSection === "message"
                            Accessible.role: Accessible.PageTab
                            onClicked: inspectorRoot.activeSection = "message"
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Tokens.borderSubtle
                }

                RoomInfoPanel {
                    id: roomInfoPanel
                    visible: inspectorRoot.activeSection === "room"
                    root: inspectorRoot.root
                }

                ChannelMediaPanel {
                    Layout.fillWidth: true
                    visible: inspectorRoot.activeSection === "files"
                    recentAttachments: inspectorRoot.root.recentChannelAttachments
                    previewLimit: inspectorRoot.root.recentChannelAttachmentLimit
                    runtimeReady: inspectorRoot.root.runtimeWorkReady
                    attachmentFetchStatus: function(messageId, selector) {
                        return inspectorRoot.root.attachmentFetchState(messageId, selector)
                    }
                    supportsAttachmentPreview: function(attachment) {
                        return inspectorRoot.root.supportsAttachmentPreview(attachment)
                    }
                    onPreviewRequested: function(messageId, attachment) {
                        inspectorRoot.root.showAttachmentPreview(messageId, attachment)
                    }
                    onBrowseRequested: inspectorRoot.root.showRoomFiles()
                    onSaveRequested: function(messageId, attachment) {
                        inspectorRoot.root.openSaveAttachmentDialog(messageId, attachment)
                    }
                    onFetchRequested: function(messageId, attachment) {
                        inspectorRoot.root.fetchAttachment(messageId, attachment)
                    }
                    onCopyRequested: function(attachment) {
                        inspectorRoot.root.copyAttachmentSelector(attachment)
                    }
                    onJumpToMessageRequested: function(messageId) {
                        inspectorRoot.root.openTimelineMessageById(messageId)
                    }
                }

                MessageDetailsPanel {
                    visible: inspectorRoot.activeSection === "message"
                        && inspectorRoot.hasSelectedMessage
                    root: inspectorRoot.root
                    replyViewport: inspectorScroll.contentItem
                }
            }
        }
    }
}
