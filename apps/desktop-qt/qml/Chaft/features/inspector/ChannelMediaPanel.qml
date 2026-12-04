pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: root
    property var recentAttachments: []
    property int previewLimit: 6
    property bool runtimeReady: false
    property var attachmentFetchStatus: null
    property var supportsAttachmentPreview: null
    readonly property int attachmentCount: (recentAttachments || []).length
    signal saveRequested(string messageId, var attachment)
    signal previewRequested(string messageId, var attachment)
    signal fetchRequested(string messageId, var attachment)
    signal copyRequested(var attachment)
    signal jumpToMessageRequested(string messageId)
    signal browseRequested()

    Layout.fillWidth: true
    spacing: 8

    function byteSizeLabel(byteLen) {
        var value = Number(byteLen || 0);
        if (value >= 1024 * 1024) {
            return (value / (1024 * 1024)).toFixed(value >= 10 * 1024 * 1024 ? 0 : 1) + " MB";
        }
        if (value >= 1024) {
            return (value / 1024).toFixed(value >= 10 * 1024 ? 0 : 1) + " KB";
        }
        return String(value) + " B";
    }

    function attachmentSelectorFor(attachment) {
        var attachmentId = String((attachment && attachment.attachmentId) || "");
        if (attachmentId.length > 0) {
            return attachmentId;
        }
        return String((attachment && attachment.blobHash) || "");
    }

    function friendlyMediaLabel(mediaType) {
        var mt = String(mediaType || "").toLowerCase();
        if (mt === "application/pdf") {
            return "PDF";
        }
        if (mt.indexOf("image/") === 0) {
            return "Image";
        }
        if (mt.indexOf("video/") === 0) {
            return "Video";
        }
        if (mt.indexOf("audio/") === 0) {
            return "Audio";
        }
        if (mt.indexOf("text/") === 0) {
            return "Text";
        }
        return "File";
    }

    function attachmentDetailLabel(attachment) {
        return root.friendlyMediaLabel(attachment && attachment.mediaType)
            + " · " + root.byteSizeLabel(Number((attachment && attachment.byteLen) || 0))
            + ((attachment && attachment.localBlobAvailable === false) ? " · missing on this device" : "");
    }

    Text {
        Layout.fillWidth: true
        text: root.attachmentCount === 0
            ? "No files in the loaded messages."
            : "Up to " + root.previewLimit + " recent files from the loaded messages."
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
    }

    Button {
        objectName: "browseRoomFilesButton"
        text: "Browse room files"
        enabled: root.runtimeReady
        onClicked: root.browseRequested()
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.attachmentCount > 0
        spacing: 6

        Repeater {
            model: root.recentAttachments

            delegate: AttachmentRow {
                id: attachmentRow
                required property var modelData

                Layout.fillWidth: true
                attachment: attachmentRow.modelData
                messageId: String((attachmentRow.modelData && attachmentRow.modelData.messageId) || "")
                detailText: root.attachmentDetailLabel(attachmentRow.modelData)
                selector: root.attachmentSelectorFor(attachmentRow.modelData)
                runtimeReady: root.runtimeReady
                previewAvailable: root.supportsAttachmentPreview
                    ? root.supportsAttachmentPreview(attachmentRow.modelData) : false
                fetchState: root.attachmentFetchStatus
                    ? root.attachmentFetchStatus(messageId, selector) : ""
                onSaveRequested: function (messageId, attachment) {
                    root.saveRequested(messageId, attachment);
                }
                onPreviewRequested: function (messageId, attachment) {
                    root.previewRequested(messageId, attachment)
                }
                onFetchRequested: function (messageId, attachment) {
                    root.fetchRequested(messageId, attachment)
                }
                onCopyRequested: function (attachment) {
                    root.copyRequested(attachment);
                }
                onJumpToMessageRequested: function (messageId) {
                    root.jumpToMessageRequested(messageId);
                }
            }
        }
    }
}
