import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

SetupSection {
    id: advancedAccessSection
    required property var setupScroll
    readonly property var app: setupScroll.app
    property alias addAnotherDeviceRecoveryPanel: addAnotherDeviceRecoveryPanel
    property alias addDeviceRecoveryPassphraseConfirmationField: addDeviceRecoveryPassphraseConfirmationField
    property alias addDeviceRecoveryPassphraseField: addDeviceRecoveryPassphraseField
    property alias recoveryPassphraseConfirmationField: recoveryPassphraseConfirmationField
    property alias recoveryPassphraseField: recoveryPassphraseField
    property alias workspaceKeyField: workspaceKeyField
    Layout.fillWidth: true
    visible: setupScroll.category === "devices"
    title: setupScroll.addAnotherDeviceGuideVisible
        ? "Message key backups"
        : ""
    collapsible: false

    property bool passphraseVisible: false
    readonly property string pendingSecurityTransfer: String(chaftController.pendingSecurityTransferStatus || "")
    readonly property var pastedCredential: workspaceKeyField.text.trim().length && app
        ? app.parsedCredentialObject(workspaceKeyField.text) : null
    readonly property bool pastedRoomKey: pastedCredential !== null
        && Boolean(pastedCredential.channelId)
        && (pastedCredential.aes256GcmSivKey !== undefined
            || pastedCredential.aes_256_gcm_siv_key !== undefined)
    readonly property bool pastedWorkspaceCredential: pastedCredential !== null && !pastedRoomKey && app
        && !app.credentialImportSummary(workspaceKeyField.text, "", "").unsupported

    function reviewPastedCredential() {
        if (pastedWorkspaceCredential && app.openWorkspaceEntry("join", "join")) {
            app.loadWorkspaceCredentialText(workspaceKeyField.text)
        }
    }

    Connections {
        target: chaftController
        function onRuntimeUnlockChanged() {
            if (!chaftController.runtimeUnlocked) {
                addDeviceRecoveryPassphraseField.text = ""
                addDeviceRecoveryPassphraseConfirmationField.text = ""
                recoveryPassphraseField.text = ""
                recoveryPassphraseConfirmationField.text = ""
                advancedAccessSection.passphraseVisible = false
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: advancedAccessSection.pendingSecurityTransfer.length > 0
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            text: setupScroll.keyTransferIsRecoveryBundle()
                ? "A message key backup is ready to save."
                : "An access response is ready to send."
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }

        Flow {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                text: setupScroll.keyTransferIsRecoveryBundle()
                    ? "Save prepared backup…" : "Save access response…"
                enabled: !chaftController.keyTransferInFlight
                onClicked: {
                    if (setupScroll.keyTransferIsRecoveryBundle()) {
                        var workspaceId = app.credentialWorkspaceId(chaftController.keyTransferJson)
                        if (workspaceId !== app.currentWorkspaceId()) {
                            if (app.selectWorkspaceId(workspaceId)) {
                                app.toastHost.show("info", "Workspace switched. Save the prepared backup there.")
                            } else {
                                app.toastHost.show("warning", "Open the workspace that prepared this backup to save it.")
                            }
                            return
                        }
                    }
                    app.openSaveKeyTransferDialog(setupScroll.keyTransferCopyLabel())
                }
            }

            Button {
                visible: setupScroll.keyTransferIsRecoveryBundle()
                text: "Discard prepared backup…"
                enabled: !chaftController.keyTransferInFlight
                onClicked: discardPreparedBackup.ask("Discard this prepared backup?",
                    "Create another backup whenever you need one.", "Discard backup",
                    String(chaftController.keyTransferJson), true)
            }

            Button {
                visible: !setupScroll.keyTransferIsRecoveryBundle()
                text: "Review response"
                onClicked: app.openPeopleAccess(false)
            }
        }
    }

    ConfirmDialog {
        id: discardPreparedBackup
        cancelFirst: true
        onConfirmed: function (artifact) {
            if (setupScroll.keyTransferIsRecoveryBundle()
                    && !chaftController.keyTransferInFlight && chaftController.keyTransferJson === artifact) {
                chaftController.clearKeyTransferJson()
            }
        }
    }

    Rectangle {
        id: addAnotherDeviceRecoveryPanel
        Layout.fillWidth: true
        visible: setupScroll.addAnotherDeviceGuideVisible
        implicitHeight: addAnotherDeviceRecoveryLayout.implicitHeight
            + Tokens.space3 * 2
        radius: Tokens.radiusSm
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.borderSubtle

        Accessible.role: Accessible.Pane
        Accessible.name: "Back up message keys"

        ColumnLayout {
            id: addAnotherDeviceRecoveryLayout
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Tokens.space3
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: "Save the workspace and private-room message keys available on this Mac when you create the backup."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: "Use this file on a device that already has workspace access. To move your identity, local history, and settings, use an encrypted Chaft backup in Settings → Backup."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                LabeledField {
                    id: addDeviceRecoveryPassphraseField
                    Layout.fillWidth: true
                    label: "Backup passphrase"
                    placeholderText: "Choose a passphrase (at least 12 characters)"
                    echoMode: advancedAccessSection.passphraseVisible
                        ? TextInput.Normal
                        : TextInput.Password
                    requiredField: true
                    maximumLength: 1024
                    errorText: text.length > 0
                        && text.length < setupScroll.decryptionKitPassphraseMinimumLength
                            ? "Use at least 12 characters (" + String(text.length) + "/12)."
                            : ""
                    supportText: text.length >= setupScroll.decryptionKitPassphraseMinimumLength
                        ? "Passphrase length ready (" + String(text.length) + " characters)."
                        : "Use at least 12 characters (" + String(text.length) + "/12) and store it separately."
                    onAccepted: setupScroll.createAddAnotherDeviceRecoveryKit()
                }

                Button {
                    Layout.alignment: Qt.AlignBottom
                    Layout.bottomMargin: 18
                    flat: true
                    text: advancedAccessSection.passphraseVisible ? "Hide" : "Show"
                    onClicked: advancedAccessSection.passphraseVisible = !advancedAccessSection.passphraseVisible
                }
            }

            LabeledField {
                id: addDeviceRecoveryPassphraseConfirmationField
                Layout.fillWidth: true
                label: "Confirm passphrase"
                placeholderText: "Enter the passphrase again"
                echoMode: advancedAccessSection.passphraseVisible
                    ? TextInput.Normal
                    : TextInput.Password
                requiredField: true
                maximumLength: 1024
                errorText: text.length > 0
                    && text !== addDeviceRecoveryPassphraseField.text
                        ? "Passphrases do not match."
                        : ""
                supportText: "Enter the same passphrase again."
                onAccepted: setupScroll.createAddAnotherDeviceRecoveryKit()
            }

            Text {
                Layout.fillWidth: true
                text: setupScroll.addAnotherDeviceOpenSaveWhenReady
                    ? "Preparing a fresh message key backup…"
                    : "Create a fresh backup after keys are refreshed or you gain access to another private room."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    Layout.minimumWidth: implicitWidth
                    text: "Create new backup…"
                    enabled: app && app.runtimeWorkReady
                        && advancedAccessSection.pendingSecurityTransfer.length === 0
                        && !chaftController.keyTransferInFlight
                        && !setupScroll.addAnotherDeviceOpenSaveWhenReady
                        && addDeviceRecoveryPassphraseField.text.trim().length > 0
                        && addDeviceRecoveryPassphraseField.text.length
                            >= setupScroll.decryptionKitPassphraseMinimumLength
                        && addDeviceRecoveryPassphraseConfirmationField.text
                            === addDeviceRecoveryPassphraseField.text
                    onClicked: setupScroll.createAddAnotherDeviceRecoveryKit()
                }

                Button {
                    Layout.minimumWidth: implicitWidth
                    text: "Cancel"
                    onClicked: {
                        addDeviceRecoveryPassphraseField.text = ""
                        addDeviceRecoveryPassphraseConfirmationField.text = ""
                        setupScroll.addAnotherDeviceGuideVisible = false
                    }
                }
            }

            Text {
                visible: setupScroll.messageKeyBackupError.length > 0
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: setupScroll.messageKeyBackupError
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && chaftController.hasRuntimeWorkspace
        spacing: Tokens.space2

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: transferKeysLayout.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: transferKeysLayout
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space3
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: "Back up message keys"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Text {
                    Layout.fillWidth: true
                    text: "Save a passphrase-protected copy so another authorized device can decrypt earlier messages it has synced."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Button {
                    Layout.fillWidth: true
                    highlighted: true
                    text: "Back up message keys"
                    enabled: app && app.runtimeWorkReady
                        && !chaftController.keyTransferInFlight
                    Accessible.name: "Back up message keys"
                    onClicked: setupScroll.startAddAnotherDeviceFlow()
                }
            }
        }

        Flow {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                objectName: "addNewMacGuideButton"
                text: "Add a device"
                onClicked: deviceChangeGuide.showGuide("add")
            }

            Button {
                objectName: "replaceMacGuideButton"
                text: Qt.platform.os === "osx" ? "Replace this Mac" : "Replace this device"
                onClicked: deviceChangeGuide.showGuide("replace")
            }

            Button {
                objectName: "retireDeviceGuideButton"
                text: "Retire a device"
                onClicked: deviceChangeGuide.showGuide("retire")
            }
        }

        Button {
            Layout.fillWidth: true
            text: setupScroll.advancedAccessToolsOpen
                ? "Hide advanced device & protocol diagnostics"
                : "Advanced device & protocol diagnostics"
            onClicked: setupScroll.advancedAccessToolsOpen =
                !setupScroll.advancedAccessToolsOpen
        }

        Button {
            Layout.fillWidth: true
            visible: setupScroll.advancedAccessToolsOpen
            text: "Share access file"
            enabled: app.runtimeWorkReady
            onClicked: {
                setupScroll.keyPackageDialog.pendingProtocol =
                    setupScroll.standardAccessUpdateProtocol
                setupScroll.keyPackageDialog.open()
            }
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: share an access file"
        }
    }

    Dialog {
        id: deviceChangeGuide
        objectName: "deviceChangeGuide"
        property string mode: "add"
        property string workspaceId: ""
        property bool checkedReplacement: false
        property string handoffStatus: ""
        readonly property bool canInvite: app && app.canManageWorkspaceAccess()
        readonly property string deviceName: Qt.platform.os === "osx" ? "Mac" : "device"
        readonly property string workspaceName: app
            ? String(app.workspaceSnapshot.name || "this workspace") : "this workspace"
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(590, parent.width - Tokens.space4 * 2)
        height: Math.min(deviceGuideContent.implicitHeight + topPadding + bottomPadding
                         + header.implicitHeight, parent.height - Tokens.space4 * 2)
        modal: true
        closePolicy: Popup.CloseOnEscape
        title: mode === "retire" ? "Retire a device"
            : mode === "replace" ? "Replace this " + deviceName : "Add a device"

        function showGuide(nextMode) {
            if (!app || !chaftController.hasRuntimeWorkspace) return
            mode = nextMode
            workspaceId = app.currentWorkspaceId()
            checkedReplacement = false
            handoffStatus = ""
            open()
        }

        function navigate(task) {
            if (app.currentWorkspaceId() !== workspaceId) {
                close()
                return
            }
            close()
            if (task === "backup") {
                setupScroll.startAddAnotherDeviceFlow()
            } else if (task === "invite") {
                if (canInvite) app.openPeopleAccess(true)
            } else {
                app.openPeopleAccess(false)
            }
        }

        function copyLocalDeviceCode() {
            if (app.currentWorkspaceId() !== workspaceId) {
                close()
                return
            }
            handoffStatus = app.copyTextToClipboard(chaftController.deviceId, "device support code")
                ? "Code copied. Match it in People & Access on the device that will remove this one."
                : "Couldn’t copy this device’s code. Try again."
        }

        contentItem: ScrollView {
            id: deviceGuideScroll
            contentWidth: availableWidth
            contentHeight: deviceGuideContent.implicitHeight
            clip: true

            ColumnLayout {
                id: deviceGuideContent
                width: deviceGuideScroll.availableWidth
                spacing: Tokens.space3

                Text {
                    Layout.fillWidth: true
                    visible: deviceChangeGuide.mode !== "retire"
                    text: deviceChangeGuide.canInvite
                        ? "Use a workspace invitation to join " + deviceChangeGuide.workspaceName + " on the new " + deviceChangeGuide.deviceName + "."
                        : "Ask a workspace owner or admin to invite the new " + deviceChangeGuide.deviceName + " to " + deviceChangeGuide.workspaceName + "."
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Button {
                    flat: true
                    visible: deviceChangeGuide.mode !== "retire" && deviceChangeGuide.canInvite
                    text: "Open workspace invitations"
                    onClicked: deviceChangeGuide.navigate("invite")
                }

                Text {
                    Layout.fillWidth: true
                    visible: deviceChangeGuide.mode !== "retire"
                    text: "Save a message key backup. On the new " + deviceChangeGuide.deviceName
                        + ", import it after joining, then sync and open a recent message and an older private-room message you need."
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Button {
                    flat: true
                    visible: deviceChangeGuide.mode !== "retire"
                    text: "Back up message keys"
                    onClicked: deviceChangeGuide.navigate("backup")
                }

                Text {
                    Layout.fillWidth: true
                    visible: deviceChangeGuide.mode === "replace"
                    text: "Review local drafts and files on this " + deviceChangeGuide.deviceName
                        + " before removing it. Restoring a full app backup also restores this device’s identity."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    visible: deviceChangeGuide.mode === "retire"
                    text: "To retire this " + deviceChangeGuide.deviceName
                        + ", copy its code. On another device with permission to remove members, open People & Access in "
                        + deviceChangeGuide.workspaceName + " and match that code before removing it."
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                CheckBox {
                    objectName: "deviceReplacementVerified"
                    visible: deviceChangeGuide.mode === "replace"
                    text: "I verified the new device can read the messages I need"
                    checked: deviceChangeGuide.checkedReplacement
                    onToggled: deviceChangeGuide.checkedReplacement = checked
                }

                Text {
                    Layout.fillWidth: true
                    visible: deviceChangeGuide.mode === "replace" && deviceChangeGuide.checkedReplacement
                    text: "When you’re ready to remove this " + deviceChangeGuide.deviceName
                        + ", match its code in People & Access on another device with permission to remove it."
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    visible: deviceChangeGuide.mode !== "add"
                    text: "If this device is the primary owner, transfer primary ownership before removing it."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: deviceChangeGuide.handoffStatus
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.AlertMessage
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Button {
                        text: "Close"
                        onClicked: deviceChangeGuide.close()
                    }

                    Button {
                        objectName: "deviceGuideReviewAccess"
                        visible: deviceChangeGuide.mode === "retire" && deviceChangeGuide.canInvite
                        text: "Find another device in People"
                        onClicked: deviceChangeGuide.navigate("access")
                    }

                    Button {
                        objectName: "deviceGuideCopyThisDeviceCode"
                        visible: deviceChangeGuide.mode !== "add"
                        text: "Copy this " + deviceChangeGuide.deviceName + "’s code"
                        enabled: chaftController.deviceId.length > 0
                            && (deviceChangeGuide.mode === "retire" || deviceChangeGuide.checkedReplacement)
                        onClicked: deviceChangeGuide.copyLocalDeviceCode()
                    }
                }
            }
        }
    }

    GridLayout {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && chaftController.hasRuntimeWorkspace
            && setupScroll.advancedAccessToolsOpen
        columns: 1
        columnSpacing: Tokens.space2
        rowSpacing: Tokens.space2

        Button {
            Layout.fillWidth: true
            text: "Share my access details"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.publishOpenMlsDeviceKeyPackage()
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: share this device's access details"
        }

        Button {
            Layout.fillWidth: true
            text: "Set up workspace access"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.createOpenMlsWorkspaceGroup()
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: set up workspace access"
        }

        Button {
            Layout.fillWidth: true
            text: "Accept workspace access"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.joinOpenMlsWorkspaceGroup("")
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: accept workspace access"
        }

        Button {
            Layout.fillWidth: true
            text: "Apply workspace access"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.applyOpenMlsWorkspaceGroupCommits("")
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: apply pending workspace access changes"
        }

        Button {
            Layout.fillWidth: true
            text: "Refresh workspace access"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.updateOpenMlsWorkspaceGroup()
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: update workspace access"
        }

        Button {
            Layout.fillWidth: true
            text: "Refresh all access"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.updateWorkspaceOpenMlsGroups()
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: update workspace and room access"
        }

        Button {
            Layout.fillWidth: true
            visible: app.selectedChannelPrivate
            text: "Set up room access"
            enabled: app.runtimeWorkReady
                && app.selectedChannelKey.length > 0
            onClicked: chaftController.createOpenMlsChannelGroup(app.selectedChannelKey)
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: set up this private room's access"
        }

        Button {
            Layout.fillWidth: true
            visible: app.selectedChannelPrivate
            text: "Accept room access"
            enabled: app.runtimeWorkReady
                && app.selectedChannelKey.length > 0
            onClicked: chaftController.joinOpenMlsChannelGroup(app.selectedChannelKey, "")
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: accept this private room's access"
        }

        Button {
            Layout.fillWidth: true
            visible: app.selectedChannelPrivate
            text: "Apply room access"
            enabled: app.runtimeWorkReady
                && app.selectedChannelKey.length > 0
            onClicked: chaftController.applyOpenMlsChannelGroupCommits(app.selectedChannelKey, "")
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: apply pending room access changes"
        }

        Button {
            Layout.fillWidth: true
            visible: app.selectedChannelPrivate
            text: "Refresh room access"
            enabled: app.runtimeWorkReady
                && app.selectedChannelKey.length > 0
            onClicked: chaftController.updateOpenMlsChannelGroup(app.selectedChannelKey)
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: update this private room's access"
        }
    }

    Text {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
        text: "Paste support item"
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeXs
        font.weight: Font.DemiBold
        elide: Text.ElideRight
    }

    TextArea {
        id: workspaceKeyField
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
        Layout.preferredHeight: 72
        placeholderText: "Invite link, access file contents, or message key backup"
        Accessible.name: "Paste support item"
        color: Tokens.textStrong
        placeholderTextColor: Tokens.textMuted
        wrapMode: TextEdit.WrapAnywhere
        background: Rectangle {
            radius: Tokens.radiusMd
            color: Tokens.sidebarInput
        }
    }

    Text {
        Layout.fillWidth: true
        visible: workspaceKeyField.visible && workspaceKeyField.text.trim().length > 0
            && !advancedAccessSection.pastedWorkspaceCredential && !advancedAccessSection.pastedRoomKey
        text: "Chaft couldn’t read this item. Paste a complete link or open the original file."
        color: Tokens.warningText
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
    }

    Flow {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
            && chaftController.keyTransferJson.length > 0
            && advancedAccessSection.pendingSecurityTransfer.length === 0
        spacing: Tokens.space2

        Button {
            text: "Copy " + setupScroll.keyTransferDisplayLabel()
            onClicked: app.copyKeyTransferArtifact(
                setupScroll.keyTransferDisplayLabel())
        }

        Button {
            text: "Save " + setupScroll.keyTransferDisplayLabel()
            onClicked: app.openSaveKeyTransferDialog(
                setupScroll.keyTransferCopyLabel())
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
        spacing: Tokens.space2

        LabeledField {
            id: recoveryPassphraseField
            Layout.fillWidth: true
            label: "Kit passphrase"
            echoMode: advancedAccessSection.passphraseVisible
                ? TextInput.Normal
                : TextInput.Password
            maximumLength: 1024
            supportText: text.length >= setupScroll.decryptionKitPassphraseMinimumLength
                ? "Passphrase length ready (" + String(text.length) + " characters)."
                : "For a new kit, enter at least 12 characters (" + String(text.length) + "/12)."
        }

        Button {
            Layout.alignment: Qt.AlignBottom
            Layout.bottomMargin: 18
            flat: true
            text: advancedAccessSection.passphraseVisible ? "Hide" : "Show"
            onClicked: advancedAccessSection.passphraseVisible = !advancedAccessSection.passphraseVisible
        }
    }

    LabeledField {
        id: recoveryPassphraseConfirmationField
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
            && chaftController.hasRuntimeWorkspace
        label: "Confirm passphrase to save"
        echoMode: advancedAccessSection.passphraseVisible
            ? TextInput.Normal
            : TextInput.Password
        maximumLength: 1024
        errorText: text.length > 0
            && text !== recoveryPassphraseField.text
                ? "Passphrases do not match."
                : ""
        supportText: "Required when creating a message key backup."
    }

    RowLayout {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
        spacing: Tokens.space2

        Button {
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
            text: "Prepare access file"
            enabled: app.runtimeWorkReady
                && advancedAccessSection.pendingSecurityTransfer.length === 0
                && !chaftController.keyTransferInFlight
            onClicked: chaftController.exportWorkspaceKey()
        }

        Button {
            Layout.fillWidth: true
            text: "Review pasted item…"
            visible: workspaceKeyField.text.trim().length > 0 && !advancedAccessSection.pastedRoomKey
            enabled: advancedAccessSection.pastedWorkspaceCredential && app.runtimeAccessReady
                && !chaftController.keyTransferInFlight
            onClicked: advancedAccessSection.reviewPastedCredential()
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
        spacing: Tokens.space2

        Button {
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
            text: "Prepare message key backup"
            enabled: recoveryPassphraseField.text.trim().length > 0
                && recoveryPassphraseField.text.length
                    >= setupScroll.decryptionKitPassphraseMinimumLength
                && recoveryPassphraseConfirmationField.text
                    === recoveryPassphraseField.text
                && app.runtimeWorkReady
                && advancedAccessSection.pendingSecurityTransfer.length === 0
                && !chaftController.keyTransferInFlight
            onClicked: {
                if (chaftController.exportRecoveryBundle(
                            recoveryPassphraseField.text)) {
                    recoveryPassphraseField.text = ""
                    recoveryPassphraseConfirmationField.text = ""
                }
            }
        }


    }

    Text {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
        text: "A message key backup adds the saved keys to this device. You still need workspace access to read the messages it decrypts."
        color: Tokens.warningText
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
    }

    Button {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
            && chaftController.hasRuntimeWorkspace
        text: "Export access record"
        enabled: app.runtimeWorkReady
            && advancedAccessSection.pendingSecurityTransfer.length === 0
            && !chaftController.keyTransferInFlight
        onClicked: chaftController.exportTrustSnapshot()
        ToolTip.visible: hovered
        ToolTip.text: "Advanced: export the workspace access record"
    }

    RowLayout {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
            && (app.selectedChannelPrivate || advancedAccessSection.pastedRoomKey)
        spacing: Tokens.space2

        Button {
            Layout.fillWidth: true
            visible: app.selectedChannelPrivate
            text: "Prepare room access"
            enabled: app.runtimeWorkReady
                && app.selectedChannelKey.length > 0
                && advancedAccessSection.pendingSecurityTransfer.length === 0
                && !chaftController.keyTransferInFlight
            onClicked: chaftController.exportChannelKey(app.selectedChannelKey)
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: export this private room's access"
        }

        Button {
            Layout.fillWidth: true
            text: "Import room access"
            visible: advancedAccessSection.pastedRoomKey
            enabled: advancedAccessSection.pastedRoomKey
                && app.runtimeWorkReady
                && !chaftController.rawEventStoreMode
                && !chaftController.keyTransferInFlight
            onClicked: {
                if (!chaftController.importChannelKey(JSON.stringify(advancedAccessSection.pastedCredential))) {
                    app.toastHost.show("warning", chaftController.syncStatus)
                }
            }
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: import this private room's access"
        }
    }
}
