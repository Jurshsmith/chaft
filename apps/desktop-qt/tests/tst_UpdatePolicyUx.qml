pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import Chaft

Item {
    id: testRoot
    width: 720
    height: 600

    QtObject {
        id: mockUpdater
        property string policyState: "up_to_date"
        property string policySeverity: "none"
        property bool updateRequired: false
        property bool syncBlocked: false
        property bool updateAvailable: false
        property bool feedSignatureVerified: true
        property bool checking: false
        property bool downloadingUpdate: false
        property double downloadProgress: 0.0
        property bool verifyingUpdateImage: false
        property bool stagedUpdateReady: false
        property bool installingUpdate: false
        property bool updateImageVerified: false
        property bool updateImageError: false
        property bool updateImageVerificationAvailable: true
        property bool snoozed: false
        property string latestVersion: "0.2.0"
        property string policyReason: ""
        property string policyCve: ""
        property string policyAdvisoryUrl: ""
        property string policySunsetAt: ""
        property string statusMessage: ""
        property string updateImageStatus: ""
        property string installMode: "atomic_bundle"
        property string homebrewUpgradeCommand: "brew upgrade --cask chaft"

        property int snoozeCount: 0
        property int downloadCount: 0
        property int applyCount: 0
        property int advisoryCount: 0
        property int releaseNotesCount: 0

        function snoozeCurrentUpdate() {
            snoozeCount += 1
            if (policyState === "update_available" && !updateRequired) {
                snoozed = true
            }
        }
        function downloadAndStageUpdate() {
            downloadCount += 1
            return true
        }
        function applyStagedUpdateAndRestart() {
            applyCount += 1
            return true
        }
        function openAdvisoryUrl() {
            advisoryCount += 1
            return true
        }
        function openReleaseNotes() {
            releaseNotesCount += 1
            return true
        }
        function openUpdateDownload() { return true }
        function openVerifiedUpdateImage() { return true }
        function cancelUpdateDownload() {}
        function checkForUpdates() {}
    }

    property int openUpdatesCount: 0
    property int exportBackupCount: 0
    property string copiedCommand: ""

    UpdatePolicyBanner {
        id: banner
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: Tokens.space2
        updater: mockUpdater
        onOpenUpdatesRequested: testRoot.openUpdatesCount += 1
        onCopyCommandRequested: function(cmd) { testRoot.copiedCommand = cmd }
    }

    UpdateRequiredOverlay {
        id: overlay
        parent: testRoot
        updater: mockUpdater
        onExportBackupRequested: testRoot.exportBackupCount += 1
        onCopyCommandRequested: function(cmd) { testRoot.copiedCommand = cmd }
    }

    TestCase {
        id: testCase
        name: "UpdatePolicyUx"
        when: windowShown

        function resetState() {
            mockUpdater.policyState = "up_to_date"
            mockUpdater.policySeverity = "none"
            mockUpdater.updateRequired = false
            mockUpdater.syncBlocked = false
            mockUpdater.updateAvailable = false
            mockUpdater.stagedUpdateReady = false
            mockUpdater.snoozed = false
            mockUpdater.latestVersion = "0.2.0"
            mockUpdater.policyReason = ""
            mockUpdater.policyCve = ""
            mockUpdater.policyAdvisoryUrl = ""
            mockUpdater.policySunsetAt = ""
            mockUpdater.installMode = "atomic_bundle"
            mockUpdater.snoozeCount = 0
            mockUpdater.downloadCount = 0
            mockUpdater.applyCount = 0
            mockUpdater.advisoryCount = 0
            mockUpdater.releaseNotesCount = 0
            overlay.backupEscapeActive = false
            testRoot.openUpdatesCount = 0
            testRoot.exportBackupCount = 0
            testRoot.copiedCommand = ""
        }

        function test_banner_lifecycle_states_and_snooze() {
            resetState()
            wait(0)
            compare(banner.visible, false)

            mockUpdater.policyState = "rollout_deferred"
            wait(0)
            compare(banner.visible, false)

            mockUpdater.policyState = "update_available"
            mockUpdater.updateAvailable = true
            wait(0)
            compare(banner.visible, true)

            var snoozeBtn = findChild(banner, "updatePolicyBannerSnoozeButton")
            verify(snoozeBtn !== null && snoozeBtn.visible)
            snoozeBtn.clicked()
            wait(0)
            compare(mockUpdater.snoozeCount, 1)
            compare(banner.visible, false)

            mockUpdater.snoozed = false
            mockUpdater.policyState = "deprecated"
            mockUpdater.policySunsetAt = "2027-02-01T00:00:00Z"
            mockUpdater.policyReason = "Please upgrade soon"
            wait(0)
            compare(banner.visible, true)
            compare(snoozeBtn.visible, false)

            mockUpdater.policyState = "os_unsupported"
            wait(0)
            compare(banner.visible, true)
            var primaryBtn = findChild(banner, "updatePolicyBannerPrimaryButton")
            compare(primaryBtn.text, "Release notes")
            primaryBtn.clicked()
            compare(mockUpdater.releaseNotesCount, 1)

            mockUpdater.policyState = "update_available"
            mockUpdater.installMode = "homebrew"
            wait(0)
            compare(primaryBtn.text, "Copy brew command")
            primaryBtn.clicked()
            compare(testRoot.copiedCommand, "brew upgrade --cask chaft")
        }

        function test_required_overlay_cve_homebrew_and_backup_escape_hatch() {
            resetState()
            mockUpdater.policyState = "security_required"
            mockUpdater.policySeverity = "critical"
            mockUpdater.updateRequired = true
            mockUpdater.syncBlocked = true
            mockUpdater.updateAvailable = true
            mockUpdater.policyCve = "CVE-2027-0001"
            mockUpdater.policyReason = "Critical update needed"
            mockUpdater.policyAdvisoryUrl = "https://chaft.ai/security/advisories/0001"
            wait(0)

            compare(banner.visible, false)
            compare(overlay.visible, true)

            var headline = findChild(overlay.contentItem, "updateRequiredHeadline")
            verify(headline !== null)
            verify(headline.text.indexOf("CVE-2027-0001") >= 0)

            var syncNote = findChild(overlay.contentItem, "updateRequiredSyncPausedNote")
            verify(syncNote !== null && syncNote.visible)

            var primaryBtn = findChild(overlay.contentItem, "updateRequiredPrimaryButton")
            compare(primaryBtn.text, "Download & verify update")
            primaryBtn.clicked()
            compare(mockUpdater.downloadCount, 1)

            mockUpdater.stagedUpdateReady = true
            wait(0)
            compare(primaryBtn.text, "Install & restart")
            primaryBtn.clicked()
            compare(mockUpdater.applyCount, 1)

            mockUpdater.stagedUpdateReady = false
            mockUpdater.installMode = "homebrew"
            wait(0)
            compare(primaryBtn.text, "Copy brew command")
            primaryBtn.clicked()
            compare(testRoot.copiedCommand, "brew upgrade --cask chaft")

            var backupBtn = findChild(overlay.contentItem, "updateRequiredBackupButton")
            verify(backupBtn !== null)
            backupBtn.clicked()
            wait(0)
            compare(testRoot.exportBackupCount, 1)
            compare(overlay.backupEscapeActive, true)
            compare(overlay.visible, false)
        }
    }
}
