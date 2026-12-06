import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

SetupSection {
    id: management
    objectName: "workspaceManagement"
    required property var app
    readonly property string workspaceId: app ? app.currentWorkspaceId() : ""
    readonly property string workspaceName: app ? app.workspaceDisplayName(app.workspaceSnapshot) : ""
    readonly property string sessionKey: workspaceId + "|" + chaftController.deviceId
        + "|" + chaftController.currentRuntimeProfileDir
    readonly property bool ready: visible && app && app.runtimeWorkReady
    readonly property bool isOwner: ready && app.canManageWorkspaceOwners()
    readonly property string primaryOwnerDeviceId: String(ownership.primaryOwnerDeviceId || "")
    readonly property bool isPrimaryOwner: primaryOwnerDeviceId.length > 0
        && primaryOwnerDeviceId === String(chaftController.deviceId || "")
    readonly property bool workspaceHidden: Array.from(chaftController.hiddenWorkspaceIds || [])
        .indexOf(workspaceId) >= 0
    readonly property var candidates: !isOwner ? [] : app.members.filter(function (member) {
        return String(member.deviceId || "") !== String(chaftController.deviceId)
            && String(member.membershipEventId || "").length > 0
            && app.normalizedRole(member.role) !== "owner"
    }).map(function (member) {
        return {
            label: app.memberLabel(member) + " · " + app.shortDeviceId(member.deviceId),
            deviceId: String(member.deviceId),
            membershipEventId: String(member.membershipEventId)
        }
    })
    readonly property var candidateMenu: [
        { label: "Choose a teammate’s device", deviceId: "" }
    ].concat(candidates)
    readonly property string membershipRevision: !ready ? "" : app.members.map(function (member) {
        return String(member.membershipEventId || "")
    }).join(",")
    property var ownership: ({})
    property string selectedCandidateDeviceId: ""
    property var review: null
    property var verification: null
    property var primaryProposalReview: null
    property var primaryTransferReview: null
    property int requestSequence: 0
    property string pendingRequest: ""
    property string pendingAction: ""
    property string statusMessage: ""
    property string errorMessage: ""
    property string visibilityStatus: ""
    property bool visibilityFailed: false
    property string departureStatus: ""
    property string departureError: ""
    property bool reviewingDeparture: false
    property var reviewedDeparture: null
    property bool deletionSubmitting: false
    readonly property bool canDeleteWorkspace: isPrimaryOwner && ready
        && chaftController.workspaceDeletionAvailable()
        && workspaceName.length > 0
    readonly property bool busy: pendingRequest.length > 0
    readonly property bool departureBusy: pendingAction === "prepareDeparture"
        || pendingAction === "reviewDeparture"
    title: "Workspace management"
    defaultExpanded: true
    collapsible: false

    function labelFor(deviceId) {
        var member = app.memberByDeviceId(deviceId)
        return member ? app.memberLabel(member) : "Device " + app.shortDeviceId(deviceId)
    }

    function submit(command) {
        if (!ready || busy) {
            return
        }
        management.requestSequence += 1
        management.pendingRequest = String(management.requestSequence)
        management.pendingAction = command.action
        var departureRequest = management.departureBusy
        if (departureRequest) {
            management.departureError = ""
            management.departureStatus = ""
        } else if (command.action !== "status") {
            management.errorMessage = ""
        }
        if (!chaftController.runWorkspaceOwnership(workspaceId, pendingRequest, command)) {
            management.pendingRequest = ""
            management.pendingAction = ""
            if (departureRequest) {
                management.departureError = "Couldn’t open the request. Try again."
            } else {
                management.errorMessage = "Workspace management is unavailable. Reopen the workspace and try again."
            }
        }
    }

    function refresh() {
        if (ready) {
            ownershipRefresh.restart()
        }
    }

    function beginReview() {
        var candidate = candidates.find(function (entry) {
            return entry.deviceId === selectedCandidateDeviceId
        })
        if (isOwner && candidate) {
            management.review = candidate
            management.statusMessage = ""
            management.errorMessage = ""
            Qt.callLater(function () { confirmOwner.forceActiveFocus() })
        }
    }

    function grantOwnership() {
        if (!isOwner || review === null) {
            return
        }
        submit({
            action: "grant",
            deviceId: review.deviceId,
            expectedMembershipEventId: review.membershipEventId
        })
    }

    function verifyAcknowledgement() {
        if (!isOwner || verification === null || acknowledgementField.text.trim().length === 0) {
            return
        }
        management.statusMessage = ""
        submit({
            action: "verify",
            deviceId: verification.deviceId,
            grantEventId: verification.grantEventId,
            receipt: acknowledgementField.text.trim()
        })
    }

    function copyDepartureRequest() {
        if (!ready || isPrimaryOwner || primaryOwnerDeviceId.length === 0 || !app.localRole()) {
            return
        }
        submit({ action: "prepareDeparture" })
    }

    function verifyDepartureRequest() {
        var request = departureRequestField.text.trim()
        if (isPrimaryOwner && reviewingDeparture && !busy && request.length > 0) {
            reviewedDeparture = null
            submit({ action: "reviewDeparture", request: request })
        }
    }

    function findDepartureDevice() {
        if (!ready || !isPrimaryOwner || !reviewedDeparture) {
            return
        }
        var deviceId = String(reviewedDeparture.deviceId)
        var scope = sessionKey
        if (app.openPeopleAccess(false)) {
            closeDepartureReview()
            Qt.callLater(function () {
                if (scope === management.sessionKey && management.app.peopleAccessDestination) {
                    management.app.setupPanel.findWorkspaceDevice(deviceId)
                }
            })
        }
    }

    function closeDepartureReview() {
        reviewingDeparture = false
        reviewedDeparture = null
        if (departureRequestField) {
            departureRequestField.text = ""
        }
        departureError = ""
        departureStatus = ""
    }

    function reviewPrimaryTransfer(proposal) {
        if (!ready || !isPrimaryOwner || !proposal.approved) {
            return
        }
        primaryTransferReview = proposal
        primaryTransferConfirm.ask(
            "Transfer primary ownership of " + workspaceName + "?",
            labelFor(proposal.deviceId) + " will become the primary owner. You’ll retain your Owner role. "
                + "Confirm that the recipient is ready to hold primary ownership.\n\n"
                + "Recipient device support code\n" + proposal.deviceId,
            "Transfer primary ownership",
            proposal.proposalEventId,
            false)
    }

    function reviewPrimaryProposal(grant) {
        if (!ready || !isPrimaryOwner || !grant.acknowledgementVerified) {
            return
        }
        primaryProposalReview = grant
        primaryProposalConfirm.ask(
            "Propose primary ownership for " + labelFor(grant.deviceId) + "?",
            "Ask the guardians of " + workspaceName + " to approve this device within 7 days. "
                + "Ownership changes only after you receive their approvals and confirm the transfer.\n\n"
                + "Recipient device support code\n" + grant.deviceId,
            "Create proposal",
            grant.grantEventId,
            false)
    }

    function createPrimaryProposal(grantEventId) {
        var grant = primaryProposalReview
        primaryProposalReview = null
        if (!ready || !isPrimaryOwner || !grant || grant.grantEventId !== grantEventId) {
            return
        }
        submit({
            action: "proposePrimaryTransfer",
            deviceId: grant.deviceId,
            grantEventId: grant.grantEventId
        })
    }

    function copyPrimaryProposalReference(proposal) {
        var reference = JSON.stringify({
            kind: "chaft.primary-ownership-proposal.v1",
            workspaceId: workspaceId,
            proposalId: proposal.proposalId,
            proposalEventId: proposal.proposalEventId,
            recipientDeviceId: proposal.deviceId,
            governanceEpoch: proposal.governanceEpoch,
            expiresAtMs: proposal.expiresAtMs
        })
        errorMessage = ""
        if (app.copyTextToClipboard(reference, "ownership proposal reference")) {
            statusMessage = "Proposal reference copied. Ask your guardians to sync and review it."
        } else {
            errorMessage = "Could not copy the proposal reference. Try again."
        }
    }

    function finalizePrimaryTransfer(proposalEventId) {
        var proposal = primaryTransferReview
        primaryTransferReview = null
        if (!ready || !isPrimaryOwner || !proposal || proposal.proposalEventId !== proposalEventId) {
            return
        }
        submit({
            action: "finalizePrimaryTransfer",
            deviceId: proposal.deviceId,
            grantEventId: proposal.grantEventId,
            proposalId: proposal.proposalId,
            proposalEventId: proposal.proposalEventId
        })
    }

    function setVisibility(targetWorkspaceId, hidden) {
        if (!ready || targetWorkspaceId !== workspaceId || hidden === workspaceHidden) {
            return
        }
        visibilityFailed = !chaftController.setWorkspaceHidden(workspaceId, hidden)
        visibilityStatus = visibilityFailed
            ? "Could not save workspace visibility. Try again."
            : (hidden ? "This workspace will be hidden when you switch away."
                      : "This workspace is visible in the switcher.")
    }

    onSessionKeyChanged: {
        ownership = ({})
        selectedCandidateDeviceId = ""
        review = null
        verification = null
        primaryProposalReview = null
        primaryTransferReview = null
        pendingRequest = ""
        pendingAction = ""
        statusMessage = ""
        errorMessage = ""
        visibilityStatus = ""
        visibilityFailed = false
        closeDepartureReview()
        if (workspaceVisibilityConfirm) {
            workspaceVisibilityConfirm.close()
        }
        if (deleteWorkspaceConfirmation) {
            management.deletionSubmitting = false
            deleteWorkspaceConfirmation.close()
        }
        if (primaryTransferConfirm) {
            primaryTransferConfirm.close()
        }
        if (primaryProposalConfirm) {
            primaryProposalConfirm.close()
        }
        if (acknowledgementField) {
            acknowledgementField.text = ""
        }
        refresh()
    }
    onReadyChanged: {
        if (!ready && !deletionSubmitting && deleteWorkspaceConfirmation) {
            deleteWorkspaceConfirmation.close()
        }
        refresh()
    }
    onIsPrimaryOwnerChanged: {
        if (!isPrimaryOwner && !deletionSubmitting && deleteWorkspaceConfirmation) {
            deleteWorkspaceConfirmation.close()
        }
    }
    onMembershipRevisionChanged: refresh()

    Timer {
        id: ownershipRefresh
        interval: 150
        onTriggered: {
            if (management.busy) {
                restart()
            } else {
                management.submit({ action: "status" })
            }
        }
    }

    Connections {
        target: chaftController
        function onSyncInFlightChanged() {
            if (!chaftController.syncInFlight) {
                management.refresh()
            }
        }
        function onWorkspaceDeletionFinished(workspaceId, success, error) {
            if (!management.deletionSubmitting
                    || workspaceId !== deleteWorkspaceConfirmation.targetWorkspaceId) {
                return
            }
            management.deletionSubmitting = false
            if (success) {
                deleteWorkspaceConfirmation.close()
            } else {
                deleteWorkspaceConfirmation.failureMessage =
                    error || "Couldn’t delete this workspace. Try again."
            }
        }

        function onWorkspaceOwnershipFinished(workspaceId, requestId, result, error) {
            if (workspaceId !== management.workspaceId || requestId !== management.pendingRequest) {
                return
            }
            var departureResult = management.departureBusy
            management.pendingRequest = ""
            management.pendingAction = ""
            if (error.length > 0) {
                if (departureResult) {
                    management.departureError = error
                    if (management.reviewingDeparture) {
                        departureRequestField.forceFieldFocus()
                    }
                } else {
                    management.errorMessage = error
                }
                return
            }
            switch (result.action) {
            case "status":
                management.ownership = result
                break
            case "accessRemoved":
                management.ownership = result
                management.errorMessage = ""
                management.statusMessage = ""
                management.closeDepartureReview()
                break
            case "prepareDeparture":
                if (management.app.copyTextToClipboard(result.request, "workspace leave request")) {
                    management.departureStatus = "Request copied. Send it to "
                        + management.labelFor(result.primaryOwnerDeviceId) + "."
                } else {
                    management.departureError = "Couldn’t copy the request. Try again."
                }
                break
            case "reviewDeparture":
                if (management.reviewingDeparture && management.isPrimaryOwner) {
                    management.reviewedDeparture = result
                    Qt.callLater(function () { findDepartureDeviceButton.forceActiveFocus() })
                }
                break
            case "grant":
                management.review = null
                management.selectedCandidateDeviceId = ""
                management.statusMessage = "Co-owner role saved for " + management.labelFor(result.grant.deviceId)
                    + ". Ask them to sync and send an acknowledgement from Workspace settings."
                management.refresh()
                break
            case "acknowledge":
                if (management.app.copyTextToClipboard(result.receipt, "ownership acknowledgement")) {
                    management.statusMessage = "Acknowledgement copied. Send it to "
                        + management.labelFor(result.grant.grantedByDeviceId) + "."
                } else {
                    management.errorMessage = "Could not copy the acknowledgement. Try Acknowledge and copy again."
                }
                break
            case "verify":
                management.statusMessage = "Acknowledgement verified for " + management.labelFor(result.grant.deviceId)
                    + " · " + management.app.shortDeviceId(result.grant.deviceId) + "."
                management.verification = null
                acknowledgementField.text = ""
                management.refresh()
                break
            case "proposePrimaryTransfer":
                management.statusMessage = result.created
                    ? "Proposal saved for " + management.labelFor(result.proposal.deviceId)
                        + ". Share its reference with your guardians."
                    : "A proposal is already open for " + management.labelFor(result.proposal.deviceId) + "."
                management.refresh()
                break
            case "finalizePrimaryTransfer":
                management.ownership = ({
                    primaryOwnerDeviceId: result.primaryOwnerDeviceId
                })
                management.statusMessage = management.labelFor(result.primaryOwnerDeviceId)
                    + " is now the primary owner on this Mac. Teammates receive the change when they sync."
                management.refresh()
                break
            }
        }
    }

    Text {
        Layout.fillWidth: true
        text: management.workspaceName
        textFormat: Text.PlainText
        color: Tokens.textStrong
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.DemiBold
        wrapMode: Text.WordWrap
    }

    Text {
        Layout.fillWidth: true
        visible: management.primaryOwnerDeviceId.length > 0
        text: visible ? "Primary owner · " + management.labelFor(management.primaryOwnerDeviceId) : ""
        textFormat: Text.PlainText
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
    }

    Text {
        Layout.fillWidth: true
        visible: management.isOwner
        text: "A co-owner can manage members, invitations and security settings. Existing owners keep their roles."
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
    }

    RowLayout {
        Layout.fillWidth: true
        visible: management.isOwner && management.review === null
        ComboBox {
            id: candidatePicker
            objectName: "coOwnerDevicePicker"
            Layout.fillWidth: true
            model: management.candidateMenu
            textRole: "label"
            valueRole: "deviceId"
            currentIndex: Math.max(0, management.candidateMenu.findIndex(function (entry) {
                return entry.deviceId === management.selectedCandidateDeviceId
            }))
            Accessible.name: "Choose a device to grant co-ownership"
            onActivated: management.selectedCandidateDeviceId = String(currentValue || "")
        }
        Button {
            id: reviewOwner
            objectName: "reviewCoOwner"
            text: "Review"
            enabled: !management.busy && management.candidates.some(function (candidate) {
                return candidate.deviceId === management.selectedCandidateDeviceId
            })
            onClicked: management.beginReview()
        }
    }

    Button {
        visible: management.isOwner && management.review === null
            && management.app.memberCount > management.app.members.length
        text: "Load more members"
        onClicked: chaftController.loadMoreMembers()
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: management.review !== null && management.isOwner

        Text {
            Layout.fillWidth: true
            text: visible ? "Add " + management.review.label + " as co-owner of "
                + management.workspaceName + "?" : ""
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            text: "Compare the full support code with your teammate. After adding this device, ask them to sync and send you their signed acknowledgement."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            text: management.review ? management.review.deviceId : ""
            color: Tokens.textStrong
            font.family: Tokens.fontMono
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WrapAnywhere
            Accessible.name: "Device support code " + text
        }
        RowLayout {
            Layout.fillWidth: true
            Button {
                text: "Copy support code"
                enabled: !management.busy
                onClicked: management.app.copyTextToClipboard(management.review.deviceId, "support code")
            }
            Item { Layout.fillWidth: true }
            Button {
                text: "Cancel"
                enabled: !management.busy
                onClicked: {
                    management.review = null
                    reviewOwner.forceActiveFocus()
                }
            }
            Button {
                id: confirmOwner
                objectName: "confirmCoOwner"
                text: "Add co-owner"
                highlighted: true
                enabled: !management.busy
                onClicked: management.grantOwnership()
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: management.isOwner && Boolean(management.ownership.incoming)

        Text {
            Layout.fillWidth: true
            text: visible ? management.labelFor(management.ownership.incoming.grantedByDeviceId)
                + " granted ownership to this device. When you’re ready to manage the workspace, send them your acknowledgement." : ""
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Button {
            objectName: "copyOwnershipAcknowledgement"
            text: "Acknowledge and copy"
            enabled: !management.busy
            onClicked: management.submit({
                action: "acknowledge",
                grantEventId: management.ownership.incoming.grantEventId
            })
        }
    }

    Repeater {
        model: management.isOwner ? management.ownership.outgoing || [] : []
        delegate: RowLayout {
            id: grantRow
            required property var modelData
            Layout.fillWidth: true
            Text {
                Layout.fillWidth: true
                text: management.labelFor(grantRow.modelData.deviceId) + " · "
                    + management.app.shortDeviceId(grantRow.modelData.deviceId)
                    + (grantRow.modelData.acknowledgementVerified
                        ? " · Acknowledged" : " · Awaiting acknowledgement")
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }
            Button {
                objectName: "reviewOwnershipAcknowledgement"
                visible: !grantRow.modelData.acknowledgementVerified
                text: "Verify acknowledgement"
                enabled: !management.busy
                onClicked: {
                    management.verification = grantRow.modelData
                    management.statusMessage = ""
                    management.errorMessage = ""
                    acknowledgementField.text = ""
                    acknowledgementField.forceFieldFocus()
                }
            }
        }
    }

    ColumnLayout {
        visible: management.verification !== null && management.isOwner
        Layout.fillWidth: true

        LabeledField {
            id: acknowledgementField
            objectName: "ownershipAcknowledgementField"
            Layout.fillWidth: true
            label: management.verification
                ? "Acknowledgement from " + management.labelFor(management.verification.deviceId) : ""
            placeholderText: "Paste acknowledgement"
            maximumLength: 4096
            onAccepted: management.verifyAcknowledgement()
        }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            Button {
                text: "Cancel"
                enabled: !management.busy
                onClicked: {
                    management.verification = null
                    acknowledgementField.text = ""
                }
            }
            Button {
                objectName: "verifyOwnershipAcknowledgement"
                text: "Verify"
                highlighted: true
                enabled: !management.busy && acknowledgementField.text.trim().length > 0
                onClicked: management.verifyAcknowledgement()
            }
        }
    }

    Text {
        Layout.fillWidth: true
        visible: text.length > 0
        text: management.errorMessage || management.statusMessage
        color: management.errorMessage.length > 0 ? Tokens.dangerText : Tokens.textStrong
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
        Accessible.role: Accessible.StaticText
    }

    ConfirmDialog {
        id: primaryProposalConfirm
        objectName: "primaryOwnershipProposalConfirmation"
        cancelFirst: true
        onConfirmed: function (grantEventId) {
            management.createPrimaryProposal(grantEventId)
        }
    }

    ConfirmDialog {
        id: primaryTransferConfirm
        objectName: "primaryOwnershipTransferConfirmation"
        cancelFirst: true
        onConfirmed: function (proposalEventId) {
            management.finalizePrimaryTransfer(proposalEventId)
        }
    }

    SetupSection {
        id: primaryTransferSection
        objectName: "primaryOwnershipTransferSection"
        Layout.fillWidth: true
        visible: management.isPrimaryOwner && Boolean(management.ownership.primaryTransfer)
        title: "Primary ownership transfer"
        readonly property var transfer: management.ownership.primaryTransfer || ({})
        readonly property var proposals: transfer.proposals || []
        readonly property bool quorumPossible: transfer.activeGuardianCount >= transfer.requiredGuardianCount
        readonly property var availableRecipients: (management.ownership.outgoing || []).filter(function (grant) {
            return grant.acknowledgementVerified
                && !primaryTransferSection.proposals.some(function (proposal) {
                    return proposal.deviceId === grant.deviceId
                })
        })

        Text {
            Layout.fillWidth: true
            text: !primaryTransferSection.transfer.guardianPolicyConfigured
                ? "A guardian policy must already be configured to transfer primary ownership."
                : (!primaryTransferSection.quorumPossible
                    ? "There are fewer active guardians than the workspace policy requires."
                    : "Verify the co-owner’s acknowledgement and ask your guardians to approve the proposed transfer.")
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Repeater {
            model: primaryTransferSection.transfer.guardianPolicyConfigured && primaryTransferSection.quorumPossible
                ? primaryTransferSection.availableRecipients : []
            delegate: Button {
                objectName: "proposePrimaryOwnership"
                required property var modelData
                Layout.fillWidth: true
                text: "Propose transfer to " + management.labelFor(modelData.deviceId)
                Accessible.description: "Device " + management.app.shortDeviceId(modelData.deviceId)
                enabled: !management.busy
                onClicked: management.reviewPrimaryProposal(modelData)
            }
        }
        Repeater {
            model: primaryTransferSection.proposals
            delegate: ColumnLayout {
                id: primaryProposal
                required property var modelData
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth: true
                    text: management.labelFor(primaryProposal.modelData.deviceId) + " · "
                        + management.app.shortDeviceId(primaryProposal.modelData.deviceId)
                    textFormat: Text.PlainText
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }
                Text {
                    Layout.fillWidth: true
                    text: primaryProposal.modelData.approved
                        ? "Guardian quorum verified"
                        : (primaryProposal.modelData.verifiedGuardianCount === null
                            ? "Guardian approvals could not be verified"
                            : primaryProposal.modelData.verifiedGuardianCount + " of "
                                + primaryProposal.modelData.requiredGuardianCount
                                + " guardian approvals verified in the same signing round")
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
                Text {
                    Layout.fillWidth: true
                    text: "Expires " + new Date(primaryProposal.modelData.expiresAtMs)
                        .toLocaleString(Qt.locale(), Locale.ShortFormat)
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: Tokens.space2
                    Button {
                        objectName: "copyPrimaryOwnershipProposal"
                        text: "Copy proposal reference"
                        onClicked: management.copyPrimaryProposalReference(primaryProposal.modelData)
                    }
                    Button {
                        objectName: "reviewPrimaryOwnershipTransfer"
                        text: "Review primary transfer…"
                        enabled: !management.busy && primaryProposal.modelData.approved
                        onClicked: management.reviewPrimaryTransfer(primaryProposal.modelData)
                    }
                }
            }
        }
        Button {
            visible: primaryTransferSection.transfer.guardianPolicyConfigured === true
            text: "Check synced approvals"
            enabled: !management.busy
            onClicked: management.submit({ action: "status" })
        }
    }

    ConfirmDialog {
        id: workspaceVisibilityConfirm
        objectName: "hideWorkspaceConfirmation"
        cancelFirst: true
        onConfirmed: function (targetWorkspaceId) {
            management.setVisibility(targetWorkspaceId, true)
        }
    }

    SetupSection {
        objectName: "workspaceVisibilitySection"
        Layout.fillWidth: true
        title: "Workspace visibility on this Mac"

        Text {
            Layout.fillWidth: true
            text: "Hide this workspace from the switcher when you switch away. Access, notifications, and local data are kept. To show it again, open Workspaces → Hidden on this Mac."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Button {
            objectName: "workspaceVisibilityButton"
            text: management.workspaceHidden ? "Show in switcher" : "Hide from switcher…"
            enabled: management.ready
            onClicked: {
                if (management.workspaceHidden) {
                    management.setVisibility(management.workspaceId, false)
                } else {
                    workspaceVisibilityConfirm.ask(
                        "Hide " + management.workspaceName + " on this Mac?",
                        "It will leave the switcher when you switch away. You can show it again from Workspaces → Hidden on this Mac.",
                        "Hide from switcher",
                        management.workspaceId,
                        false)
                }
            }
        }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            text: management.visibilityStatus
            color: management.visibilityFailed ? Tokens.dangerText : Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
    }

    SetupSection {
        objectName: "workspaceDeletionSection"
        Layout.fillWidth: true
        visible: management.canDeleteWorkspace
        title: "Delete workspace"

        Button {
            objectName: "deleteWorkspaceButton"
            text: "Delete workspace…"
            enabled: !management.busy && !management.app.workspaceOperationInFlight
            onClicked: {
                deleteWorkspaceConfirmation.targetWorkspaceId = management.workspaceId
                deleteWorkspaceConfirmation.targetWorkspaceName = management.workspaceName
                deleteWorkspaceConfirmation.failureMessage = ""
                deleteWorkspaceNameInput.text = ""
                deleteWorkspaceUpgradeConfirmed.checked = false
                deleteWorkspaceConfirmation.open()
            }
        }
    }

    Dialog {
        id: deleteWorkspaceConfirmation
        objectName: "deleteWorkspaceConfirmation"
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(500, parent ? parent.width - Tokens.space4 * 2 : 500)
        padding: Tokens.space4
        title: "Delete workspace?"
        modal: true
        closePolicy: management.deletionSubmitting ? Popup.NoAutoClose : Popup.CloseOnEscape

        property string targetWorkspaceId: ""
        property string targetWorkspaceName: ""
        property string failureMessage: ""
        readonly property bool canConfirm: management.canDeleteWorkspace
            && !management.deletionSubmitting && !management.app.workspaceOperationInFlight
            && targetWorkspaceId === management.workspaceId
            && targetWorkspaceName === management.workspaceName
            && deleteWorkspaceNameInput.text === targetWorkspaceName
            && deleteWorkspaceUpgradeConfirmed.checked

        onOpened: Qt.callLater(function () { cancelWorkspaceDeletion.forceActiveFocus() })

        contentItem: ColumnLayout {
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                text: "This permanently closes “" + deleteWorkspaceConfirmation.targetWorkspaceName
                    + "” for everyone. Offline teammates learn it was deleted when they sync with a peer that has the change. Copies already on their devices can remain."
                textFormat: Text.PlainText
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            LabeledField {
                id: deleteWorkspaceNameInput
                objectName: "deleteWorkspaceNameInput"
                Layout.fillWidth: true
                label: "Type the workspace name"
                enabled: !management.deletionSubmitting
            }

            CheckBox {
                id: deleteWorkspaceUpgradeConfirmed
                objectName: "deleteWorkspaceUpgradeConfirmed"
                Layout.fillWidth: true
                enabled: !management.deletionSubmitting
                text: "All workspace devices and replicas have upgraded to a version that supports workspace deletion."
                wrapText: true
            }

            Text {
                Layout.fillWidth: true
                visible: text.length > 0
                text: deleteWorkspaceConfirmation.failureMessage
                textFormat: Text.PlainText
                color: Tokens.dangerText
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            RowLayout {
                Layout.fillWidth: true

                Item { Layout.fillWidth: true }

                Button {
                    id: cancelWorkspaceDeletion
                    objectName: "cancelWorkspaceDeletion"
                    text: "Cancel"
                    enabled: !management.deletionSubmitting
                    onClicked: deleteWorkspaceConfirmation.close()
                }

                Button {
                    id: confirmWorkspaceDeletion
                    objectName: "confirmWorkspaceDeletion"
                    text: management.deletionSubmitting ? "Deleting…" : "Delete workspace"
                    enabled: deleteWorkspaceConfirmation.canConfirm
                    onClicked: {
                        deleteWorkspaceConfirmation.failureMessage = ""
                        management.deletionSubmitting = true
                        var workspaceId = deleteWorkspaceConfirmation.targetWorkspaceId
                        var endpoints = management.app.workspaceClosurePeerEndpoints(workspaceId)
                        if (!chaftController.deleteWorkspace(workspaceId, endpoints)) {
                            management.deletionSubmitting = false
                            deleteWorkspaceConfirmation.failureMessage =
                                "Couldn’t start deletion. Try again when the workspace is ready."
                        }
                    }

                    background: Rectangle {
                        radius: Tokens.radiusSm
                        color: Tokens.dangerSurface
                        border.width: confirmWorkspaceDeletion.visualFocus ? 2 : 1
                        border.color: confirmWorkspaceDeletion.visualFocus ? Tokens.accent : Tokens.danger
                        opacity: confirmWorkspaceDeletion.enabled ? 1 : 0.45
                    }

                    contentItem: Text {
                        text: confirmWorkspaceDeletion.text
                        color: Tokens.dangerText
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.DemiBold
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        opacity: confirmWorkspaceDeletion.enabled ? 1 : 0.55
                    }
                }
            }
        }
    }

    SetupSection {
        objectName: "workspaceDepartureSection"
        Layout.fillWidth: true
        title: "Leave workspace"

        Text {
            Layout.fillWidth: true
            text: {
                if (management.ownership.action === "accessRemoved") {
                    return "This device’s access was removed. Ask for a new invitation to rejoin. Copies on this Mac stay here."
                }
                if (management.primaryOwnerDeviceId.length === 0) {
                    return "Workspace access must be verified before you can request to leave."
                }
                return management.isPrimaryOwner
                    ? "Transfer primary ownership before removing this device."
                    : "Send a signed request to the primary owner. This device keeps access until it’s removed. Other devices keep their access. Copies on this Mac stay here, and this device needs a new invitation to rejoin."
            }
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Button {
            objectName: "copyWorkspaceDepartureRequest"
            visible: management.primaryOwnerDeviceId.length > 0 && !management.isPrimaryOwner
            enabled: management.ready && !management.busy && management.app.localRole() !== ""
            text: management.departureBusy ? "Preparing request…" : "Copy leave request"
            onClicked: management.copyDepartureRequest()
        }
        Button {
            id: openDepartureReviewButton
            objectName: "openWorkspaceDepartureReview"
            visible: management.isPrimaryOwner && !management.reviewingDeparture
            enabled: management.ready && !management.busy
            text: "Review a leave request…"
            onClicked: {
                management.reviewingDeparture = true
                Qt.callLater(function () { departureRequestField.forceFieldFocus() })
            }
        }
        LabeledField {
            id: departureRequestField
            objectName: "workspaceDepartureRequestField"
            Layout.fillWidth: true
            visible: management.isPrimaryOwner && management.reviewingDeparture
            enabled: !management.departureBusy
            label: "Signed leave request"
            placeholderText: "Paste the request from your teammate"
            maximumLength: 4096
            onTextChanged: {
                management.reviewedDeparture = null
                management.departureError = ""
            }
            onAccepted: management.verifyDepartureRequest()
        }
        Flow {
            Layout.fillWidth: true
            visible: departureRequestField.visible
            spacing: Tokens.space2
            Button {
                objectName: "cancelWorkspaceDepartureReview"
                enabled: !management.departureBusy
                text: "Cancel"
                onClicked: {
                    management.closeDepartureReview()
                    openDepartureReviewButton.forceActiveFocus()
                }
            }
            Button {
                objectName: "verifyWorkspaceDepartureRequest"
                enabled: !management.busy && departureRequestField.text.trim().length > 0
                text: management.departureBusy ? "Verifying…" : "Verify request"
                onClicked: management.verifyDepartureRequest()
            }
        }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            text: management.departureError || management.departureStatus
            textFormat: Text.PlainText
            color: management.departureError.length > 0 ? Tokens.dangerText : Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            visible: management.isPrimaryOwner && Boolean(management.reviewedDeparture)
            text: visible ? "Verified request from " + management.labelFor(management.reviewedDeparture.deviceId)
                + " · Device " + management.app.shortDeviceId(management.reviewedDeparture.deviceId)
                + ". Review this device in People to remove its access." : ""
            textFormat: Text.PlainText
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Button {
            id: findDepartureDeviceButton
            objectName: "findWorkspaceDepartureDevice"
            visible: management.isPrimaryOwner && Boolean(management.reviewedDeparture)
            enabled: management.ready && !management.busy
            text: "Find device in People"
            onClicked: management.findDepartureDevice()
        }
    }
}
