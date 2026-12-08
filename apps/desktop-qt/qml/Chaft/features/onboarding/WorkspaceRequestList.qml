import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: root
    required property var app
    required property var rows
    property bool showHeading: false
    signal inviteOpened
    property double replyClockMs: Date.now()
    spacing: Tokens.space2

    Timer {
        interval: 5000
        repeat: true
        running: root.visible && root.rows.some(function(row) { return row.replyUnconfirmedAt > 0 })
        triggeredOnStart: true
        onTriggered: root.replyClockMs = Date.now()
    }

    Text {
        Layout.fillWidth: true
        visible: root.showHeading
        text: "Pending access"
        color: Tokens.textStrong
        font.pixelSize: Tokens.fontSizeXs
        font.weight: Font.DemiBold
        elide: Text.ElideRight
    }

    Repeater {
        model: root.rows

        delegate: Rectangle {
            id: pendingRequestCard
            objectName: "workspaceRequestCard"
            required property var modelData
            readonly property bool secureClaim: String(
                modelData.sourceType || "").trim() === "invite_claim"
            readonly property bool replyUnconfirmed: modelData.replyUnconfirmedAt > 0
                && root.replyClockMs >= modelData.replyUnconfirmedAt

            Layout.fillWidth: true
            implicitHeight: pendingRequestContent.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: pendingRequestContent
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space3
                spacing: Tokens.space2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Rectangle {
                        Layout.preferredWidth: Math.max(66, statusBadgeText.implicitWidth + Tokens.space3 * 2)
                        Layout.preferredHeight: Math.max(26, statusBadgeText.implicitHeight + Tokens.space1 * 2)
                        radius: Tokens.radiusSm
                        color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.18)
                        border.width: 1
                        border.color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.5)

                        Text {
                            id: statusBadgeText
                            anchors.centerIn: parent
                            text: pendingRequestCard.replyUnconfirmed ? "Unconfirmed"
                                : pendingRequestCard.modelData.statusBadgeLabel
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.DemiBold
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        Text {
                            Layout.fillWidth: true
                            text: pendingRequestCard.replyUnconfirmed ? "Access still unconfirmed"
                                : pendingRequestCard.modelData.statusTitle
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: pendingRequestCard.replyUnconfirmed ? pendingRequestCard.modelData.unconfirmedReplyMessage
                                : pendingRequestCard.modelData.statusMessage
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: String(pendingRequestCard.modelData.error || "").length > 0
                    text: String(pendingRequestCard.modelData.error || "")
                    color: Tokens.warningText
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: pendingRequestCard.modelData.workspaceLabel
                        + " · " + pendingRequestCard.modelData.displayLabel
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideRight
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Button {
                        visible: pendingRequestCard.modelData.canOpenInvite
                            || pendingRequestCard.modelData.canCheckResponse
                            || pendingRequestCard.modelData.canSendDirect
                            || pendingRequestCard.modelData.canShareRequest
                        text: pendingRequestCard.modelData.status === "approved"
                            && pendingRequestCard.modelData.canOpenInvite
                            ? (pendingRequestCard.secureClaim
                                ? "Open access"
                                : "Open invite")
                            : ((pendingRequestCard.modelData.status === "sent"
                                    || pendingRequestCard.modelData.status === "sent_unpersisted"
                                    || pendingRequestCard.modelData.status === "unverified_response")
                                && pendingRequestCard.modelData.canCheckResponse
                                ? (chaftController.accessEnvelopePullInFlight
                                    ? "Checking..."
                                    : (pendingRequestCard.modelData.status === "unverified_response"
                                            || pendingRequestCard.modelData.status === "sent_unpersisted"
                                        ? "Check again"
                                        : (pendingRequestCard.secureClaim
                                            ? "Check for access"
                                            : "Check for approval")))
                                : (pendingRequestCard.modelData.status === "sending"
                                    ? "Sending..."
                                    : (pendingRequestCard.modelData.status === "send_failed"
                                        ? "Try again"
                                        : (pendingRequestCard.modelData.canSendDirect
                                            ? "Send now"
                                            : (pendingRequestCard.modelData.canShareRequest
                                                ? (pendingRequestCard.secureClaim
                                                    ? "Copy join request"
                                                    : "Copy request link")
                                                : "Open invite")))))
                        enabled: !chaftController.joinRequestSubmitInFlight
                            && !chaftController.accessEnvelopePullInFlight
                            && pendingRequestCard.modelData.status !== "sending"
                        onClicked: {
                            if (pendingRequestCard.modelData.status === "approved"
                                    && pendingRequestCard.modelData.canOpenInvite) {
                                if (root.app.openReceivedApprovalInvite(
                                        true, pendingRequestCard.modelData.requestId)) {
                                    root.inviteOpened()
                                }
                            } else if ((pendingRequestCard.modelData.status === "sent"
                                        || pendingRequestCard.modelData.status === "sent_unpersisted"
                                        || pendingRequestCard.modelData.status === "unverified_response")
                                    && pendingRequestCard.modelData.canCheckResponse) {
                                root.app.checkPendingAccessRequestResponse(
                                    pendingRequestCard.modelData)
                            } else if (pendingRequestCard.modelData.canSendDirect) {
                                root.app.sendPendingAccessRequest(
                                    pendingRequestCard.modelData)
                            } else if (pendingRequestCard.modelData.canShareRequest) {
                                root.app.copyPendingAccessRequest(
                                    pendingRequestCard.modelData)
                            } else if (root.app.openWorkspaceEntry("join")) {
                                root.inviteOpened()
                            }
                        }
                    }

                    Item {
                        Layout.fillWidth: true
                    }

                    Button {
                        objectName: "workspaceRequestOptionsButton"
                        text: "⋯"
                        Accessible.name: pendingRequestCard.secureClaim
                            ? "More join request actions"
                            : "More request actions"
                        onClicked: pendingRequestActionsMenu.open()

                        Menu {
                            id: pendingRequestActionsMenu
                            y: parent.height

                            MenuItem {
                                visible: pendingRequestCard.modelData.status === "sent"
                                    && pendingRequestCard.modelData.canSendDirect
                                text: pendingRequestCard.secureClaim
                                    ? "Resend join request"
                                    : "Resend request"
                                enabled: !chaftController.joinRequestSubmitInFlight
                                onTriggered: root.app.sendPendingAccessRequest(
                                    pendingRequestCard.modelData)
                            }

                            MenuItem {
                                visible: pendingRequestCard.modelData.canShareRequest
                                text: pendingRequestCard.secureClaim
                                    ? "Copy join request"
                                    : "Copy request link"
                                enabled: !chaftController.joinRequestSubmitInFlight
                                onTriggered: root.app.copyPendingAccessRequest(
                                    pendingRequestCard.modelData)
                            }

                            MenuItem {
                                visible: pendingRequestCard.modelData.canShareRequest
                                text: pendingRequestCard.secureClaim
                                    ? "Save join request"
                                    : "Save request file"
                                enabled: !chaftController.joinRequestSubmitInFlight
                                onTriggered: root.app.openSavePendingAccessRequestDialog(
                                    pendingRequestCard.modelData)
                            }

                            MenuItem {
                                visible: pendingRequestCard.modelData.canCheckResponse
                                    && pendingRequestCard.modelData.status !== "sent"
                                text: pendingRequestCard.secureClaim
                                    ? "Check for access"
                                    : "Check for approval"
                                enabled: !chaftController.joinRequestSubmitInFlight
                                    && !chaftController.accessEnvelopePullInFlight
                                onTriggered: root.app.checkPendingAccessRequestResponse(
                                    pendingRequestCard.modelData)
                            }

                            MenuItem {
                                objectName: "workspaceRequestHideAction"
                                text: pendingRequestCard.modelData.reminderHidden
                                    ? "Show reminder" : "Hide reminder"
                                onTriggered: root.app.setPendingAccessRequestReminderHidden(
                                    pendingRequestCard.modelData,
                                    !pendingRequestCard.modelData.reminderHidden)
                            }

                            MenuItem {
                                text: "Stop tracking request…"
                                visible: pendingRequestCard.modelData.status !== "approved"
                                enabled: !chaftController.joinRequestSubmitInFlight
                                onTriggered: root.app.confirmDismissPendingAccessRequest(
                                    pendingRequestCard.modelData)
                            }
                        }
                    }
                }
            }
        }
    }
}
