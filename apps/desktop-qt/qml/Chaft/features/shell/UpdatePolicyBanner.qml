import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: banner
    objectName: "updatePolicyBanner"
    required property var updater

    signal openUpdatesRequested()
    signal copyCommandRequested(string command)

    readonly property bool policyBannerState: updater !== null
        && !updater.updateRequired
        && !updater.snoozed
        && (updater.policyState === "update_available"
            || updater.policyState === "deprecated"
            || updater.policyState === "os_unsupported")
    readonly property bool isWarningState: updater !== null
        && (updater.policyState === "deprecated"
            || updater.policyState === "os_unsupported")
    readonly property bool canSnooze: updater !== null
        && updater.policyState === "update_available"
        && !updater.updateRequired
        && !updater.stagedUpdateReady

    Layout.fillWidth: true
    visible: policyBannerState
    implicitHeight: visible ? bannerRow.implicitHeight + Tokens.space2 * 2 : 0
    radius: Tokens.radiusSm
    color: isWarningState ? Tokens.warningSurface : Tokens.surfaceRaised
    border.width: 1
    border.color: isWarningState ? Tokens.warning : Tokens.accentBorder

    RowLayout {
        id: bannerRow
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Tokens.space2
        spacing: Tokens.space3

        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.space1

            Text {
                objectName: "updatePolicyBannerTitle"
                Layout.fillWidth: true
                text: {
                    if (banner.updater === null) {
                        return ""
                    }
                    if (banner.updater.stagedUpdateReady) {
                        return "Chaft " + banner.updater.latestVersion + " ready to install"
                    }
                    if (banner.updater.policyState === "deprecated") {
                        return banner.updater.policySunsetAt.length > 0
                            ? "Version deprecated — support ends " + banner.updater.policySunsetAt
                            : "This version is deprecated"
                    }
                    if (banner.updater.policyState === "os_unsupported") {
                        return "Newer update requires a newer macOS release"
                    }
                    return "Chaft " + banner.updater.latestVersion + " is available"
                }
                color: banner.isWarningState ? Tokens.warningText : Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
                wrapMode: Text.WordWrap
            }

            Text {
                objectName: "updatePolicyBannerDetail"
                Layout.fillWidth: true
                visible: text.length > 0
                text: {
                    if (banner.updater === null) {
                        return ""
                    }
                    if (banner.updater.policyState === "os_unsupported") {
                        return "Your local chats continue to work, but Chaft "
                            + banner.updater.latestVersion
                            + " requires a newer macOS version."
                    }
                    if (banner.updater.policyReason.length > 0) {
                        return banner.updater.policyReason
                    }
                    if (banner.updater.installMode === "homebrew") {
                        return "Installed via Homebrew Cask. Run: "
                            + banner.updater.homebrewUpgradeCommand
                    }
                    return banner.updater.statusMessage
                }
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        Button {
            objectName: "updatePolicyBannerPrimaryButton"
            highlighted: true
            enabled: banner.updater !== null
                && !banner.updater.checking
                && !banner.updater.downloadingUpdate
                && !banner.updater.verifyingUpdateImage
                && !banner.updater.installingUpdate
            text: {
                if (banner.updater === null) {
                    return "Update"
                }
                if (banner.updater.stagedUpdateReady) {
                    return "Install & restart"
                }
                if (banner.updater.policyState === "os_unsupported") {
                    return "Release notes"
                }
                if (banner.updater.installMode === "homebrew") {
                    return "Copy brew command"
                }
                return banner.updater.policyState === "deprecated" ? "Update now" : "Update…"
            }
            onClicked: {
                if (banner.updater === null) {
                    return
                }
                if (banner.updater.stagedUpdateReady) {
                    banner.updater.applyStagedUpdateAndRestart()
                } else if (banner.updater.policyState === "os_unsupported") {
                    banner.updater.openReleaseNotes()
                } else if (banner.updater.installMode === "homebrew") {
                    banner.copyCommandRequested(banner.updater.homebrewUpgradeCommand)
                } else {
                    banner.openUpdatesRequested()
                }
            }
        }

        Button {
            objectName: "updatePolicyBannerSnoozeButton"
            visible: banner.canSnooze
            flat: true
            text: "Later"
            onClicked: {
                if (banner.updater !== null) {
                    banner.updater.snoozeCurrentUpdate()
                }
            }
        }
    }
}
