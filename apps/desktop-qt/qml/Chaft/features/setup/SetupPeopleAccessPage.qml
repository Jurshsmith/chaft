import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

SetupSection {
    id: peopleAccessSection
    required property var setupScroll
    readonly property var app: setupScroll.app
    property alias accessRequestsColumn: accessRequestsColumn
    property alias accessRequestsPanel: accessRequestsPanel
    property alias accessRequestsRepeater: accessRequestsRepeater
    property alias inviteDeviceField: inviteDeviceField
    property alias inviteExpiryBox: inviteExpiryBox
    property alias inviteRoleBox: inviteRoleBox
    property alias inviteHistoryPanel: peopleHistoryPart.inviteHistoryPanel
    property alias inviteReadyPanel: peopleHistoryPart.inviteReadyPanel
    Layout.fillWidth: true
    visible: setupScroll.category === "people"
        && chaftController.hasRuntimeWorkspace
    title: ""
    collapsible: false
    defaultExpanded: setupScroll.app
        && setupScroll.app.waitingAccessRequestCount > 0

    RowLayout {
        Layout.fillWidth: true
        spacing: Tokens.space2

        Button {
            id: accessPolicyButton
            text: "Access: " + (app
                ? app.workspaceAccessPolicyLabel(app.accessPolicy)
                : "Invite only")
            enabled: app && app.runtimeWorkReady
                && app.canManageWorkspaceAccess()
            Accessible.name: "Workspace access policy"
            Accessible.description: "Change who can ask to join"
            ToolTip.visible: hovered && !enabled
            ToolTip.text: app ? app.workspaceAccessUnavailableReason() : ""
            onClicked: accessPolicyMenu.open()

            Menu {
                id: accessPolicyMenu
                y: accessPolicyButton.height

                MenuItem {
                    text: "Invite only"
                    checkable: true
                    checked: setupScroll.workspaceAccessPolicy() === "invite_only"
                    onTriggered: setupScroll.updateWorkspaceAccessPolicy("invite_only")
                }

                MenuItem {
                    text: "People can request access"
                    checkable: true
                    checked: setupScroll.workspaceAccessPolicy() === "request_access"
                    onTriggered: setupScroll.updateWorkspaceAccessPolicy("request_access")
                }
            }
        }

        Item {
            Layout.fillWidth: true
        }

        Button {
            text: "Invite people"
            enabled: app.runtimeWorkReady && app.canManageWorkspaceAccess()
                && !app.keyTransferIsInviteResponse()
                && !chaftController.keyTransferInFlight
            Accessible.name: "Invite people"
            ToolTip.visible: hovered && !enabled
            ToolTip.text: setupScroll.inviteCreateUnavailableReason()
            onClicked: setupScroll.focusInviteForm()
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: Tokens.space1

        Button {
            Layout.fillWidth: true
            checkable: true
            checked: setupScroll.peopleAccessTab === "members"
            text: "Members  " + String(app ? app.memberCount : 0)
            Accessible.name: "Members"
            Accessible.description: checked ? "Selected" : "Show workspace members"
            onClicked: setupScroll.peopleAccessTab = "members"
        }

        Button {
            Layout.fillWidth: true
            checkable: true
            checked: setupScroll.peopleAccessTab === "requests"
            text: "Requests  " + String(app ? app.waitingAccessRequestCount : 0)
            Accessible.name: "Access requests"
            Accessible.description: checked ? "Selected" : "Show access requests"
            onClicked: setupScroll.peopleAccessTab = "requests"
        }

        Button {
            Layout.fillWidth: true
            checkable: true
            checked: setupScroll.peopleAccessTab === "invites"
            text: "Invites  " + String(
                setupScroll.activeWorkspaceInvites().length)
            Accessible.name: "Invitations"
            Accessible.description: checked ? "Selected" : "Show invitations"
            onClicked: setupScroll.peopleAccessTab = "invites"
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: setupScroll.peopleAccessTab === "members"
        spacing: Tokens.space2

        Repeater {
            model: app ? app.members : []

            delegate: MemberRow {
                id: peopleMemberRow
                required property var modelData

                Layout.fillWidth: true
                deviceId: String(peopleMemberRow.modelData.deviceId || "")
                avatarId: app.memberAvatarId(peopleMemberRow.modelData)
                workspaceId: app.currentWorkspaceId()
                displayLabel: app.memberLabel(peopleMemberRow.modelData)
                initial: app.memberInitial(peopleMemberRow.modelData)
                roleLabel: app.roleLabel(peopleMemberRow.modelData.role)
                roleValue: app.normalizedRole(peopleMemberRow.modelData.role)
                roleOptions: app.memberRoleOptions(peopleMemberRow.modelData)
                owner: peopleMemberRow.modelData.role === "owner"
                localDevice: deviceId === chaftController.deviceId
                canMessage: app.runtimeWorkReady
                showRoleEditor: app.canManageWorkspaceAccess() && !localDevice
                canChangeRole: app.canChangeMemberRole(peopleMemberRow.modelData)
                roleUnavailableReason: app.memberRoleUnavailableReason(peopleMemberRow.modelData)
                showRemoveAction: !localDevice
                canRemove: app.canRemoveMember(peopleMemberRow.modelData)
                removeUnavailableReason: app.memberRemovalUnavailableReason(
                    peopleMemberRow.modelData)
                onCopyDeviceRequested: function(deviceId) {
                    app.copyTextToClipboard(deviceId, "support code")
                }
                onMessageRequested: function(deviceId, displayLabel) {
                    app.startDirectMessage(deviceId, displayLabel)
                }
                onRoleChangeRequested: function(deviceId, role) {
                    app.confirmMemberRoleChange(
                        deviceId, peopleMemberRow.displayLabel, role)
                }
                onRemoveRequested: function(deviceId, displayLabel) {
                    app.confirmMemberRemoval(deviceId, displayLabel)
                }
            }
        }

        Button {
            Layout.fillWidth: true
            visible: app && app.memberCount > app.members.length
            text: "Load more members"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.loadMoreMembers()
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: false
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            text: setupScroll.peopleAccessPolicyHintText()
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        LabeledField {
            id: inviteDeviceField
            Layout.fillWidth: true
            label: setupScroll.inviteDeviceFieldLabel()
            placeholderText: setupScroll.inviteDeviceFieldPlaceholder()
            onTextChanged: {
                if (setupScroll.updatingInviteDeviceField) {
                    return
                }
                if (setupScroll.joinRequestObjectFromText(text) !== null) {
                    Qt.callLater(function() {
                        setupScroll.applyJoinRequestText(inviteDeviceField.text)
                    })
                } else {
                    setupScroll.loadedJoinRequestText = ""
                    setupScroll.accessRequestImportError = ""
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: setupScroll.accessRequestImportError.length > 0
            text: setupScroll.accessRequestImportError
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                Layout.fillWidth: true
                text: "Open join request"
                enabled: app.runtimeWorkReady
                Accessible.name: "Open join request file"
                onClicked: setupScroll.joinRequestDialog.open()
            }

            ComboBox {
                id: inviteExpiryBox
                Layout.fillWidth: true
                model: ["1 day", "7 days", "30 days", "Never"]
                currentIndex: 1
                enabled: app.runtimeWorkReady && app.canManageWorkspaceAccess()
                Accessible.name: "Invite expiry"
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            ComboBox {
                id: inviteRoleBox
                Layout.preferredWidth: 120
                model: setupScroll.inviteRoleOptions()
                textRole: "label"
                valueRole: "role"
                enabled: app.runtimeWorkReady && app.canManageWorkspaceAccess()
                Accessible.name: "Invited member role"
            }

            Button {
                id: createInviteButton
                Layout.fillWidth: true
                text: setupScroll.createInviteActionLabel()
                Accessible.name: setupScroll.createInviteActionLabel()
                enabled: setupScroll.canCreateWorkspaceInvite()
                ToolTip.visible: hovered && !enabled
                ToolTip.text: setupScroll.inviteCreateUnavailableReason()
                onClicked: {
                    var loadedRequest = setupScroll.loadedJoinRequestObject()
                    var loadedRequestId = loadedRequest !== null
                        ? setupScroll.joinRequestId(loadedRequest)
                        : ""
                    if (loadedRequest !== null
                            && !setupScroll.joinRequestAlreadyTracked(loadedRequest)) {
                        setupScroll.trackLoadedJoinRequest()
                    }
                    var created = false
                    if (loadedRequest !== null) {
                        created = chaftController.prepareWorkspaceInvitePackage(
                                    setupScroll.inviteDeviceCodeFromText(inviteDeviceField.text),
                                    setupScroll.inviteRoleValue(),
                                    app.preferredInvitePeerEndpoint(),
                                    setupScroll.inviteDisplayNameFromText(inviteDeviceField.text),
                                    app.inviteExpiresAtIso(setupScroll.inviteExpiryDays()),
                                    "preapproved",
                                    loadedRequestId)
                    } else {
                        created = chaftController.prepareClaimableWorkspaceInvite(
                                    inviteDeviceField.text.trim(),
                                    setupScroll.inviteRoleValue(),
                                    app.preferredInvitePeerEndpoint(),
                                    app.inviteExpiresAtIso(setupScroll.inviteExpiryDays()))
                    }
                    if (created) {
                        inviteDeviceField.text = ""
                    }
                }
            }
        }

        CheckBox {
            id: approvalInviteModeBox
            Layout.fillWidth: true
            visible: setupScroll.approvalInviteModeAvailable()
            enabled: app.runtimeWorkReady
                && app.canManageWorkspaceAccess()
                && !chaftController.keyTransferInFlight
            checked: setupScroll.approvalInviteModeEnabled
            text: "Require approval before messages load"
            Accessible.name: "Require approval before messages load"
            onClicked: setupScroll.approvalInviteModeEnabled = checked
            onVisibleChanged: {
                if (!visible && setupScroll) {
                    setupScroll.approvalInviteModeEnabled = false
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: inviteAccessModeColumn.implicitHeight + Tokens.space2 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceBase
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: inviteAccessModeColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space2
                spacing: Tokens.space1

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Text {
                        Layout.fillWidth: true
                    text: setupScroll.loadedJoinRequestObject() !== null
                        ? "Request approval"
                        : "Secure invite"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }

                    StatusChip {
                        text: "No key inside"
                        description: "Access is encrypted after the recipient uses the invite"
                        warning: false
                        secure: true
                        minWidth: 108
                        maxWidth: 130
                    }
                }

                Text {
                    Layout.fillWidth: true
                    text: setupScroll.inviteAccessModeText()
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            visible: setupScroll.workspacePolicyEncouragesRequests()
            implicitHeight: requestOnlyInviteColumn.implicitHeight + Tokens.space2 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceBase
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: requestOnlyInviteColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space2
                spacing: Tokens.space1

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Text {
                        Layout.fillWidth: true
                        text: "Request link"
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }

                    StatusChip {
                        text: "Approval first"
                        description: "This link shares no workspace access"
                        warning: true
                        minWidth: 106
                        maxWidth: 130
                    }
                }

                Text {
                    Layout.fillWidth: true
                    text: "Shares workspace info only. They send a request; you approve it here."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space1

                    Button {
                        Layout.fillWidth: true
                        text: "Copy link"
                        enabled: setupScroll.canShareWorkspaceCard()
                        Accessible.name: "Copy request link"
                        ToolTip.visible: hovered
                        ToolTip.text: enabled
                            ? "Copy request link"
                            : setupScroll.workspaceCardUnavailableReason()
                        onClicked: setupScroll.copyRequestOnlyInvite()
                    }

                    Button {
                        Layout.fillWidth: true
                        text: "Save card"
                        enabled: setupScroll.canShareWorkspaceCard()
                        Accessible.name: "Save request card"
                        ToolTip.visible: hovered
                        ToolTip.text: enabled
                            ? "Save request card"
                            : setupScroll.workspaceCardUnavailableReason()
                        onClicked: setupScroll.saveRequestOnlyInvite()
                    }
                }
            }
        }

        Text {
            Layout.fillWidth: true
            text: app.roleDescription(setupScroll.inviteRoleValue())
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    Text {
        Layout.fillWidth: true
        visible: false
        text: setupScroll.inviteFormHelperText()
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
    }

    Rectangle {
        Layout.fillWidth: true
        visible: setupScroll.loadedJoinRequestObject() !== null
            && setupScroll.peopleAccessTab === "requests"
            && !setupScroll.keyTransferIsInvitePackage()
            && !setupScroll.joinRequestAlreadyTracked(setupScroll.loadedJoinRequestObject())
        implicitHeight: requestStatusColumn.implicitHeight + Tokens.space3 * 2
        radius: Tokens.radiusSm
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.borderSubtle

        ColumnLayout {
            id: requestStatusColumn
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
                    text: setupScroll.loadedJoinRequestIsSecureClaim()
                        ? "Invite join request"
                        : "Access request"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                StatusChip {
                    text: setupScroll.loadedJoinRequestIsSecureClaim()
                        ? "Signed"
                        : "Waiting"
                    description: setupScroll.loadedJoinRequestIsSecureClaim()
                        ? "The signed request is verified before access is granted"
                        : "Waiting for an admin to create and send an invite"
                    warning: !setupScroll.loadedJoinRequestIsSecureClaim()
                    secure: setupScroll.loadedJoinRequestIsSecureClaim()
                    minWidth: 82
                    maxWidth: 104
                }

                Button {
                    text: setupScroll.manualInviteClaimPending
                        ? "Approving..."
                        : (setupScroll.loadedJoinRequestIsSecureClaim()
                            ? "Approve"
                            : "Track")
                    visible: !setupScroll.joinRequestAlreadyTracked(setupScroll.loadedJoinRequestObject())
                    enabled: app.runtimeWorkReady
                        && app.canManageWorkspaceAccess()
                        && setupScroll.secureClaimCanBeAccepted(
                            setupScroll.loadedJoinRequestObject())
                        && String(chaftController.keyTransferJson || "")
                            .trim().length === 0
                        && !setupScroll.hasUnreturnedInviteResponse()
                        && !setupScroll.manualInviteClaimPending
                        && !chaftController.keyTransferInFlight
                    Accessible.name: setupScroll.loadedJoinRequestIsSecureClaim()
                        ? "Approve invite join request"
                        : "Track access request"
                    ToolTip.visible: hovered && !enabled
                    ToolTip.text: !setupScroll.secureClaimTargetsThisDevice(
                            setupScroll.loadedJoinRequestObject())
                        ? "Open this on the device that created the invite"
                        : (setupScroll.secureClaimIsKnownExpired(
                                setupScroll.loadedJoinRequestObject())
                            ? "This invite has expired"
                        : (String(chaftController.keyTransferJson || "")
                                .trim().length > 0
                            && !setupScroll.hasUnreturnedInviteResponse()
                            ? "Finish the current access handoff first"
                        : (setupScroll.hasUnreturnedInviteResponse()
                        ? setupScroll.unreturnedInviteResponseReason()
                        : (app.canManageWorkspaceAccess()
                            ? "Open a workspace before tracking requests"
                            : "Only workspace admins can track access requests"))))
                    onClicked: {
                        if (setupScroll.loadedJoinRequestIsSecureClaim()) {
                            setupScroll.acceptLoadedWorkspaceInviteClaim()
                        } else {
                            setupScroll.trackLoadedJoinRequest()
                        }
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                text: setupScroll.loadedJoinRequestStatusText()
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.loadedJoinRequestIsSecureClaim()
                    && setupScroll.secureClaimIssuerLabel(
                        setupScroll.loadedJoinRequestObject()).length > 0
                text: "Invite created by "
                    + setupScroll.secureClaimIssuerLabel(
                        setupScroll.loadedJoinRequestObject())
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.loadedJoinRequestNote().length > 0
                text: "Note: " + setupScroll.loadedJoinRequestNote()
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.manualInviteClaimError.length > 0
                text: setupScroll.manualInviteClaimError
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.joinRequestWorkspaceLabel(setupScroll.loadedJoinRequestObject()).length > 0
                text: "Workspace: " + setupScroll.joinRequestWorkspaceLabel(setupScroll.loadedJoinRequestObject())
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.joinRequestSourceLabel(setupScroll.loadedJoinRequestObject()).length > 0
                text: "Started from " + setupScroll.joinRequestSourceLabel(setupScroll.loadedJoinRequestObject())
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.loadedJoinRequestDeviceLabel().length > 0
                text: setupScroll.loadedJoinRequestDeviceLabel()
                color: Tokens.textMuted
                font.family: Tokens.fontMono
                font.pixelSize: Tokens.fontSizeXs
                elide: Text.ElideMiddle
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        visible: setupScroll.peopleAccessTab === "requests"
            && setupScroll.keyTransferIsInviteResponse()
            && !setupScroll.secureAccessReadyDismissed
        implicitHeight: secureAccessReadyColumn.implicitHeight
            + Tokens.space3 * 2
        radius: Tokens.radiusSm
        color: Qt.rgba(Tokens.accent.r, Tokens.accent.g,
                       Tokens.accent.b, 0.1)
        border.width: 1
        border.color: Qt.rgba(Tokens.accent.r, Tokens.accent.g,
                              Tokens.accent.b, 0.45)

        ColumnLayout {
            id: secureAccessReadyColumn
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
                    text: "Encrypted access ready"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                }

                StatusChip {
                    text: "Device-bound"
                    description: "Only the requesting device can open it"
                    secure: true
                    minWidth: 104
                    maxWidth: 132
                }
            }

            Text {
                Layout.fillWidth: true
                text: "Return this access file to the requester. Copy or save it before clearing this handoff."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Text {
                Layout.fillWidth: true
                visible: setupScroll.manualInviteClaimError.length > 0
                text: setupScroll.manualInviteClaimError
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Button {
                    Layout.fillWidth: true
                    text: "Copy access"
                    onClicked: app.copyKeyTransferArtifact("secure access")
                }

                Button {
                    Layout.fillWidth: true
                    text: "Save access file"
                    onClicked: app.openSaveKeyTransferDialog("secure access")
                }

                Button {
                    text: "Clear"
                    ToolTip.visible: hovered
                    ToolTip.text: "Clear this response after it has been returned"
                    onClicked: setupScroll.confirmDiscardSecureInviteResponse()
                }
            }
        }
    }

    Item {
        id: accessRequestsPanel

        Layout.fillWidth: true
        visible: setupScroll.peopleAccessTab === "requests" && app
        implicitHeight: accessRequestsColumn.implicitHeight

        ColumnLayout {
            id: accessRequestsColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                visible: setupScroll.accessRequestImportError.length > 0
                text: setupScroll.accessRequestImportError
                color: Tokens.warningText
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage
                Accessible.name: text
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Item {
                        Layout.fillWidth: true
                    }

                    Button {
                        id: openAccessRequestButton
                        visible: app && app.canManageWorkspaceAccess()
                        text: "Open"
                        Accessible.name: "Open join request"
                        onClicked: openAccessRequestMenu.open()

                        Menu {
                            id: openAccessRequestMenu
                            y: openAccessRequestButton.height

                            MenuItem {
                                text: "Paste join request"
                                onTriggered: setupScroll.pasteJoinRequestDialog.open()
                            }

                            MenuItem {
                                text: "Open join request file"
                                onTriggered: setupScroll.joinRequestDialog.open()
                            }
                        }
                    }

                    Button {
                        text: setupScroll.showRequestHistory ? "Active" : "History"
                        enabled: app && app.joinRequestCount > 0
                        Accessible.name: setupScroll.showRequestHistory
                            ? "Show active requests"
                            : "Show request history"
                        onClicked: setupScroll.showRequestHistory =
                            !setupScroll.showRequestHistory
                    }

                    Button {
                        visible: app && app.canManageWorkspaceAccess()
                        text: chaftController.joinRequestInboxInFlight
                            ? "Checking..."
                            : "↻"
                        Accessible.name: chaftController.joinRequestInboxInFlight
                            ? "Checking for delivered access requests"
                            : "Check for delivered access requests"
                        enabled: app && app.runtimeWorkReady
                            && app.canManageWorkspaceAccess()
                            && !chaftController.joinRequestInboxInFlight
                        onClicked: chaftController.refreshJoinRequestInbox()
                        ToolTip.visible: hovered
                        ToolTip.text: app && app.canManageWorkspaceAccess()
                            ? "Check this device for new access requests"
                            : setupScroll.app
                                ? setupScroll.app.workspaceAccessUnavailableReason()
                                : "Open a workspace before checking access requests"
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: false
                    spacing: Tokens.space1

                    StatusChip {
                        text: String(app ? app.joinRequestCount : 0)
                        description: "Tracked access requests"
                        minWidth: 42
                        maxWidth: 64
                    }

                    StatusChip {
                        visible: app && app.waitingAccessRequestCount > 0
                        text: app ? app.accessRequestCountLabel(app.waitingAccessRequestCount) : ""
                        description: "Waiting access requests"
                        warning: true
                        minWidth: 78
                        maxWidth: 112
                    }

                    Item {
                        Layout.fillWidth: true
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                text: setupScroll.showRequestHistory
                    ? (setupScroll.resolvedJoinRequests().length > 0
                        ? "Previous access decisions"
                        : "No request history")
                    : (setupScroll.waitingJoinRequests().length > 0
                        ? "Review who is waiting to join"
                        : "No requests need attention")
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }

            Repeater {
                id: accessRequestsRepeater

                model: setupScroll.showRequestHistory
                    ? setupScroll.resolvedJoinRequests()
                    : setupScroll.waitingJoinRequests()

                delegate: Rectangle {
                    id: accessRequestRow

                    readonly property string requestStatus: String(modelData.status || "")

                    Layout.fillWidth: true
                    implicitHeight: requestRowLayout.implicitHeight + Tokens.space2 * 2
                    radius: Tokens.radiusSm
                    color: Tokens.surfaceRaised
                    border.width: 1
                    border.color: Tokens.borderSubtle

                    ColumnLayout {
                        id: requestRowLayout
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
                                    text: setupScroll.joinRequestLabel(modelData)
                                    color: Tokens.textStrong
                                    font.pixelSize: Tokens.fontSizeXs
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                }

                                Text {
                                    Layout.fillWidth: true
                                    text: setupScroll.joinRequestCompactContextLabel(modelData)
                                    color: Tokens.textMuted
                                    font.pixelSize: Tokens.fontSizeXs
                                    elide: Text.ElideRight
                                }
                            }

                            StatusChip {
                                text: setupScroll.joinRequestStatusLabel(accessRequestRow.requestStatus)
                                description: "Access request status"
                                warning: accessRequestRow.requestStatus === "waiting"
                                secure: accessRequestRow.requestStatus === "approved"
                                minWidth: 82
                                maxWidth: 104
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: accessRequestRow.requestStatus !== "waiting"
                            text: setupScroll.joinRequestStatusDetail(modelData)
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: accessRequestRow.requestStatus !== "waiting"
                                && setupScroll.joinRequestNextActionText(modelData).length > 0
                            text: setupScroll.joinRequestNextActionText(modelData)
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeXs
                            font.weight: Font.Medium
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: setupScroll.joinRequestNoteSummary(modelData).length > 0
                            text: setupScroll.joinRequestNoteSummary(modelData)
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: setupScroll.joinRequestReceiptLabel(modelData).length > 0
                            text: setupScroll.joinRequestReceiptLabel(modelData)
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: false
                            text: "Started from " + setupScroll.joinRequestSourceLabel(modelData)
                            color: Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.space1

                            Text {
                                Layout.fillWidth: true
                                visible: accessRequestRow.requestStatus === "waiting"
                                    && !setupScroll.canApproveJoinRequest(modelData)
                                text: setupScroll.approveJoinRequestUnavailableReason(modelData)
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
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
                                visible: setupScroll.canShareCurrentInviteForJoinRequest(modelData)
                                spacing: Tokens.space1

                                Button {
                                    Layout.fillWidth: true
                                    text: "Copy link"
                                    Accessible.name: "Copy invite link for "
                                        + setupScroll.joinRequestLabel(modelData)
                                    ToolTip.visible: hovered
                                    ToolTip.text: "Copy the approved invite link"
                                    onClicked: setupScroll.copyCurrentInviteForJoinRequest(modelData)
                                }

                                Button {
                                    Layout.fillWidth: true
                                    text: "Save file"
                                    Accessible.name: "Save invite for "
                                        + setupScroll.joinRequestLabel(modelData)
                                    ToolTip.visible: hovered
                                    ToolTip.text: "Save the approved invite file"
                                    onClicked: setupScroll.saveCurrentInviteForJoinRequest(modelData)
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: accessRequestRow.requestStatus === "approved"
                                    && !setupScroll.canShareCurrentInviteForJoinRequest(modelData)
                                text: setupScroll.joinRequestInviteRecoveryLabel(modelData)
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            Button {
                                Layout.fillWidth: true
                                visible: accessRequestRow.requestStatus === "approved"
                                    && !setupScroll.canShareCurrentInviteForJoinRequest(modelData)
                                    && setupScroll.hasLostInviteForJoinRequest(modelData)
                                text: "Replace invite"
                                enabled: setupScroll.canReplaceLostInviteForJoinRequest(modelData)
                                Accessible.name: "Replace invite for "
                                    + setupScroll.joinRequestLabel(modelData)
                                ToolTip.visible: hovered && !enabled
                                ToolTip.text: setupScroll.replaceLostInviteForJoinRequestUnavailableReason(modelData)
                                onClicked: setupScroll.confirmReplaceLostInviteForJoinRequest(modelData)
                            }

                            Button {
                                Layout.fillWidth: true
                                visible: accessRequestRow.requestStatus === "approved"
                                    && !setupScroll.canShareCurrentInviteForJoinRequest(modelData)
                                    && !setupScroll.hasLostInviteForJoinRequest(modelData)
                                text: "Create new invite"
                                enabled: setupScroll.canCreateReplacementInviteForJoinRequest(modelData)
                                Accessible.name: "Create new invite for "
                                    + setupScroll.joinRequestLabel(modelData)
                                ToolTip.visible: hovered && !enabled
                                ToolTip.text: setupScroll.replacementInviteForJoinRequestUnavailableReason(modelData)
                                onClicked: setupScroll.createReplacementInviteForJoinRequest(modelData)
                            }

                        RowLayout {
                            Layout.fillWidth: true
                            visible: accessRequestRow.requestStatus === "waiting"
                            spacing: Tokens.space1

                                Button {
                                    Layout.fillWidth: true
                                    text: "Approve"
                                    enabled: setupScroll.canApproveJoinRequest(modelData)
                                    Accessible.name: "Approve access request"
                                ToolTip.visible: hovered && !enabled
                                ToolTip.text: setupScroll.approveJoinRequestUnavailableReason(modelData)
                                onClicked: setupScroll.openJoinRequestReview(modelData)
                            }

                            Button {
                                id: requestActionsButton
                                text: "⋯"
                                Layout.preferredWidth: 38
                                Accessible.name: "More actions for "
                                    + setupScroll.joinRequestLabel(modelData)
                                onClicked: requestActionsMenu.open()

                                Menu {
                                    id: requestActionsMenu
                                    y: requestActionsButton.height

                                    MenuItem {
                                        text: "Decline"
                                        enabled: setupScroll.canResolveJoinRequest(modelData)
                                        onTriggered: setupScroll.confirmDeclineJoinRequest(modelData)
                                    }

                                    MenuItem {
                                        text: "Close as duplicate"
                                        enabled: setupScroll.canResolveJoinRequest(modelData)
                                        onTriggered: setupScroll.confirmRevokeJoinRequest(modelData)
                                    }

                                    MenuSeparator {}

                                    MenuItem {
                                        text: "Copy technical request"
                                        enabled: setupScroll.canShareJoinRequest(modelData)
                                        onTriggered: setupScroll.copyJoinRequest(modelData)
                                    }
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                visible: false
                                    spacing: Tokens.space1

                                    Button {
                                        Layout.fillWidth: true
                                        text: "Decline"
                                        enabled: setupScroll.canResolveJoinRequest(modelData)
                                        Accessible.name: "Decline access request"
                                        ToolTip.visible: hovered && !enabled
                                        ToolTip.text: setupScroll.resolveJoinRequestUnavailableReason(modelData)
                                        onClicked: setupScroll.confirmDeclineJoinRequest(modelData)
                                    }

                                    Button {
                                        Layout.fillWidth: true
                                        text: "Close request"
                                        enabled: setupScroll.canResolveJoinRequest(modelData)
                                        Accessible.name: "Close access request"
                                        ToolTip.visible: hovered && !enabled
                                        ToolTip.text: setupScroll.resolveJoinRequestUnavailableReason(modelData)
                                        onClicked: setupScroll.confirmRevokeJoinRequest(modelData)
                                    }
                                }
                            }

                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: false
                            spacing: Tokens.space1

                                Text {
                                    Layout.fillWidth: true
                                    visible: accessRequestRow.requestStatus === "approved"
                                        && setupScroll.canShareJoinRequest(modelData)
                                    text: "Original request"
                                    color: Tokens.textMuted
                                    font.pixelSize: Tokens.fontSizeXs
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: Tokens.space1

                                    Button {
                                        Layout.fillWidth: true
                                        text: "Copy link"
                                        enabled: setupScroll.canShareJoinRequest(modelData)
                                        Accessible.name: "Copy access request"
                                        ToolTip.visible: hovered
                                        ToolTip.text: enabled
                                            ? "Copy the original access request"
                                            : setupScroll.shareJoinRequestUnavailableReason(modelData)
                                        onClicked: setupScroll.copyJoinRequest(modelData)
                                    }

                                    Button {
                                        Layout.fillWidth: true
                                        text: "Save file"
                                        enabled: setupScroll.canShareJoinRequest(modelData)
                                        Accessible.name: "Save access request"
                                        ToolTip.visible: hovered
                                        ToolTip.text: enabled
                                            ? "Save the original access request file"
                                            : setupScroll.shareJoinRequestUnavailableReason(modelData)
                                        onClicked: setupScroll.saveJoinRequest(modelData)
                                    }
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                visible: !setupScroll.canShareJoinRequest(modelData)
                                text: setupScroll.shareJoinRequestUnavailableReason(modelData)
                                color: Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeXs
                                wrapMode: Text.WordWrap
                            }
                        }
                    }
                }
            }
        }
    }

    SetupPeopleHistoryPart {
        id: peopleHistoryPart
        setupScroll: peopleAccessSection.setupScroll
    }
}
