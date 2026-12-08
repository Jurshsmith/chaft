import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: joinRequestColumn
    required property var root
    property alias joinRequestNoteArea: joinRequestNoteArea

    anchors.left: parent.left
    anchors.right: parent.right
    anchors.top: parent.top
    anchors.margins: Tokens.space3
    spacing: Tokens.space2

    ColumnLayout {
        Layout.fillWidth: true
        visible: !root.joinRequestPrepared
            && !root.joinRequestHasContext
            && !root.credentialSummaryVisible
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            text: "Need an invite?"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }

        Text {
            Layout.fillWidth: true
            text: "Ask an owner or admin, or open a request link to ask for access."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    Text {
        objectName: "joinAccessResponseNotice"
        Layout.fillWidth: true
        visible: root.joinResponseRecoveryVisible
        text: root.joinResponseRecoveryMessage
        color: Tokens.textStrong
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: !root.joinRequestPrepared
            && root.joinRequestHasContext
            && root.workspaceCardAllowsRequests
            && !root.joinResponseRecoveryVisible
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            visible: !root.secureInviteClaim
            text: "Request access"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }

        Text {
            Layout.fillWidth: true
            visible: !root.secureInviteClaim
            text: root.workspaceCard !== null || root.approvalInviteNeedsRequest
                ? "Send an access request for " + root.joinRequestTargetLabel()
                    + ". An owner or admin will send back an invite you can open here."
                : "Send an access request to a workspace admin. They'll send back an invite you can open here."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Button {
            Layout.alignment: Qt.AlignLeft
            text: root.joinRequestNoteExpanded
                ? "Hide note"
                : "Add a note"
            flat: true
            Accessible.description: "Optional context for the workspace admin"
            onClicked: {
                root.joinRequestNoteExpanded = !root.joinRequestNoteExpanded
                if (root.joinRequestNoteExpanded) {
                    joinRequestNoteArea.forceActiveFocus()
                }
            }
        }

        TextArea {
            id: joinRequestNoteArea
            Layout.fillWidth: true
            Layout.preferredHeight: 58
            visible: root.joinRequestNoteExpanded
            placeholderText: "Team or project (optional)"
            Accessible.name: "Access request note"
            color: Tokens.textStrong
            placeholderTextColor: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: TextEdit.WordWrap
            background: Rectangle {
                radius: Tokens.radiusSm
                color: Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                border.width: joinRequestNoteArea.activeFocus ? 2 : 1
                border.color: joinRequestNoteArea.activeFocus
                    ? Tokens.accent
                    : Tokens.borderSubtle
            }
        }

        Text {
            objectName: "joinRequestPreparationError"
            Layout.fillWidth: true
            visible: root.joinRequestDirectSubmitError.length > 0
            text: root.joinRequestDirectSubmitError
            textFormat: Text.PlainText
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: !root.joinRequestPrepared
            && root.joinRequestHasContext
            && !root.workspaceCardAllowsRequests
            && !root.joinResponseRecoveryVisible
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            text: root.requestInviteExpired
                ? "Invite expired"
                : "Invite required"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }

        Text {
            Layout.fillWidth: true
            text: root.requestInviteExpired
                ? "Ask an owner or admin for a fresh invite."
                : "This workspace is invite only. Ask an owner or admin for a Chaft invite, then paste or open it here."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: root.joinRequestPrepared
        spacing: Tokens.space2

        Text {
            objectName: "joinRequestPreparedTitle"
            Layout.fillWidth: true
            text: root.joinRequestPreparedTitle()
            textFormat: Text.PlainText
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            wrapMode: Text.Wrap
        }

        Text {
            objectName: "joinRequestPreparedMessage"
            Layout.fillWidth: true
            text: root.joinRequestPreparedMessage()
            textFormat: Text.PlainText
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.Wrap
        }

        Text {
            Layout.fillWidth: true
            visible: !root.preparedAccessResponseReceived
                && root.joinRequestDirectSubmitError.length > 0
            text: root.joinRequestDirectSubmitError
            textFormat: Text.PlainText
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                text: chaftController.accessEnvelopePullInFlight ? "Checking…"
                    : (root.preparedAccessResponseReceived ? "Check again" : "Check for access")
                visible: root.joinRequestPreparedAction === "sent"
                    && root.preparedAccessRequest.canCheckResponse === true
                enabled: !chaftController.accessEnvelopePullInFlight
                onClicked: root.app.checkPendingAccessRequestResponse(root.preparedAccessRequest)
            }

            Button {
                text: "Copy request"
                visible: !root.preparedAccessResponseReceived
                    && (root.joinRequestPreparedAction === "send-failed"
                        || root.joinRequestPreparedAction === "storage-failed"
                        || root.joinRequestPreparedAction === "save-failed")
                enabled: root.app.runtimeAccessReady
                    && !chaftController.joinRequestSubmitInFlight
                    && !chaftController.keyTransferInFlight
                onClicked: root.copyPreparedJoinRequest()
            }

            Button {
                text: "Save request file"
                visible: !root.preparedAccessResponseReceived
                    && (root.joinRequestPreparedAction === "send-failed"
                        || root.joinRequestPreparedAction === "storage-failed"
                        || root.joinRequestPreparedAction === "copied"
                        || (root.joinRequestPreparedAction === "prepared"
                            && !root.joinRequestCanSendDirect()))
                enabled: root.app.runtimeAccessReady
                    && !chaftController.joinRequestSubmitInFlight
                    && !chaftController.keyTransferInFlight
                onClicked: root.savePreparedJoinRequest()
            }

            Button {
                objectName: "revealSavedJoinRequest"
                text: Qt.platform.os === "osx" ? "Reveal in Finder" : "Open containing folder"
                visible: root.joinRequestPreparedAction === "save"
                    && root.joinRequestSavedPath.length > 0
                onClicked: {
                    if (!chaftController.revealSavedAttachment(root.joinRequestSavedPath)) {
                        root.app.toastHost.show("warning", chaftController.syncStatus)
                    }
                }
            }

            Item {
                Layout.fillWidth: true
            }
        }
    }
}
