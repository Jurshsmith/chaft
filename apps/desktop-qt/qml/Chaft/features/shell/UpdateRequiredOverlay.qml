import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: overlay
    objectName: "updateRequiredOverlay"
    required property var updater
    property bool backupEscapeActive: false
    property string handoffError: ""

    signal exportBackupRequested()
    signal copyCommandRequested(string command)
    signal verifyImageRequested()

    parent: Overlay.overlay
    anchors.centerIn: parent
    modal: true
    visible: updater !== null && Boolean(updater.updateRequired) && !backupEscapeActive
    closePolicy: Popup.NoAutoClose
    width: parent ? Math.min(500, parent.width - Tokens.space4 * 2) : 480
    title: updater !== null && updater.policyState === "security_required"
        ? "Security update required"
        : "Version no longer supported"

    onOpened: {
        handoffError = ""
    }

    contentItem: ColumnLayout {
        spacing: Tokens.space3

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: headerColumn.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: Tokens.dangerSurface
            border.width: 1
            border.color: Tokens.danger

            ColumnLayout {
                id: headerColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space3
                spacing: Tokens.space1

                Text {
                    objectName: "updateRequiredHeadline"
                    Layout.fillWidth: true
                    text: overlay.updater !== null && overlay.updater.policyCve.length > 0
                        ? "Update to " + overlay.updater.latestVersion + " (" + overlay.updater.policyCve + ")"
                        : (overlay.updater !== null && overlay.updater.latestVersion.length > 0
                            ? "Update to Chaft " + overlay.updater.latestVersion
                            : "A required update must be installed")
                    color: Tokens.dangerText
                    font.pixelSize: Tokens.fontSizeMd
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }

                Text {
                    objectName: "updateRequiredReason"
                    Layout.fillWidth: true
                    text: overlay.updater !== null && overlay.updater.policyReason.length > 0
                        ? overlay.updater.policyReason
                        : "This version can no longer continue until Chaft is updated."
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }

                Text {
                    objectName: "updateRequiredSyncPausedNote"
                    Layout.fillWidth: true
                    visible: overlay.updater !== null && Boolean(overlay.updater.syncBlocked)
                    text: "Peer synchronization is paused to protect workspace data until you update."
                    color: Tokens.dangerText
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: overlay.updater !== null && overlay.updater.installMode === "homebrew"
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: "This installation is managed by Homebrew Cask. Upgrade using Terminal, then check again:"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: brewText.implicitHeight + Tokens.space2 * 2
                radius: Tokens.radiusXs
                color: Tokens.controlFill
                border.width: 1
                border.color: Tokens.cardBorder

                Text {
                    id: brewText
                    objectName: "updateRequiredBrewCommand"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Tokens.space2
                    text: overlay.updater !== null ? overlay.updater.homebrewUpgradeCommand : ""
                    color: Tokens.textStrong
                    font.family: Tokens.fontMono
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WrapAnywhere
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: overlay.updater !== null
                && (overlay.updater.downloadingUpdate || overlay.updater.verifyingUpdateImage)
            spacing: Tokens.space1

            ProgressBar {
                Layout.fillWidth: true
                visible: overlay.updater !== null && overlay.updater.downloadingUpdate
                from: 0.0
                to: 1.0
                value: overlay.updater !== null ? overlay.updater.downloadProgress : 0.0
            }

            Text {
                Layout.fillWidth: true
                text: overlay.updater !== null ? overlay.updater.updateImageStatus : ""
                visible: text.length > 0
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        Text {
            Layout.fillWidth: true
            visible: overlay.updater !== null
                && overlay.updater.updateImageStatus.length > 0
                && !overlay.updater.downloadingUpdate
                && !overlay.updater.verifyingUpdateImage
            text: overlay.updater !== null ? overlay.updater.updateImageStatus : ""
            color: overlay.updater !== null && overlay.updater.updateImageError
                ? Tokens.dangerText
                : Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: overlay.handoffError.length > 0
            text: overlay.handoffError
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                objectName: "updateRequiredBackupButton"
                flat: true
                text: "Export encrypted backup"
                onClicked: {
                    overlay.backupEscapeActive = true
                    overlay.exportBackupRequested()
                }
            }

            Button {
                objectName: "updateRequiredAdvisoryButton"
                flat: true
                visible: overlay.updater !== null && overlay.updater.policyAdvisoryUrl.length > 0
                text: "Advisory"
                onClicked: {
                    if (overlay.updater !== null && !overlay.updater.openAdvisoryUrl()) {
                        overlay.handoffError = "Could not open the advisory link."
                    }
                }
            }

            Item { Layout.fillWidth: true }

            Button {
                objectName: "updateRequiredVerifyDmgButton"
                visible: overlay.updater !== null
                    && overlay.updater.installMode === "manual_dmg"
                    && overlay.updater.updateImageVerificationAvailable
                enabled: !overlay.updater.verifyingUpdateImage
                text: "Verify DMG…"
                onClicked: overlay.verifyImageRequested()
            }

            Button {
                objectName: "updateRequiredPrimaryButton"
                highlighted: true
                enabled: overlay.updater !== null
                    && !overlay.updater.checking
                    && !overlay.updater.verifyingUpdateImage
                    && !overlay.updater.installingUpdate
                text: {
                    if (overlay.updater === null) {
                        return "Check for updates"
                    }
                    if (overlay.updater.downloadingUpdate) {
                        return "Cancel download"
                    }
                    if (overlay.updater.stagedUpdateReady) {
                        return "Install & restart"
                    }
                    if (overlay.updater.updateImageVerified) {
                        return "Open verified disk image"
                    }
                    if (overlay.updater.installMode === "homebrew") {
                        return "Copy brew command"
                    }
                    if (overlay.updater.installMode === "atomic_bundle"
                            && overlay.updater.updateImageVerificationAvailable) {
                        return "Download & verify update"
                    }
                    return overlay.updater.updateAvailable
                        ? "Download " + overlay.updater.latestVersion
                        : "Check for updates"
                }
                onClicked: {
                    if (overlay.updater === null) {
                        return
                    }
                    overlay.handoffError = ""
                    if (overlay.updater.downloadingUpdate) {
                        overlay.updater.cancelUpdateDownload()
                    } else if (overlay.updater.stagedUpdateReady) {
                        overlay.updater.applyStagedUpdateAndRestart()
                    } else if (overlay.updater.updateImageVerified) {
                        overlay.updater.openVerifiedUpdateImage()
                    } else if (overlay.updater.installMode === "homebrew") {
                        overlay.copyCommandRequested(overlay.updater.homebrewUpgradeCommand)
                    } else if (overlay.updater.installMode === "atomic_bundle"
                            && overlay.updater.updateImageVerificationAvailable) {
                        if (!overlay.updater.downloadAndStageUpdate()) {
                            overlay.handoffError = "Could not start the update download."
                        }
                    } else if (overlay.updater.updateAvailable) {
                        if (!overlay.updater.openUpdateDownload()) {
                            overlay.handoffError = "Could not open the download link."
                        }
                    } else {
                        overlay.updater.checkForUpdates()
                    }
                }
            }
        }
    }
}
