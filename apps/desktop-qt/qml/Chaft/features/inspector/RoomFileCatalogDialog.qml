import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root
    required property var app
    property var files: []
    property var nextCursor: null
    property int requestId: 0
    property bool loading: false
    property bool appending: false
    property string loadError: ""
    property var manualFetchFile: null
    readonly property string workspaceId: app.currentWorkspaceId()
    readonly property string channelId: app.selectedChannelId

    objectName: "roomFileCatalogDialog"
    title: "Room files"
    parent: Overlay.overlay
    anchors.centerIn: parent
    modal: true
    focus: true
    width: Math.max(260, Math.min(app.width - 48, 730))
    height: Math.max(240, Math.min(app.height - 48, 600))
    standardButtons: Dialog.Close

    onOpened: filenameFilter.forceActiveFocus(Qt.TabFocusReason)
    onWorkspaceIdChanged: if (visible) close()
    onChannelIdChanged: if (visible) close()
    onClosed: {
        requestId++
        manualFetchFile = null
        teammateAddress.clear()
        filterDebounce.stop()
        filenameFilter.clear()
        files = []
        nextCursor = null
        loading = false
        loadError = ""
    }

    function openRoom() {
        if (!app.runtimeWorkReady || !channelId || visible) {
            return false
        }
        open()
        loadFiles(false)
        return true
    }

    function loadFiles(append) {
        requestId++
        loading = true
        appending = append
        loadError = ""
        if (!append) {
            files = []
            nextCursor = null
        }
        if (!chaftController.loadRoomFiles(channelId, filenameFilter.text, nextCursor || ({}), requestId)) {
            loading = false
            loadError = "Could not load files for this room."
        }
    }

    function detail(file) {
        var bytes = Number(file.byteLen || 0)
        var size = bytes >= 1024 * 1024
            ? (bytes / (1024 * 1024)).toFixed(1) + " MB"
            : (bytes >= 1024 ? (bytes / 1024).toFixed(1) + " KB" : bytes + " B")
        var time = Qt.formatDateTime(new Date(Number(file.sentAtMs)), "MMM d, yyyy")
        return time + " · " + size + (file.localBlobAvailable ? "" : " · waiting for file")
    }

    Timer {
        id: filterDebounce
        interval: 230
        onTriggered: root.loadFiles(false)
    }

    Connections {
        target: chaftController
        function onRoomFilesFinished(requestId, page, error) {
            if (!root.visible || root.requestId !== requestId) {
                return
            }
            root.loading = false
            root.loadError = error
            if (!error) {
                root.files = root.appending ? root.files.concat(page.files || []) : (page.files || [])
                root.nextCursor = page.nextCursor || null
            }
        }
        function onWorkspaceHistoryCheckFinished(workspaceId, outcome, receivedBlobHashes) {
            if (!root.visible || workspaceId !== root.workspaceId || !receivedBlobHashes || !receivedBlobHashes.length) return
            var received = new Set(receivedBlobHashes)
            root.files = root.files.map(function(file) {
                return received.has(file.blobHash) ? Object.assign({}, file, {localBlobAvailable: true}) : file
            })
            if (root.manualFetchFile && received.has(root.manualFetchFile.blobHash)) root.manualFetchFile = null
        }
        function onRuntimeUnlockChanged() {
            if (chaftController.runtimeLocked && root.visible) {
                root.close()
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: Tokens.space3

        Text {
            Layout.fillWidth: true
            text: "Browse files from the history for this room on this device."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        TextField {
            id: filenameFilter
            objectName: "roomFileCatalogFilter"
            Layout.fillWidth: true
            placeholderText: "Filter by filename"
            Accessible.name: "Filter by filename"
            maximumLength: 256
            onTextEdited: {
                root.manualFetchFile = null
                root.requestId++
                root.files = []
                root.nextCursor = null
                root.loading = true
                root.loadError = ""
                filterDebounce.restart()
            }
        }

        Text {
            Layout.fillWidth: true
            visible: root.files.length === 0 || root.loadError.length > 0
            text: root.loadError || (root.loading ? "Loading room files…"
                : (filenameFilter.text.trim().length > 0 ? "No files match that name." : "No files in this room’s local history."))
            color: root.loadError.length > 0 ? Tokens.warningText : Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            Accessible.role: root.loadError.length > 0 ? Accessible.AlertMessage : Accessible.StatusBar
        }

        RowLayout {
            Layout.fillWidth: true
            visible: root.manualFetchFile !== null
            TextField {
                id: teammateAddress
                Layout.fillWidth: true
                placeholderText: "Address of a teammate with this file"
                Accessible.name: placeholderText
            }
            Button {
                text: "Fetch file"
                enabled: root.app.runtimeWorkReady && !root.app.workspaceOperationInFlight
                    && chaftController.peerAddressAvailableForSync(teammateAddress.text.trim(), false)
                onClicked: {
                    var file = root.manualFetchFile
                    root.app.fetchAttachment(file.messageId, file, teammateAddress.text.trim(), true)
                }
            }
        }

        ListView {
            id: fileList
            objectName: "roomFileCatalogList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: Tokens.space2
            model: root.files
            ScrollBar.vertical: ScrollBar {}

            delegate: AttachmentRow {
                id: fileRow
                required property var modelData
                width: fileList.width
                attachment: modelData
                detailText: root.detail(modelData)
                selector: root.app.attachmentSelectorFor(modelData)
                runtimeReady: root.app.runtimeWorkReady
                previewAvailable: root.app.supportsAttachmentPreview(modelData)
                fetchState: root.app.attachmentFetchState(messageId, selector)
                onFetchRequested: function(messageId, attachment) {
                    if (!root.app.fetchAttachment(messageId, attachment, "", true) && fetchState === "no_route") {
                        root.manualFetchFile = attachment
                        teammateAddress.forceActiveFocus()
                    }
                }
                onPreviewRequested: function(messageId, attachment) {
                    root.app.showAttachmentPreview(messageId, attachment)
                }
                onSaveRequested: function(messageId, attachment) {
                    root.app.openSaveAttachmentDialog(messageId, attachment)
                }
                onCopyRequested: function(attachment) {
                    root.app.copyAttachmentSelector(attachment)
                }
                onJumpToMessageRequested: function(messageId) {
                    root.close()
                    root.app.openTimelineMessageById(messageId)
                }
            }
        }

        Button {
            objectName: "roomFileCatalogMore"
            Layout.alignment: Qt.AlignHCenter
            visible: Boolean(root.nextCursor) || root.loadError.length > 0
            enabled: !root.loading
            text: root.loading ? "Loading…" : (root.loadError ? "Try again" : "Load older files")
            onClicked: root.loadFiles(Boolean(root.nextCursor))
        }
    }
}
