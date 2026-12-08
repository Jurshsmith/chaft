import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: root
    property var attachment: ({})
    property string detailText: ""
    property string messageId: String((attachment && attachment.messageId) || "")
    property string selector: ""
    property bool runtimeReady: false
    property bool previewAvailable: false
    property bool fetchAvailable: true
    property string fetchState: ""
    readonly property string displayName: String((attachment && attachment.displayName) || "attachment")
    readonly property string attachmentId: String((attachment && attachment.attachmentId) || "")
    readonly property string copyActionLabel: "Copy file support ID"
    readonly property bool missingLocalBlob: Boolean(attachment && attachment.localBlobAvailable === false)
    readonly property string actionVerb: !missingLocalBlob ? "Save"
        : (!fetchAvailable ? "View message" : (fetchState === "fetching" ? "Fetching…"
            : (fetchState === "alternate" ? "Try another teammate"
                : (fetchState === "retry" ? "Retry" : "Fetch"))))
    readonly property string availabilityLabel: missingLocalBlob
        ? (fetchState === "fetching" ? "Checking for this file"
            : fetchState === "no_route" ? "A teammate address is needed"
            : (fetchState === "alternate" || fetchState === "retry") ? "Last check did not fetch this file"
            : "Waiting for this file")
        : "File is available on this device"
    readonly property string actionBlockedReason: {
        if (!runtimeReady)
            return "Open a workspace to use this file"
        if (fetchState === "fetching")
            return "Checking with a teammate for this file"
        if (selector.length <= 0 || messageId.length <= 0)
            return "File details are unavailable"
        return ""
    }
    signal saveRequested(string messageId, var attachment)
    signal previewRequested(string messageId, var attachment)
    signal fetchRequested(string messageId, var attachment)
    signal copyRequested(var attachment)
    signal jumpToMessageRequested(string messageId)

    width: parent ? parent.width : 320
    implicitHeight: Math.max(58, attachmentRowLayout.implicitHeight + 16)
    height: implicitHeight
    radius: Tokens.radiusSm
    color: Tokens.surfaceBase
    border.color: missingLocalBlob ? Tokens.warning : Tokens.borderSubtle

    Accessible.role: Accessible.ListItem
    Accessible.name: displayName
    Accessible.description: detailText.length > 0 ? detailText + ". " + availabilityLabel : availabilityLabel

    RowLayout {
        id: attachmentRowLayout
        anchors.fill: parent
        anchors.margins: 8
        spacing: 8

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2

            Text {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                text: root.displayName
                color: root.missingLocalBlob ? Tokens.warningText : Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                font.weight: Font.DemiBold
                elide: Text.ElideMiddle
            }

            Text {
                Layout.fillWidth: true
                text: root.detailText + (root.fetchState === "alternate" || root.fetchState === "retry" ? " · last check unsuccessful" : "")
                color: root.missingLocalBlob ? Tokens.warningText : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }
        }

        Button {
            visible: root.previewAvailable
            enabled: root.actionBlockedReason.length === 0
            text: "Preview"
            Accessible.name: "Preview " + root.displayName
            onClicked: root.previewRequested(root.messageId, root.attachment)
        }

        Button {
            text: root.actionVerb
            Layout.preferredWidth: Math.max(56, implicitWidth)
            enabled: root.actionBlockedReason.length === 0
            Accessible.name: root.actionVerb + " " + root.displayName
            Accessible.description: enabled
                ? (root.missingLocalBlob
                    ? (root.fetchAvailable ? "Check a teammate for this file" : "Open the source message")
                    : "Save this file to disk")
                : root.actionBlockedReason
            onClicked: {
                if (root.missingLocalBlob) {
                    if (root.fetchAvailable) {
                        root.fetchRequested(root.messageId, root.attachment)
                    } else {
                        root.jumpToMessageRequested(root.messageId)
                    }
                } else {
                    root.saveRequested(root.messageId, root.attachment)
                }
            }

            HoverHandler {
                id: saveButtonHover
            }

            ToolTip.visible: saveButtonHover.hovered
            ToolTip.text: enabled ? Accessible.description : root.actionBlockedReason
        }

        Button {
            id: moreAttachmentButton
            text: "⋯"
            Layout.preferredWidth: 34
            visible: root.messageId.length > 0 || root.selector.length > 0
            Accessible.name: "More options for " + root.displayName
            onClicked: attachmentActionsMenu.open()

            Menu {
                id: attachmentActionsMenu
                y: moreAttachmentButton.height

                MenuItem {
                    text: "Jump to message"
                    visible: root.messageId.length > 0
                    onTriggered: root.jumpToMessageRequested(root.messageId)
                }

                MenuItem {
                    text: root.copyActionLabel
                    enabled: root.selector.length > 0
                    onTriggered: root.copyRequested(root.attachment)
                }
            }
        }
    }
}
