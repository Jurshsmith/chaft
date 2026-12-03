import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    required property var root
    property alias addWorkspacePopup: addWorkspacePopup

    Layout.fillHeight: true
    Layout.minimumWidth: root.workspaceRailWidth
    Layout.preferredWidth: root.workspaceRailWidth
    Layout.maximumWidth: root.workspaceRailWidth
    Layout.minimumHeight: 0
    clip: true
    color: Tokens.rail

    Rectangle {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        width: 1
        color: Tokens.sidebarDivider
        z: 2
    }

    Flickable {
        id: workspaceRailFlick
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: addWorkspaceButton.top
        anchors.topMargin: 14
        anchors.bottomMargin: 10
        clip: true
        contentWidth: width
        contentHeight: workspaceRailColumn.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {
            policy: ScrollBar.AsNeeded
        }

        Column {
            id: workspaceRailColumn
            x: Math.round((workspaceRailFlick.width - width) / 2)
            width: 40
            spacing: 10

            BrandMark {
                width: 40
                height: 40
            }

            Rectangle {
                visible: root.workspaceRailItems.length > 0
                anchors.horizontalCenter: parent.horizontalCenter
                width: 24
                height: 1
                color: Tokens.sidebarDivider
            }

            Repeater {
                model: root.workspaceRailItems
                delegate: WorkspaceRailItem {
                    id: workspaceRailDelegate
                    required property int index
                    required property var modelData

                    workspaceId: String(workspaceRailDelegate.modelData.workspaceId || "")
                    workspaceName: root.workspaceDisplayName(
                        workspaceRailDelegate.modelData)
                    initial: root.workspaceInitial(workspaceRailDelegate.modelData)
                    selected: String(workspaceRailDelegate.modelData.workspaceId || "") === chaftController.selectedWorkspaceId
                    actionable: root.runtimeAccessReady
                    unreadCount: root.workspaceRailUnreadCount(workspaceRailDelegate.modelData)
                    onActivated: function(workspaceId) {
                        root.selectWorkspaceId(workspaceId)
                    }
                }
            }
        }
    }

    Button {
        id: addWorkspaceButton
        objectName: "addWorkspaceButton"
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 14
        width: 40
        height: 40
        text: "+"
        Accessible.name: "Add workspace"
        Accessible.description: "Join, create, or import a decryption key kit"
        enabled: root.runtimeAccessReady && !root.composerContextBusy
        onClicked: root.openAddWorkspaceChooser()
        ToolTip.visible: hovered
        ToolTip.text: "Add workspace"
        background: Rectangle {
            radius: addWorkspaceButton.hovered ? Tokens.radiusLg : Tokens.radiusMd
            color: addWorkspaceButton.hovered ? Tokens.railElevated : "transparent"
            border.width: addWorkspaceButton.visualFocus ? 2 : 1
            border.color: addWorkspaceButton.visualFocus || addWorkspaceButton.hovered
                ? Tokens.accentBorder
                : Tokens.sidebarDivider

            Behavior on color {
                enabled: Tokens.motionEnabled
                ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
            }
            Behavior on border.color {
                enabled: Tokens.motionEnabled
                ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
            }
            Behavior on radius {
                enabled: Tokens.motionEnabled
                NumberAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
            }
        }
        contentItem: Text {
            text: addWorkspaceButton.text
            color: Tokens.railText
            font.pixelSize: Tokens.fontSizeXl
            font.weight: Font.DemiBold
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
    }

    Popup {
        id: addWorkspacePopup
        parent: addWorkspaceButton
        x: addWorkspaceButton.width + Tokens.space2
        y: Math.max(
            -addWorkspaceButton.y + Tokens.space2,
            Math.min(0, addWorkspaceButton.height - height))
        width: 252
        height: Math.min(
            addWorkspaceColumn.implicitHeight + topPadding + bottomPadding,
            Math.max(180, root.height - Tokens.space4 * 2))
        padding: Tokens.space2
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        background: Rectangle {
            radius: Tokens.radiusMd
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.borderSubtle
        }

        contentItem: ScrollView {
            id: addWorkspaceScroll
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

        ColumnLayout {
            id: addWorkspaceColumn
            width: addWorkspaceScroll.availableWidth
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: "Add workspace"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeLg
                font.weight: Font.Bold
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                visible: false
                text: chaftController.hasRuntimeWorkspace
                    ? "Join with an invite, request link, or access file; create another workspace; or import a decryption key kit."
                    : "Open an invite, request link, or access file; create a workspace; import a decryption key kit; or explore a demo."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Button {
                id: addWorkspaceJoinButton
                Layout.fillWidth: true
                text: "Join workspace"
                Accessible.name: text
                Accessible.description: "Open an invite, request link, or access file"
                onClicked: root.chooseWorkspaceEntry("join")

                background: Rectangle {
                    radius: Tokens.radiusSm
                    color: addWorkspaceJoinButton.hovered
                        ? Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                        : Tokens.surfaceBase
                    border.width: addWorkspaceJoinButton.visualFocus ? 2 : 1
                    border.color: addWorkspaceJoinButton.visualFocus ? Tokens.accent : Tokens.borderSubtle
                }

                contentItem: RowLayout {
                    spacing: Tokens.space2

                    Text {
                        text: "⇄"
                        color: Tokens.accent
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.Bold
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        Text {
                            Layout.fillWidth: true
                            text: addWorkspaceJoinButton.text
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: false
                            text: "Open an invite or access file"
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                            maximumLineCount: 2
                        }
                    }
                }
            }

            Button {
                id: addWorkspaceCreateButton
                Layout.fillWidth: true
                text: "Create workspace"
                Accessible.name: text
                Accessible.description: "Start a new workspace"
                onClicked: root.chooseWorkspaceEntry("create")

                background: Rectangle {
                    radius: Tokens.radiusSm
                    color: addWorkspaceCreateButton.hovered
                        ? Qt.lighter(Tokens.accent, 1.06)
                        : Tokens.accent
                    border.width: addWorkspaceCreateButton.visualFocus ? 2 : 1
                    border.color: Tokens.accent
                }

                contentItem: RowLayout {
                    spacing: Tokens.space2

                    Text {
                        text: "#"
                        color: Tokens.textOnAccent
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.Bold
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        Text {
                            Layout.fillWidth: true
                            text: addWorkspaceCreateButton.text
                            color: Tokens.textOnAccent
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: false
                            text: "Start a private space, then invite teammates any time"
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                            maximumLineCount: 2
                        }
                    }
                }
            }

            Button {
                id: addWorkspaceRestoreButton
                Layout.fillWidth: true
                text: "Import key kit"
                Accessible.name: text
                Accessible.description: "Import saved decryption keys"
                onClicked: root.chooseWorkspaceEntry("join", "restore")

                background: Rectangle {
                    radius: Tokens.radiusSm
                    color: addWorkspaceRestoreButton.hovered
                        ? Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                        : Tokens.surfaceBase
                    border.width: addWorkspaceRestoreButton.visualFocus ? 2 : 1
                    border.color: addWorkspaceRestoreButton.visualFocus ? Tokens.accent : Tokens.borderSubtle
                }

                contentItem: RowLayout {
                    spacing: Tokens.space2

                    Text {
                        text: "↺"
                        color: Tokens.accent
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.Bold
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        Text {
                            Layout.fillWidth: true
                            text: addWorkspaceRestoreButton.text
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: false
                            text: "Import keys; an unauthorized device still needs an invite"
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                            maximumLineCount: 2
                        }
                    }
                }
            }

            Button {
                id: addWorkspaceDemoButton
                Layout.fillWidth: true
                text: "Explore demo workspace"
                visible: !chaftController.hasRuntimeWorkspace
                enabled: !chaftController.hasRuntimeWorkspace
                Accessible.name: text
                Accessible.description: "Preview Chaft without saving or sharing anything"
                onClicked: root.chooseDemoWorkspace()

                background: Rectangle {
                    radius: Tokens.radiusSm
                    color: addWorkspaceDemoButton.hovered && addWorkspaceDemoButton.enabled
                        ? Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                        : Tokens.surfaceBase
                    border.width: addWorkspaceDemoButton.visualFocus ? 2 : 1
                    border.color: addWorkspaceDemoButton.visualFocus ? Tokens.accent : Tokens.borderSubtle
                }

                contentItem: RowLayout {
                    spacing: Tokens.space2

                    Text {
                        text: "▶"
                        color: addWorkspaceDemoButton.enabled ? Tokens.accent : Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.Bold
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        Text {
                            Layout.fillWidth: true
                            text: addWorkspaceDemoButton.text
                            color: addWorkspaceDemoButton.enabled ? Tokens.textStrong : Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: addWorkspaceDemoButton.enabled
                                ? "Explore a read-only sample workspace"
                                : "Available before opening a workspace"
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                            maximumLineCount: 2
                        }
                    }
                }
            }
        }
        }
    }
}
