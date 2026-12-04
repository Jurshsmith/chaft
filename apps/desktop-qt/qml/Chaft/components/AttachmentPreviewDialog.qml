import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root
    required property var app
    property int requestId: 0
    property string messageId: ""
    property var attachment: ({})
    property var preview: ({})
    property string error: ""
    property bool loading: false
    readonly property string workspaceId: app.currentWorkspaceId()
    readonly property string channelId: app.selectedChannelId
    readonly property bool textReady: typeof preview.text === "string"
    readonly property string imageUrl: String(preview.image || "")

    objectName: "attachmentPreviewDialog"
    title: "File preview"
    parent: Overlay.overlay
    anchors.centerIn: parent
    modal: true
    focus: true
    width: Math.max(240, Math.min(app.width - 48, 690))
    height: Math.max(220, Math.min(app.height - 48, 560))

    onWorkspaceIdChanged: if (visible) close()
    onChannelIdChanged: if (visible) close()
    onClosed: {
        requestId++
        loading = false
        preview = ({})
        attachment = ({})
        messageId = ""
        error = ""
    }

    function supports(file) {
        if (!file || file.localBlobAvailable !== true) {
            return false
        }
        var mediaType = String(file.mediaType || "")
        var byteLen = Number(file.byteLen || 0)
        if (mediaType === "image/png" || mediaType === "image/jpeg") {
            return byteLen <= 4 * 1024 * 1024 + 16
        }
        return ["text/plain", "text/markdown", "text/csv", "application/json"]
            .indexOf(mediaType) >= 0 && byteLen <= 512 * 1024 + 16
    }

    function showFile(id, file) {
        var selector = app.attachmentSelectorFor(file)
        if (!app.runtimeWorkReady || visible || !supports(file) || !id || !selector) {
            return false
        }
        requestId++
        preview = ({})
        error = ""
        loading = true
        messageId = id
        attachment = file
        open()
        if (!chaftController.previewAttachment(id, selector, requestId)) {
            loading = false
            error = "Could not open the preview. Save a copy to open this file."
        }
        return true
    }

    Connections {
        target: chaftController
        function onAttachmentPreviewFinished(workspaceId, requestId, preview, error) {
            if (!root.visible || root.workspaceId !== workspaceId || root.requestId !== requestId) {
                return
            }
            root.loading = false
            root.preview = preview
            root.error = error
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
            text: String(root.attachment.displayName || "")
            textFormat: Text.PlainText
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeLg
            font.weight: Font.DemiBold
            elide: Text.ElideMiddle
        }

        Text {
            Layout.fillWidth: true
            visible: root.loading || root.error.length > 0
            text: root.loading ? "Opening preview…" : root.error
            textFormat: Text.PlainText
            color: root.loading ? Tokens.textMuted : Tokens.warningText
            wrapMode: Text.WordWrap
            Accessible.role: root.loading ? Accessible.StatusBar : Accessible.AlertMessage
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: root.textReady
            contentWidth: availableWidth

            TextArea {
                objectName: "attachmentPreviewText"
                readOnly: true
                selectByMouse: true
                textFormat: TextEdit.PlainText
                color: Tokens.textStrong
                font.family: Tokens.fontMono
                font.pixelSize: Tokens.fontSizeSm
                text: root.textReady ? root.preview.text : ""
                placeholderText: "This file is empty."
                wrapMode: TextEdit.Wrap
                Accessible.name: "File contents"
            }
        }

        Image {
            objectName: "attachmentPreviewImage"
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: root.imageUrl.length > 0
            source: root.imageUrl
            cache: false
            fillMode: Image.PreserveAspectFit
            Accessible.role: Accessible.Graphic
            Accessible.name: String(root.attachment.displayName || "")
            onStatusChanged: {
                if (status === Image.Error) {
                    root.error = "Could not display this image. Save a copy to open it."
                }
            }
        }

        Item {
            Layout.fillHeight: true
            visible: !root.textReady && root.imageUrl.length === 0
        }
    }

    footer: DialogButtonBox {
        Button {
            text: "Save a copy…"
            DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
            enabled: !root.loading
            onClicked: {
                var messageId = root.messageId
                var attachment = root.attachment
                root.close()
                root.app.openSaveAttachmentDialog(messageId, attachment)
            }
        }

        Button {
            text: "Close"
            DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            onClicked: root.close()
        }
    }
}
