import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Chaft

SetupSection {
    id: encryptedFullBackupSection
    objectName: "encryptedFullBackupSection"
    Layout.fillWidth: true
    title: "Back up Chaft"
    collapsible: false

    required property var app
    required property var controller
    property bool saving: false
    property string unlockStatus: ""
    property bool unlockAttempted: false
    readonly property bool locked: controller.runtimeLocked || controller.runtimeUnlockRequired
    readonly property bool readyToSave: controller.encryptedBackupSourceAvailable
        && !locked && !controller.encryptedBackupInFlight

    function clearPassphrases() {
        runtimePassphrase.text = ""
        fullBackupPassphraseField.text = ""
        fullBackupPassphraseConfirmField.text = ""
        backupPassphraseVisible = false
    }

    function unlockForBackup() {
        if (controller.runtimeUnlockInFlight || runtimePassphrase.text.trim().length === 0) {
            return
        }
        unlockAttempted = true
        unlockStatus = ""
        if (controller.unlockRuntime(runtimePassphrase.text)) {
            runtimePassphrase.text = ""
        } else {
            unlockStatus = String(controller.runtimeUnlockError || "Couldn’t unlock this local profile. Try again.")
            runtimePassphrase.forceFieldFocus()
        }
    }

    property string backupStatusMessage: ""
    property bool backupStatusError: false
    property bool backupPassphraseVisible: false
    property string savedBackupPath: ""

    function saveEncryptedBackup(fileUrl, passphrase, includeBlobs) {
        if (encryptedFullBackupSection.controller.encryptedBackupInFlight) {
            return false
        }
        backupStatusMessage = ""
        backupStatusError = false
        savedBackupPath = ""
        saving = true
        var accepted = encryptedFullBackupSection.controller.exportEncryptedBackup(fileUrl, passphrase, includeBlobs)
        if (!accepted) {
            saving = false
        }
        return accepted
    }

    Text {
        Layout.fillWidth: true
        text: encryptedFullBackupSection.controller.encryptedBackupSourceAvailable
            ? "Save your identity, workspaces, locally available history, and settings in a passphrase-protected file."
            : "There is no local Chaft profile to back up on this device."
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
    }

    LabeledField {
        id: runtimePassphrase
        objectName: "encryptedBackupRuntimePassphrase"
        Layout.fillWidth: true
        visible: encryptedFullBackupSection.controller.encryptedBackupSourceAvailable
            && encryptedFullBackupSection.locked
        label: "Chaft unlock passphrase"
        placeholderText: "Enter your current passphrase"
        echoMode: TextInput.Password
        errorText: encryptedFullBackupSection.unlockStatus
        onAccepted: encryptedFullBackupSection.unlockForBackup()
    }

    Button {
        objectName: "unlockForEncryptedBackupButton"
        visible: runtimePassphrase.visible
        enabled: runtimePassphrase.text.trim().length > 0
            && !encryptedFullBackupSection.controller.encryptedBackupInFlight
        text: "Unlock to back up"
        onClicked: encryptedFullBackupSection.unlockForBackup()
    }

    RowLayout {
        Layout.fillWidth: true
        visible: encryptedFullBackupSection.controller.encryptedBackupSourceAvailable
            && !encryptedFullBackupSection.locked
        spacing: Tokens.space2
        enabled: encryptedFullBackupSection.readyToSave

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
        visible: encryptedFullBackupSection.controller.encryptedBackupSourceAvailable
            && !encryptedFullBackupSection.locked
        enabled: encryptedFullBackupSection.readyToSave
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
        visible: encryptedFullBackupSection.controller.encryptedBackupSourceAvailable
            && !encryptedFullBackupSection.locked
        enabled: encryptedFullBackupSection.readyToSave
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
            visible: encryptedFullBackupSection.controller.encryptedBackupSourceAvailable
                && !encryptedFullBackupSection.locked
            enabled: encryptedFullBackupSection.readyToSave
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
            if (!encryptedFullBackupSection.controller.openContainingFolder(encryptedFullBackupSection.savedBackupPath)) {
                encryptedFullBackupSection.backupStatusError = true
                encryptedFullBackupSection.backupStatusMessage = String(encryptedFullBackupSection.controller.syncStatus)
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
        target: encryptedFullBackupSection.controller
        function onRuntimeUnlockChanged() {
            if (!encryptedFullBackupSection.controller.runtimeUnlocked) {
                encryptedFullBackupSection.clearPassphrases()
                if (encryptedFullBackupSection.unlockAttempted && encryptedFullBackupSection.locked) {
                    encryptedFullBackupSection.unlockStatus = String(
                        encryptedFullBackupSection.controller.runtimeUnlockError || "")
                    if (encryptedFullBackupSection.unlockStatus) {
                        runtimePassphrase.forceFieldFocus()
                    }
                }
            }
        }
        function onEncryptedBackupFinished(success, message, summary) {
            if (!encryptedFullBackupSection.saving) {
                return
            }
            encryptedFullBackupSection.saving = false
            encryptedFullBackupSection.backupStatusError = !success
            encryptedFullBackupSection.backupStatusMessage = message
            if (success) {
                encryptedFullBackupSection.savedBackupPath = String(summary.outputPath || "")
                var count = Number(summary.fileCount || 0)
                encryptedFullBackupSection.backupStatusMessage =
                    "Encrypted backup saved " + new Date().toLocaleString()
                    + " · " + count + (count === 1 ? " file" : " files")
                    + (summary.includesBlobs ? " · Includes local media" : " · Local media excluded")
                encryptedFullBackupSection.clearPassphrases()
                encryptedFullBackupSection.unlockAttempted = false
            }
        }
    }
}
