import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import QtCore
import Chaft

Item {
    id: root

    property var controller: null
    property string workspaceName: ""
    property bool includeDirectMessages: false
    property bool includeAttachments: false
    property string openFolderError: ""
    readonly property var exportJob: root.controller
        ? (root.controller.workspaceExportJob || ({ state: "idle" }))
        : ({ state: "idle" })
    readonly property string rawExportState: String(root.exportJob.state || "idle")
    readonly property string selectedWorkspaceId: root.controller
        ? String(root.controller.selectedWorkspaceId || "")
        : ""
    readonly property string jobWorkspaceId: String(root.exportJob.workspaceId || "")
    readonly property bool exportJobMatchesWorkspace:
        root.selectedWorkspaceId.length === 0
        || root.jobWorkspaceId.length === 0
        || root.selectedWorkspaceId === root.jobWorkspaceId
    readonly property string exportState: root.rawExportState === "running"
        || root.exportJobMatchesWorkspace
        ? root.rawExportState
        : "idle"
    readonly property bool exportRunning: root.rawExportState === "running"
    readonly property bool exportSucceeded: root.exportState === "succeeded"
    readonly property bool exportFailed: root.exportState === "failed"
    readonly property bool exportAvailable: root.controller
        ? root.controller.workspaceExportAvailable === true
        : false
    readonly property bool runtimeLocked: root.controller
        ? root.controller.runtimeLocked === true
        : false
    property bool accessibilityAnnouncementsReady: false
    property string lastAnnouncedExportState: "idle"

    onExportStateChanged: {
        root.openFolderError = ""
        root.announceExportState()
    }
    onSelectedWorkspaceIdChanged: {
        root.includeDirectMessages = false
        root.includeAttachments = false
    }

    Component.onCompleted: {
        root.lastAnnouncedExportState = root.exportState
        root.accessibilityAnnouncementsReady = true
    }

    function safeWorkspaceSlug() {
        var value = String(root.workspaceName || "workspace")
            .trim()
            .toLowerCase()
            .replace(/[^a-z0-9._-]+/g, "-")
            .replace(/^[._-]+|[._-]+$/g, "")
        return value.length > 0 ? value.slice(0, 64) : "workspace"
    }

    function suggestedFileName() {
        var timestamp = new Date().toISOString().slice(0, 23)
            .replace(/[-:]/g, "")
            .replace("T", "-")
            .replace(".", "-")
        return "chaft-" + root.safeWorkspaceSlug() + "-"
            + timestamp + ".zip"
    }

    function fileUrlFromLocalPath(path) {
        var normalized = String(path || "").replace(/\\/g, "/")
        if (normalized.length === 0) {
            return ""
        }
        if (Qt.platform.os === "windows") {
            return "file:///" + encodeURI(normalized)
                .replace(/#/g, "%23").replace(/\?/g, "%3F")
        }
        return "file://" + encodeURI(normalized)
            .replace(/#/g, "%23").replace(/\?/g, "%3F")
    }

    function suggestedFileUrl() {
        var folder = StandardPaths.writableLocation(StandardPaths.DownloadLocation)
        if (String(folder || "").length === 0) {
            folder = StandardPaths.writableLocation(StandardPaths.DocumentsLocation)
        }
        if (String(folder || "").length === 0) {
            folder = StandardPaths.writableLocation(StandardPaths.HomeLocation)
        }
        if (String(folder || "").length === 0) {
            return root.suggestedFileName()
        }
        return root.fileUrlFromLocalPath(
            root.localPathFromUrl(folder).replace(/\/$/, "") + "/" + root.suggestedFileName())
    }

    function localPathFromUrl(urlValue) {
        var value = String(urlValue || "")
        if (value.indexOf("file://") !== 0) {
            return value
        }
        var path = decodeURIComponent(value.replace(/^file:\/\//, ""))
        if (Qt.platform.os === "windows" && path.charAt(0) === "/") {
            path = path.slice(1)
        }
        return path
    }

    function zipOutputPath(path) {
        var value = String(path || "")
        return /\.zip$/i.test(value) ? value : value + ".zip"
    }

    function exportToPath(path, directMessages, attachments) {
        if (!root.controller || root.exportRunning || !root.exportAvailable
                || String(path || "").trim().length === 0) {
            return false
        }
        return root.controller.exportWorkspaceArchive(
            root.zipOutputPath(path),
            directMessages === undefined ? root.includeDirectMessages : directMessages,
            attachments === undefined ? root.includeAttachments : attachments)
    }

    function chooseExportLocation() {
        if (root.exportRunning || !root.exportAvailable || saveWorkspaceCopyDialog.visible) {
            return
        }
        saveWorkspaceCopyDialog.workspaceId = root.selectedWorkspaceId
        saveWorkspaceCopyDialog.includeDirectMessages = root.includeDirectMessages
        saveWorkspaceCopyDialog.includeAttachments = root.includeAttachments
        saveWorkspaceCopyDialog.selectedFile = root.suggestedFileUrl()
        saveWorkspaceCopyDialog.open()
    }

    ScrollView {
        id: portabilityScroll
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth
        contentHeight: panelColumn.implicitHeight + Tokens.space4 * 2
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ScrollBar.vertical.policy: ScrollBar.AsNeeded

        ColumnLayout {
            id: panelColumn
            x: Tokens.space4
            y: Tokens.space4
            width: Math.max(0, portabilityScroll.availableWidth - Tokens.space4 * 2)
            spacing: Tokens.space4

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                Text {
                    Layout.fillWidth: true
                    text: "Data & portability"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXl
                    font.weight: Font.Bold
                }

                Text {
                    Layout.fillWidth: true
                    text: "Export readable workspace data as an unencrypted ZIP."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: exportCardColumn.implicitHeight + Tokens.space4 * 2
                radius: Tokens.radiusLg
                color: Tokens.surfaceRaised
                border.width: 1
                border.color: Tokens.cardBorder

                ColumnLayout {
                    id: exportCardColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Tokens.space4
                    spacing: Tokens.space3

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.space1

                        Text {
                            Layout.fillWidth: true
                            text: "Readable workspace copy"
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeLg
                            font.weight: Font.DemiBold
                        }

                        Text {
                            Layout.fillWidth: true
                            text: "Browse offline as HTML or open the structured JSONL data."
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }
                    }

                    Text {
                        objectName: "workspaceCopyDisclosure"
                        Layout.fillWidth: true
                        text: "Includes readable room messages in the history on this device, including private rooms you can read. Encryption keys and credentials stay in Chaft. Use an encrypted backup to restore the app."
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        wrapMode: Text.WordWrap
                    }

                    CheckBox {
                        objectName: "workspaceCopyIncludeDirectMessages"
                        Layout.fillWidth: true
                        text: "Include direct messages"
                        checked: root.includeDirectMessages
                        enabled: root.exportAvailable && !root.exportRunning
                        onToggled: root.includeDirectMessages = checked
                    }

                    CheckBox {
                        objectName: "workspaceCopyIncludeAttachments"
                        Layout.fillWidth: true
                        text: "Include locally available attachments"
                        checked: root.includeAttachments
                        enabled: root.exportAvailable && !root.exportRunning
                        onToggled: root.includeAttachments = checked
                    }

                    Text {
                        Layout.fillWidth: true
                        text: "Anyone with the ZIP can read its contents. Keep it somewhere private."
                        color: Tokens.warningText
                        font.pixelSize: Tokens.fontSizeSm
                        wrapMode: Text.WordWrap
                    }

                    Button {
                        objectName: "downloadWorkspaceCopyButton"
                        text: root.exportSucceeded
                            ? "Export another ZIP…"
                            : (root.exportFailed ? "Try again" : "Export ZIP…")
                        enabled: root.exportAvailable && !root.exportRunning
                        Accessible.name: text
                        Accessible.description: "Choose where to save a portable workspace ZIP"
                        onClicked: root.chooseExportLocation()
                    }

                    Text {
                        objectName: "workspaceCopyUnavailableText"
                        visible: !root.exportAvailable && !root.exportRunning
                        Layout.fillWidth: true
                        text: root.runtimeLocked
                            ? "Unlock Chaft to export this workspace."
                            : (root.controller && root.controller.hasRuntimeWorkspace === false
                                ? "Open a workspace to export its data."
                                : "Update Chaft to export workspace data.")
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WordWrap
                    }
                }
            }

            Rectangle {
                id: exportStatusCard
                objectName: "workspaceCopyStatusCard"
                visible: root.exportState !== "idle"
                Layout.fillWidth: true
                implicitHeight: exportStatusColumn.implicitHeight + Tokens.space4 * 2
                radius: Tokens.radiusMd
                color: root.exportFailed ? Tokens.warningSurface : Tokens.surfaceRaised
                border.width: 1
                border.color: root.exportFailed ? Tokens.warning : Tokens.borderSubtle
                Accessible.role: root.exportFailed
                    ? Accessible.AlertMessage
                    : Accessible.StatusBar
                Accessible.name: root.statusAccessibleName()

                ColumnLayout {
                    id: exportStatusColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Tokens.space4
                    spacing: Tokens.space2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.space2

                        Item {
                            objectName: "workspaceCopyBusyIndicator"
                            property bool running: root.exportRunning
                            visible: root.exportRunning
                            implicitWidth: 22
                            implicitHeight: 22
                            Layout.preferredWidth: 22
                            Layout.preferredHeight: 22
                            Accessible.role: Accessible.Indicator
                            Accessible.name: "Exporting workspace"

                            Rectangle {
                                anchors.fill: parent
                                radius: width / 2
                                color: "transparent"
                                border.width: 2
                                border.color: Tokens.borderSubtle
                            }

                            Item {
                                id: spinnerRotor
                                anchors.fill: parent

                                Rectangle {
                                    width: 6
                                    height: 6
                                    radius: width / 2
                                    anchors.top: parent.top
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    color: Tokens.accent
                                }

                                RotationAnimator on rotation {
                                    from: 0
                                    to: 360
                                    duration: 900
                                    loops: Animation.Infinite
                                    running: root.exportRunning && Tokens.motionEnabled
                                }
                            }
                        }

                        Text {
                            objectName: "workspaceCopyStatusTitle"
                            Layout.fillWidth: true
                            text: root.exportRunning
                                ? root.runningStatusTitle()
                                : (root.exportSucceeded
                                    ? "Workspace export saved"
                                    : "Workspace export failed")
                            textFormat: Text.PlainText
                            color: root.exportFailed
                                ? Tokens.warningText
                                : Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeMd
                            font.weight: Font.DemiBold
                            wrapMode: Text.WordWrap
                        }
                    }

                    Text {
                        objectName: "workspaceCopyStatusDetail"
                        Layout.fillWidth: true
                        text: root.exportRunning
                            ? "You can continue using Chaft."
                            : (root.exportFailed
                                ? String(root.exportJob.error || "Try a different save location.")
                                : root.successSummary())
                        textFormat: Text.PlainText
                        color: root.exportFailed
                            ? Tokens.warningText
                            : Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeSm
                        wrapMode: Text.WordWrap
                    }

                    Text {
                        objectName: "workspaceExportOutputPath"
                        visible: !root.exportRunning
                            && String(root.exportJob.outputPath || "").length > 0
                        Layout.fillWidth: true
                        text: String(root.exportJob.outputPath || "")
                        textFormat: Text.PlainText
                        color: Tokens.textMuted
                        font.family: Tokens.fontMono
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideMiddle
                        Accessible.name: "Export file path: " + text
                    }

                    Button {
                        objectName: "openWorkspaceCopyFolderButton"
                        visible: root.exportSucceeded
                        text: "Open containing folder"
                        Accessible.name: text
                        onClicked: {
                            root.openFolderError = root.controller.openContainingFolder(
                                String(root.exportJob.outputPath || "")) ? ""
                                : "The export folder could not be opened. Check the save location in Finder."
                        }
                    }

                    Text {
                        Layout.fillWidth: true
                        visible: root.openFolderError.length > 0
                        text: root.openFolderError
                        color: Tokens.warningText
                        font.pixelSize: Tokens.fontSizeSm
                        wrapMode: Text.WordWrap
                        Accessible.role: Accessible.AlertMessage
                    }
                }
            }
        }
    }

    function successSummary() {
        var channels = Number(root.exportJob.channelCount || 0)
        var messages = Number(root.exportJob.messageCount || 0)
        var attachments = Number(root.exportJob.includedAttachmentCount || 0)
        var warnings = Number(root.exportJob.warningCount || 0)
        var place = root.exportJob.includesDirectMessages === true ? " conversation" : " room"
        var summary = channels + place + (channels === 1 ? "" : "s")
            + ", " + messages + " message" + (messages === 1 ? "" : "s")
        if (root.exportJob.includesAttachments === false) {
            summary += " included. Attachments skipped."
        } else {
            summary += ", and " + attachments + " attachment"
                + (attachments === 1 ? "" : "s") + " included."
        }
        if (root.exportJob.includesDirectMessages === false) {
            summary += " Direct messages skipped."
        }
        if (warnings > 0) {
            var missingFiles = Number(root.exportJob.missingAttachmentCount || 0)
            var unavailableMessages = Number(root.exportJob.unavailableMessageBodyCount || 0)
            var historyGaps = Number(root.exportJob.gapCount || 0)
            if (missingFiles > 0) {
                summary += " " + missingFiles
                    + (missingFiles === 1 ? " attachment is missing." : " attachments are missing.")
            }
            if (unavailableMessages > 0) {
                summary += " " + unavailableMessages
                    + (unavailableMessages === 1 ? " message body is unavailable." : " message bodies are unavailable.")
            }
            if (historyGaps > 0) {
                summary += " " + historyGaps
                    + (historyGaps === 1 ? " gap in available history." : " gaps in available history.")
            }
            if (missingFiles === 0 && unavailableMessages === 0 && historyGaps === 0) {
                summary += " " + warnings + " item"
                    + (warnings === 1 ? " may be missing." : "s may be missing.")
            }
            summary += " See completeness.json in the ZIP for details."
        }
        return summary
    }

    function runningStatusTitle() {
        var name = String(root.exportJob.workspaceName || "").trim()
        return name.length > 0
            ? "Exporting “" + name + "”…"
            : "Exporting workspace…"
    }

    function statusAccessibleName() {
        if (root.exportState === "idle") {
            return ""
        }
        var title = root.exportRunning
            ? root.runningStatusTitle()
            : (root.exportSucceeded
                ? "Workspace export saved"
                : "Workspace export failed")
        var detail = root.exportRunning
            ? "You can continue using Chaft."
            : (root.exportFailed
                ? String(root.exportJob.error || "Try a different save location.")
                : root.successSummary())
        return title + " " + detail
    }

    function announceExportState() {
        var state = root.exportState
        if (!root.accessibilityAnnouncementsReady
                || state === root.lastAnnouncedExportState) {
            return
        }
        root.lastAnnouncedExportState = state
        if (!root.visible || state === "idle") {
            return
        }
        exportStatusCard.Accessible.announce(
            root.statusAccessibleName(),
            state === "failed" ? Accessible.Assertive : Accessible.Polite)
    }

    FileDialog {
        id: saveWorkspaceCopyDialog
        objectName: "workspaceCopySaveDialog"
        property string workspaceId: ""
        property bool includeDirectMessages: false
        property bool includeAttachments: false
        title: "Export workspace"
        fileMode: FileDialog.SaveFile
        nameFilters: [ "Chaft workspace exports (*.zip)" ]
        onAccepted: {
            if (workspaceId === root.selectedWorkspaceId) {
                root.exportToPath(root.localPathFromUrl(selectedFile),
                                  includeDirectMessages, includeAttachments)
            }
        }
    }
}
