import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: backupSafetyRoot
    required property var setupScroll
    readonly property var app: setupScroll.app
    property string encryptedBackupOperation: ""
    property alias hostingBackupSection: hostingBackupSection
    property alias securityToolsSection: securityToolsSection
    Layout.fillWidth: true
    spacing: Tokens.space4

    function restartProfile(restartAction) {
        if (app.editingMessageId.length > 0) {
            return "Save or cancel your message edit before restarting."
        }
        if (app.persistComposerDrafts() === false) {
            return "Chaft couldn’t save your drafts. Try saving them again before restarting."
        }
        return restartAction() ? "" : String(chaftController.syncStatus)
    }

    SetupSection {
        id: localProfilesSection
        objectName: "localProfilesSection"
        Layout.fillWidth: true
        visible: setupScroll.category === "backup"
        title: "Local profiles"
        collapsible: false
        readonly property string defaultDir: String(chaftController.defaultRuntimeProfileDir || "")
        readonly property string previousDir: String(chaftController.previousRuntimeProfileDir || "")
        readonly property string restoredDir: String(chaftController.latestRestoredRuntimeProfileDir || "")
        readonly property bool hasRestored: restoredDir.length > 0
            && restoredDir !== chaftController.currentRuntimeProfileDir
            && restoredDir !== defaultDir && restoredDir !== previousDir
        readonly property bool hasDefault: defaultDir.length > 0
        readonly property bool hasPrevious: previousDir.length > 0 && previousDir !== defaultDir
        property string restartError: ""
        property bool restarting: false

        LabeledField {
            Layout.fillWidth: true
            label: "Current profile"
            text: chaftController.currentRuntimeProfileDir
            readOnly: true
        }

        LabeledField {
            Layout.fillWidth: true
            visible: localProfilesSection.hasPrevious
            label: "Previous profile"
            text: localProfilesSection.previousDir
            readOnly: true
        }

        LabeledField {
            Layout.fillWidth: true
            visible: localProfilesSection.hasDefault
            label: "Default profile"
            text: localProfilesSection.defaultDir
            readOnly: true
        }

        Button {
            objectName: "restartWithPreviousProfileButton"
            visible: localProfilesSection.hasPrevious
            text: localProfilesSection.restarting ? "Restarting Chaft…" : "Restart with previous profile"
            enabled: !localProfilesSection.restarting && !app.workspaceOperationInFlight
                && !chaftController.encryptedBackupInFlight
            onClicked: {
                localProfilesSection.restartError = backupSafetyRoot.restartProfile(function () {
                    return chaftController.restartWithPreviousRuntimeProfile()
                })
                localProfilesSection.restarting = localProfilesSection.restartError.length === 0
            }
        }

        Button {
            objectName: "restartWithDefaultProfileButton"
            visible: localProfilesSection.hasDefault
            text: localProfilesSection.restarting ? "Restarting Chaft…" : "Restart with default profile"
            enabled: !localProfilesSection.restarting && !app.workspaceOperationInFlight
                && !chaftController.encryptedBackupInFlight
            onClicked: {
                localProfilesSection.restartError = backupSafetyRoot.restartProfile(function () {
                    return chaftController.restartWithDefaultRuntimeProfile()
                })
                localProfilesSection.restarting = localProfilesSection.restartError.length === 0
            }
        }

        Text {
            Layout.fillWidth: true
            visible: localProfilesSection.hasRestored
            text: "Latest restored profile: " + localProfilesSection.restoredDir
            textFormat: Text.PlainText
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WrapAnywhere
        }

        Button {
            objectName: "openLatestRestoredProfileButton"
            visible: localProfilesSection.hasRestored
            text: "Restart with restored profile"
            enabled: !localProfilesSection.restarting && !app.workspaceOperationInFlight
                && !chaftController.encryptedBackupInFlight
            onClicked: localProfilesSection.openProfile(localProfilesSection.restoredDir)
        }

        Button {
            text: "Open another profile folder…"
            enabled: !localProfilesSection.restarting && !app.workspaceOperationInFlight
                && !chaftController.encryptedBackupInFlight
            onClicked: existingProfileFolderDialog.open()
        }

        FolderDialog {
            id: existingProfileFolderDialog
            title: "Choose a Chaft profile folder"
            onAccepted: localProfilesSection.openProfile(app.localPathFromUrl(selectedFolder))
        }

        function openProfile(path) {
            restartError = backupSafetyRoot.restartProfile(function () {
                return chaftController.restartWithRestoredRuntimeProfile(path)
            })
            restarting = restartError.length === 0
        }

        Text {
            objectName: "localProfileRestartError"
            Layout.fillWidth: true
            visible: localProfilesSection.restartError.length > 0
            text: localProfilesSection.restartError
            textFormat: Text.PlainText
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }
    }

    SetupSection {
        id: hostingBackupSection
        Layout.fillWidth: true
        visible: setupScroll.category === "backup"
            && chaftController.hasRuntimeWorkspace
        title: "Replicate to another device"
        collapsible: false
        badgeText: (chaftController.backupPeerEndpoints || []).length > 0
            ? String((chaftController.backupPeerEndpoints || []).length)
            : ""

        Text {
            Layout.fillWidth: true
            text: "Check a teammate’s copy of the encrypted history and files this workspace can share."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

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
                    objectName: "savedBackupPeerRow"
                    required property string modelData

                    endpoint: savedBackupPeerDelegate.modelData
                    stateLabel: app.backupPeerStateLabel(savedBackupPeerDelegate.modelData)
                    stateColor: app.backupPeerStateColor(savedBackupPeerDelegate.modelData)
                    statusText: app.backupPeerStatusText(savedBackupPeerDelegate.modelData)
                    canBackUp: app.runtimeWorkReady && !app.workspaceOperationInFlight
                    onBackupRequested: function (endpoint) {
                        if (!chaftController.backupWorkspace(endpoint)) {
                            app.toastHost.show("info", chaftController.syncStatus)
                        }
                    }
                    onCopyRequested: function (endpoint) {
                        app.copyTextToClipboard(endpoint, "backup address")
                    }
                    onRemoveRequested: function (endpoint) {
                        chaftController.removeBackupPeerEndpoint(endpoint)
                    }
                }
            }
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
        readonly property string workspaceId: app ? app.currentWorkspaceId() : ""
        readonly property string pendingTransfer: String(chaftController.pendingSecurityTransferStatus || "")
        property bool accessCheckRunning: false
        property bool accessCheckNeedsAttention: false
        property string accessCheckResult: ""

        onWorkspaceIdChanged: {
            accessCheckRunning = false
            accessCheckNeedsAttention = false
            accessCheckResult = ""
        }

        Connections {
            target: chaftController
            function onWorkspaceAccessCheckFinished(workspaceId, success, signalCount, status) {
                if (!securityToolsSection.accessCheckRunning
                        || workspaceId !== securityToolsSection.workspaceId) {
                    return
                }
                securityToolsSection.accessCheckRunning = false
                securityToolsSection.accessCheckNeedsAttention = !success || signalCount > 0
                securityToolsSection.accessCheckResult = !success
                    ? "Couldn’t check access. Try again. " + status
                    : signalCount > 0 ? status
                        : "No issues found in the access history available on this device."
            }
        }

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
                    text: "Local storage and backups"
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
                text: securityToolsSection.accessCheckRunning ? "Checking access…" : "Check access"
                enabled: app.runtimeWorkReady
                    && !chaftController.keyTransferInFlight
                    && !chaftController.workspaceOperationInFlight
                onClicked: {
                    securityToolsSection.accessCheckResult = ""
                    securityToolsSection.accessCheckRunning = chaftController.detectCompromise()
                    if (!securityToolsSection.accessCheckRunning) {
                        securityToolsSection.accessCheckNeedsAttention = true
                        securityToolsSection.accessCheckResult =
                            "Couldn’t start the access check. Try again. " + chaftController.syncStatus
                    }
                }
            }

            Button {
                Layout.fillWidth: true
                text: "Protect future messages"
                enabled: app.runtimeWorkReady
                    && !chaftController.keyTransferInFlight
                    && securityToolsSection.pendingTransfer.length === 0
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
            visible: app.selectedChannelPrivate && !app.selectedChannelDirectMessage
            text: "Protect #" + app.selectedChannelDisplayName
            enabled: app.selectedChannelCanRefreshKey
                && securityToolsSection.pendingTransfer.length === 0
            onClicked: app.confirmRefreshSelectedPrivateRoomKey()
            ToolTip.visible: hovered
            ToolTip.text: "Protect future messages in this private room"
        }

        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            text: securityToolsSection.accessCheckResult
            textFormat: Text.PlainText
            color: securityToolsSection.accessCheckNeedsAttention ? Tokens.warningText : Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }

        Text {
            Layout.fillWidth: true
            visible: securityToolsSection.pendingTransfer.length > 0
            text: "Finish the prepared item before refreshing access."
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        Button {
            visible: securityToolsSection.pendingTransfer.length > 0
            text: "Open Devices & keys"
            onClicked: app.openSettings("devices")
        }
    }

    SetupSection {
        id: encryptedFullBackupSection
        objectName: "encryptedFullBackupSection"
        Layout.fillWidth: true
        visible: setupScroll.category === "backup"
            && chaftController.hasRuntimeWorkspace
        title: "Back up Chaft"
        collapsible: false

        property string backupStatusMessage: ""
        property bool backupStatusError: false
        property bool backupPassphraseVisible: false
        property string savedBackupPath: ""
        readonly property bool saving: backupSafetyRoot.encryptedBackupOperation === "export"

        function saveEncryptedBackup(fileUrl, passphrase, includeBlobs) {
            if (chaftController.encryptedBackupInFlight) {
                return false
            }
            backupStatusMessage = ""
            backupStatusError = false
            savedBackupPath = ""
            backupSafetyRoot.encryptedBackupOperation = "export"
            var accepted = chaftController.exportEncryptedBackup(fileUrl, passphrase, includeBlobs)
            if (!accepted) {
                backupSafetyRoot.encryptedBackupOperation = ""
            }
            return accepted
        }

        Text {
            Layout.fillWidth: true
            text: "Save your identity, workspaces, locally available history, and settings in a passphrase-protected file for restoring or moving Chaft."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2
            enabled: !chaftController.encryptedBackupInFlight

            LabeledField {
                id: fullBackupPassphraseField
                Layout.fillWidth: true
                label: "Backup passphrase"
                placeholderText: "Enter a strong passphrase (at least 12 characters)"
                requiredField: true
                supportText: "Store this passphrase separately. It is required to restore the backup."
                echoMode: encryptedFullBackupSection.backupPassphraseVisible
                    ? TextInput.Normal
                    : TextInput.Password
                onAccepted: {
                    if (text.trim().length >= 12) {
                        fullBackupPassphraseConfirmField.forceFieldFocus()
                    }
                }
            }

            Button {
                Layout.alignment: Qt.AlignBottom
                Layout.bottomMargin: 18
                flat: true
                text: encryptedFullBackupSection.backupPassphraseVisible ? "Hide" : "Show"
                onClicked: encryptedFullBackupSection.backupPassphraseVisible = !encryptedFullBackupSection.backupPassphraseVisible
            }
        }

        LabeledField {
            id: fullBackupPassphraseConfirmField
            Layout.fillWidth: true
            enabled: !chaftController.encryptedBackupInFlight
            label: "Confirm backup passphrase"
            placeholderText: "Enter the backup passphrase again"
            requiredField: true
            echoMode: encryptedFullBackupSection.backupPassphraseVisible
                ? TextInput.Normal
                : TextInput.Password
            errorText: fullBackupPassphraseConfirmField.text.length > 0
                && fullBackupPassphraseConfirmField.text !== fullBackupPassphraseField.text
                ? "Passphrases do not match."
                : ""
        }

        CheckBox {
            id: fullBackupIncludeBlobsCheck
            checked: true
            enabled: !chaftController.encryptedBackupInFlight
            text: "Include local attachments and media"
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                objectName: "saveEncryptedAppBackupButton"
                highlighted: true
                text: encryptedFullBackupSection.saving
                    ? "Saving encrypted backup…"
                    : "Save encrypted backup…"
                enabled: !chaftController.encryptedBackupInFlight
                    && !chaftController.runtimeLocked
                    && !chaftController.runtimeUnlockRequired
                    && fullBackupPassphraseField.text.trim().length >= 12
                    && fullBackupPassphraseConfirmField.text === fullBackupPassphraseField.text
                onClicked: {
                    if (app) {
                        fullBackupSaveDialog.selectedFile = app.suggestedFileUrl(
                            "Chaft Backup " + Qt.formatDate(new Date(), "yyyy-MM-dd")
                                + ".chaft-backup")
                    }
                    fullBackupSaveDialog.open()
                }
            }

            BusyIndicator {
                visible: encryptedFullBackupSection.saving
                running: visible
                Layout.preferredWidth: 24
                Layout.preferredHeight: 24
                Accessible.name: "Saving encrypted backup"
            }
        }

        Text {
            objectName: "encryptedAppBackupStatus"
            Layout.fillWidth: true
            visible: encryptedFullBackupSection.backupStatusMessage.length > 0
            textFormat: Text.PlainText
            text: encryptedFullBackupSection.backupStatusMessage
            color: encryptedFullBackupSection.backupStatusError
                ? Tokens.warningText : Tokens.secure
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: encryptedFullBackupSection.backupStatusError
                ? Accessible.AlertMessage : Accessible.StatusBar
        }

        Text {
            Layout.fillWidth: true
            visible: encryptedFullBackupSection.savedBackupPath.length > 0
            textFormat: Text.PlainText
            text: encryptedFullBackupSection.savedBackupPath
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            elide: Text.ElideMiddle
        }

        Button {
            visible: encryptedFullBackupSection.savedBackupPath.length > 0
            text: Qt.platform.os === "osx" ? "Open folder in Finder" : "Open containing folder"
            onClicked: {
                if (!chaftController.openContainingFolder(encryptedFullBackupSection.savedBackupPath)) {
                    encryptedFullBackupSection.backupStatusError = true
                    encryptedFullBackupSection.backupStatusMessage = String(chaftController.syncStatus)
                }
            }
        }

        FileDialog {
            id: fullBackupSaveDialog
            title: "Save encrypted Chaft backup"
            fileMode: FileDialog.SaveFile
            defaultSuffix: "chaft-backup"
            nameFilters: ["Chaft encrypted backup (*.chaft-backup)", "All files (*)"]
            onAccepted: {
                encryptedFullBackupSection.saveEncryptedBackup(
                    fullBackupSaveDialog.selectedFile.toString(),
                    fullBackupPassphraseField.text,
                    fullBackupIncludeBlobsCheck.checked
                )
            }
        }

        Connections {
            target: chaftController
            function onRuntimeUnlockChanged() {
                if (!chaftController.runtimeUnlocked) {
                    fullBackupPassphraseField.text = ""
                    fullBackupPassphraseConfirmField.text = ""
                    encryptedFullBackupSection.backupPassphraseVisible = false
                }
            }
            function onEncryptedBackupFinished(success, message, summary) {
                backupSafetyRoot.encryptedBackupOperation = ""
                encryptedFullBackupSection.backupStatusError = !success
                encryptedFullBackupSection.backupStatusMessage = message
                if (success) {
                    encryptedFullBackupSection.savedBackupPath = String(summary.outputPath || "")
                    var count = Number(summary.fileCount || 0)
                    encryptedFullBackupSection.backupStatusMessage =
                        "Encrypted backup saved " + new Date().toLocaleString()
                        + " · " + count + (count === 1 ? " file" : " files")
                        + (summary.includesBlobs ? " · Includes local media" : " · Local media excluded")
                    fullBackupPassphraseField.text = ""
                    fullBackupPassphraseConfirmField.text = ""
                    encryptedFullBackupSection.backupPassphraseVisible = false
                }
            }
        }
    }

    SetupSection {
        id: restoreEncryptedBackupSection
        objectName: "restoreEncryptedAppBackupSection"
        Layout.fillWidth: true
        visible: setupScroll.category === "backup"
        title: "Restore Chaft"
        collapsible: false

        property string restoreBackupPath: ""
        property string restoreTargetDir: ""
        property bool useCustomRestoreFolder: false
        property string restoreStatusMessage: ""
        property bool restoreStatusError: false
        property string restoredTargetDir: ""
        property string restoreReceipt: ""
        property bool restorePassphraseVisible: false
        property bool restarting: false
        readonly property bool restoring: backupSafetyRoot.encryptedBackupOperation === "restore"

        function resetRestoreResult() {
            restoreStatusMessage = ""
            restoreStatusError = false
        }

        onRestoreBackupPathChanged: resetRestoreResult()
        onRestoreTargetDirChanged: resetRestoreResult()

        function restoreFromBackup(backupPath, targetDir, passphrase) {
            if (chaftController.encryptedBackupInFlight) {
                return false
            }
            resetRestoreResult()
            backupSafetyRoot.encryptedBackupOperation = "restore"
            var accepted = chaftController.restoreEncryptedBackup(backupPath, targetDir, passphrase)
            if (!accepted) {
                backupSafetyRoot.encryptedBackupOperation = ""
            }
            return accepted
        }

        Text {
            Layout.fillWidth: true
            text: "Restore an encrypted Chaft backup into a separate local profile. Restart to open it when you’re ready."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            LabeledField {
                id: restoreBackupPathField
                Layout.fillWidth: true
                label: "Encrypted Chaft backup"
                placeholderText: "Choose a .chaft-backup archive"
                readOnly: true
                text: restoreEncryptedBackupSection.restoreBackupPath
            }

            Button {
                Layout.alignment: Qt.AlignBottom
                text: "Choose file..."
                enabled: !chaftController.encryptedBackupInFlight
                Accessible.name: "Choose encrypted backup file"
                onClicked: restoreBackupFileDialog.open()
            }
        }

        CheckBox {
            text: "Choose a different restore folder"
            enabled: !chaftController.encryptedBackupInFlight
            checked: restoreEncryptedBackupSection.useCustomRestoreFolder
            onToggled: {
                restoreEncryptedBackupSection.useCustomRestoreFolder = checked
                restoreEncryptedBackupSection.resetRestoreResult()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2
            visible: restoreEncryptedBackupSection.useCustomRestoreFolder

            LabeledField {
                id: restoreTargetDirField
                Layout.fillWidth: true
                label: "Empty restore folder"
                placeholderText: "Choose an empty folder for restored data"
                readOnly: true
                text: restoreEncryptedBackupSection.restoreTargetDir
            }

            Button {
                Layout.alignment: Qt.AlignBottom
                text: "Choose folder..."
                enabled: !chaftController.encryptedBackupInFlight
                Accessible.name: "Choose empty restore folder"
                onClicked: restoreTargetFolderDialog.open()
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2
            enabled: !chaftController.encryptedBackupInFlight

            LabeledField {
                id: restorePassphraseField
                Layout.fillWidth: true
                label: "Backup passphrase"
                placeholderText: "Enter the passphrase used to encrypt this backup"
                requiredField: true
                echoMode: restoreEncryptedBackupSection.restorePassphraseVisible
                    ? TextInput.Normal
                    : TextInput.Password
            }

            Button {
                Layout.alignment: Qt.AlignBottom
                flat: true
                text: restoreEncryptedBackupSection.restorePassphraseVisible ? "Hide" : "Show"
                onClicked: restoreEncryptedBackupSection.restorePassphraseVisible = !restoreEncryptedBackupSection.restorePassphraseVisible
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                objectName: "restoreEncryptedAppBackupButton"
                highlighted: true
                text: restoreEncryptedBackupSection.restoring
                    ? "Verifying and restoring…"
                    : "Restore encrypted backup"
                enabled: !chaftController.encryptedBackupInFlight
                    && restoreEncryptedBackupSection.restoreBackupPath.length > 0
                    && (!restoreEncryptedBackupSection.useCustomRestoreFolder
                        || restoreEncryptedBackupSection.restoreTargetDir.length > 0)
                    && restorePassphraseField.text.trim().length > 0
                onClicked: {
                    restoreEncryptedBackupSection.restoreFromBackup(
                        restoreEncryptedBackupSection.restoreBackupPath,
                        restoreEncryptedBackupSection.useCustomRestoreFolder
                            ? restoreEncryptedBackupSection.restoreTargetDir : "",
                        restorePassphraseField.text
                    )
                }
            }

            BusyIndicator {
                visible: restoreEncryptedBackupSection.restoring
                running: visible
                Layout.preferredWidth: 24
                Layout.preferredHeight: 24
                Accessible.name: "Verifying and restoring encrypted backup"
            }
        }

        Text {
            objectName: "restoreEncryptedAppBackupStatus"
            Layout.fillWidth: true
            visible: restoreEncryptedBackupSection.restoreStatusMessage.length > 0
            textFormat: Text.PlainText
            text: restoreEncryptedBackupSection.restoreStatusMessage
            color: restoreEncryptedBackupSection.restoreStatusError
                ? Tokens.warningText : Tokens.secure
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: restoreEncryptedBackupSection.restoreStatusError
                ? Accessible.AlertMessage : Accessible.StatusBar
        }

        Rectangle {
            Layout.fillWidth: true
            visible: restoreEncryptedBackupSection.restoredTargetDir.length > 0
            implicitHeight: restoreNextStepsLayout.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: Tokens.secureSurface
            border.width: 1
            border.color: Tokens.secure

            ColumnLayout {
                id: restoreNextStepsLayout
                anchors.fill: parent
                anchors.margins: Tokens.space3
                spacing: Tokens.space1

                Text {
                    Layout.fillWidth: true
                    text: "Restored data is ready"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: restoreEncryptedBackupSection.restoreReceipt
                        + " You can open a profile from Local profiles in Backup."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: restoreEncryptedBackupSection.restoredTargetDir
                    textFormat: Text.PlainText
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideMiddle
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Button {
                        objectName: "restartWithRestoredProfileButton"
                        highlighted: true
                        text: restoreEncryptedBackupSection.restarting
                            ? "Restarting Chaft…" : "Restart with restored profile"
                        enabled: !restoreEncryptedBackupSection.restarting
                            && !app.workspaceOperationInFlight && !chaftController.encryptedBackupInFlight
                        onClicked: {
                            var error = backupSafetyRoot.restartProfile(function () {
                                return chaftController.restartWithRestoredRuntimeProfile(
                                    restoreEncryptedBackupSection.restoredTargetDir)
                            })
                            restoreEncryptedBackupSection.restoreStatusError = error.length > 0
                            restoreEncryptedBackupSection.restoreStatusMessage = error
                            restoreEncryptedBackupSection.restarting = error.length === 0
                        }
                    }

                    Button {
                        text: Qt.platform.os === "osx" ? "Open folder in Finder" : "Open folder"
                        onClicked: {
                            if (!chaftController.openContainingFolder(
                                    restoreEncryptedBackupSection.restoredTargetDir)) {
                                restoreEncryptedBackupSection.restoreStatusError = true
                                restoreEncryptedBackupSection.restoreStatusMessage =
                                    String(chaftController.syncStatus)
                            }
                        }
                    }
                }
            }
        }

        FileDialog {
            id: restoreBackupFileDialog
            title: "Choose encrypted Chaft backup"
            fileMode: FileDialog.OpenFile
            nameFilters: ["Chaft encrypted backup (*.chaft-backup)", "All files (*)"]
            onAccepted: {
                restoreEncryptedBackupSection.restoreBackupPath = app
                    ? app.localPathFromUrl(restoreBackupFileDialog.selectedFile)
                    : restoreBackupFileDialog.selectedFile.toString()
            }
        }

        FolderDialog {
            id: restoreTargetFolderDialog
            title: "Choose empty folder for restored Chaft data"
            onAccepted: {
                restoreEncryptedBackupSection.restoreTargetDir = app
                    ? app.localPathFromUrl(restoreTargetFolderDialog.selectedFolder)
                    : restoreTargetFolderDialog.selectedFolder.toString()
            }
        }

        Connections {
            target: chaftController
            function onRuntimeUnlockChanged() {
                if (!chaftController.runtimeUnlocked) {
                    restorePassphraseField.text = ""
                    restoreEncryptedBackupSection.restorePassphraseVisible = false
                }
            }
            function onEncryptedBackupRestored(success, message, summary) {
                backupSafetyRoot.encryptedBackupOperation = ""
                restoreEncryptedBackupSection.restoreStatusError = !success
                restoreEncryptedBackupSection.restoreStatusMessage = message
                if (success) {
                    restoreEncryptedBackupSection.restoredTargetDir =
                        String(summary.targetDataDir || "")
                    var count = Number(summary.restoredFileCount || 0)
                    restoreEncryptedBackupSection.restoreReceipt =
                        count + (count === 1 ? " file verified and restored." : " files verified and restored.")
                        + (summary.includesBlobs ? " Includes local media." : " Local media excluded.")
                    restoreEncryptedBackupSection.restoreStatusError = summary.savedToLocalProfiles === false
                    restoreEncryptedBackupSection.restoreStatusMessage = summary.savedToLocalProfiles === false
                        ? "The backup is restored. Keep this folder path to open it again later."
                        : ""
                    restorePassphraseField.text = ""
                    restoreEncryptedBackupSection.restorePassphraseVisible = false
                }
            }
        }
    }

    SetupSection {
        id: storageSection
        Layout.fillWidth: true
        visible: setupScroll.category === "advanced"
        title: "Local storage"
        collapsible: false

        readonly property var formatStatus: chaftController.storageFormatStatus || ({})

        Text {
            Layout.fillWidth: true
            text: "Storage format " + (storageSection.formatStatus.storageFormatVersion || 2)
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
        }

        Text {
            Layout.fillWidth: true
            text: "Pre-upgrade snapshots saved on this device · "
                + (storageSection.formatStatus.preUpgradeSnapshotCount || 0)
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        Button {
            text: "Open backup settings"
            flat: true
            onClicked: app.openSettings("backup")
        }
    }
}
