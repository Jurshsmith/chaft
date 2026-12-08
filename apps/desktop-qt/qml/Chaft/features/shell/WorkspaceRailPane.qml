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

    Item {
        id: railBrandButton
        anchors.top: parent.top
        anchors.topMargin: 14
        anchors.horizontalCenter: parent.horizontalCenter
        width: 40
        height: 40
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: "Chaft workspace home"
        Accessible.onPressAction: {
            workspaceRailFlick.contentY = 0
            root.closeMainDestination(true)
        }
        Keys.onPressed: function (event) {
            if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter
                    || event.key === Qt.Key_Space) {
                workspaceRailFlick.contentY = 0
                root.closeMainDestination(true)
                event.accepted = true
            }
        }

        Rectangle {
            anchors.fill: parent
            radius: Tokens.radiusMd
            color: "transparent"
            border.width: railBrandButton.activeFocus ? 2 : 0
            border.color: Tokens.accent
        }

        BrandMark {
            anchors.fill: parent
        }

        MouseArea {
            id: brandMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                workspaceRailFlick.contentY = 0
                root.closeMainDestination(true)
            }
        }

        ToolTip.visible: brandMouse.containsMouse
        ToolTip.text: "Chaft"
    }

    Rectangle {
        id: railBrandDivider
        visible: root.workspaceRailItems.length > 0
        anchors.top: railBrandButton.bottom
        anchors.topMargin: 10
        anchors.horizontalCenter: parent.horizontalCenter
        width: 24
        height: 1
        color: Tokens.sidebarDivider
    }

    Flickable {
        id: workspaceRailFlick
        anchors.top: railBrandDivider.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: addWorkspaceButton.top
        anchors.topMargin: 10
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
                    onSelectedChanged: {
                        if (selected && workspaceRailFlick.height > 0) {
                            var itemTop = y
                            var itemBottom = y + height
                            if (itemTop < workspaceRailFlick.contentY) {
                                workspaceRailFlick.contentY = itemTop
                            } else if (itemBottom > workspaceRailFlick.contentY + workspaceRailFlick.height) {
                                workspaceRailFlick.contentY = itemBottom - workspaceRailFlick.height
                            }
                        }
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
        Accessible.name: "Workspaces"
        Accessible.description: "Switch workspaces, open requests, or restore access"
        enabled: root.runtimeAccessReady && !root.composerContextBusy
        onClicked: root.openAddWorkspaceChooser()
        ToolTip.visible: hovered
        ToolTip.text: "Workspaces"
        background: Rectangle {
            radius: addWorkspaceButton.hovered ? Tokens.radiusLg : Tokens.radiusMd
            color: addWorkspaceButton.hovered ? Tokens.railElevated : "transparent"
            border.width: addWorkspaceButton.visualFocus ? 2 : 1
            border.color: addWorkspaceButton.visualFocus
                ? Tokens.accent
                : (addWorkspaceButton.hovered ? Tokens.accentBorder : Tokens.sidebarDivider)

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
        width: 280
        height: Math.min(
            addWorkspaceColumn.implicitHeight + topPadding + bottomPadding,
            Math.max(180, root.height - Tokens.space4 * 2))
        padding: Tokens.space2
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        property bool showHiddenWorkspaces: false
        property bool showDeletedWorkspaces: false
        readonly property var deletedWorkspaces: (chaftController.workspaceSummaries || []).filter(function(workspace) {
            return root.workspaceStatus.workspaceIsDeleted(workspace.workspaceId)
        })
        readonly property var hiddenWorkspaces: {
            var hidden = Array.from(chaftController.hiddenWorkspaceIds || [])
            return (chaftController.workspaceSummaries || []).filter(function(workspace) {
                return !root.workspaceStatus.workspaceIsDeleted(workspace.workspaceId)
                    && hidden.indexOf(String(workspace.workspaceId || "")) >= 0
            })
        }

        function restoreWorkspaceInSwitcher(workspaceId) {
            if (!chaftController.setWorkspaceHidden(workspaceId, false)) {
                root.toastHost.show("warning", "Could not show this workspace. Try again.")
                return
            }
            Qt.callLater(focusRestoredWorkspace, workspaceId)
        }

        function focusRestoredWorkspace(workspaceId) {
            var index = root.workspaceRailItems.findIndex(function (workspace) {
                return workspace.workspaceId === workspaceId
            })
            var entry = index >= 0 ? switchWorkspaceEntries.itemAt(index) : null
            if (!entry) {
                return
            }
            var flickable = addWorkspaceScroll.contentItem
            if (flickable && flickable.contentY !== undefined) {
                var top = entry.mapToItem(addWorkspaceColumn, 0, 0).y
                if (top < flickable.contentY || top + entry.height > flickable.contentY + flickable.height) {
                    flickable.contentY = Math.max(0, top)
                }
            }
            entry.forceActiveFocus()
        }
        readonly property var recentConversations: (root.workspaceDeleted ? [] : root.channels || []).filter(function(room) {
            return Boolean(room.latestActivity) && !root.channelArchived(room)
        }).sort(function(left, right) {
            return Number(right.latestActivity.physicalMs || 0)
                - Number(left.latestActivity.physicalMs || 0)
        }).slice(0, 3)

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
                text: "Workspaces"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeLg
                font.weight: Font.Bold
                elide: Text.ElideRight
            }

            Repeater {
                id: switchWorkspaceEntries
                model: root.workspaceRailItems
                delegate: Button {
                    id: switchWorkspaceEntry
                    objectName: "workspaceSwitcherEntry"
                    required property var modelData
                    readonly property string workspaceId: String(modelData.workspaceId || "")
                    readonly property bool current: workspaceId === root.currentWorkspaceId()
                    Layout.fillWidth: true
                    checkable: true
                    checked: current
                    text: root.workspaceDisplayName(modelData)
                    Accessible.description: current ? "Current workspace" : "Switch to workspace"
                    onClicked: {
                        if (current || root.selectWorkspaceId(workspaceId)) {
                            addWorkspacePopup.close()
                            root.closeMainDestination(false)
                        }
                        checked = Qt.binding(function() { return switchWorkspaceEntry.current })
                    }
                }
            }

            Button {
                id: hiddenWorkspacesToggle
                objectName: "hiddenWorkspacesToggle"
                Layout.fillWidth: true
                visible: addWorkspacePopup.hiddenWorkspaces.length > 0
                flat: true
                text: "Hidden on this Mac (" + addWorkspacePopup.hiddenWorkspaces.length + ")"
                Accessible.description: addWorkspacePopup.showHiddenWorkspaces
                    ? "Collapse hidden workspaces" : "Show hidden workspaces"
                onClicked: addWorkspacePopup.showHiddenWorkspaces = !addWorkspacePopup.showHiddenWorkspaces
            }

            Repeater {
                model: addWorkspacePopup.showHiddenWorkspaces ? addWorkspacePopup.hiddenWorkspaces : []
                delegate: Button {
                    id: showWorkspaceEntry
                    objectName: "showHiddenWorkspace"
                    required property var modelData
                    readonly property string workspaceId: String(modelData.workspaceId || "")
                    readonly property string workspaceName: root.workspaceDisplayName(modelData)
                    Layout.fillWidth: true
                    flat: true
                    text: "Show " + workspaceName
                    Accessible.name: text + " in switcher"
                    onClicked: addWorkspacePopup.restoreWorkspaceInSwitcher(workspaceId)
                }
            }

            Button {
                objectName: "deletedWorkspacesToggle"
                Layout.fillWidth: true
                visible: addWorkspacePopup.deletedWorkspaces.length > 0
                flat: true
                text: "Deleted workspaces (" + addWorkspacePopup.deletedWorkspaces.length + ")"
                Accessible.description: addWorkspacePopup.showDeletedWorkspaces
                    ? "Collapse deleted workspaces" : "Show deleted workspaces"
                onClicked: addWorkspacePopup.showDeletedWorkspaces = !addWorkspacePopup.showDeletedWorkspaces
            }

            Repeater {
                model: addWorkspacePopup.showDeletedWorkspaces ? addWorkspacePopup.deletedWorkspaces : []
                delegate: ColumnLayout {
                    id: deletedWorkspaceRow
                    required property var modelData
                    readonly property string workspaceId: String(modelData.workspaceId || "")
                    property bool deliveryRunning: false
                    property string deliveryStatus: ""
                    Layout.fillWidth: true
                    Layout.leftMargin: Tokens.space2
                    spacing: Tokens.space1

                    Connections {
                        target: chaftController
                        function onWorkspaceClosureDeliveryStarted(workspaceId) {
                            if (workspaceId === deletedWorkspaceRow.workspaceId) {
                                deletedWorkspaceRow.deliveryRunning = true
                                deletedWorkspaceRow.deliveryStatus = "Trying saved peer addresses…"
                            }
                        }
                        function onWorkspaceClosureDeliveryFinished(workspaceId, attempted, contacted) {
                            if (workspaceId === deletedWorkspaceRow.workspaceId) {
                                deletedWorkspaceRow.deliveryRunning = false
                                deletedWorkspaceRow.deliveryStatus = attempted === 0
                                    ? "No saved routes for this workspace."
                                    : contacted === 0 ? "Sync couldn’t finish at any tried address. Try again later."
                                        : "Sync completed at " + contacted + " of " + attempted
                                            + " tried addresses."
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Text {
                            Layout.fillWidth: true
                            text: root.workspaceDisplayName(deletedWorkspaceRow.modelData)
                            textFormat: Text.PlainText
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeSm
                            elide: Text.ElideRight
                            Accessible.name: text + ", deleted"
                        }

                        Button {
                            flat: true
                            text: "Retry delivery"
                            enabled: !deletedWorkspaceRow.deliveryRunning
                            Accessible.description: "Try saved addresses for " + root.workspaceDisplayName(deletedWorkspaceRow.modelData)
                            onClicked: {
                                var workspaceId = deletedWorkspaceRow.workspaceId
                                if (!chaftController.retryWorkspaceClosureDelivery(
                                        workspaceId, root.workspaceClosurePeerEndpoints(workspaceId))) {
                                    deletedWorkspaceRow.deliveryStatus = "Delivery is unavailable right now."
                                }
                            }
                        }
                    }

                    Text {
                        Layout.fillWidth: true
                        text: deletedWorkspaceRow.deliveryStatus
                            ? deletedWorkspaceRow.deliveryStatus + (deletedWorkspaceRow.deliveryRunning
                                ? "" : " Delivery to every device is unconfirmed.")
                            : "Delivery to every device is unconfirmed."
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WordWrap
                        Accessible.role: Accessible.AlertMessage
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                visible: addWorkspacePopup.recentConversations.length > 0
                text: "Recent conversations"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
                Accessible.role: Accessible.Heading
            }

            Repeater {
                model: addWorkspacePopup.recentConversations
                delegate: Button {
                    id: recentConversation
                    objectName: "workspaceSwitcherRecentConversation"
                    required property var modelData
                    Layout.fillWidth: true
                    flat: true
                    text: root.channelDisplayName(modelData)
                    Accessible.description: root.channelIsDirectMessage(modelData)
                        ? "Open direct message in current workspace"
                        : "Open room in current workspace"
                    onClicked: {
                        if (root.selectChannelId(String(modelData.channelId || ""), true)) {
                            addWorkspacePopup.close()
                        }
                    }
                }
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
                        Layout.preferredWidth: 18
                        horizontalAlignment: Text.AlignHCenter
                        text: "⇄"
                        color: Tokens.accent
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.Bold
                    }

                    Text {
                        Layout.fillWidth: true
                        text: addWorkspaceJoinButton.text
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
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
                        Layout.preferredWidth: 18
                        horizontalAlignment: Text.AlignHCenter
                        text: "+"
                        color: Tokens.textOnAccent
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.Bold
                    }

                    Text {
                        Layout.fillWidth: true
                        text: addWorkspaceCreateButton.text
                        color: Tokens.textOnAccent
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                }
            }

            Button {
                objectName: "openWorkspaceRequestsButton"
                Layout.fillWidth: true
                text: root.visiblePendingAccessRequests.length > 0
                    ? "Workspace requests (" + root.visiblePendingAccessRequests.length + ")"
                    : "Workspace requests"
                onClicked: root.openWorkspaceRequests()
            }

            Button {
                objectName: "workspaceSwitcherBackupButton"
                Layout.fillWidth: true
                visible: root.hasWorkspaceContent
                text: "Backup & restore"
                onClicked: {
                    addWorkspacePopup.close()
                    root.openSettings("backup")
                }
            }

            Button {
                id: addWorkspaceRestoreButton
                Layout.fillWidth: true
                text: "Restore message keys"
                Accessible.name: text
                Accessible.description: "Import a saved message key backup"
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
                        Layout.preferredWidth: 18
                        horizontalAlignment: Text.AlignHCenter
                        text: "↺"
                        color: Tokens.accent
                        font.pixelSize: Tokens.fontSizeMd
                        font.weight: Font.Bold
                    }

                    Text {
                        Layout.fillWidth: true
                        text: addWorkspaceRestoreButton.text
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                visible: !chaftController.hasRuntimeWorkspace
                color: Tokens.borderSubtle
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
                        Layout.preferredWidth: 18
                        horizontalAlignment: Text.AlignHCenter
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
