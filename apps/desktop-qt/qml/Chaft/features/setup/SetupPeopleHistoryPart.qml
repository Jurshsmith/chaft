import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: peopleHistoryRoot
    required property var setupScroll
    readonly property var app: setupScroll.app
    property alias inviteHistoryPanel: inviteHistoryPanel
    property alias inviteReadyPanel: inviteReadyPanel
    Layout.fillWidth: true
    spacing: Tokens.space2

    Item {
        id: inviteHistoryPanel

        Layout.fillWidth: true
        visible: setupScroll.peopleAccessTab === "invites"
            && app && app.invites.length > 0
            && (!setupScroll.keyTransferIsInvitePackage()
                || setupScroll.inviteReadyDismissed)
        implicitHeight: inviteHistoryColumn.implicitHeight

        ColumnLayout {
            id: inviteHistoryColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            spacing: Tokens.space2

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Item {
                    Layout.fillWidth: true
                }

                Button {
                    text: setupScroll.showInviteHistory ? "Active" : "History"
                    enabled: app && app.inviteCount > 0
                    Accessible.name: setupScroll.showInviteHistory
                        ? "Show active invitations"
                        : "Show invitation history"
                    onClicked: setupScroll.showInviteHistory =
                        !setupScroll.showInviteHistory
                }

                StatusChip {
                    text: String(setupScroll.showInviteHistory
                        ? setupScroll.resolvedWorkspaceInvites().length
                        : setupScroll.activeWorkspaceInvites().length)
                    description: "Invitations"
                    minWidth: 42
                    maxWidth: 64
                }
            }

            Text {
                Layout.fillWidth: true
                text: setupScroll.showInviteHistory
                    ? "Expired, revoked, and completed invitations"
                    : (setupScroll.activeWorkspaceInvites().length > 0
                        ? "Invitations that can still be used"
                        : "No active invitations")
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Repeater {
                model: setupScroll.showInviteHistory
                    ? setupScroll.resolvedWorkspaceInvites()
                    : setupScroll.activeWorkspaceInvites()

                delegate: Rectangle {
                    id: inviteHistoryRow

                    readonly property string inviteStatus: setupScroll.workspaceInviteStatus(modelData)

                    Layout.fillWidth: true
                    implicitHeight: inviteHistoryRowLayout.implicitHeight + Tokens.space2 * 2
                    radius: Tokens.radiusSm
                    color: Tokens.surfaceRaised
                    border.width: 1
                    border.color: Tokens.borderSubtle

                    ColumnLayout {
                        id: inviteHistoryRowLayout
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Tokens.space2
                        spacing: Tokens.space2

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.space2

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                Text {
                                    Layout.fillWidth: true
                                    text: setupScroll.workspaceInviteLabel(modelData)
                                    color: Tokens.textStrong
                                    font.pixelSize: Tokens.fontSizeXs
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                }

                                Text {
                                    Layout.fillWidth: true
                                    text: setupScroll.workspaceInviteAccessLabel(modelData)
                                    color: Tokens.textMuted
                                    font.pixelSize: Tokens.fontSizeXs
                                    elide: Text.ElideRight
                                }
                            }

                            StatusChip {
                                text: setupScroll.workspaceInviteStatusLabel(modelData)
                                description: "Invite status"
                                warning: inviteHistoryRow.inviteStatus === "invited"
                                    || inviteHistoryRow.inviteStatus === "expired"
                                secure: inviteHistoryRow.inviteStatus === "accepted"
                                minWidth: 82
                                maxWidth: 126
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: setupScroll.workspaceInviteExpirySummary(modelData)
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: false
                            text: setupScroll.workspaceInviteStatusDetail(modelData)
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: setupScroll.workspaceInviteNextActionText(modelData).length > 0
                            text: setupScroll.workspaceInviteNextActionText(modelData)
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.Medium
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: false
                            text: "Invite to send"
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            visible: setupScroll.canShareCurrentWorkspaceInvite(modelData)
                            spacing: Tokens.space1

                            Button {
                                Layout.fillWidth: true
                                text: "Copy invite"
                                Accessible.name: "Copy invite link for "
                                    + setupScroll.workspaceInviteLabel(modelData)
                                ToolTip.visible: hovered
                                ToolTip.text: "Copy the current invite link"
                                onClicked: setupScroll.copyCurrentWorkspaceInvite(modelData)
                            }

                            Button {
                                id: inviteActionsButton
                                text: "⋯"
                                Layout.preferredWidth: 38
                                Accessible.name: "More actions for "
                                    + setupScroll.workspaceInviteLabel(modelData)
                                onClicked: inviteActionsMenu.open()

                                Menu {
                                    id: inviteActionsMenu
                                    y: inviteActionsButton.height

                                    MenuItem {
                                        text: "Save invite file"
                                        onTriggered: setupScroll.saveCurrentWorkspaceInvite(modelData)
                                    }

                                    MenuItem {
                                        text: "Revoke invite"
                                        enabled: setupScroll.canRevokeWorkspaceInvite(modelData)
                                        onTriggered: setupScroll.confirmRevokeWorkspaceInvite(modelData)
                                    }
                                }
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: inviteHistoryRow.inviteStatus === "expired"
                                || inviteHistoryRow.inviteStatus === "revoked"
                                || (inviteHistoryRow.inviteStatus === "invited"
                                    && !setupScroll.canShareCurrentWorkspaceInvite(modelData))
                            text: setupScroll.workspaceInviteRecoveryLabel(modelData)
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Button {
                            Layout.fillWidth: true
                            visible: inviteHistoryRow.inviteStatus === "expired"
                                || inviteHistoryRow.inviteStatus === "revoked"
                            text: "Create new invite"
                            enabled: setupScroll.canCreateReplacementWorkspaceInvite(modelData)
                            Accessible.name: "Create new invite for "
                                + setupScroll.workspaceInviteLabel(modelData)
                            ToolTip.visible: hovered && !enabled
                            ToolTip.text: setupScroll.replacementWorkspaceInviteUnavailableReason(modelData)
                            onClicked: setupScroll.createReplacementWorkspaceInvite(modelData)
                        }

                        Button {
                            Layout.fillWidth: true
                            visible: inviteHistoryRow.inviteStatus === "invited"
                                && !setupScroll.canShareCurrentWorkspaceInvite(modelData)
                            text: "Replace invite"
                            enabled: setupScroll.canReplaceLostWorkspaceInvite(modelData)
                            Accessible.name: "Replace invite for "
                                + setupScroll.workspaceInviteLabel(modelData)
                            ToolTip.visible: hovered && !enabled
                            ToolTip.text: setupScroll.replaceLostWorkspaceInviteUnavailableReason(modelData)
                            onClicked: setupScroll.confirmReplaceLostWorkspaceInvite(modelData)
                        }

                        Button {
                            Layout.fillWidth: true
                            visible: false
                            text: inviteHistoryRow.inviteStatus === "invited"
                                && !setupScroll.canShareCurrentWorkspaceInvite(modelData)
                                ? "Close invite"
                                : "Revoke invite"
                            enabled: setupScroll.canRevokeWorkspaceInvite(modelData)
                            Accessible.name: text + " for "
                                + setupScroll.workspaceInviteLabel(modelData)
                            ToolTip.visible: hovered && !enabled
                            ToolTip.text: setupScroll.revokeWorkspaceInviteUnavailableReason(modelData)
                            onClicked: setupScroll.confirmRevokeWorkspaceInvite(modelData)
                        }
                    }
                }
            }
        }
    }

    Text {
        Layout.fillWidth: true
        visible: setupScroll.peopleAccessTab === "invites"
            && app && app.invites.length === 0
            && setupScroll.activeWorkspaceInvites().length === 0
            && !setupScroll.showInviteHistory
            && !setupScroll.keyTransferIsInvitePackage()
        text: "No active invitations"
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        horizontalAlignment: Text.AlignHCenter
    }

    Rectangle {
        id: inviteReadyPanel

        Layout.fillWidth: true
        visible: setupScroll.peopleAccessTab === "invites"
            && setupScroll.keyTransferIsInvitePackage()
            && !setupScroll.inviteReadyDismissed
        implicitHeight: inviteReadyColumn.implicitHeight + Tokens.space3 * 2
        radius: Tokens.radiusSm
        color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.1)
        border.width: 1
        border.color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.45)

        ColumnLayout {
            id: inviteReadyColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: Tokens.space3
            spacing: Tokens.space2

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: "Ready to share"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                StatusChip {
                    visible: setupScroll.invitePackageRequiresApproval()
                    text: "Approval required"
                    description: "The recipient requests approval before joining"
                    warning: true
                    minWidth: 118
                    maxWidth: 130
                }
            }

            Text {
                Layout.fillWidth: true
                text: setupScroll.invitePackageReadySummaryText()
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                text: setupScroll.invitePackageExpiryLabel()
                    + " · " + setupScroll.invitePackageApprovalLabel()
                    + (setupScroll.invitePackageIsClaimable()
                        ? " · " + setupScroll.invitePackageClaimLimitLabel()
                        : "")
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.invitePackageSyncExpectationMessage().length > 0
                text: setupScroll.invitePackageSyncExpectationLabel()
                    + ". " + setupScroll.invitePackageSyncExpectationMessage()
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    Layout.fillWidth: true
                    text: "Copy invite"
                    onClicked: app.copyKeyTransferArtifact("invite link")
                }

                Button {
                    id: readyInviteActionsButton
                    text: "⋯"
                    Layout.preferredWidth: 42
                    Accessible.name: "More invite actions"
                    onClicked: readyInviteActionsMenu.open()

                    Menu {
                        id: readyInviteActionsMenu
                        y: readyInviteActionsButton.height

                        MenuItem {
                            text: "Save invite file"
                            onTriggered: app.openSaveKeyTransferDialog("invite")
                        }

                        MenuSeparator {}

                        MenuItem {
                            text: "Close"
                            onTriggered: {
                                chaftController.clearKeyTransferJson()
                                setupScroll.inviteReadyDismissed = true
                            }
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    Layout.fillWidth: true
                    visible: !setupScroll.invitePackageHasSyncSource()
                        && !chaftController.peerHosting
                        && !setupScroll.invitePackageIsClaimable()
                    text: "Make history available"
                    enabled: app.runtimeWorkReady
                        && !chaftController.peerHostingInFlight
                    onClicked: chaftController.startLocalIrohPeer()
                }

                Button {
                    Layout.fillWidth: true
                    visible: !setupScroll.invitePackageHasSyncSource()
                        && chaftController.peerHosting
                        && !setupScroll.invitePackageIsClaimable()
                    text: "Add history to invite"
                    enabled: chaftController.hostedPeerEndpoint.length > 0
                    onClicked: chaftController.updateWorkspaceInvitePeerEndpoint(
                        chaftController.hostedPeerEndpoint)
                }

                Button {
                    Layout.fillWidth: true
                    visible: setupScroll.invitePackageHasSyncSource()
                    text: "Copy history detail"
                    onClicked: app.copyTextToClipboard(
                        setupScroll.invitePackagePeerEndpoint(),
                        "history detail")
                }
            }
        }
    }
}
