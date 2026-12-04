import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Item {
    id: root

    property var app
    property string destination: "settings"
    property string category: "profile"
    property alias approvalInviteModeEnabled: setupPanel.approvalInviteModeEnabled
    property alias invitePeopleDialog: setupPanel.invitePeopleDialog
    property alias reviewAccessRequestDialog: setupPanel.reviewAccessRequestDialog
    readonly property bool settingsDestination: destination === "settings"
    readonly property bool wideNavigation: width >= 860
    readonly property bool hasDevice: chaftController.deviceId.length > 0
    readonly property bool hasWorkspace: chaftController.hasRuntimeWorkspace
    readonly property var personalCategories: [
        { id: "profile", label: "Profile" },
        { id: "preferences", label: "Preferences" }
    ]
    readonly property var workspaceCategories: [
        { id: "workspace", label: "General" },
        { id: "devices", label: "Devices & keys" },
        { id: "backup", label: "Backup" },
        { id: "data", label: "Data & portability" },
        { id: "advanced", label: "Advanced" }
    ]
    readonly property var availableCategories: root.hasWorkspace
        ? root.personalCategories.concat(root.workspaceCategories)
        : (root.hasDevice
            ? root.personalCategories.concat([{ id: "backup", label: "Backup" }])
            : [
                { id: "preferences", label: "Preferences" },
                { id: "backup", label: "Backup" }
            ])

    signal closeRequested
    signal categoryRequested(string categoryId)
    signal peopleAccessRequested(bool focusInvite)

    function categoryIndex(categoryId) {
        for (var i = 0; i < root.availableCategories.length; i += 1) {
            if (root.availableCategories[i].id === categoryId) {
                return i
            }
        }
        return 0
    }

    function openMessageKeyBackup() {
        return setupPanel.startAddAnotherDeviceFlow()
    }

    function focusHeading() {
        settingsHeading.forceActiveFocus()
    }

    function startPendingWorkspaceInviteReplacement(inviteId) {
        return setupPanel.startPendingWorkspaceInviteReplacement(inviteId)
    }

    function discardSecureInviteResponse() {
        return setupPanel.discardSecureInviteResponse()
    }

    function openPeopleAccessSection() {
        setupPanel.openPeopleAccessSection()
    }

    function findWorkspaceDevice(deviceId) {
        setupPanel.peopleAccessSection.findDevice(deviceId)
    }

    function openAccessRequestsSection() {
        setupPanel.openAccessRequestsSection()
    }

    function reviewIncomingAccessRequest(text) {
        if (!setupPanel.applyJoinRequestText(text) || !root.app.openPeopleAccess(false)) {
            return false
        }
        Qt.callLater(setupPanel.openAccessRequestsSection)
        return true
    }

    function openFirstWaitingJoinRequestReview() {
        return setupPanel.openFirstWaitingJoinRequestReview()
    }

    function openInvitationsSection() {
        setupPanel.openInvitationsSection()
    }

    function focusInviteForm() {
        setupPanel.focusInviteForm()
    }

    function openProfileAvatarPicker() {
        setupPanel.openProfileAvatarPicker()
    }

    Rectangle {
        anchors.fill: parent
        color: Tokens.surfaceBase

        Rectangle {
            id: pageHeader
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: 64
            color: Tokens.surfaceBase

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Tokens.space4
                anchors.rightMargin: Tokens.space3
                spacing: Tokens.space3

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1

                    Text {
                        id: settingsHeading
                        objectName: "settingsHeading"
                        Layout.fillWidth: true
                        text: root.settingsDestination ? "Settings" : "People & Access"
                        Accessible.role: Accessible.Heading
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXl
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                    }

                    Text {
                        visible: !root.settingsDestination
                            && root.app
                            && String(root.app.workspaceSnapshot.name || "").length > 0
                        Layout.fillWidth: true
                        text: root.app ? String(root.app.workspaceSnapshot.name || "") : ""
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
                    }
                }

                Button {
                    flat: true
                    readonly property string backLabel: root.app.demoTourActive
                        ? "Back to demo"
                        : root.app.hasWorkspaceContent ? "Back to chat" : "Back to start"
                    text: "← " + backLabel
                    implicitHeight: 34
                    Accessible.name: root.settingsDestination
                        ? backLabel + " from settings"
                        : "Back to chat from People & Access"
                    onClicked: root.closeRequested()
                    ToolTip.visible: hovered
                    ToolTip.text: backLabel + " (Esc)"
                }
            }

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: Tokens.hairlineBorder
            }
        }

        RowLayout {
            anchors.top: pageHeader.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            spacing: 0

            Rectangle {
                visible: root.settingsDestination && root.wideNavigation
                Layout.fillHeight: true
                Layout.preferredWidth: visible ? 200 : 0
                color: Tokens.surfaceBase

                ColumnLayout {
                    anchors.top: parent.top
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.margins: Tokens.space3
                    spacing: 3

                    Repeater {
                        model: root.availableCategories

                        delegate: ColumnLayout {
                            id: categoryGroup
                            required property var modelData
                            required property int index
                            readonly property bool isWorkspaceFirst: root.hasWorkspace
                                ? String(categoryGroup.modelData.id || "") === "workspace"
                                : String(categoryGroup.modelData.id || "") === "backup"

                            Layout.fillWidth: true
                            Layout.topMargin: categoryGroup.isWorkspaceFirst
                                ? Tokens.space4
                                : 0
                            spacing: Tokens.space1

                            Text {
                                Layout.fillWidth: true
                                Layout.leftMargin: Tokens.space2
                                Layout.bottomMargin: 2
                                visible: categoryGroup.index === 0
                                    || categoryGroup.isWorkspaceFirst
                                text: categoryGroup.isWorkspaceFirst
                                    ? "Workspace"
                                    : "Personal"
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                font.weight: Font.DemiBold
                                font.capitalization: Font.AllUppercase
                                font.letterSpacing: 0.7
                            }

                            Button {
                                id: categoryButton
                                readonly property bool isCurrentCategory:
                                    root.category === String(categoryGroup.modelData.id || "")
                                Layout.fillWidth: true
                                implicitHeight: 36
                                checkable: false
                                text: String(categoryGroup.modelData.label || "")
                                Accessible.name: text + " settings"
                                Accessible.description: categoryButton.isCurrentCategory
                                    ? "Current settings category"
                                    : "Open settings category"
                                onClicked: root.categoryRequested(
                                    String(categoryGroup.modelData.id || ""))

                                background: Rectangle {
                                    radius: Tokens.radiusMd
                                    color: categoryButton.isCurrentCategory
                                        ? Tokens.accentSoft
                                        : categoryButton.hovered
                                            ? Tokens.hoverWash
                                            : "transparent"
                                    border.width: categoryButton.visualFocus ? 2 : 0
                                    border.color: Tokens.accent

                                    Behavior on color {
                                        enabled: Tokens.motionEnabled
                                        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
                                    }

                                    Rectangle {
                                        visible: categoryButton.isCurrentCategory
                                        anchors.left: parent.left
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: 3
                                        height: 18
                                        radius: 2
                                        color: Tokens.accent
                                    }
                                }

                                contentItem: Text {
                                    leftPadding: 4
                                    text: categoryButton.text
                                    color: categoryButton.isCurrentCategory
                                        ? Tokens.textStrong
                                        : (categoryButton.enabled
                                            ? Tokens.textMuted
                                            : Tokens.textMuted)
                                    font.pixelSize: Tokens.fontSizeSm
                                    font.weight: categoryButton.isCurrentCategory ? Font.DemiBold : Font.Medium
                                    horizontalAlignment: Text.AlignLeft
                                    verticalAlignment: Text.AlignVCenter
                                    elide: Text.ElideRight
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    anchors.top: parent.top
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    width: 1
                    color: Tokens.hairlineBorder
                }
            }

            Item {
                id: pageContent
                Layout.fillWidth: true
                Layout.fillHeight: true

                ComboBox {
                    id: compactCategorySelector
                    visible: root.settingsDestination && !root.wideNavigation
                    anchors.top: parent.top
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.topMargin: Tokens.space3
                    anchors.leftMargin: Tokens.space4
                    anchors.rightMargin: Tokens.space4
                    model: root.availableCategories
                    textRole: "label"
                    Accessible.name: "Settings category"
                    onActivated: function(index) {
                        var row = root.availableCategories[index] || ({})
                        root.categoryRequested(String(row.id || "profile"))
                    }
                }

                Binding {
                    target: compactCategorySelector
                    property: "currentIndex"
                    value: root.categoryIndex(root.category)
                }

                SetupPanel {
                    id: setupPanel
                    app: root.app
                    category: root.settingsDestination ? root.category : "people"
                    visible: !root.settingsDestination || root.category !== "data"
                    anchors.top: compactCategorySelector.visible
                        ? compactCategorySelector.bottom
                        : parent.top
                    anchors.bottom: parent.bottom
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.topMargin: compactCategorySelector.visible
                        ? Tokens.space3
                        : Tokens.space4
                    anchors.bottomMargin: Tokens.space4
                    width: Math.max(0, Math.min(
                        parent.width - Tokens.space4 * 2,
                        root.settingsDestination ? 840 : 920))
                    onCategoryRequested: function(categoryId) {
                        if (categoryId === "people") {
                            root.peopleAccessRequested(false)
                        } else {
                            root.categoryRequested(categoryId)
                        }
                    }
                }

                DataPortabilityPanel {
                    id: dataPortabilityPanel
                    visible: root.settingsDestination && root.category === "data"
                    controller: chaftController
                    workspaceName: root.app
                        ? String(root.app.workspaceSnapshot.name || "")
                        : ""
                    anchors.top: compactCategorySelector.visible
                        ? compactCategorySelector.bottom
                        : parent.top
                    anchors.bottom: parent.bottom
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.topMargin: compactCategorySelector.visible
                        ? Tokens.space3
                        : Tokens.space4
                    anchors.bottomMargin: Tokens.space4
                    width: Math.max(0, Math.min(
                        parent.width - Tokens.space4 * 2, 840))
                }
            }
        }
    }
}
