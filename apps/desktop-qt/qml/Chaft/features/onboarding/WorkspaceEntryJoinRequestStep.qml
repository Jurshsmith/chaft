import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: joinRequestColumn
    required property var root
    property alias joinRequestNoteArea: joinRequestNoteArea
    property alias preparedRequestActionsMenu: preparedRequestActionsMenu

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

    ColumnLayout {
        Layout.fillWidth: true
        visible: !root.joinRequestPrepared
            && root.joinRequestHasContext
            && root.workspaceCardAllowsRequests
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            visible: !root.secureInviteClaim
            text: root.secureInviteClaim
                ? "Join workspace"
                : "Request access"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }

        Text {
            Layout.fillWidth: true
            visible: !root.secureInviteClaim
            text: root.secureInviteClaim
                ? "Access is encrypted for this device. "
                    + (root.secureInviteMaxClaims === 1
                        ? "This invite can add one device."
                        : "This invite can add up to "
                            + root.secureInviteMaxClaims
                            + " devices.")
                : (root.workspaceCard !== null || root.approvalInviteNeedsRequest
                ? "Send an access request for " + root.joinRequestTargetLabel()
                    + ". An owner or admin will send back an invite you can open here."
                : "Send an access request to a workspace admin. They'll send back an invite you can open here.")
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

        EntryPrimaryButton {
            Layout.fillWidth: true
            text: chaftController.joinRequestSubmitInFlight
                ? (root.secureInviteClaim ? "Joining..." : "Sending...")
                : (root.secureInviteClaim ? "Join workspace" : "Request access")
            enabled: root.app.runtimeAccessReady
                && root.displayNameReady
                && !chaftController.keyTransferInFlight
                && !chaftController.joinRequestSubmitInFlight
            onClicked: root.startWorkspaceAccess()
        }

        Text {
            Layout.fillWidth: true
            visible: root.joinRequestDirectSubmitError.length > 0
            text: root.joinRequestDirectSubmitError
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
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            text: root.secureInviteExpired
                ? "Invite expired"
                : "Invite required"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }

        Text {
            Layout.fillWidth: true
            text: root.secureInviteExpired
                ? "Ask an owner or admin for a fresh secure invite."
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

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Rectangle {
                Layout.preferredWidth: 64
                Layout.preferredHeight: 26
                radius: Tokens.radiusSm
                color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.18)
                border.width: 1
                border.color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.5)

                Text {
                    anchors.centerIn: parent
                    text: root.joinRequestPreparedBadgeLabel()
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
                    text: root.joinRequestPreparedTitle()
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Text {
                    Layout.fillWidth: true
                    text: root.joinRequestPreparedMessage()
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            visible: false
            implicitHeight: requestReadyRows.implicitHeight + Tokens.space2 * 2
            radius: Tokens.radiusSm
            color: Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.04)
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: requestReadyRows
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space2
                spacing: Tokens.space1

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Text {
                        Layout.preferredWidth: 88
                        text: "Workspace"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.joinRequestPreparedWorkspaceLabel
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: root.joinRequestPreparedSourceLabel().length > 0
                    spacing: Tokens.space2

                    Text {
                        Layout.preferredWidth: 88
                        text: "Started with"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.joinRequestPreparedSourceLabel()
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Text {
                        Layout.preferredWidth: 88
                        text: "Name"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.joinRequestPreparedDisplayName
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Text {
                        Layout.preferredWidth: 88
                        text: "Next step"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.joinRequestNextStepLabel()
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: (root.joinRequestPreparedAction === "send-failed"
                        || root.joinRequestPreparedAction === "save-failed")
                        && root.joinRequestDirectSubmitError.length > 0
                    spacing: Tokens.space2

                    Text {
                        Layout.preferredWidth: 88
                        text: "Reason"
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        elide: Text.ElideRight
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.joinRequestDirectSubmitError
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }
                }
            }
        }

        Menu {
            id: preparedRequestActionsMenu

            MenuItem {
                text: root.secureInviteClaim
                    ? "Copy join request"
                    : "Copy request link"
                enabled: root.app.runtimeAccessReady
                    && !chaftController.keyTransferInFlight
                    && !chaftController.joinRequestSubmitInFlight
                onTriggered: root.copyPreparedJoinRequest()
            }

            MenuItem {
                text: root.secureInviteClaim
                    ? "Save join request"
                    : "Save request file"
                enabled: root.app.runtimeAccessReady
                    && !chaftController.keyTransferInFlight
                    && !chaftController.joinRequestSubmitInFlight
                onTriggered: root.savePreparedJoinRequest()
            }
        }
    }
}
