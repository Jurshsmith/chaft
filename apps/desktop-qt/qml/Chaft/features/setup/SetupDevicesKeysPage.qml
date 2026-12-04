import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

SetupSection {
    id: advancedAccessSection
    required property var setupScroll
    readonly property var app: setupScroll.app
    readonly property bool hasPreparedMessageKeyBackup:
        setupScroll.keyTransferIsCurrentWorkspaceRecoveryBundle()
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
                        && !setupScroll.hasUnreturnedInviteResponse()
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
                visible: advancedAccessSection.hasPreparedMessageKeyBackup
                Layout.fillWidth: true
                text: setupScroll.messageKeyBackupPreparedAtMs > 0
                    ? "Unsaved point-in-time copy prepared "
                        + new Date(setupScroll.messageKeyBackupPreparedAtMs).toLocaleString() + "."
                    : "Unsaved point-in-time copy."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Button {
                visible: advancedAccessSection.hasPreparedMessageKeyBackup
                enabled: !chaftController.keyTransferInFlight
                text: "Save prepared copy…"
                onClicked: app.openSaveKeyTransferDialog("recovery key backup")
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
        placeholderText: "Invite, decryption key kit, or access file"
        Accessible.name: "Paste support item"
        color: Tokens.textStrong
        placeholderTextColor: Tokens.textMuted
        wrapMode: TextEdit.WrapAnywhere
        background: Rectangle {
            radius: Tokens.radiusMd
            color: Tokens.sidebarInput
        }
    }

    Flow {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
            && chaftController.keyTransferJson.length > 0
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
            text: "Save access file"
            enabled: app.runtimeWorkReady
                && !setupScroll.hasUnreturnedInviteResponse()
                && !chaftController.keyTransferInFlight
            onClicked: chaftController.exportWorkspaceKey()
        }

        Button {
            Layout.fillWidth: true
            text: "Apply access file"
            enabled: workspaceKeyField.text.trim().length > 0
                && app.runtimeAccessReady
                && !chaftController.rawEventStoreMode
                && !chaftController.keyTransferInFlight
            onClicked: chaftController.importWorkspaceKey(workspaceKeyField.text)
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
                && !setupScroll.hasUnreturnedInviteResponse()
                && !chaftController.keyTransferInFlight
            onClicked: {
                if (chaftController.exportRecoveryBundle(
                            recoveryPassphraseField.text)) {
                    recoveryPassphraseField.text = ""
                    recoveryPassphraseConfirmationField.text = ""
                }
            }
        }

        Button {
            Layout.fillWidth: true
            text: "Import decryption keys"
            enabled: workspaceKeyField.text.trim().length > 0
                && recoveryPassphraseField.text.trim().length > 0
                && app.runtimeAccessReady
                && !chaftController.rawEventStoreMode
                && !chaftController.keyTransferInFlight
            onClicked: {
                if (chaftController.importRecoveryBundle(
                            workspaceKeyField.text,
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
            && !setupScroll.hasUnreturnedInviteResponse()
            && !chaftController.keyTransferInFlight
        onClicked: chaftController.exportTrustSnapshot()
        ToolTip.visible: hovered
        ToolTip.text: "Advanced: export the workspace access record"
    }

    RowLayout {
        Layout.fillWidth: true
        visible: !setupScroll.addAnotherDeviceGuideVisible
            && setupScroll.advancedAccessToolsOpen
            && chaftController.hasRuntimeWorkspace
            && app.selectedChannelPrivate
        spacing: Tokens.space2

        Button {
            Layout.fillWidth: true
            text: "Save room access"
            enabled: app.runtimeWorkReady
                && app.selectedChannelKey.length > 0
                && !setupScroll.hasUnreturnedInviteResponse()
                && !chaftController.keyTransferInFlight
            onClicked: chaftController.exportChannelKey(app.selectedChannelKey)
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: export this private room's access"
        }

        Button {
            Layout.fillWidth: true
            text: "Apply room access"
            enabled: workspaceKeyField.text.trim().length > 0
                && app.runtimeWorkReady
                && !chaftController.rawEventStoreMode
                && !chaftController.keyTransferInFlight
            onClicked: chaftController.importChannelKey(workspaceKeyField.text)
            ToolTip.visible: hovered
            ToolTip.text: "Advanced: import this private room's access"
        }
    }
}
