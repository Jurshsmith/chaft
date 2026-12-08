import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Chaft

Item {
    required property var root
    visible: false
    property alias confirmDialog: confirmDialog
    property alias reactionDetailsDialog: reactionDetailsDialog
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

    ConfirmDialog {
        id: confirmDialog
        parent: Overlay.overlay
        onConfirmed: function (contextId) {
            var id = String(contextId || "")
            if (id === "close-with-unsaved-drafts") {
                root.closeWithUnsavedDrafts = true
                Qt.callLater(function() { root.close() })
            } else if (id === "lock-with-unsaved-drafts") {
                if (!root.composerContextChangeBlocked(true)) {
                    chaftController.clearRuntimeUnlock()
                }
            } else if (id.indexOf("remove-member:") === 0) {
                var memberTarget = id.slice("remove-member:".length).split("::")
                if ((memberTarget.length === 2 || memberTarget.length === 3)
                        && decodeURIComponent(memberTarget[0]) === root.currentWorkspaceId()) {
                    var targetDevice = decodeURIComponent(memberTarget[1])
                    if (memberTarget.length === 3) {
                        var member = root.memberByDeviceId(targetDevice)
                        if (!member || member.membershipEventId !== decodeURIComponent(memberTarget[2])) {
                            root.toastHost.show("info", "The device’s access changed.",
                                "Verify the leave request again before removing the device.", "", 5000)
                            return
                        }
                    }
                    chaftController.removeMember(targetDevice)
                }
            } else if (id.indexOf("update-member-role:") === 0) {
                var roleTarget = id.slice("update-member-role:".length).split("::")
                if (roleTarget.length === 3
                        && decodeURIComponent(roleTarget[0]) === root.currentWorkspaceId()) {
                    chaftController.updateMemberRole(decodeURIComponent(roleTarget[1]), roleTarget[2])
                }
            } else if (id.indexOf("revoke-workspace-invite:") === 0) {
                chaftController.resolveWorkspaceInvite(
                    id.slice("revoke-workspace-invite:".length),
                    "revoked")
            } else if (id.indexOf("decline-join-request:") === 0) {
                var declineTarget = id.slice("decline-join-request:".length)
                var declineSeparator = declineTarget.indexOf("::")
                var declineRequestId = declineSeparator >= 0
                    ? decodeURIComponent(declineTarget.slice(0, declineSeparator))
                    : declineTarget
                var declineResponseEndpoint = declineSeparator >= 0
                    ? decodeURIComponent(declineTarget.slice(declineSeparator + 2))
                    : ""
                chaftController.resolveWorkspaceJoinRequest(
                    declineRequestId,
                    "declined",
                    declineResponseEndpoint)
            } else if (id.indexOf("revoke-join-request:") === 0) {
                var revokeJoinTarget = id.slice("revoke-join-request:".length)
                var revokeJoinSeparator = revokeJoinTarget.indexOf("::")
                var revokeJoinRequestId = revokeJoinSeparator >= 0
                    ? decodeURIComponent(revokeJoinTarget.slice(0, revokeJoinSeparator))
                    : revokeJoinTarget
                var revokeJoinResponseEndpoint = revokeJoinSeparator >= 0
                    ? decodeURIComponent(revokeJoinTarget.slice(revokeJoinSeparator + 2))
                    : ""
                chaftController.resolveWorkspaceJoinRequest(
                    revokeJoinRequestId,
                    "revoked",
                    revokeJoinResponseEndpoint)
            } else if (id.indexOf("replace-workspace-invite:") === 0) {
                root.setupPanel.startPendingWorkspaceInviteReplacement(
                    id.slice("replace-workspace-invite:".length))
            } else if (id === "finish-access-response") {
                root.setupPanel.finishAccessResponse()
            } else if (id.indexOf("dismiss-pending-access-request:") === 0) {
                root.dismissPendingAccessRequest({
                    key: id.slice("dismiss-pending-access-request:".length)
                })
            } else if (id.indexOf("hide-first-sync-waiting:") === 0) {
                root.clearJoinWaitingForPeer(id.slice("hide-first-sync-waiting:".length))
            } else if (id.indexOf("grant-unnamed-channel-device:") === 0) {
                var grantTarget = id.slice("grant-unnamed-channel-device:".length).split("::")
                if (grantTarget.length === 3
                        && decodeURIComponent(grantTarget[0]) === root.currentWorkspaceId()
                        && decodeURIComponent(grantTarget[1]) === root.selectedChannelKey
                        && root.runtimeWorkReady && root.canManageWorkspaceAccess()) {
                    var grantDeviceId = decodeURIComponent(grantTarget[2])
                    var stillEligible = root.selectedChannelGrantCandidates.some(function(candidate) {
                        return candidate.deviceId === grantDeviceId
                    })
                    if (stillEligible) chaftController.addChannelMember(root.selectedChannelKey, grantDeviceId)
                }
            } else if (id.indexOf("revoke-channel-member:") === 0) {
                var revokeTarget = id.slice("revoke-channel-member:".length)
                var revokeChannelId = root.selectedChannelKey
                var revokeDeviceId = revokeTarget
                var revokeSeparator = revokeTarget.indexOf("::")
                if (revokeSeparator >= 0) {
                    revokeChannelId = revokeTarget.slice(0, revokeSeparator)
                    revokeDeviceId = revokeTarget.slice(revokeSeparator + 2)
                }
                chaftController.removeChannelMember(revokeChannelId, revokeDeviceId)
            } else if (id.indexOf("leave-private-room:") === 0) {
                var leaveChannelId = id.slice("leave-private-room:".length)
                if (leaveChannelId.length > 0 && chaftController.deviceId.length > 0) {
                    chaftController.removeChannelMember(
                        leaveChannelId,
                        chaftController.deviceId)
                }
            } else if (id === "rotate-keys") {
                chaftController.rotateWorkspaceManualKeys()
            } else if (id.indexOf("rotate-channel-key:") === 0) {
                var roomTarget = id.slice("rotate-channel-key:".length).split("::")
                if (roomTarget.length === 2 && decodeURIComponent(roomTarget[0]) === root.currentWorkspaceId()) {
                    chaftController.rotateChannelKey(decodeURIComponent(roomTarget[1]))
                }
            } else if (id.indexOf("archive-room:") === 0) {
                var archiveTarget = id.slice("archive-room:".length).split("::")
                if (archiveTarget.length === 3 && decodeURIComponent(archiveTarget[0]) === root.currentWorkspaceId()
                        && decodeURIComponent(archiveTarget[1]) === root.selectedChannelKey
                        && root.selectedChannelCanArchive) {
                    if (!chaftController.updateChannelArchive(root.selectedChannelKey, archiveTarget[2] === "true")) {
                        root.showInfo("Room update unavailable", String(chaftController.syncStatus || "Try again shortly."))
                    }
                }
            }
        }
    }

    ReactionDetailsDialog {
        id: reactionDetailsDialog
        activeWorkspaceId: root.currentWorkspaceId()
        activeChannelId: root.selectedChannelKey
        roomAccessible: root.runtimeWorkReady && root.conversationDestination
            && !root.selectedChannelKeyPending && !root.searchHasTerms
        requestPage: function(workspaceId, channelId, messageId, offset, revision) {
            return chaftController.loadMessageReactions(workspaceId, channelId, messageId, offset, revision)
        }
        reactionChangeAvailable: roomAccessible && !root.workspaceOperationInFlight
            && !root.composerOperationPending
        requestReactionChange: function(workspaceId, channelId, messageId, reaction, add) {
            if (workspaceId !== root.currentWorkspaceId() || channelId !== root.selectedChannelKey) {
                return false
            }
            return add ? chaftController.addReaction(messageId, reaction)
                : chaftController.removeReaction(messageId, reaction)
        }

        Connections {
            target: chaftController
            function onMessageReactionPageFinished(revision, page) {
                reactionDetailsDialog.finishPage(revision, page)
            }
            function onMessageReactionChangeFinished(workspaceId, messageId, reaction, added, success) {
                reactionDetailsDialog.finishReactionChange(workspaceId, messageId, reaction, added, success)
            }
        }
    }

    AttachmentPreviewDialog {
        id: attachmentPreviewDialog
        app: root
        z: 2
    }

    RoomFileCatalogDialog {
        id: roomFileCatalogDialog
        app: root
    }

    function showRoomFiles() {
        return roomFileCatalogDialog.openRoom()
    }

    function overlayHasFocus() {
        var overlay = Overlay.overlay
        if (overlay) {
            for (var item = root.activeFocusItem; item; item = item.parent) {
                if (item === overlay) {
                    return true
                }
            }
        }
        return false
    }

    function supportsAttachmentPreview(attachment) {
        return attachmentPreviewDialog.supports(attachment)
    }

    function showAttachmentPreview(messageId, attachment) {
        return attachmentPreviewDialog.showFile(messageId, attachment)
    }

    function showInfo(title, message) {
        root.infoDialog.title = String(title || "Details")
        root.infoDialog.message = String(message || "")
        root.infoDialog.open()
    }

    function openSoftwareUpdates(checkNow) {
        root.softwareUpdatesDialog.open()
        if (checkNow) {
            updateController.checkForUpdates()
        }
    }

    function runDesktopMenuAction(action) {
        switch (String(action)) {
        case "about":
            root.showInfo("About Chaft", "Version " + updateController.currentVersion + "\nPrivate workspace chat")
            break
        case "settings":
            root.openSettings("preferences")
            break
        case "updates":
            root.openSoftwareUpdates(true)
            break
        case "new-message":
            if (root.runtimeWorkReady && root.hasWorkspaceContent) {
                root.commandPalette.openForPeople()
            } else if (chaftController.runtimeUnlockRequired) {
                root.runtimeUnlockDismissed = false
            } else {
                root.showInfo("Message a teammate", "Create or join a workspace to start a conversation.")
            }
            break
        case "new-workspace":
            root.openWorkspaceEntry("create")
            break
        case "join-workspace":
            root.openWorkspaceEntry("join")
            break
        case "shortcuts":
            root.shortcutOverlay.open()
            break
        case "close":
            root.close()
            break
        case "minimize":
            root.showMinimized()
            break
        case "zoom":
            if (root.visibility === Window.Maximized) {
                root.showNormal()
            } else {
                root.showMaximized()
            }
            break
        case "undo":
        case "redo":
        case "cut":
        case "copy":
        case "paste":
        case "selectAll":
            var item = root.activeFocusItem
            if (item && typeof item[action] === "function") {
                item[action]()
            }
            break
        }
    }


    function requestExternalLink(link) {
        var detail = chaftController.externalMessageLinkDetails(String(link || ""))
        if (!detail.url) {
            root.showInfo("Link unavailable", "Chaft can open a valid web or email link from messages.")
            return
        }
        root.pendingExternalLink = detail.url
        root.externalLinkError = ""
        if (!chaftController.externalLinkConfirmationEnabled) {
            if (chaftController.openExternalMessageLink(detail.url)) {
                root.pendingExternalLink = ""
                return
            }
            root.externalLinkError = "The system could not open this link. Copy it to try in another app."
        }
        root.externalLinkDialog.open()
    }

    function openPendingExternalLink() {
        if (chaftController.openExternalMessageLink(root.pendingExternalLink)) {
            root.externalLinkDialog.close()
        } else {
            root.externalLinkError = "The system could not open this link. Copy it to try in another app."
        }
    }

    // Danger-zone confirmation path shared with SetupPanel. Everything routed
    // here renders with destructive styling; actionId dispatch stays in
    // confirmDialog.onConfirmed above.
    function confirmSetupAction(title, message, confirmLabel, actionId) {
        confirmDialog.ask(title, message, confirmLabel, actionId, true)
    }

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
                    selected: !workspaceRequestsDialog.showHidden
                    Accessible.role: Accessible.PageTab
                    text: "Active (" + root.visiblePendingAccessRequests.length + ")"
                    onClicked: workspaceRequestsDialog.showHidden = false
                }

                Button {
                    objectName: "workspaceRequestsHiddenTab"
                    selected: workspaceRequestsDialog.showHidden
                    Accessible.role: Accessible.PageTab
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

    UpdateRequiredOverlay {
        id: updateRequiredOverlay
        updater: typeof updateController === "undefined" ? null : updateController
        backupEscapeActive: updateBackupDialog.visible
        onExportBackupRequested: updateBackupDialog.open()
        onCopyCommandRequested: function(command) {
            root.copyTextToClipboard(command, "Homebrew upgrade command")
        }
        onVerifyImageRequested: updateDiskImagePicker.open()
    }

    UpdateBackupDialog {
        id: updateBackupDialog
        app: root
        controller: chaftController
    }

    Dialog {
        id: updateInstallRecoveryDialog
        objectName: "updateInstallRecoveryDialog"
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        width: Math.min(460, parent.width - Tokens.space4 * 2)
        visible: typeof updateController !== "undefined"
            && !updateController.updateRequired
            && updateController.updateInstallResult.length > 0
            && !softwareUpdatesDialog.visible
        title: updateController.updateInstallResultError ? "Update stopped" : "Update installed"
        closePolicy: Popup.NoAutoClose

        contentItem: ColumnLayout {
            Text {
                Layout.fillWidth: true
                text: updateController.updateInstallResult
                textFormat: Text.PlainText
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.alignment: Qt.AlignRight

                Button {
                    text: "Dismiss"
                    onClicked: updateController.dismissUpdateInstallResult()
                }

                Button {
                    visible: updateController.updateInstallResultError
                    highlighted: true
                    text: "Software updates"
                    onClicked: softwareUpdatesDialog.open()
                }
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
        width: Math.min(480, parent.width - Tokens.space4 * 2)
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

            Rectangle {
                Layout.fillWidth: true
                visible: updateController.policyState !== "up_to_date"
                    && updateController.policyState !== "rollout_deferred"
                implicitHeight: policyBadgeText.implicitHeight + Tokens.space2 * 2
                radius: Tokens.radiusSm
                color: updateController.updateRequired
                    ? Tokens.dangerSurface
                    : (updateController.policyState === "deprecated"
                        || updateController.policyState === "os_unsupported"
                            ? Tokens.warningSurface
                            : Tokens.accentSoft)

                Text {
                    id: policyBadgeText
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Tokens.space2
                    text: {
                        if (updateController.policyState === "security_required") {
                            return updateController.policyCve.length > 0
                                ? "Required security update (" + updateController.policyCve + ")"
                                : "Required security update"
                        }
                        if (updateController.policyState === "sunset_required") {
                            return "Version no longer supported"
                        }
                        if (updateController.policyState === "deprecated") {
                            return updateController.policySunsetAt.length > 0
                                ? "Deprecated — support ends " + updateController.policySunsetAt
                                : "Deprecated version"
                        }
                        if (updateController.policyState === "os_unsupported") {
                            return "macOS update required for Chaft " + updateController.latestVersion
                        }
                        return updateController.feedSignatureVerified
                            ? "Signed release available"
                            : "Update available"
                    }
                    color: updateController.updateRequired
                        ? Tokens.dangerText
                        : (updateController.policyState === "deprecated"
                            || updateController.policyState === "os_unsupported"
                                ? Tokens.warningText
                                : Tokens.textStrong)
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }
            }

            Text {
                Layout.fillWidth: true
                id: menuUpdateStatus
                text: updateController.checking ? "Checking for updates…" : updateController.statusMessage
                visible: text.length > 0
                textFormat: Text.PlainText
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: updateController.updateInstallResultPending
                    ? "Checking the previous update’s result…"
                    : updateController.updateInstallResult
                visible: text.length > 0
                textFormat: Text.PlainText
                color: updateController.updateInstallResultError ? Tokens.warningText : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: updateController.updateCompatibilityMessage
                visible: text.length > 0 && menuUpdateStatus.text !== text
                textFormat: Text.PlainText
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: updateController.updateAvailable
                    && updateController.installMode === "homebrew"
                spacing: Tokens.space1

                Text {
                    Layout.fillWidth: true
                    text: "Managed by Homebrew Cask. Run this command to upgrade:"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: brewCmdLabel.implicitHeight + Tokens.space2 * 2
                    radius: Tokens.radiusXs
                    color: Tokens.controlFill
                    border.width: 1
                    border.color: Tokens.cardBorder

                    Text {
                        id: brewCmdLabel
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Tokens.space2
                        text: updateController.homebrewUpgradeCommand
                        color: Tokens.textStrong
                        font.family: Tokens.fontMono
                        font.pixelSize: Tokens.fontSizeSm
                        wrapMode: Text.WrapAnywhere
                    }
                }
            }

            ProgressBar {
                Layout.fillWidth: true
                visible: updateController.downloadingUpdate
                from: 0.0
                to: 1.0
                value: updateController.downloadProgress
            }

            Text {
                Layout.fillWidth: true
                text: softwareUpdatesDialog.downloadOpened
                    ? (updateController.updateImageVerificationAvailable
                        ? "When the download finishes, choose the disk image to verify it."
                        : "Opened the download in your browser.")
                    : (updateController.installMode === "atomic_bundle"
                        && updateController.updateImageVerificationAvailable
                            ? "Chaft can download, verify, and install this update automatically."
                            : "Download opens in your browser.")
                visible: updateController.updateAvailable
                    && updateController.updateImageStatus.length === 0
                    && updateController.installMode !== "homebrew"
                    && !updateController.downloadingUpdate
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: updateController.updateAvailable && Qt.platform.os === "osx"
                    && !updateController.updateImageVerificationAvailable && !updateController.checking
                text: "In-app verification is unavailable for this package. See the release notes for installation details."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                visible: updateController.updateAvailable
                    && (softwareUpdatesDialog.hasChecksum || updateController.updateImageVerificationAvailable)

                Button {
                    objectName: "chooseUpdateDiskImageButton"
                    visible: updateController.updateImageVerificationAvailable
                    enabled: !updateController.verifyingUpdateImage && !updateController.downloadingUpdate
                    text: updateController.updateImageVerified ? "Choose another disk image…" : "Verify downloaded disk image…"
                    onClicked: updateDiskImagePicker.open()
                }

                Item { Layout.fillWidth: true }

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
                text: updateController.updateImageStatus
                visible: text.length > 0
                textFormat: Text.PlainText
                color: updateController.updateImageError ? Tokens.dangerText : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage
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
                    text: updateController.downloadingUpdate ? "Cancel download" : "Close"
                    onClicked: {
                        if (updateController.downloadingUpdate) {
                            updateController.cancelUpdateDownload()
                        } else {
                            softwareUpdatesDialog.close()
                        }
                    }
                }

                Button {
                    objectName: "softwareUpdatesPrimaryButton"
                    highlighted: true
                    text: updateController.stagedUpdateReady ? "Install & restart"
                        : (updateController.updateImageVerified ? "Open verified disk image"
                            : (updateController.updateAvailable && updateController.installMode === "homebrew"
                                ? "Copy Homebrew command"
                                : (updateController.updateAvailable
                                    && updateController.installMode === "atomic_bundle"
                                    && updateController.updateImageVerificationAvailable
                                        ? "Download & install " + updateController.latestVersion
                                        : (updateController.updateAvailable
                                            ? "Download " + updateController.latestVersion
                                            : "Check for updates"))))
                    enabled: !updateController.checking
                        && !updateController.verifyingUpdateImage
                        && !updateController.downloadingUpdate
                        && !updateController.installingUpdate
                        && !updateController.updateInstallResultPending
                    onClicked: {
                        softwareUpdatesDialog.handoffError = ""
                        if (updateController.stagedUpdateReady) {
                            updateController.applyStagedUpdateAndRestart()
                        } else if (updateController.updateImageVerified) {
                            updateController.openVerifiedUpdateImage()
                        } else if (!updateController.updateAvailable) {
                            softwareUpdatesDialog.downloadOpened = false
                            updateController.checkForUpdates()
                        } else if (updateController.installMode === "homebrew") {
                            root.copyTextToClipboard(
                                updateController.homebrewUpgradeCommand,
                                "Homebrew upgrade command")
                        } else if (updateController.installMode === "atomic_bundle"
                                && updateController.updateImageVerificationAvailable) {
                            if (!updateController.downloadAndStageUpdate()) {
                                softwareUpdatesDialog.handoffError =
                                    "Could not start the update download."
                            }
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

    FileDialog {
        id: updateDiskImagePicker
        title: "Choose the downloaded Chaft disk image"
        fileMode: FileDialog.OpenFile
        nameFilters: ["Mac disk images (*.dmg)"]
        onAccepted: updateController.verifyUpdateImage(selectedFile)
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
            && !(typeof updateController !== "undefined" && updateController.updateRequired)
            && !updateBackupDialog.visible && !updateInstallRecoveryDialog.visible
        closePolicy: chaftController.runtimeUnlockInFlight ? Popup.NoAutoClose : Popup.CloseOnEscape
        title: "Unlock Chaft"

        Connections {
            target: chaftController
            function onRuntimeUnlockChanged() {
                if (runtimeUnlockDialog.visible && chaftController.runtimeUnlockError.length > 0) {
                    runtimeUnlockDialog.unlockError = chaftController.runtimeUnlockError
                    runtimePassphraseField.forceFieldFocus()
                }
            }
        }

        function attemptUnlock() {
            if (chaftController.runtimeUnlockInFlight || runtimePassphraseField.text.trim().length === 0) {
                return
            }
            if (chaftController.unlockRuntime(runtimePassphraseField.text)) {
                runtimeUnlockDialog.unlockError = ""
                runtimePassphraseField.text = ""
            } else {
                runtimeUnlockDialog.unlockError = chaftController.runtimeUnlockError
                    || "Chaft couldn’t unlock this local profile. Try again."
                runtimePassphraseField.forceFieldFocus()
            }
        }

        ColumnLayout {
            anchors.left: parent.left
            anchors.right: parent.right
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                text: "Enter the passphrase for this local profile to open your workspaces."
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
                    label: "Profile passphrase"
                    placeholderText: "Enter passphrase"
                    enabled: !chaftController.runtimeUnlockInFlight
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
                    enabled: !chaftController.runtimeUnlockInFlight
                    Accessible.name: "Unlock Chaft later"
                    onClicked: {
                        runtimePassphraseField.text = ""
                        runtimeUnlockDialog.unlockError = ""
                        root.runtimeUnlockDismissed = true
                    }
                }

                Button {
                    highlighted: true
                    text: chaftController.runtimeUnlockInFlight ? "Unlocking…" : "Unlock"
                    enabled: !chaftController.runtimeUnlockInFlight
                        && runtimePassphraseField.text.trim().length > 0
                    Accessible.name: "Unlock Chaft"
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
            runtimeUnlockDialog.unlockError = chaftController.runtimeUnlockError
            runtimeUnlockDialog.showPassphrase = false
            Qt.callLater(() => runtimePassphraseField.forceFieldFocus())
        }

        onVisibleChanged: {
            if (!visible) {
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
        property int openedForSelection: -1
        title: root.workspaceEntryDialog.keyKitMode
            ? "Open recovery key backup"
            : "Open invite, workspace request link, recovery key backup, or access file"
        fileMode: FileDialog.OpenFile
        nameFilters: root.workspaceCredentialNameFilters(
            root.workspaceEntryDialog.keyKitMode)
        onAccepted: {
            if (openedForSelection === root.workspaceEntryDialog.credentialSelectionRevision) {
                root.loadWorkspaceCredentialUrl(selectedFile)
            }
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
        property bool transferIsOutgoingInviteResponse: false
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
            transferIsOutgoingInviteResponse = false
            operationToken = ""
            trackPendingAccessRequest = false
        }

        function saveTransferTo(outputPath) {
            var savedLabel = transferLabel
            var savedText = transferText
            var savedKind = transferKind
            var savedToken = operationToken
            var savedOutgoingInviteResponse = transferIsOutgoingInviteResponse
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
                    releaseMatchingRecoveryBundle()
                } else if (savedOutgoingInviteResponse
                        && !chaftController.keyTransferFromJoinResponseInbox
                        && root.keyTransferIsInviteResponse()
                        && root.keyTransferFileText() === savedText) {
                    chaftController.clearKeyTransferJson()
                    root.toastHost.show("success", "Access file saved. Send it to the requester.")
                }
            } else if (transferIsRecoveryBundle) {
                root.toastHost.show("error", recoveryBundleMatches
                    ? "Message key backup could not be saved. Choose another location."
                    : "The prepared backup changed. Prepare a new message key backup.")
            } else if (savedOutgoingInviteResponse) {
                root.toastHost.show("error", "Could not save the access file. Choose another location.")
            }
            resetTransfer()
            return saved
        }

        onAccepted: {
            saveTransferTo(root.outputPathWithExtension(
                root.localPathFromUrl(selectedFile),
                root.keyTransferFileExtension(transferLabel)))
        }
        onRejected: resetTransfer()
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
