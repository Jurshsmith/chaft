import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Chaft

// First-run hero for the no-workspace state, plus the read-only raw-store
// variant. All colors flow from Tokens so the surface follows every theme;
// actions reuse the existing workspace entry flow on the App root.
Item {
    id: root
    objectName: "workspaceWelcome"
    property var app
    property bool appearanceOptionsOpen: false

    readonly property bool rawStoreMode: chaftController.rawEventStoreMode
    readonly property bool needsUnlock: chaftController.runtimeLocked
        || chaftController.runtimeUnlockRequired
    readonly property var pendingAccessRequests: root.app ? root.app.pendingAccessRequests : []
    readonly property var curatedThemeIds: [
        "chaft-signal",
        "chaft-canvas",
        "midnight-relay",
        "terminal-phosphor",
        "sakura-morning"
    ]

    PeerMeshBackdrop {
        anchors.fill: parent
    }

    Flickable {
        id: contentFlick
        anchors.fill: parent
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        contentWidth: width
        contentHeight: Math.max(height, onboardingContent.y + onboardingContent.implicitHeight + Tokens.space3 * 2)

        ScrollBar.vertical: ScrollBar {
            policy: contentFlick.contentHeight > contentFlick.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
        }

        ColumnLayout {
            id: onboardingContent
            x: Math.round((contentFlick.width - width) / 2)
            y: Math.max(Tokens.space3, Math.round((contentFlick.height - implicitHeight) / 2))
            width: Math.min(720, Math.max(300, contentFlick.width - 96))
            spacing: Tokens.space3

            BrandMark {
                Layout.preferredWidth: 56
                Layout.preferredHeight: 56
                Layout.bottomMargin: Tokens.space1
                Accessible.ignored: true
            }

            Text {
                Layout.fillWidth: true
                text: root.rawStoreMode
                    ? "Viewing read-only history"
                    : "Start with a workspace"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeDisplay
                font.weight: Font.Bold
                lineHeight: 1.05
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                Layout.maximumWidth: 560
                text: root.rawStoreMode
                    ? "Choose a workspace folder to unlock the full app."
                    : "Messages sync directly between devices when teammates are reachable."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeMd
                lineHeight: 1.25
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                visible: root.needsUnlock && !root.rawStoreMode
                spacing: Tokens.space3

                Text {
                    Layout.fillWidth: true
                    text: "Unlock this device to create or join a workspace."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Button {
                    text: "Unlock"
                    onClicked: {
                        root.app.runtimeUnlockDismissed = false
                        chaftController.requestRuntimeUnlock()
                    }
                }
            }

            OnboardingActionCard {
                Layout.fillWidth: true
                Layout.topMargin: Tokens.space2
                visible: root.rawStoreMode
                primary: true
                glyph: "⌘"
                title: "Choose workspace folder"
                body: "Select a workspace folder to unlock messaging, sync, and invites."
                actionable: true
                onActivated: rawStoreFolderDialog.open()
            }

            FolderDialog {
                id: rawStoreFolderDialog
                title: "Choose workspace folder"
                onAccepted: {
                    var path = root.app
                        ? root.app.localPathFromUrl(rawStoreFolderDialog.selectedFolder)
                        : rawStoreFolderDialog.selectedFolder.toString()
                    if (path.length > 0) {
                        chaftController.switchRuntimeDirAndRestart(path)
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: Tokens.space3
                visible: !root.rawStoreMode && root.pendingAccessRequests.length > 0
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: "Pending access"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Repeater {
                    model: root.pendingAccessRequests

                    delegate: Rectangle {
                        id: pendingRequestCard
                        required property var modelData
                        readonly property bool secureClaim: String(
                            modelData.sourceType || "").trim() === "invite_claim"

                        Layout.fillWidth: true
                        implicitHeight: pendingRequestContent.implicitHeight + Tokens.space3 * 2
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceRaised
                        border.width: 1
                        border.color: Tokens.borderSubtle

                        ColumnLayout {
                            id: pendingRequestContent
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.margins: Tokens.space3
                            spacing: Tokens.space2

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.space2

                                Rectangle {
                                    Layout.preferredWidth: Math.max(66, statusBadgeText.implicitWidth + Tokens.space3 * 2)
                                    Layout.preferredHeight: Math.max(26, statusBadgeText.implicitHeight + Tokens.space1 * 2)
                                    radius: Tokens.radiusSm
                                    color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.18)
                                    border.width: 1
                                    border.color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.5)

                                    Text {
                                        id: statusBadgeText
                                        anchors.centerIn: parent
                                        text: pendingRequestCard.modelData.statusBadgeLabel
                                        color: Tokens.textStrong
                                        font.pixelSize: Tokens.fontSizeXs
                                        font.weight: Font.DemiBold
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1

                                    Text {
                                        Layout.fillWidth: true
                                        text: pendingRequestCard.modelData.statusTitle
                                        color: Tokens.textStrong
                                        font.pixelSize: Tokens.fontSizeSm
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: pendingRequestCard.modelData.statusMessage
                                        color: Tokens.textMuted
                                        font.pixelSize: Tokens.fontSizeXs
                                        wrapMode: Text.WordWrap
                                    }
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: String(pendingRequestCard.modelData.error || "").length > 0
                                text: String(pendingRequestCard.modelData.error || "")
                                color: Tokens.warningText
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }

                            Text {
                                Layout.fillWidth: true
                                text: pendingRequestCard.modelData.workspaceLabel
                                    + " · " + pendingRequestCard.modelData.displayLabel
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                elide: Text.ElideRight
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.space2

                                Button {
                                    visible: pendingRequestCard.modelData.canOpenInvite
                                        || pendingRequestCard.modelData.canCheckResponse
                                        || pendingRequestCard.modelData.canSendDirect
                                        || pendingRequestCard.modelData.canShareRequest
                                    text: pendingRequestCard.modelData.status === "approved"
                                        && pendingRequestCard.modelData.canOpenInvite
                                        ? (pendingRequestCard.secureClaim
                                            ? "Open access"
                                            : "Open invite")
                                        : ((pendingRequestCard.modelData.status === "sent"
                                                || pendingRequestCard.modelData.status === "sent_unpersisted"
                                                || pendingRequestCard.modelData.status === "unverified_response")
                                            && pendingRequestCard.modelData.canCheckResponse
                                            ? (chaftController.accessEnvelopePullInFlight
                                                ? "Checking..."
                                                : (pendingRequestCard.modelData.status === "unverified_response"
                                                        || pendingRequestCard.modelData.status === "sent_unpersisted"
                                                    ? "Check again"
                                                    : (pendingRequestCard.secureClaim
                                                        ? "Check for access"
                                                        : "Check for approval")))
                                            : (pendingRequestCard.modelData.status === "sending"
                                                ? "Sending..."
                                                : (pendingRequestCard.modelData.status === "send_failed"
                                                    ? "Try again"
                                                    : (pendingRequestCard.modelData.canSendDirect
                                                        ? "Send now"
                                                        : (pendingRequestCard.modelData.canShareRequest
                                                            ? (pendingRequestCard.secureClaim
                                                                ? "Copy join request"
                                                                : "Copy request link")
                                                            : "Open invite")))))
                                    enabled: !chaftController.joinRequestSubmitInFlight
                                        && !chaftController.accessEnvelopePullInFlight
                                        && pendingRequestCard.modelData.status !== "sending"
                                    onClicked: {
                                        if (pendingRequestCard.modelData.status === "approved"
                                                && pendingRequestCard.modelData.canOpenInvite) {
                                            root.app.openWorkspaceEntry("join")
                                        } else if ((pendingRequestCard.modelData.status === "sent"
                                                    || pendingRequestCard.modelData.status === "sent_unpersisted"
                                                    || pendingRequestCard.modelData.status === "unverified_response")
                                                && pendingRequestCard.modelData.canCheckResponse) {
                                            root.app.checkPendingAccessRequestResponse(
                                                pendingRequestCard.modelData)
                                        } else if (pendingRequestCard.modelData.canSendDirect) {
                                            root.app.sendPendingAccessRequest(
                                                pendingRequestCard.modelData)
                                        } else if (pendingRequestCard.modelData.canShareRequest) {
                                            root.app.copyPendingAccessRequest(
                                                pendingRequestCard.modelData)
                                        } else {
                                            root.app.openWorkspaceEntry("join")
                                        }
                                    }
                                }

                                Item {
                                    Layout.fillWidth: true
                                }

                                Button {
                                    text: "⋯"
                                    Accessible.name: pendingRequestCard.secureClaim
                                        ? "More join request actions"
                                        : "More request actions"
                                    onClicked: pendingRequestActionsMenu.open()

                                    Menu {
                                        id: pendingRequestActionsMenu
                                        y: parent.height

                                        MenuItem {
                                            visible: pendingRequestCard.modelData.status === "sent"
                                                && pendingRequestCard.modelData.canSendDirect
                                            text: pendingRequestCard.secureClaim
                                                ? "Resend join request"
                                                : "Resend request"
                                            enabled: !chaftController.joinRequestSubmitInFlight
                                            onTriggered: root.app.sendPendingAccessRequest(
                                                pendingRequestCard.modelData)
                                        }

                                        MenuItem {
                                            visible: pendingRequestCard.modelData.canShareRequest
                                            text: pendingRequestCard.secureClaim
                                                ? "Copy join request"
                                                : "Copy request link"
                                            enabled: !chaftController.joinRequestSubmitInFlight
                                            onTriggered: root.app.copyPendingAccessRequest(
                                                pendingRequestCard.modelData)
                                        }

                                        MenuItem {
                                            visible: pendingRequestCard.modelData.canShareRequest
                                            text: pendingRequestCard.secureClaim
                                                ? "Save join request"
                                                : "Save request file"
                                            enabled: !chaftController.joinRequestSubmitInFlight
                                            onTriggered: root.app.openSavePendingAccessRequestDialog(
                                                pendingRequestCard.modelData)
                                        }

                                        MenuItem {
                                            visible: pendingRequestCard.modelData.canCheckResponse
                                                && pendingRequestCard.modelData.status !== "sent"
                                            text: pendingRequestCard.secureClaim
                                                ? "Check for access"
                                                : "Check for approval"
                                            enabled: !chaftController.joinRequestSubmitInFlight
                                                && !chaftController.accessEnvelopePullInFlight
                                            onTriggered: root.app.checkPendingAccessRequestResponse(
                                                pendingRequestCard.modelData)
                                        }

                                        MenuItem {
                                            text: pendingRequestCard.secureClaim
                                                ? "Hide join request"
                                                : "Hide request"
                                            enabled: !chaftController.joinRequestSubmitInFlight
                                            onTriggered: root.app.confirmDismissPendingAccessRequest(
                                                pendingRequestCard.modelData)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: Tokens.space3
                visible: !root.rawStoreMode
                spacing: Tokens.space3

                GridLayout {
                    Layout.fillWidth: true
                    columns: onboardingContent.width >= 620 ? 2 : 1
                    uniformCellWidths: true
                    uniformCellHeights: true
                    columnSpacing: Tokens.space3
                    rowSpacing: Tokens.space2

                    OnboardingActionCard {
                        objectName: "welcomeCreateWorkspace"
                        Layout.fillWidth: true
                        primary: true
                        glyph: "+"
                        title: "Create workspace"
                        body: "Start a private space for your team."
                        actionable: Boolean(root.app && root.app.runtimeAccessReady)
                        onActivated: root.app.openWorkspaceEntry("create")
                    }

                    OnboardingActionCard {
                        objectName: "welcomeJoinWorkspace"
                        Layout.fillWidth: true
                        primary: true
                        glyph: "→"
                        title: "Join workspace"
                        body: "Paste an invite link or open an invite file."
                        actionable: Boolean(root.app && root.app.runtimeAccessReady)
                        onActivated: root.app.openWorkspaceEntry("join")
                    }
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Button {
                        objectName: "welcomeDemoButton"
                        text: "Explore demo"
                        Accessible.name: "Explore demo workspace"
                        Accessible.description: "Open a read-only sample workspace"
                        onClicked: {
                            if (root.app) {
                                root.app.startDemoTour()
                            }
                        }
                    }

                    Button {
                        flat: true
                        text: "Import message keys"
                        enabled: Boolean(root.app && root.app.runtimeAccessReady)
                        Accessible.description: "Import saved decryption keys. A fresh device still needs an invite."
                        onClicked: {
                            if (root.app) {
                                root.app.openWorkspaceEntry("join", "restore")
                            }
                        }
                    }

                    Button {
                        flat: true
                        text: "Restore encrypted backup"
                        Accessible.name: "Restore encrypted backup"
                        Accessible.description: "Verify and unpack a passphrase-encrypted Chaft backup archive"
                        onClicked: {
                            if (root.app) {
                                root.app.openSettings("backup")
                            }
                        }
                    }

                    Button {
                        objectName: "welcomeSettingsButton"
                        flat: true
                        text: "Settings"
                        onClicked: root.app.openSettings("preferences")
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: Tokens.space3
                visible: !root.rawStoreMode
                spacing: Tokens.space2

                Button {
                    flat: true
                    text: root.appearanceOptionsOpen
                        ? "Hide theme previews"
                        : "Preview themes"
                    Accessible.description: root.appearanceOptionsOpen
                        ? "Collapse theme choices"
                        : "Show a few theme choices"
                    onClicked: root.appearanceOptionsOpen = !root.appearanceOptionsOpen
                }

                Flow {
                    Layout.fillWidth: true
                    visible: root.appearanceOptionsOpen
                    spacing: Tokens.space2

                    Repeater {
                        model: root.curatedThemeIds

                        delegate: ThemeSwatch {
                            id: curatedSwatchDelegate
                            required property var modelData

                            themeData: Themes.themeById(curatedSwatchDelegate.modelData)
                            active: curatedSwatchDelegate.modelData === Tokens.activeThemeId
                            onChosen: function (themeId) {
                                root.app.applyThemeChoice(themeId);
                            }
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.appearanceOptionsOpen
                    text: String(Themes.catalog.length) + " themes are available in Appearance."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }

        }
    }
}
