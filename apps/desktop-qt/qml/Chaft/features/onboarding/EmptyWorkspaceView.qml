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
    objectName: root.app && root.app.workspaceDeleted ? "deletedWorkspaceView" : "workspaceWelcome"
    property var app
    property bool appearanceOptionsOpen: false

    readonly property bool rawStoreMode: chaftController.rawEventStoreMode
    readonly property bool needsUnlock: chaftController.runtimeLocked
        || chaftController.runtimeUnlockRequired
    readonly property string deletionWorkspaceId: app && app.workspaceDeleted
        ? app.currentWorkspaceId() : ""
    property bool deletionDeliveryRunning: false
    property string deletionDeliveryStatus: ""
    onDeletionWorkspaceIdChanged: {
        deletionDeliveryRunning = false
        deletionDeliveryStatus = ""
    }

    Connections {
        target: chaftController
        function onWorkspaceClosureDeliveryStarted(workspaceId) {
            if (workspaceId === root.deletionWorkspaceId) {
                root.deletionDeliveryRunning = true
                root.deletionDeliveryStatus = ""
            }
        }
        function onWorkspaceClosureDeliveryFinished(workspaceId, attempted, contacted) {
            if (workspaceId !== root.deletionWorkspaceId) {
                return
            }
            root.deletionDeliveryRunning = false
            root.deletionDeliveryStatus = attempted === 0
                ? "No saved routes are available. A teammate can still get the update from a reachable peer that has it."
                : contacted === 0 ? "Sync couldn’t finish at any tried address. Try again when a teammate is reachable."
                    : "Sync completed at " + contacted + " of " + attempted
                        + " tried addresses. Delivery to every device is unconfirmed."
        }
    }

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
                text: root.app && root.app.workspaceDeleted ? "Workspace deleted"
                    : (root.rawStoreMode ? "Viewing read-only history" : "Start with a workspace")
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeDisplay
                font.weight: Font.Bold
                lineHeight: 1.05
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                Layout.maximumWidth: 560
                text: root.app && root.app.workspaceDeleted
                    ? "“" + root.app.workspaceDisplayName(root.app.workspaceSnapshot)
                        + "” is closed on this device. Existing copies can remain. Teammates get the signed change when they sync with a peer that has it."
                    : (root.rawStoreMode ? "Choose a workspace folder to unlock the full app."
                        : "Messages sync directly between devices when teammates are reachable.")
                textFormat: Text.PlainText
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeMd
                lineHeight: 1.25
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                visible: root.deletionWorkspaceId.length > 0 && !root.needsUnlock
                spacing: Tokens.space3

                Text {
                    Layout.fillWidth: true
                    text: root.deletionDeliveryRunning ? "Trying saved peer addresses…"
                        : root.deletionDeliveryStatus || "Delivery to every device is unconfirmed."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.AlertMessage
                }

                Button {
                    objectName: "retryWorkspaceClosureDelivery"
                    text: "Retry delivery"
                    enabled: !root.deletionDeliveryRunning
                    onClicked: {
                        if (!chaftController.retryWorkspaceClosureDelivery(
                                root.deletionWorkspaceId,
                                root.app.workspaceClosurePeerEndpoints(root.deletionWorkspaceId))) {
                            root.deletionDeliveryStatus = "Couldn’t start delivery. Try again when Chaft is ready."
                        }
                    }
                }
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

            WorkspaceRequestList {
                Layout.fillWidth: true
                Layout.topMargin: Tokens.space3
                app: root.app
                rows: root.app ? root.app.visiblePendingAccessRequests : []
                showHeading: true
                visible: !root.rawStoreMode && rows.length > 0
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
                        flat: true
                        text: "Workspace requests"
                        visible: root.app && root.app.pendingAccessRequests.length > 0
                        onClicked: root.app.openWorkspaceRequests()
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
