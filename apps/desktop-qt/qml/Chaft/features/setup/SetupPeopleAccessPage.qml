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
    property alias inviteHistoryPanel: peopleHistoryPart.inviteHistoryPanel
    property alias inviteReadyPanel: peopleHistoryPart.inviteReadyPanel
    Layout.fillWidth: true
    visible: setupScroll.category === "people"
        && chaftController.hasRuntimeWorkspace
    title: ""
    collapsible: false
    defaultExpanded: setupScroll.app
        && setupScroll.app.waitingAccessRequestCount > 0

    readonly property bool adminAccess: app ? app.canManageWorkspaceAccess() : false
    readonly property string rosterWorkspaceId: app ? app.currentWorkspaceId() : ""
    readonly property var memberDirectory: buildMemberDirectory()
    readonly property string memberQuery: memberSearchField.text.trim()
    property var memberSearchPage: null
    property int memberSearchRequestId: 0
    property bool memberSearchFailed: false

    onRosterWorkspaceIdChanged: {
        if (memberSearchField) {
            memberSearchField.clear()
        }
    }

    onMemberQueryChanged: restartMemberSearch()

    function findDevice(deviceId) {
        setupScroll.peopleAccessTab = "members"
        memberSearchField.text = deviceId
        memberSearchField.forceActiveFocus()
    }

    function focusPendingAccessResponse() {
        if (pendingAccessResponseCard.visible) {
            if (pendingAccessResponseCard.received) {
                openReceivedAccessResponseButton.forceActiveFocus()
            } else {
                copyOutgoingAccessResponseButton.forceActiveFocus()
            }
        }
    }

    function restartMemberSearch() {
        memberSearchRequestId += 1
        memberSearchPage = null
        memberSearchFailed = false
        if (memberQuery.length > 0 && rosterWorkspaceId.length > 0) {
            memberSearchDebounce.restart()
        } else {
            memberSearchDebounce.stop()
        }
    }

    Timer {
        id: memberSearchDebounce
        interval: 140
        repeat: false
        onTriggered: {
            peopleAccessSection.memberSearchFailed = !chaftController.searchWorkspaceMembers(
                peopleAccessSection.memberQuery, "directory:" + peopleAccessSection.memberSearchRequestId)
        }
    }

    Connections {
        target: chaftController
        function onWorkspaceMemberSearchFinished(workspaceId, requestToken, page) {
            if (workspaceId !== peopleAccessSection.rosterWorkspaceId
                    || requestToken !== "directory:" + peopleAccessSection.memberSearchRequestId) {
                return
            }
            peopleAccessSection.memberSearchFailed = !page || page.members === undefined
            peopleAccessSection.memberSearchPage = peopleAccessSection.memberSearchFailed ? null : page
        }
        function onWorkspaceSnapshotChanged() {
            if (peopleAccessSection.memberQuery.length > 0 && peopleAccessSection.visible) {
                peopleAccessSection.restartMemberSearch()
            }
        }
    }

    function buildMemberDirectory() {
        if (!app) return []
        var links = Object.create(null)
        var groupNames = Object.create(null)
        var groups = Object.create(null)
        var groupOrder = []
        var displayNames = Object.create(null)
        var page = memberSearchPage
        var terms = page ? [] : memberQuery.toLocaleLowerCase()
            .split(/\s+/).filter(function(term) { return term.length > 0 })
        var members = page ? Array.from(page.members) : app.members

        for (var link of app.personDeviceLinks || []) {
            if (link.deviceId && link.personId) {
                links[link.deviceId] = link
                if (link.personDisplayName) groupNames[link.personId] = link.personDisplayName
            }
        }
        for (var person of app.personProfiles || []) {
            if (person.personId && person.displayName) {
                groupNames[person.personId] = person.displayName
            }
        }
        for (var member of members) {
            var deviceId = String(member.deviceId || "")
            var deviceName = String(member.displayName || "").trim()
            var displayKey = deviceName.toLocaleLowerCase()
            displayNames[displayKey] = (displayNames[displayKey] || 0) + 1
            var personLink = links[deviceId]
            var personId = personLink ? personLink.personId : ""
            var groupKey = personId ? "person:" + personId : "device:" + deviceId
            if (!groups[groupKey]) {
                groupOrder.push(groupKey)
                groups[groupKey] = []
            }
            groups[groupKey].push({
                member: member, deviceName: deviceName,
                personName: String(groupNames[personId] || "").trim()
            })
        }

        var rows = []
        for (var key of groupOrder) {
            var devices = groups[key]
            var matches = devices.filter(function(row) {
                var searchText = [app.memberLabel(row.member), row.member.deviceId, row.personName]
                    .join(" ").toLocaleLowerCase()
                return terms.every(function(term) { return searchText.includes(term) })
            })
            for (var i = 0; i < matches.length; i++) {
                var row = matches[i]
                var groupLabel = devices.length > 1
                    ? row.personName || "Linked devices" : ""
                rows.push({
                    member: row.member,
                    groupHeading: i === 0 ? groupLabel : "",
                    showDeviceCode: Boolean(groupLabel) || row.deviceName.length === 0
                        || displayNames[row.deviceName.toLocaleLowerCase()] > 1
                })
            }
        }
        return rows
    }

    Rectangle {
        id: pendingAccessResponseCard
        objectName: "pendingAccessResponseCard"
        readonly property bool received: chaftController.keyTransferFromJoinResponseInbox
        Layout.fillWidth: true
        visible: setupScroll.hasUnreturnedInviteResponse()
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
                    text: pendingAccessResponseCard.received
                        ? "Workspace access received"
                        : "Access response ready to send"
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
                text: pendingAccessResponseCard.received
                    ? "Open the approval to review and join the workspace."
                    : setupScroll.outgoingAccessResponseCopied
                        ? "Paste the response into a message to the requester, then choose Done."
                        : "Copy the response to send it now, or save a file to share later."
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

            Button {
                id: openReceivedAccessResponseButton
                objectName: "openReceivedAccessResponse"
                visible: pendingAccessResponseCard.received
                enabled: !chaftController.keyTransferInFlight
                highlighted: true
                text: "Open access"
                onClicked: {
                    var response = setupScroll.keyTransferObject()
                    if (response && app.openReceivedApprovalInvite(true, String(response.requestId || ""))) {
                        setupScroll.manualInviteClaimError = ""
                    } else {
                        setupScroll.manualInviteClaimError = "Open this approval from Workspace requests."
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                visible: !pendingAccessResponseCard.received
                spacing: Tokens.space2

                Button {
                    id: copyOutgoingAccessResponseButton
                    objectName: "copyOutgoingAccessResponse"
                    Layout.fillWidth: true
                    enabled: !chaftController.keyTransferInFlight
                    text: setupScroll.outgoingAccessResponseCopied ? "Copied access" : "Copy access"
                    onClicked: setupScroll.outgoingAccessResponseCopied = app.copyKeyTransferArtifact("secure access")
                }

                Button {
                    objectName: "saveOutgoingAccessResponse"
                    Layout.fillWidth: true
                    enabled: !chaftController.keyTransferInFlight
                    text: "Save access file"
                    onClicked: app.openSaveKeyTransferDialog("secure access")
                }

                Button {
                    objectName: "finishOutgoingAccessResponse"
                    enabled: !chaftController.keyTransferInFlight
                    text: "Done"
                    Accessible.description: "Finish after sending or saving the access response"
                    onClicked: setupScroll.confirmFinishAccessResponse()
                }
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: peopleAccessSection.adminAccess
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
            highlighted: true
            enabled: app.runtimeWorkReady && app.canManageWorkspaceAccess()
                && !chaftController.keyTransferInFlight
            Accessible.name: "Invite people"
            ToolTip.visible: hovered && !enabled
            ToolTip.text: setupScroll.inviteCreateUnavailableReason()
            onClicked: setupScroll.focusInviteForm()
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: peopleAccessSection.adminAccess
        spacing: Tokens.space1

        Button {
            Layout.fillWidth: true
            selected: setupScroll.peopleAccessTab === "members"
            Accessible.role: Accessible.PageTab
            text: "Members  " + String(app ? app.memberCount : 0)
            Accessible.name: "Members"
            Accessible.description: selected ? "Selected" : "Show workspace members"
            onClicked: setupScroll.peopleAccessTab = "members"
        }

        Button {
            Layout.fillWidth: true
            selected: setupScroll.peopleAccessTab === "requests"
            Accessible.role: Accessible.PageTab
            text: "Requests  " + String(app ? app.waitingAccessRequestCount : 0)
            Accessible.name: "Access requests"
            Accessible.description: selected ? "Selected" : "Show access requests"
            onClicked: setupScroll.peopleAccessTab = "requests"
        }

        Button {
            Layout.fillWidth: true
            selected: setupScroll.peopleAccessTab === "invites"
            Accessible.role: Accessible.PageTab
            text: "Invites  " + String(
                setupScroll.activeWorkspaceInvites().length)
            Accessible.name: "Invitations"
            Accessible.description: selected ? "Selected" : "Show invitations"
            onClicked: setupScroll.peopleAccessTab = "invites"
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: !peopleAccessSection.adminAccess || setupScroll.peopleAccessTab === "members"
        spacing: Tokens.space2

        TextField {
            id: memberSearchField
            objectName: "memberDirectorySearch"
            Layout.fillWidth: true
            placeholderText: "Search names or device codes"
            Accessible.name: "Search workspace members"
        }

        Text {
            Layout.fillWidth: true
            visible: peopleAccessSection.memberQuery.length > 0
            text: {
                var page = peopleAccessSection.memberSearchPage
                if (peopleAccessSection.memberSearchFailed) {
                    return "Couldn’t search all members. Refine the search or try again."
                }
                if (!page) return "Searching workspace members…"
                if (page.totalCount === 0) return "No members match this search."
                if (page.hasMoreAfter) {
                    return "Showing " + page.itemCount + " of " + page.totalCount
                        + " matching devices. Refine your search to see others."
                }
                return page.totalCount === 1 ? "1 matching device"
                    : page.totalCount + " matching devices"
            }
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Button {
            flat: true
            visible: peopleAccessSection.memberSearchFailed
            text: "Retry member search"
            onClicked: peopleAccessSection.restartMemberSearch()
        }

        Repeater {
            model: peopleAccessSection.memberDirectory

            delegate: ColumnLayout {
                id: directoryRow
                required property var modelData
                Layout.fillWidth: true

                Text {
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: directoryRow.modelData.groupHeading
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    Accessible.role: Accessible.Heading
                }

                MemberRow {
                    id: peopleMemberRow
                    objectName: "directoryMemberRow"
                    readonly property var member: directoryRow.modelData.member

                    Layout.fillWidth: true
                    deviceId: String(peopleMemberRow.member.deviceId || "")
                    avatarId: app.memberAvatarId(peopleMemberRow.member)
                    workspaceId: app.currentWorkspaceId()
                    displayLabel: app.memberLabel(peopleMemberRow.member)
                    initial: app.memberInitial(peopleMemberRow.member)
                    roleLabel: app.roleLabel(peopleMemberRow.member.role)
                    roleValue: app.normalizedRole(peopleMemberRow.member.role)
                    roleOptions: app.memberRoleOptions(peopleMemberRow.member)
                    owner: peopleMemberRow.member.role === "owner"
                    localDevice: deviceId === chaftController.deviceId
                    distinguishDevice: directoryRow.modelData.showDeviceCode
                    readonly property var directMessageAttempt: {
                        var attempt = app.workspaceStatus.directMessageAttempt
                        return attempt.source === "people" && attempt.workspaceId === workspaceId
                            && attempt.deviceId === deviceId ? attempt : ({})
                    }
                    canMessage: app.runtimeWorkReady && directMessageAttempt.outcome !== "opening"
                    showRoleEditor: app.canManageWorkspaceAccess() && !localDevice
                    canChangeRole: app.canChangeMemberRole(peopleMemberRow.member)
                    roleUnavailableReason: app.memberRoleUnavailableReason(peopleMemberRow.member)
                    showRemoveAction: !localDevice
                    canRemove: app.canRemoveMember(peopleMemberRow.member)
                    removeUnavailableReason: app.memberRemovalUnavailableReason(
                        peopleMemberRow.member)
                    onCopyDeviceRequested: function(deviceId) {
                        app.copyTextToClipboard(deviceId, "support code")
                    }
                    onMessageRequested: function(deviceId, displayLabel) {
                        if (!app.startDirectMessage(deviceId, displayLabel, "people")
                                && !peopleMemberRow.directMessageAttempt.outcome) {
                            app.toastHost.show("info", "Finish the current workspace update, then try opening this conversation.")
                        }
                    }
                    onRoleChangeRequested: function(deviceId, role) {
                        app.confirmMemberRoleChange(
                            deviceId, peopleMemberRow.displayLabel, role, peopleMemberRow.member)
                    }
                    onRemoveRequested: function(deviceId, displayLabel) {
                        app.confirmMemberRemoval(deviceId, displayLabel, peopleMemberRow.member)
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: ["opening", "failed", "saved"].includes(peopleMemberRow.directMessageAttempt.outcome)
                    Text {
                        Layout.fillWidth: true
                        text: peopleMemberRow.directMessageAttempt.outcome === "opening" ? "Opening conversation…"
                            : peopleMemberRow.directMessageAttempt.outcome === "saved" ? "Conversation saved."
                            : "Couldn’t open this conversation."
                        font.pixelSize: Tokens.fontSizeSm
                        color: Tokens.textMuted
                        wrapMode: Text.WordWrap
                        Accessible.role: Accessible.StatusBar
                    }
                    Button {
                        visible: peopleMemberRow.directMessageAttempt.outcome !== "opening"
                        enabled: app.runtimeWorkReady && !app.workspaceOperationInFlight
                        text: peopleMemberRow.directMessageAttempt.outcome === "saved" ? "Open conversation" : "Try again"
                        onClicked: {
                            if (!app.workspaceStatus.retryDirectMessage(peopleMemberRow.directMessageAttempt)
                                    && peopleMemberRow.directMessageAttempt.outcome === "saved") {
                                app.toastHost.show("info", "The conversation list is still updating. Try opening it again.")
                            }
                        }
                    }
                }
            }
        }

        Button {
            Layout.fillWidth: true
            visible: app && peopleAccessSection.memberQuery.length === 0
                && app.memberCount > app.members.length
            text: "Load more members"
            enabled: app.runtimeWorkReady
            onClicked: chaftController.loadMoreMembers()
        }
    }

    Rectangle {
        Layout.fillWidth: true
        visible: peopleAccessSection.adminAccess
            && setupScroll.loadedJoinRequestObject() !== null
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

    Item {
        id: accessRequestsPanel

        Layout.fillWidth: true
        visible: peopleAccessSection.adminAccess
            && setupScroll.peopleAccessTab === "requests" && app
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
                                    && (setupScroll.hasLostInviteForJoinRequest(modelData)
                                        || setupScroll.canCreateReplacementInviteForJoinRequest(modelData))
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
                                        objectName: "destructive"
                                        text: "Decline"
                                        enabled: setupScroll.canResolveJoinRequest(modelData)
                                        onTriggered: setupScroll.confirmDeclineJoinRequest(modelData)
                                    }

                                    MenuItem {
                                        objectName: "destructive"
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
                        }
                    }
                }
            }
        }
    }
    }

    SetupPeopleHistoryPart {
        id: peopleHistoryPart
        visible: peopleAccessSection.adminAccess
        setupScroll: peopleAccessSection.setupScroll
    }
}
