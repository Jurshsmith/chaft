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
    readonly property bool homebrewUpdateAvailable:
        updater !== null && updater.installMode === "homebrew" && updater.updateAvailable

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
                    text: {
                        const version = overlay.updater === null ? "" : overlay.updater.latestVersion
                        const cve = overlay.updater === null ? "" : overlay.updater.policyCve
                        const headline = version.length > 0 ? "Update to Chaft " + version : "Update Chaft to continue"
                        return cve.length > 0 ? headline + " (" + cve + ")" : headline
                    }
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
            visible: overlay.homebrewUpdateAvailable
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: "Run this command in Terminal. When Homebrew finishes upgrading, quit and reopen Chaft."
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

        Text {
            objectName: "updateRequiredCompatibilityMessage"
            Layout.fillWidth: true
            text: String(overlay.updater?.updateCompatibilityMessage ?? "")
            visible: text.length > 0
            textFormat: Text.PlainText
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }

        Text {
            objectName: "updateRequiredCheckStatus"
            Layout.fillWidth: true
            text: overlay.updater?.checking
                ? "Checking for updates…" : String(overlay.updater?.updateCheckError ?? "")
            visible: text.length > 0
            textFormat: Text.PlainText
            color: overlay.updater?.checking ? Tokens.textMuted : Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: overlay.updater?.checking ? Accessible.StatusBar : Accessible.AlertMessage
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
            objectName: "updateRequiredInstallResult"
            Layout.fillWidth: true
            text: overlay.updater?.updateInstallResultPending
                ? "Checking the previous update’s result…"
                : String(overlay.updater?.updateInstallResult ?? "")
            visible: text.length > 0
            textFormat: Text.PlainText
            color: overlay.updater?.updateInstallResultError ? Tokens.dangerText : Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: overlay.updater?.updateInstallResultError
                ? Accessible.AlertMessage : Accessible.StatusBar
        }

        Text {
            Layout.fillWidth: true
            visible: overlay.handoffError.length > 0
            text: overlay.handoffError
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        Flow {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                objectName: "updateRequiredBackupButton"
                flat: true
                text: "Export encrypted backup"
                enabled: !overlay.updater?.installingUpdate
                    && !overlay.updater?.downloadingUpdate && !overlay.updater?.verifyingUpdateImage
                onClicked: overlay.exportBackupRequested()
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

        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Item { Layout.fillWidth: true }

            Button {
                objectName: "updateRequiredCheckAgainButton"
                visible: overlay.homebrewUpdateAvailable
                enabled: !overlay.updater?.checking
                text: "Check again"
                onClicked: overlay.updater.checkForUpdates()
            }

            Button {
                objectName: "updateRequiredVerifyDmgButton"
                visible: overlay.updater !== null
                    && overlay.updater.installMode === "manual_dmg"
                    && overlay.updater.updateImageVerificationAvailable
                enabled: !overlay.updater.verifyingUpdateImage
                text: "Verify downloaded DMG…"
                onClicked: overlay.verifyImageRequested()
            }

            Button {
                objectName: "updateRequiredPrimaryButton"
                highlighted: true
                enabled: overlay.updater !== null
                    && !overlay.updater.checking
                    && !overlay.updater.verifyingUpdateImage
                    && !overlay.updater.installingUpdate
                    && !overlay.updater?.updateInstallResultPending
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
                    if (overlay.homebrewUpdateAvailable) {
                        return "Copy Homebrew command"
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
                    } else if (overlay.homebrewUpdateAvailable) {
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
