import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Chaft

Item {
    required property var root
    visible: false
    property alias attachmentDialog: attachmentDialog
    property alias externalLinkDialog: externalLinkDialog
    property alias externalLinkSkipConfirmation: externalLinkSkipConfirmation
    property alias infoDialog: infoDialog
    property alias pendingAccessRequestSaveDialog: pendingAccessRequestSaveDialog
    property alias postCreateExportDialog: postCreateExportDialog
    property alias saveAttachmentDialog: saveAttachmentDialog
    property alias saveKeyTransferDialog: saveKeyTransferDialog
    property alias workspaceCredentialDialog: workspaceCredentialDialog

    Dialog {
        id: infoDialog
        property string message: ""

        modal: true
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(440, parent ? parent.width - Tokens.space4 * 2 : 440)
        height: Math.min(implicitHeight, parent ? Math.max(180, parent.height - Tokens.space6) : implicitHeight)
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        onOpened: {
            Qt.callLater(function() {
                infoOkButton.forceActiveFocus()
            })
        }

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: Tokens.space3

            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: infoMessageText.implicitHeight
                clip: true
                contentWidth: availableWidth
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                ScrollBar.vertical.policy: ScrollBar.AsNeeded

                Text {
                    id: infoMessageText
                    width: parent.width
                    text: infoDialog.message
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }
            }

            Button {
                id: infoOkButton
                Layout.alignment: Qt.AlignRight
                highlighted: true
                text: "OK"
                onClicked: infoDialog.close()
            }
        }
    }

    Dialog {
        id: externalLinkDialog

        modal: true
        parent: Overlay.overlay
        anchors.centerIn: parent
        title: "Open link?"
        width: Math.min(500, parent ? parent.width - Tokens.space4 * 2 : 500)
        height: Math.min(implicitHeight, parent ? Math.max(220, parent.height - Tokens.space6) : implicitHeight)
        closePolicy: Popup.CloseOnEscape
        onOpened: externalLinkSkipConfirmation.checked = false

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                property string hostLabel: root.externalLinkHost(root.pendingExternalLink)
                text: hostLabel.length > 0
                    ? ("This opens " + hostLabel + " outside Chaft.")
                    : "This opens outside Chaft."
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
                wrapMode: Text.WordWrap
            }

            ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: Math.max(44, externalLinkText.implicitHeight + Tokens.space3)
                clip: true
                contentWidth: availableWidth
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                ScrollBar.vertical.policy: ScrollBar.AsNeeded

                Rectangle {
                    width: parent.width
                    implicitHeight: Math.max(44, externalLinkText.implicitHeight + Tokens.space3)
                    radius: Tokens.radiusSm
                    color: Tokens.surfaceRaised
                    border.color: Tokens.borderSubtle

                    Text {
                        id: externalLinkText
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: Tokens.space2
                        anchors.rightMargin: Tokens.space2
                        text: root.compactExternalLink(root.pendingExternalLink)
                        color: Tokens.textMuted
                        font.family: Tokens.fontMono
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WrapAnywhere
                    }
                }
            }

            CheckBox {
                id: externalLinkSkipConfirmation
                text: "Don't ask again"
                Accessible.name: "Do not ask again before opening external links"
            }

            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: Tokens.space2

                Button {
                    text: "Cancel"
                    onClicked: externalLinkDialog.close()
                }

                Button {
                    highlighted: true
                    text: "Open link"
                    enabled: root.pendingExternalLink.length > 0
                    onClicked: root.openPendingExternalLink()
                }
            }
        }
    }

    Dialog {
        id: postCreateExportDialog
        property string workspaceId: ""
        property bool advancedOpen: false
        property bool openRecoverySaveWhenReady: false
        property bool recoverySetupOpen: false
        property bool openedForNewWorkspace: false
        property bool keyKitBackedUp: false
        property bool explicitlyDeferred: false
        readonly property bool keyKitReady:
            chaftController.keyTransferJson.length > 0
            && root.keyTransferIsRecoveryBundle()
            && root.credentialWorkspaceId(chaftController.keyTransferJson)
                === postCreateExportDialog.workspaceId

        modal: true
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(root.width - 48, 560)
        height: Math.min(implicitHeight, Math.max(260, root.height - Tokens.space6))
        closePolicy: Popup.CloseOnEscape
        title: "Save recovery key backup"

        ScrollView {
            id: postCreateBodyScroll
            anchors.left: parent.left
            anchors.right: parent.right
            height: Math.min(
                postCreateBodyColumn.implicitHeight,
                postCreateExportDialog.availableHeight > 0
                    ? postCreateExportDialog.availableHeight
                    : Math.max(200, root.height - 140))
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

        ColumnLayout {
            id: postCreateBodyColumn
            width: postCreateBodyScroll.availableWidth
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                text: (root.workspaceSnapshot.name || "Your workspace")
                    + " is ready. Save an encrypted backup of your recovery keys "
                    + "so you can restore saved message keys on another device "
                    + "(adding another owner in People & Access protects admin control)."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            LabeledField {
                id: postCreateRecoveryPassphraseField
                Layout.fillWidth: true
                visible: postCreateExportDialog.recoverySetupOpen
                    && !postCreateExportDialog.keyKitReady
                label: "Backup passphrase"
                placeholderText: "At least 12 characters"
                echoMode: TextInput.Password
                requiredField: true
                errorText: text.length > 0 && text.trim().length === 0
                    ? "Passphrase cannot be blank spaces."
                    : (text.length > 0 && text.length < 12
                        ? "Use at least 12 characters."
                        : "")
                supportText: "Use at least 12 characters, and store this passphrase separately."
                onAccepted: {
                    if (text.trim().length > 0) {
                        postCreateRecoveryPassphraseConfirmationField.forceFieldFocus()
                    }
                }
            }

            LabeledField {
                id: postCreateRecoveryPassphraseConfirmationField
                Layout.fillWidth: true
                visible: postCreateRecoveryPassphraseField.visible
                label: "Confirm passphrase"
                placeholderText: "Enter the passphrase again"
                echoMode: TextInput.Password
                requiredField: true
                errorText: text.length > 0
                    && text !== postCreateRecoveryPassphraseField.text
                    ? "Passphrases do not match."
                    : ""
                onAccepted: {
                    if (postCreateRecoveryPassphraseField.text.trim().length > 0
                            && postCreateRecoveryPassphraseField.text.length >= 12
                            && text === postCreateRecoveryPassphraseField.text
                            && root.runtimeWorkReady
                            && !root.workspaceOperationInFlight
                            && !root.pendingEntryDisplayNameUpdateInFlight) {
                        postCreateExportDialog.openRecoverySaveWhenReady =
                            chaftController.exportRecoveryBundle(
                                postCreateRecoveryPassphraseField.text)
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    id: postCreateStartButton
                    text: postCreateExportDialog.keyKitBackedUp
                        ? "Done"
                        : "Not now"
                    enabled: !chaftController.keyTransferInFlight
                        && !postCreateExportDialog.openRecoverySaveWhenReady
                    Accessible.name: text
                    onClicked: {
                        if (!postCreateExportDialog.keyKitBackedUp) {
                            postCreateExportDialog.explicitlyDeferred = true
                            root.setKeyKitReminder(
                                postCreateExportDialog.workspaceId, false)
                        }
                        postCreateExportDialog.close()
                    }
                }

                Item {
                    Layout.fillWidth: true
                }

                Button {
                    id: postCreateKeyKitButton
                    highlighted: true
                    text: postCreateExportDialog.keyKitReady
                        ? "Save backup file"
                        : (postCreateExportDialog.recoverySetupOpen
                            ? "Create recovery backup"
                            : "Create backup")
                    Accessible.name: text
                    enabled: root.runtimeWorkReady
                        && !chaftController.keyTransferInFlight
                        && !root.workspaceOperationInFlight
                        && !root.pendingEntryDisplayNameUpdateInFlight
                        && (postCreateExportDialog.keyKitReady
                            || !postCreateExportDialog.recoverySetupOpen
                            || (postCreateRecoveryPassphraseField.text.trim().length > 0
                                && postCreateRecoveryPassphraseField.text.length >= 12
                                && postCreateRecoveryPassphraseConfirmationField.text
                                    === postCreateRecoveryPassphraseField.text))
                    onClicked: {
                        if (postCreateExportDialog.keyKitReady) {
                            root.openSaveKeyTransferDialog("recovery key backup")
                            return
                        }
                        if (!postCreateExportDialog.recoverySetupOpen) {
                            postCreateExportDialog.recoverySetupOpen = true
                            Qt.callLater(function() {
                                postCreateRecoveryPassphraseField.forceFieldFocus()
                            })
                            return
                        }
                        postCreateExportDialog.openRecoverySaveWhenReady =
                            chaftController.exportRecoveryBundle(
                                postCreateRecoveryPassphraseField.text)
                    }
                }
            }

            Button {
                Layout.alignment: Qt.AlignLeft
                flat: true
                visible: postCreateExportDialog.keyKitReady
                text: postCreateExportDialog.advancedOpen ? "Hide raw backup text" : "Show raw backup text"
                onClicked: postCreateExportDialog.advancedOpen = !postCreateExportDialog.advancedOpen
            }

            TextArea {
                Layout.fillWidth: true
                Layout.preferredHeight: 132
                visible: postCreateExportDialog.keyKitReady
                    && postCreateExportDialog.advancedOpen
                readOnly: true
                text: chaftController.keyTransferJson
                Accessible.name: "Recovery key backup data"
                color: Tokens.textStrong
                wrapMode: TextEdit.WrapAnywhere
                background: Rectangle {
                    radius: Tokens.radiusMd
                    color: Tokens.sidebarInput
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: postCreateExportDialog.keyKitReady
                    && postCreateExportDialog.advancedOpen
                spacing: Tokens.space2

                Button {
                    text: "Copy text"
                    enabled: postCreateExportDialog.keyKitReady
                    onClicked: {
                        if (root.copyTextToClipboard(
                                chaftController.keyTransferJson,
                                "recovery key backup")) {
                            root.toastHost.show(
                                "info",
                                "Copied. Store it somewhere safe offline.",
                                "",
                                "",
                                5000)
                        }
                    }
                }
            }
        }
        }

        Connections {
            target: root
            function onKeyTransferFileSaveFinished(success, label,
                                                   artifactKind,
                                                   operationToken) {
                var normalizedLabel = String(label || "").toLowerCase()
                if (postCreateExportDialog.visible && success
                        && (normalizedLabel.indexOf("recovery") >= 0
                            || normalizedLabel.indexOf("key kit") >= 0)) {
                    postCreateExportDialog.keyKitBackedUp = true
                    root.setKeyKitReminder(
                        postCreateExportDialog.workspaceId, false)
                }
            }
        }

        onOpened: {
            Qt.callLater(function() {
                if (postCreateExportDialog.keyKitReady
                        && postCreateKeyKitButton.enabled) {
                    postCreateKeyKitButton.forceActiveFocus()
                } else if (postCreateRecoveryPassphraseField.visible) {
                    postCreateRecoveryPassphraseField.forceFieldFocus()
                } else {
                    postCreateKeyKitButton.forceActiveFocus()
                }
            })
        }
        onClosed: {
            var shouldRemind = postCreateExportDialog.openedForNewWorkspace
                && !postCreateExportDialog.keyKitBackedUp
                && postCreateExportDialog.explicitlyDeferred
            postCreateRecoveryPassphraseField.text = ""
            postCreateRecoveryPassphraseConfirmationField.text = ""
            postCreateExportDialog.advancedOpen = false
            postCreateExportDialog.openRecoverySaveWhenReady = false
            postCreateExportDialog.recoverySetupOpen = false
            postCreateExportDialog.openedForNewWorkspace = false
            postCreateExportDialog.keyKitBackedUp = false
            postCreateExportDialog.explicitlyDeferred = false
            postCreateExportDialog.workspaceId = ""
            if (shouldRemind) {
                root.toastHost.show(
                    "info",
                    "You can save a recovery key backup anytime in Settings → Safety.",
                    "Open Safety",
                    "open-safety-settings",
                    6000)
            }
        }
    }

    Dialog {
        id: runtimeUnlockDialog
        property string unlockError: ""
        property bool showPassphrase: false

        modal: true
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(root.width - 48, 420)
        height: Math.min(implicitHeight, Math.max(220, root.height - Tokens.space6))
        visible: chaftController.runtimeUnlockRequired && !root.runtimeUnlockDismissed
        closePolicy: Popup.CloseOnEscape
        title: "Unlock workspace"

        function attemptUnlock() {
            if (runtimePassphraseField.text.trim().length === 0) {
                return
            }
            if (chaftController.unlockRuntime(runtimePassphraseField.text)) {
                runtimeUnlockDialog.unlockError = ""
                runtimePassphraseField.text = ""
            } else {
                runtimeUnlockDialog.unlockError = "Passphrase did not unlock this workspace. Check it and try again."
                runtimePassphraseField.forceFieldFocus()
            }
        }

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                text: "Enter your workspace passphrase to read messages and manage access on this device."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                LabeledField {
                    id: runtimePassphraseField
                    Layout.fillWidth: true
                    label: "Workspace passphrase"
                    placeholderText: "Enter passphrase"
                    echoMode: runtimeUnlockDialog.showPassphrase
                        ? TextInput.Normal
                        : TextInput.Password
                    errorText: runtimeUnlockDialog.unlockError
                    onTextChanged: {
                        if (runtimeUnlockDialog.unlockError.length > 0) {
                            runtimeUnlockDialog.unlockError = ""
                        }
                    }
                    onAccepted: runtimeUnlockDialog.attemptUnlock()
                }

                Button {
                    Layout.alignment: Qt.AlignBottom
                    Layout.bottomMargin: runtimeUnlockDialog.unlockError.length > 0 ? 18 : 0
                    text: runtimeUnlockDialog.showPassphrase ? "Hide" : "Show"
                    Accessible.name: runtimeUnlockDialog.showPassphrase
                        ? "Hide passphrase"
                        : "Show passphrase"
                    onClicked: runtimeUnlockDialog.showPassphrase =
                        !runtimeUnlockDialog.showPassphrase
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Item {
                    Layout.fillWidth: true
                }

                Button {
                    text: "Not now"
                    Accessible.name: "Unlock workspace later"
                    onClicked: {
                        runtimePassphraseField.text = ""
                        runtimeUnlockDialog.unlockError = ""
                        root.runtimeUnlockDismissed = true
                    }
                }

                Button {
                    highlighted: true
                    text: "Unlock"
                    enabled: runtimePassphraseField.text.trim().length > 0
                    Accessible.name: "Unlock workspace"
                    onClicked: runtimeUnlockDialog.attemptUnlock()
                }
            }
        }

        onRejected: {
            runtimePassphraseField.text = ""
            runtimeUnlockDialog.unlockError = ""
            root.runtimeUnlockDismissed = true
        }

        onOpened: {
            runtimeUnlockDialog.unlockError = ""
            runtimeUnlockDialog.showPassphrase = false
            Qt.callLater(function() {
                runtimePassphraseField.forceFieldFocus()
            })
        }

        onVisibleChanged: {
            if (visible) {
                runtimeUnlockDialog.unlockError = ""
                Qt.callLater(function() {
                    runtimePassphraseField.forceFieldFocus()
                })
            } else {
                runtimePassphraseField.text = ""
                runtimeUnlockDialog.unlockError = ""
            }
        }
    }

    FileDialog {
        id: attachmentDialog
        property string pendingText: ""
        property string pendingWorkspaceId: ""
        property string pendingChannelId: ""
        property string pendingReplyToMessageId: ""
        title: "Attach file"
        fileMode: FileDialog.OpenFile
        onAccepted: {
            var filePath = root.localPathFromUrl(selectedFile).trim()
            var sent = false
            if (!root.composerOperationPending
                    && pendingWorkspaceId === root.currentWorkspaceId()) {
                sent = pendingReplyToMessageId.length > 0
                    ? chaftController.sendAttachmentReply(
                        pendingChannelId,
                        pendingReplyToMessageId,
                        pendingText,
                        filePath,
                        ""
                    )
                    : chaftController.sendAttachment(pendingChannelId, pendingText, filePath, "")
            }
            if (sent) {
                root.beginComposerOperation(
                    "attachment",
                    pendingWorkspaceId,
                    pendingChannelId,
                    pendingReplyToMessageId,
                    "",
                    pendingText,
                    filePath)
            }
            pendingText = ""
            pendingWorkspaceId = ""
            pendingChannelId = ""
            pendingReplyToMessageId = ""
        }
        onRejected: {
            pendingText = ""
            pendingWorkspaceId = ""
            pendingChannelId = ""
            pendingReplyToMessageId = ""
        }
    }

    FileDialog {
        id: workspaceCredentialDialog
        title: root.workspaceEntryDialog.keyKitMode
            ? "Open recovery key backup"
            : "Open invite, workspace request link, recovery key backup, or access file"
        fileMode: FileDialog.OpenFile
        nameFilters: root.workspaceCredentialNameFilters(
            root.workspaceEntryDialog.keyKitMode)
        onAccepted: {
            root.loadWorkspaceCredentialUrl(selectedFile)
        }
    }

    FileDialog {
        id: saveAttachmentDialog
        property string messageId: ""
        property string attachmentSelector: ""
        property string displayName: ""
        title: displayName.length > 0 ? "Save " + displayName : "Save attachment"
        fileMode: FileDialog.SaveFile
        onAccepted: {
            var outputPath = root.localPathFromUrl(selectedFile)
            chaftController.saveAttachment(messageId, attachmentSelector, outputPath)
            messageId = ""
            attachmentSelector = ""
            displayName = ""
        }
        onRejected: {
            messageId = ""
            attachmentSelector = ""
            displayName = ""
        }
    }

    FileDialog {
        id: saveKeyTransferDialog
        property string transferLabel: "support detail"
        property string transferText: ""
        property string transferKind: ""
        property string operationToken: ""
        property bool trackPendingAccessRequest: false
        title: "Save " + transferLabel
        fileMode: FileDialog.SaveFile
        nameFilters: root.keyTransferNameFilters(transferLabel)
        onAccepted: {
            var savedLabel = transferLabel
            var savedText = transferText
            var savedKind = transferKind
            var savedToken = operationToken
            var shouldTrackPendingAccessRequest = trackPendingAccessRequest
            var outputPath = root.outputPathWithExtension(
                root.localPathFromUrl(selectedFile),
                root.keyTransferFileExtension(savedLabel))
            var saved = chaftController.saveTextFile(
                outputPath,
                savedText,
                savedLabel)
            if (saved && shouldTrackPendingAccessRequest) {
                saved = root.recordPendingAccessRequestFromArtifact(
                    "file_ready", savedText)
            }
            root.keyTransferFileSaveFinished(
                saved, savedLabel, savedKind, savedToken)
            transferLabel = "support detail"
            transferText = ""
            transferKind = ""
            operationToken = ""
            trackPendingAccessRequest = false
        }
        onRejected: {
            transferLabel = "support detail"
            transferText = ""
            transferKind = ""
            operationToken = ""
            trackPendingAccessRequest = false
        }
    }

    FileDialog {
        id: pendingAccessRequestSaveDialog
        title: "Save " + root.pendingAccessRequestSaveLabel
        fileMode: FileDialog.SaveFile
        nameFilters: root.pendingAccessRequestSaveLabel === "join request"
            ? [ "Chaft join requests (*.chaftrequest)", "Older support files (*.json)", "All files (*)" ]
            : [ "Chaft access requests (*.chaftrequest)", "Older support files (*.json)", "All files (*)" ]
        onAccepted: {
            var outputPath = root.outputPathWithExtension(
                root.localPathFromUrl(selectedFile),
                ".chaftrequest")
            var saved = chaftController.saveTextFile(
                outputPath,
                root.pendingAccessRequestSaveText,
                root.pendingAccessRequestSaveLabel)
            if (saved && root.pendingAccessRequestSaveKey.length > 0) {
                var pendingRow = root.pendingAccessRequestRowByKey(
                    root.pendingAccessRequestSaveKey)
                if (String(pendingRow.status || "").trim() !== "sent") {
                    root.updatePendingAccessRequestStatus(
                        pendingRow, "file_ready", "")
                }
            }
            root.pendingAccessRequestSaveText = ""
            root.pendingAccessRequestSaveKey = ""
            root.pendingAccessRequestSaveLabel = "access request"
        }
        onRejected: {
            root.pendingAccessRequestSaveText = ""
            root.pendingAccessRequestSaveKey = ""
            root.pendingAccessRequestSaveLabel = "access request"
        }
    }
}
