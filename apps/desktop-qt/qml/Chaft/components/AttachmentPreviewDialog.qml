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
        imageViewport.fitImage()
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

        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            visible: previewImage.status === Image.Ready
            spacing: Tokens.space2

            Button {
                objectName: "attachmentPreviewZoomOut"
                text: "Zoom out"
                enabled: imageViewport.zoomStep > 0
                onClicked: imageViewport.changeZoom(-1)
            }
            Button {
                objectName: "attachmentPreviewFit"
                text: "Fit"
                Accessible.name: "Fit image to preview"
                enabled: imageViewport.zoomStep > 0
                onClicked: imageViewport.fitImage()
            }
            Button {
                objectName: "attachmentPreviewZoomIn"
                text: "Zoom in"
                enabled: imageViewport.zoomStep < imageViewport.zoomFactors.length - 1
                onClicked: imageViewport.changeZoom(1)
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: root.imageUrl.length > 0

            Flickable {
                id: imageViewport
                objectName: "attachmentPreviewViewport"
                anchors.fill: parent
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                flickableDirection: Flickable.AutoFlickDirection
                contentWidth: Math.max(width, previewImage.width)
                contentHeight: Math.max(height, previewImage.height)
                interactive: previewImage.status === Image.Ready && zoomStep > 0
                activeFocusOnTab: previewImage.status === Image.Ready
                Accessible.role: Accessible.Pane
                Accessible.name: "Image preview"
                Accessible.description: "Use the arrow keys to pan. Press plus or minus to zoom, or 0 to fit."

                readonly property var zoomFactors: [1, 1.5, 2, 3, 4]
                property int zoomStep: 0
                readonly property real scaleToFit: previewImage.status === Image.Ready
                    ? Math.min(width / previewImage.sourceSize.width, height / previewImage.sourceSize.height, 1)
                    : 0

                function position(x, y) {
                    contentX = Math.max(0, Math.min(x, contentWidth - width))
                    contentY = Math.max(0, Math.min(y, contentHeight - height))
                }

                function changeZoom(steps) {
                    const next = Math.max(0, Math.min(zoomStep + steps, zoomFactors.length - 1))
                    if (next === zoomStep) return
                    cancelFlick()
                    const centerX = previewImage.width > width ? (contentX + width / 2) / previewImage.width : 0.5
                    const centerY = previewImage.height > height ? (contentY + height / 2) / previewImage.height : 0.5
                    zoomStep = next
                    position(previewImage.width * centerX - width / 2,
                             previewImage.height * centerY - height / 2)
                }

                function fitImage() {
                    cancelFlick()
                    zoomStep = 0
                    position(0, 0)
                }

                function panBy(x, y) {
                    cancelFlick()
                    position(contentX + x, contentY + y)
                }

                Keys.enabled: previewImage.status === Image.Ready
                Keys.onLeftPressed: panBy(-48, 0)
                Keys.onRightPressed: panBy(48, 0)
                Keys.onUpPressed: panBy(0, -48)
                Keys.onDownPressed: panBy(0, 48)
                Keys.onPressed: function(event) {
                    if (event.key === Qt.Key_Plus || event.key === Qt.Key_Equal) {
                        changeZoom(1)
                    } else if (event.key === Qt.Key_Minus) {
                        changeZoom(-1)
                    } else if (event.key === Qt.Key_0) {
                        fitImage()
                    } else {
                        return
                    }
                    event.accepted = true
                }

                ScrollBar.horizontal: ScrollBar {}
                ScrollBar.vertical: ScrollBar {}

                Image {
                    id: previewImage
                    objectName: "attachmentPreviewImage"
                    x: (imageViewport.contentWidth - width) / 2
                    y: (imageViewport.contentHeight - height) / 2
                    width: sourceSize.width * imageViewport.scaleToFit * imageViewport.zoomFactors[imageViewport.zoomStep]
                    height: sourceSize.height * imageViewport.scaleToFit * imageViewport.zoomFactors[imageViewport.zoomStep]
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
            }

            Rectangle {
                anchors.fill: parent
                visible: imageViewport.activeFocus
                color: "transparent"
                border.color: Tokens.accent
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
