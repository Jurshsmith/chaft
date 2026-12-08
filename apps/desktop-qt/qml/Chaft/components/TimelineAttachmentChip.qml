import QtQuick
import QtQuick.Controls
import Chaft

Rectangle {
    id: root
    property string messageId: ""
    property string selector: ""
    property string displayName: "attachment"
    property string mediaType: "application/octet-stream"
    property int byteLen: 0
    property bool available: true
    property bool actionsEnabled: false
    property bool previewAvailable: false
    property string fetchState: ""
    readonly property bool actionable: actionsEnabled && fetchState !== "fetching"
        && selector.length > 0 && messageId.length > 0
    readonly property string formattedSize: {
        var bytes = Math.max(0, Number(byteLen || 0))
        if (bytes < 1024) {
            return String(bytes) + " B"
        }
        if (bytes < 1024 * 1024) {
            return (bytes / 1024).toFixed(bytes < 10240 ? 1 : 0) + " KB"
        }
        if (bytes < 1024 * 1024 * 1024) {
            return (bytes / (1024 * 1024)).toFixed(1) + " MB"
        }
        return (bytes / (1024 * 1024 * 1024)).toFixed(1) + " GB"
    }
    readonly property string friendlyMediaLabel: {
        var mt = String(mediaType || "").toLowerCase()
        if (mt === "application/pdf") {
            return "PDF"
        }
        if (mt.indexOf("image/") === 0) {
            return "Image"
        }
        if (mt.indexOf("video/") === 0) {
            return "Video"
        }
        if (mt.indexOf("audio/") === 0) {
            return "Audio"
        }
        if (mt.indexOf("text/") === 0) {
            return "Text"
        }
        return "File"
    }
    readonly property string actionVerb: available ? "Save"
        : (fetchState === "fetching" ? "Fetching" : (fetchState === "alternate" ? "Try another teammate"
            : (fetchState === "retry" ? "Retry" : "Fetch")))
    readonly property string detailText: friendlyMediaLabel + " · " + formattedSize
        + (available ? "" : (fetchState === "fetching"
            ? " · checking for this file"
            : (fetchState === "alternate" || fetchState === "retry") ? " · last check unsuccessful"
            : " · waiting for this file"))
    signal saveRequested(string messageId, string selector, string displayName)
    signal previewRequested(string messageId)
    signal fetchRequested(string messageId, string selector, string displayName)

    width: Math.min(256, Math.max(108, attachmentGlyph.implicitWidth
        + attachmentLabel.implicitWidth + 28 + (previewAvailable ? previewButton.width : 0)))
    height: 28
    radius: Tokens.radiusSm
    color: available
        ? (attachmentMouse.containsMouse && actionable ? Tokens.accentSoft : Tokens.surfaceRaised)
        : Tokens.warningSurface
    border.width: activeFocus ? 2 : 1
    border.color: activeFocus
        ? Tokens.accent
        : (available
            ? (attachmentMouse.containsMouse && actionable ? Tokens.accentBorder : Tokens.cardBorder)
            : Tokens.warning)
    activeFocusOnTab: actionable

    Behavior on color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }
    Behavior on border.color {
        enabled: Tokens.motionEnabled
        ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
    }

    Accessible.role: actionable ? Accessible.Button : Accessible.StaticText
    Accessible.name: actionVerb + " " + displayName
    Accessible.description: detailText
    Accessible.onPressAction: root.activate()

    function activate() {
        if (!root.actionable) {
            return
        }
        if (root.available) {
            root.saveRequested(root.messageId, root.selector, root.displayName)
        } else {
            root.fetchRequested(root.messageId, root.selector, root.displayName)
        }
    }

    Text {
        id: attachmentGlyph
        anchors.left: parent.left
        anchors.leftMargin: 9
        anchors.verticalCenter: parent.verticalCenter
        text: "↓"
        color: root.available ? Tokens.accent : Tokens.warningText
        font.pixelSize: Tokens.fontSizeXs
        font.weight: Font.Bold
    }

    Text {
        id: attachmentLabel
        anchors.left: attachmentGlyph.right
        anchors.leftMargin: 6
        anchors.right: root.previewAvailable ? previewButton.left : parent.right
        anchors.rightMargin: 9
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        text: root.available ? root.displayName : root.actionVerb + " · " + root.displayName
        color: root.available ? Tokens.textStrong : Tokens.warningText
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.Medium
        elide: Text.ElideMiddle
    }

    ToolTip.visible: attachmentMouse.containsMouse
    ToolTip.text: root.displayName + "\n" + root.detailText

    MouseArea {
        id: attachmentMouse
        anchors.fill: parent
        scrollGestureEnabled: false
        hoverEnabled: true
        cursorShape: root.actionable ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.activate()
    }

    Button {
        id: previewButton
        objectName: "timelineAttachmentPreviewButton"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        height: parent.height - 4
        padding: 5
        flat: true
        visible: root.previewAvailable
        enabled: root.actionable
        text: "Preview"
        font.pixelSize: Tokens.fontSizeXs
        Accessible.name: "Preview " + root.displayName
        onClicked: root.previewRequested(root.messageId)
    }

    Keys.onPressed: function (event) {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            root.activate();
            event.accepted = true;
        }
    }
}
