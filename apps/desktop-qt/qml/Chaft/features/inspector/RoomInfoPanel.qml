import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: panel
    required property var root
    property alias peopleActionsSection: peopleActionsSection

    Layout.fillWidth: true
    spacing: Tokens.space3

    RowLayout {
        Layout.fillWidth: true
        spacing: Tokens.space2

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 58
            radius: Tokens.radiusSm
            color: Tokens.surfaceBase
            border.width: 1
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
                    text: String(panel.root.selectedChannelMemberCount)
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXl
                    font.weight: Font.DemiBold
                }
            }
        }

        Rectangle {
            visible: panel.root.selectedChannelIssueCount > 0
            Layout.fillWidth: true
            Layout.preferredHeight: 58
            radius: Tokens.radiusSm
            color: Tokens.warningSurface
            border.width: 1
            border.color: Tokens.warning

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 8
                spacing: 2

                Text {
                    text: "Needs review"
                    color: Tokens.warningText
                    font.pixelSize: Tokens.fontSizeXs
                }

                Text {
                    text: String(panel.root.selectedChannelIssueCount)
                    color: Tokens.warningText
                    font.pixelSize: Tokens.fontSizeXl
                    font.weight: Font.DemiBold
                }
            }
        }
    }

    Rectangle {
        visible: panel.root.selectedChannelPrivate
            && !panel.root.selectedChannelDirectMessage
        Layout.fillWidth: true
        implicitHeight: privateReadabilityLayout.implicitHeight + Tokens.space3 * 2
        radius: Tokens.radiusSm
        color: panel.root.selectedChannelLockedMessageCount > 0
            ? Tokens.warningSurface
            : (panel.root.selectedChannelLoadedMessageCount > 0
                ? Tokens.secureSurface
                : Tokens.surfaceBase)
        border.width: 1
        border.color: panel.root.selectedChannelLockedMessageCount > 0
            ? Tokens.warning
            : (panel.root.selectedChannelLoadedMessageCount > 0
                ? Tokens.secure
                : Tokens.borderSubtle)

        ColumnLayout {
            id: privateReadabilityLayout
            anchors.fill: parent
            anchors.margins: Tokens.space3
            spacing: Tokens.space1

            Text {
                Layout.fillWidth: true
                text: panel.root.privateRoomReadabilityTitle()
                color: panel.root.selectedChannelLockedMessageCount > 0
                    ? Tokens.warningText
                    : (panel.root.selectedChannelLoadedMessageCount > 0
                        ? Tokens.secure
                        : Tokens.textStrong)
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: panel.root.privateRoomReadabilityText()
                color: panel.root.selectedChannelLockedMessageCount > 0
                    ? Tokens.warningText
                    : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Flow {
                visible: panel.root.privateRoomHistoryRepairActionVisible()
                Layout.fillWidth: true
                Layout.topMargin: Tokens.space1
                spacing: Tokens.space2

                Button {
                    visible: panel.root.privateRoomHistoryRepairChangeAddressVisible()
                    text: "Change address"
                    onClicked: panel.root.focusPeerAddressField()
                }

                Button {
                    text: panel.root.privateRoomHistoryRepairActionLabel()
                    enabled: panel.root.privateRoomHistoryRepairActionEnabled()
                    onClicked: panel.root.handlePrivateRoomHistoryRepairAction()
                }
            }

            Text {
                visible: panel.root.privateRoomHistoryRepairFailedVisible()
                Layout.fillWidth: true
                text: panel.root.privateRoomHistoryRepairFailedText()
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Flow {
                visible: panel.root.privateRoomHistoryRepairFailedVisible()
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    text: "Message someone"
                    onClicked: panel.root.openPeopleAccessForPrivateRoomHelp()
                }

                Button {
                    text: "Copy help"
                    onClicked: panel.root.copyPrivateRoomHelpNote()
                }
            }
        }
    }

    ColumnLayout {
        visible: panel.root.selectedChannelPrivate
            && !panel.root.selectedChannelDirectMessage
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
            model: panel.root.channelAccessHistoryRows(
                2, panel.root.inspectorAccessHistoryExpanded)

            delegate: ColumnLayout {
                id: accessHistoryRow
                required property var modelData

                Layout.fillWidth: true
                spacing: 1

                Text {
                    Layout.fillWidth: true
                    text: String(accessHistoryRow.modelData.title || "")
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideRight
                }

                Text {
                    Layout.fillWidth: true
                    text: String(accessHistoryRow.modelData.detail || "")
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: panel.root.channelAccessHistoryActorText(accessHistoryRow.modelData)
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideRight
                }
            }
        }

        Button {
            visible: panel.root.selectedChannelAccessHistory.length > 2
            Layout.alignment: Qt.AlignLeft
            flat: true
            text: panel.root.channelAccessHistoryToggleText(
                2, panel.root.inspectorAccessHistoryExpanded)
            onClicked: panel.root.inspectorAccessHistoryExpanded =
                !panel.root.inspectorAccessHistoryExpanded
        }

        Text {
            visible: panel.root.selectedChannelAccessHistory.length === 0
            Layout.fillWidth: true
            text: "No access changes loaded here yet."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    ColumnLayout {
        id: peopleActionsSection
        Layout.fillWidth: true
        spacing: Tokens.space2

        Button {
            Layout.fillWidth: true
            text: "Manage people & invites"
            onClicked: panel.root.openPeopleAccess(false)
        }

        Button {
            Layout.fillWidth: true
            visible: panel.root.runtimeWorkReady
                && panel.root.selectedChannelKey.length > 0
                && !panel.root.selectedChannelDirectMessage
            text: panel.root.selectedChannelArchived ? "Restore room" : "Archive room"
            enabled: panel.root.selectedChannelCanArchive
            onClicked: panel.root.toggleSelectedChannelArchived()
        }

        Button {
            Layout.fillWidth: true
            visible: panel.root.selectedChannelCanLeave
            text: "Leave private room"
            onClicked: panel.root.confirmLeaveSelectedPrivateRoom()
        }
    }
}
