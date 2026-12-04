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
    property alias softwareUpdatesDialog: softwareUpdatesDialog
    property alias infoDialog: infoDialog
    property alias pendingAccessRequestSaveDialog: pendingAccessRequestSaveDialog
    property alias postCreateExportDialog: postCreateExportDialog
    property alias saveAttachmentDialog: saveAttachmentDialog
    property alias saveKeyTransferDialog: saveKeyTransferDialog
    property alias workspaceCredentialDialog: workspaceCredentialDialog
    property alias workspaceRequestsDialog: workspaceRequestsDialog

    Dialog {
        id: workspaceRequestsDialog
        objectName: "workspaceRequestsDialog"
        property bool showHidden: false
        readonly property var hiddenRows: root.pendingAccessRequests.filter(function(row) {
            return row.reminderHidden
        })
        readonly property var visibleRows: showHidden ? hiddenRows : root.visiblePendingAccessRequests

        parent: Overlay.overlay
        anchors.centerIn: parent
        title: "Workspace requests"
        modal: true
        width: Math.min(620, parent ? parent.width - Tokens.space4 * 2 : 620)
        height: Math.min(implicitHeight, parent ? parent.height - Tokens.space5 * 2 : 640)
        closePolicy: Popup.CloseOnEscape

        onOpened: activeRequestsButton.forceActiveFocus()
        onClosed: showHidden = false
        onShowHiddenChanged: {
            if (workspaceRequestsScroll.contentItem) {
                workspaceRequestsScroll.contentItem.contentY = 0
            }
        }

        contentItem: ColumnLayout {
            spacing: Tokens.space3

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    id: activeRequestsButton
                    objectName: "workspaceRequestsActiveTab"
                    checkable: true
                    checked: !workspaceRequestsDialog.showHidden
                    text: "Active (" + root.visiblePendingAccessRequests.length + ")"
                    onClicked: workspaceRequestsDialog.showHidden = false
                }

                Button {
                    objectName: "workspaceRequestsHiddenTab"
                    checkable: true
                    checked: workspaceRequestsDialog.showHidden
                    text: "Hidden (" + workspaceRequestsDialog.hiddenRows.length + ")"
                    onClicked: workspaceRequestsDialog.showHidden = true
                }
            }

            Text {
                Layout.fillWidth: true
                visible: workspaceRequestsDialog.visibleRows.length === 0
                text: workspaceRequestsDialog.showHidden ? "No hidden requests" : "No active requests"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
            }

            ScrollView {
                id: workspaceRequestsScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 0
                Layout.preferredHeight: workspaceRequestsList.implicitHeight
                visible: workspaceRequestsDialog.visibleRows.length > 0
                clip: true
                contentWidth: availableWidth
                contentHeight: workspaceRequestsList.implicitHeight
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                WorkspaceRequestList {
                    id: workspaceRequestsList
                    width: workspaceRequestsScroll.availableWidth
                    app: root
                    rows: workspaceRequestsDialog.visibleRows
                    onInviteOpened: workspaceRequestsDialog.close()
                }
            }

            Button {
                Layout.alignment: Qt.AlignRight
                text: "Close"
                onClicked: workspaceRequestsDialog.close()
            }
        }
    }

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
        id: softwareUpdatesDialog
        objectName: "softwareUpdatesDialog"
        property string handoffError: ""
        property bool downloadOpened: false
        readonly property bool hasChecksum: /^[0-9a-f]{64}$/i.test(
            String(updateController.latestSha256 || ""))
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        title: "Software updates"
        width: Math.min(440, parent.width - Tokens.space4 * 2)
        closePolicy: Popup.CloseOnEscape
        onOpened: {
            handoffError = ""
            downloadOpened = false
        }

        contentItem: ColumnLayout {
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                text: "Installed version " + updateController.currentVersion
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: updateController.checking ? "Checking for updates…" : updateController.statusMessage
                visible: text.length > 0
                textFormat: Text.PlainText
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: softwareUpdatesDialog.downloadOpened
                    ? "Opened the download in your browser."
                    : "Download opens in your browser."
                visible: updateController.updateAvailable
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: updateController.updateAvailable && Qt.platform.os === "osx"
                text: "After the download, quit Chaft. Open the disk image, replace Chaft in Applications, then reopen it."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                visible: updateController.updateAvailable
                    && (softwareUpdatesDialog.hasChecksum || updateController.latestSigningStatus === "notarized")

                Text {
                    Layout.fillWidth: true
                    visible: updateController.latestSigningStatus === "notarized"
                    text: "The release lists an Apple-notarized package."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Button {
                    visible: softwareUpdatesDialog.hasChecksum
                    flat: true
                    text: "Copy SHA-256"
                    Accessible.name: "Copy download checksum"
                    onClicked: root.copyTextToClipboard(updateController.latestSha256, "download checksum")
                }
            }

            Text {
                Layout.fillWidth: true
                visible: text.length > 0
                text: softwareUpdatesDialog.handoffError
                color: Tokens.dangerText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage
            }

            RowLayout {
                Layout.fillWidth: true

                Button {
                    text: "Release notes"
                    flat: true
                    onClicked: {
                        softwareUpdatesDialog.handoffError = updateController.openReleaseNotes()
                            ? "" : "Could not open release notes. Try again in your browser."
                    }
                }

                Item { Layout.fillWidth: true }

                Button {
                    text: "Close"
                    onClicked: softwareUpdatesDialog.close()
                }

                Button {
                    highlighted: true
                    text: updateController.updateAvailable
                        ? "Download " + updateController.latestVersion : "Check for updates"
                    enabled: !updateController.checking
                    onClicked: {
                        softwareUpdatesDialog.handoffError = ""
                        if (!updateController.updateAvailable) {
                            softwareUpdatesDialog.downloadOpened = false
                            updateController.checkForUpdates()
                        } else {
                            softwareUpdatesDialog.downloadOpened = updateController.openUpdateDownload()
                            if (!softwareUpdatesDialog.downloadOpened) {
                                softwareUpdatesDialog.handoffError = "Could not open the download. Try again or check the release notes."
                            }
                        }
                    }
                }
            }
        }
    }

    Dialog {
        id: externalLinkDialog
        objectName: "externalMessageLinkDialog"
        readonly property var destination: chaftController.externalMessageLinkDetails(root.pendingExternalLink)
        property bool copied: false

        modal: true
        parent: Overlay.overlay
        anchors.centerIn: parent
        title: destination.mail ? "Open in Mail?" : "Open in Browser?"
        width: Math.min(500, parent ? parent.width - Tokens.space4 * 2 : 500)
        height: Math.min(implicitHeight, parent ? Math.max(220, parent.height - Tokens.space6) : implicitHeight)
        closePolicy: Popup.CloseOnEscape
        onOpened: copied = false
        onClosed: {
            root.pendingExternalLink = ""
            root.externalLinkError = ""
        }

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                text: String(externalLinkDialog.destination.destination || "")
                textFormat: Text.PlainText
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
                        text: root.pendingExternalLink
                        textFormat: Text.PlainText
                        color: Tokens.textMuted
                        font.family: Tokens.fontMono
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WrapAnywhere
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                visible: root.externalLinkError.length > 0
                text: root.externalLinkError
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: Tokens.dangerText
                Accessible.role: Accessible.AlertMessage
            }

            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: Tokens.space2

                Button {
                    text: externalLinkDialog.copied ? "Copied" : "Copy link"
                    onClicked: externalLinkDialog.copied = root.copyTextToClipboard(root.pendingExternalLink, "link")
                }

                Button {
                    text: "Cancel"
                    onClicked: externalLinkDialog.close()
                }

                Button {
                    highlighted: true
                    text: externalLinkDialog.destination.mail ? "Open in Mail" : "Open in Browser"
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
        title: "Back up message keys"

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
                text: postCreateExportDialog.keyKitBackedUp
                    ? "Message key backup saved."
                    : "Save a passphrase-protected copy of the message keys on this device. "
                        + "To use it elsewhere, that device still needs workspace access."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            LabeledField {
                id: postCreateRecoveryPassphraseField
                Layout.fillWidth: true
                visible: postCreateExportDialog.recoverySetupOpen
                    && !postCreateExportDialog.keyKitReady
                    && !postCreateExportDialog.keyKitBackedUp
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
                    visible: !postCreateExportDialog.keyKitBackedUp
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
            var workspaceId = postCreateExportDialog.workspaceId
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
                root.showMessageKeyBackupReminder(workspaceId)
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
        property string pendingDraftContext: ""
        title: "Add files to draft"
        fileMode: FileDialog.OpenFiles
        onAccepted: {
            root.composer.stageAttachments(pendingDraftContext, selectedFiles)
            pendingDraftContext = ""
        }
        onRejected: pendingDraftContext = ""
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
        property string workspaceId: ""
        property string messageId: ""
        property string attachmentSelector: ""
        property string displayName: ""
        title: displayName.length > 0 ? "Save " + displayName : "Save attachment"
        fileMode: FileDialog.SaveFile
        onAccepted: {
            var outputPath = root.localPathFromUrl(selectedFile)
            if (!root.runtimeWorkReady || workspaceId !== root.currentWorkspaceId()) {
                root.showAttachmentSaveResult(outputPath, false,
                    "Workspace access changed. Open the file from its conversation and try again.")
            } else if (!chaftController.saveAttachment(messageId, attachmentSelector, outputPath)) {
                root.showAttachmentSaveResult(outputPath, false, chaftController.syncStatus)
            }
            workspaceId = ""
            messageId = ""
            attachmentSelector = ""
            displayName = ""
        }
        onRejected: {
            workspaceId = ""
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
        property bool transferIsRecoveryBundle: false
        property string operationToken: ""
        property bool trackPendingAccessRequest: false
        title: transferIsRecoveryBundle ? "Save message key backup" : "Save " + transferLabel
        fileMode: FileDialog.SaveFile
        nameFilters: root.keyTransferNameFilters(transferLabel)

        function releaseMatchingRecoveryBundle() {
            if (transferIsRecoveryBundle
                    && root.keyTransferIsRecoveryBundle()
                    && root.keyTransferFileText() === transferText) {
                chaftController.clearKeyTransferJson()
            }
        }

        function resetTransfer() {
            transferLabel = "support detail"
            transferText = ""
            transferKind = ""
            transferIsRecoveryBundle = false
            operationToken = ""
            trackPendingAccessRequest = false
        }

        function saveTransferTo(outputPath) {
            var savedLabel = transferLabel
            var savedText = transferText
            var savedKind = transferKind
            var savedToken = operationToken
            var recoveryBundleMatches = !transferIsRecoveryBundle
                || (root.keyTransferIsRecoveryBundle()
                    && root.keyTransferFileText() === savedText
                    && root.credentialWorkspaceId(savedText) === root.currentWorkspaceId())
            var fileWritten = recoveryBundleMatches && chaftController.saveTextFile(
                outputPath, savedText, transferIsRecoveryBundle ? "message key backup" : savedLabel)
            var saved = fileWritten
            if (saved && trackPendingAccessRequest) {
                saved = root.recordPendingAccessRequestFromArtifact(
                    "file_ready", savedText)
            }
            root.keyTransferFileSaveFinished(
                saved, savedLabel, savedKind, savedToken, fileWritten ? outputPath.trim() : "")
            if (saved) {
                if (transferIsRecoveryBundle) {
                    root.setKeyKitReminder(root.currentWorkspaceId(), false)
                    root.toastHost.show("success", "Message key backup saved.")
                }
                releaseMatchingRecoveryBundle()
            } else if (transferIsRecoveryBundle) {
                root.toastHost.show("error", recoveryBundleMatches
                    ? "Message key backup could not be saved. Choose another location."
                    : "The prepared backup changed. Prepare a new message key backup.")
            }
            resetTransfer()
            return saved
        }

        onAccepted: {
            saveTransferTo(root.outputPathWithExtension(
                root.localPathFromUrl(selectedFile),
                root.keyTransferFileExtension(transferLabel)))
        }
        onRejected: {
            releaseMatchingRecoveryBundle()
            resetTransfer()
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
