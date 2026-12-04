pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: root
    property var attachments: []
    property var recentAttachments: []
    property bool runtimeReady: false
    readonly property int attachmentCount: (attachments || []).length
    signal saveRequested(string messageId, var attachment)
    signal copyRequested(var attachment)
    signal jumpToMessageRequested(string messageId)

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

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        Text {
            Layout.fillWidth: true
            text: "Media"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeLg
            font.weight: Font.DemiBold
        }

        Text {
            text: String(root.attachmentCount)
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            Accessible.role: Accessible.StaticText
            Accessible.name: root.attachmentCount === 1 ? "1 conversation file" : String(root.attachmentCount) + " conversation files"
        }
    }

    Text {
        Layout.fillWidth: true
        visible: root.attachmentCount === 0
        text: "No conversation files"
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        elide: Text.ElideRight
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
                onSaveRequested: function (messageId, attachment) {
                    root.saveRequested(messageId, attachment);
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
