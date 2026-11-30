import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: backupSafetyRoot
    required property var setupScroll
    readonly property var app: setupScroll.app
    property alias hostingBackupSection: hostingBackupSection
    property alias securityToolsSection: securityToolsSection
    Layout.fillWidth: true
    spacing: Tokens.space4

    SetupSection {
        id: hostingBackupSection
        Layout.fillWidth: true
        visible: setupScroll.category === "backup"
            && chaftController.hasRuntimeWorkspace
        title: "Backup destinations"
        collapsible: false
        badgeText: (chaftController.backupPeerEndpoints || []).length > 0
            ? String((chaftController.backupPeerEndpoints || []).length)
            : ""

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            LabeledField {
                id: backupPeerField
                Layout.fillWidth: true
                label: "Teammate address"
                placeholderText: "Paste teammate address"
                onAccepted: {
                    if (chaftController.addBackupPeerEndpoint(text)) {
                        text = ""
                    }
                }
            }

            Button {
                Layout.alignment: Qt.AlignBottom
                text: "Add"
                Accessible.name: "Save backup address"
                enabled: backupPeerField.text.trim().length > 0
                onClicked: {
                    if (chaftController.addBackupPeerEndpoint(backupPeerField.text)) {
                        backupPeerField.text = ""
                    }
                }
            }

            CheckBox {
                Layout.alignment: Qt.AlignBottom
                text: "Automatic"
                checked: app.autoBackupEnabled
                enabled: app.hasAutoBackupTargets
                onToggled: app.autoBackupEnabled = checked
                Accessible.name: "Automatic backup"
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.space1
            visible: (chaftController.backupPeerEndpoints || []).length > 0

            Repeater {
                model: chaftController.backupPeerEndpoints

                delegate: SavedBackupPeerRow {
                    id: savedBackupPeerDelegate
                    required property string modelData

                    endpoint: savedBackupPeerDelegate.modelData
                    statusText: app.backupPeerStatusText(savedBackupPeerDelegate.modelData)
                    onCopyRequested: function (endpoint) {
                        app.copyTextToClipboard(endpoint, "backup address")
                    }
                    onRemoveRequested: function (endpoint) {
                        chaftController.removeBackupPeerEndpoint(endpoint)
                    }
                }
            }
        }

        Button {
            Layout.fillWidth: true
            visible: false
            text: "Refresh search"
            enabled: app.runtimeWorkReady
                && !chaftController.keyTransferInFlight
            onClicked: chaftController.reindexWorkspaceSearch()
            ToolTip.visible: hovered
            ToolTip.text: "Refresh local message search"
        }
    }

    SetupSection {
        id: securityToolsSection
        Layout.fillWidth: true
        visible: setupScroll.category === "advanced"
            && chaftController.hasRuntimeWorkspace
        title: "Safety tools"
        collapsible: false
        danger: true

        Text {
            Layout.fillWidth: true
            text: "Use these tools only when access looks wrong or someone should no longer read future messages."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: securitySummaryLayout.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: app && (app.storageHealthHasIssue || app.backupDeviceReviewCount() > 0)
                ? Tokens.warningSurface
                : Tokens.secureSurface
            border.width: 1
            border.color: app && (app.storageHealthHasIssue || app.backupDeviceReviewCount() > 0)
                ? Tokens.warning
                : Tokens.secure

            Accessible.role: Accessible.StaticText
            Accessible.name: app
                ? app.safetyChatStatusText() + " " + app.safetyNextActionText()
                : "Safety status unavailable."

            ColumnLayout {
                id: securitySummaryLayout
                anchors.fill: parent
                anchors.margins: Tokens.space3
                spacing: Tokens.space1

                Text {
                    Layout.fillWidth: true
                    text: "Can I keep chatting?"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Text {
                    Layout.fillWidth: true
                    text: app ? app.safetyChatStatusText() : "Safety status unavailable."
                    color: app && (app.storageHealthHasIssue || app.backupDeviceReviewCount() > 0)
                        ? Tokens.warningText
                        : Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: app ? app.safetyNextActionText() : ""
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: app ? app.safetySupportDetailText() : ""
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                    maximumLineCount: 3
                    elide: Text.ElideRight
                }

                Button {
                    Layout.alignment: Qt.AlignRight
                    text: "Copy detail"
                    enabled: app && app.runtimeAccessReady
                    Accessible.name: "Copy safety support detail"
                    onClicked: app.copyTextToClipboard(
                        app.safetySupportCopyText(),
                        "support detail")
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                Layout.fillWidth: true
                text: "Check access"
                enabled: app.runtimeWorkReady
                    && !chaftController.keyTransferInFlight
                onClicked: chaftController.detectCompromise()
                ToolTip.visible: hovered
                ToolTip.text: "Check for suspicious access changes"
            }

            Button {
                Layout.fillWidth: true
                text: "Protect future messages"
                enabled: app.runtimeWorkReady
                    && !chaftController.keyTransferInFlight
                onClicked: app.confirmSetupAction(
                    "Protect future messages",
                    "Protect future messages with fresh access now? People "
                        + "who miss the change may need help receiving updates before they can read new messages.",
                    "Refresh access",
                    "rotate-keys")
                ToolTip.visible: hovered
                ToolTip.text: "Protect future messages with fresh access"
            }
        }

        Button {
            Layout.fillWidth: true
            visible: app.selectedChannelPrivate
            text: "Protect this room"
            enabled: app.runtimeWorkReady
                && app.selectedChannelKey.length > 0
                && !chaftController.keyTransferInFlight
            onClicked: app.confirmSetupAction(
                "Protect this room",
                "Refresh access for this private room? People without the "
                    + "update cannot read new room messages.",
                "Refresh access",
                "rotate-channel-key:" + app.selectedChannelKey)
            ToolTip.visible: hovered
            ToolTip.text: "Protect future messages in this private room"
        }
    }

    SetupSection {
        id: encryptedFullBackupSection
        Layout.fillWidth: true
        visible: setupScroll.category === "backup"
            && chaftController.hasRuntimeWorkspace
        title: "Encrypted full backup"
        collapsible: false

        property string backupStatusMessage: ""
        property bool backupStatusError: false

        Text {
            Layout.fillWidth: true
            text: "Create a single passphrase-encrypted archive (chaft.backup.v1) of your identity, workspaces, keys, and settings so you can upgrade or move devices without losing data."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        LabeledField {
            id: fullBackupPassphraseField
            Layout.fillWidth: true
            label: "Backup passphrase"
            placeholderText: "Enter a strong passphrase (at least 12 characters)"
            supportText: fullBackupPassphraseField.text.trim().length >= 12
                ? "Passphrase ready for Argon2id + ChaCha20-Poly1305 archive encryption."
                : "Enter at least 12 characters (" + String(fullBackupPassphraseField.text.trim().length) + "/12)."
            echoMode: TextInput.Password
        }

        CheckBox {
            id: fullBackupIncludeBlobsCheck
            checked: true
            text: "Include local attachments and media cache"
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                highlighted: true
                text: chaftController.encryptedBackupInFlight
                    ? "Saving backup..."
                    : "Export encrypted backup..."
                enabled: !chaftController.encryptedBackupInFlight
                    && fullBackupPassphraseField.text.trim().length >= 12
                onClicked: fullBackupSaveDialog.open()
            }

            Text {
                Layout.fillWidth: true
                visible: encryptedFullBackupSection.backupStatusMessage.length > 0
                text: encryptedFullBackupSection.backupStatusMessage
                color: encryptedFullBackupSection.backupStatusError
                    ? Tokens.warningText
                    : Tokens.secure
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        FileDialog {
            id: fullBackupSaveDialog
            title: "Save encrypted Chaft backup"
            fileMode: FileDialog.SaveFile
            defaultSuffix: "chaft-backup"
            nameFilters: ["Chaft encrypted backup (*.chaft-backup)", "All files (*)"]
            onAccepted: {
                encryptedFullBackupSection.backupStatusMessage = ""
                encryptedFullBackupSection.backupStatusError = false
                chaftController.exportEncryptedBackup(
                    fullBackupSaveDialog.selectedFile.toString(),
                    fullBackupPassphraseField.text,
                    fullBackupIncludeBlobsCheck.checked
                )
            }
        }

        Connections {
            target: chaftController
            function onEncryptedBackupFinished(success, message, summary) {
                encryptedFullBackupSection.backupStatusError = !success
                encryptedFullBackupSection.backupStatusMessage = message
                if (success) {
                    fullBackupPassphraseField.text = ""
                }
            }
        }
    }

    SetupSection {
        id: updatesAndStorageSection
        Layout.fillWidth: true
        visible: setupScroll.category === "advanced"
        title: "Software updates & storage format"
        collapsible: false

        readonly property var formatStatus: chaftController.storageFormatStatus || ({})

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: versionMetaLayout.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceBase
            border.width: 1
            border.color: Tokens.hairlineBorder

            ColumnLayout {
                id: versionMetaLayout
                anchors.fill: parent
                anchors.margins: Tokens.space3
                spacing: Tokens.space1

                Text {
                    Layout.fillWidth: true
                    text: "Chaft " + updateController.currentVersion
                        + " (" + updateController.releaseChannel + " • "
                        + updateController.releaseTarget + ")"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: "Storage format v"
                        + (updatesAndStorageSection.formatStatus.storageFormatVersion || 2)
                        + " • Pre-upgrade snapshots kept: "
                        + (updatesAndStorageSection.formatStatus.preUpgradeSnapshotCount || 0)
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    visible: updateController.statusMessage.length > 0
                    text: updateController.statusMessage
                    color: updateController.updateAvailable
                        ? Tokens.accent
                        : Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    visible: updateController.updateAvailable
                        && updateController.latestSha256.length > 0
                    text: "Signing: " + (updateController.latestSigningStatus || "verified")
                        + " • SHA-256: " + updateController.latestSha256.slice(0, 16) + "..."
                    color: Tokens.textMuted
                    font.family: Tokens.fontMono
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                text: updateController.checking ? "Checking..." : "Check for updates"
                enabled: !updateController.checking
                onClicked: updateController.checkForUpdates()
            }

            Button {
                highlighted: true
                visible: updateController.updateAvailable
                text: "Download " + updateController.latestVersion
                onClicked: updateController.openUpdateDownload()
            }

            Button {
                text: "Release notes"
                onClicked: updateController.openReleaseNotes()
            }
        }
    }

}
