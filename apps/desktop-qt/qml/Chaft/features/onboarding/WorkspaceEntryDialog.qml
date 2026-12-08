import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root
    property var app
    property alias credentialsText: credentialsArea.text
    property alias recoveryPassphraseText: recoveryPassphraseField.text
    property alias peerEndpointText: peerEndpointField.text
    property alias createNameText: createNameField.text
    property alias createChannelText: createChannelField.text
    property string createAccessPolicyText: createAccessPolicyBox.currentValue || "invite_only"
    property alias displayNameText: displayNameField.text
    property string avatarIdText: ""
    property bool displayNameEditing: false
    property bool receivedApprovalDisplayNamePreserved: false

    readonly property bool createMode: root.app.workspaceEntryMode === "create"
    readonly property var createAccessPolicyOptions: [
        {
            label: "Invite only",
            value: "invite_only",
            description: "Only people with an invite can join."
        },
        {
            label: "People can request access",
            value: "request_access",
            description: "New people can send a request for an admin to approve."
        }
    ]
    readonly property bool restoreMode: !root.createMode
        && root.app.workspaceEntryIntent === "restore"
    readonly property var credentialSummary: root.app
        ? root.app.credentialImportSummary(
            credentialsArea.text,
            peerEndpointField.text,
            recoveryPassphraseField.text)
        : ({ title: "", message: "", rows: [], canImport: false, warning: false })
    readonly property bool credentialSummaryVisible: !root.createMode
        && String(root.credentialSummary.title || "").length > 0
    readonly property var credentialObject: root.app
        ? root.app.parsedCredentialObject(credentialsArea.text)
        : null
    readonly property string credentialKind: String((root.credentialObject && root.credentialObject.kind) || "")
    readonly property bool incomingAccessRequest:
        root.credentialKind === "chaft.workspace-join-request.v1"
        || root.credentialKind === "chaft.workspace-invite-claim.v1"
    readonly property string incomingAccessRequestWorkspaceId: root.incomingAccessRequest
        ? String(root.credentialObject.workspaceId || "").trim() : ""
    readonly property bool incomingAccessRequestForAnotherWorkspace: root.app
        && root.incomingAccessRequestWorkspaceId.length > 0
        && root.incomingAccessRequestWorkspaceId !== root.app.currentWorkspaceId()
    readonly property bool canReviewIncomingAccessRequest:
        root.incomingAccessRequest && root.app.runtimeWorkReady
        && root.app.canManageWorkspaceAccess()
        && root.incomingAccessRequestWorkspaceId === root.app.currentWorkspaceId()
        && String(root.app.workspaceSnapshot.workspaceId || "") === root.app.currentWorkspaceId()
    readonly property var recoveryBundle: root.app
        ? root.app.credentialRecoveryBundleObject(root.credentialObject)
        : null
    readonly property bool credentialIsRecoveryBundle:
        root.recoveryBundle !== null
    readonly property bool keyKitMode: !root.createMode
        && (root.restoreMode || root.credentialIsRecoveryBundle)
    readonly property bool restoreCredentialSelected: root.credentialSummaryVisible
        && root.credentialIsRecoveryBundle
    readonly property var workspaceInvite: root.credentialKind === "chaft.workspace-invite.v1"
        ? root.credentialObject
        : null
    readonly property var claimableInvite: root.credentialKind === "chaft.workspace-invite.v2"
        ? root.credentialObject
        : null
    readonly property var workspaceInviteResponse:
        root.credentialKind === "chaft.workspace-invite-response.v1"
            ? root.credentialObject
            : null
    readonly property var credentialApprovalContext: root.app
        ? root.app.workspaceCredentialApprovalContext(credentialsArea.text)
        : ({ recognized: false, requestId: "", pendingDisplayName: "" })
    readonly property bool secureInviteClaim: root.claimableInvite !== null
    readonly property int secureInviteMaxClaims: root.secureInviteClaim && root.app
        ? root.app.inviteMaxClaims(root.claimableInvite)
        : 1
    readonly property bool secureInviteExpired: root.secureInviteClaim
        && root.app
        && root.app.inviteExpired(root.claimableInvite.expiresAt)
    readonly property string credentialEmbeddedPeerEndpoint: root.workspaceInvite !== null
        ? String(root.workspaceInvite.peerEndpoint || "").trim()
        : (root.claimableInvite !== null
            ? String(root.claimableInvite.peerEndpoint || "").trim()
            : "")
    readonly property bool approvalInviteNeedsRequest: root.workspaceInvite !== null
        && root.app !== null
        && root.app.inviteApprovalBlocksJoin(root.workspaceInvite.approvalPolicy)
    readonly property bool credentialTextSummaryVisible: root.credentialSummaryVisible
        && (root.restoreCredentialSelected
            || root.workspaceCard !== null
            || root.workspaceInvite !== null
            || root.claimableInvite !== null
            || root.workspaceInviteResponse !== null
            || root.incomingAccessRequest
            || root.app.credentialWorkspaceKeyObject(root.credentialObject) !== null)
    readonly property var workspaceCard: root.app
        ? root.app.workspaceCardObjectFromCredentials(credentialsArea.text)
        : null
    readonly property bool requestInviteExpired: root.secureInviteExpired
        || (root.approvalInviteNeedsRequest && root.app.inviteExpired(root.workspaceInvite.expiresAt))
    readonly property bool workspaceCardAllowsRequests: !root.requestInviteExpired
        && (root.workspaceCard === null
            || (root.app && root.app.workspaceAccessPolicyAllowsRequests(root.workspaceCard.accessPolicy)))
    readonly property bool joinRequestHasContext: root.workspaceCard !== null
        || root.approvalInviteNeedsRequest
        || root.secureInviteClaim
    readonly property bool requestAccessContext: !root.restoreMode
        && !root.joinRequestPrepared
        && root.joinRequestHasContext
    readonly property string joinResponseRecoveryAction: entryLogic.joinResponseRecoveryAction
    readonly property string joinResponseRecoveryMessage: entryLogic.joinResponseRecoveryMessage
    readonly property bool joinResponseRecoveryVisible: root.joinResponseRecoveryAction.length > 0
    readonly property bool receivedApprovalCredential:
        root.credentialApprovalContext.recognized === true
    readonly property bool joinIdentityVisible: !root.createMode && !root.joinResponseRecoveryVisible
        && !root.credentialIsRecoveryBundle
        && root.credentialSummaryVisible
        && (!root.receivedApprovalCredential
            || !root.receivedApprovalDisplayNamePreserved)
    readonly property bool createIdentityVisible: root.createMode
        && root.app
        && root.app.localDeviceDisplayName().trim().length === 0
    readonly property bool identityVisible: root.joinIdentityVisible
        || root.createIdentityVisible
    readonly property bool displayNameReady:
        displayNameField.text.trim().length > 0
    readonly property bool displayNameEditorVisible: root.identityVisible
        && (root.createIdentityVisible
            || root.displayNameEditing
            || !root.displayNameReady)
    readonly property bool requestOnlyCredential: root.credentialKind === "chaft.workspace-card.v1"
        || root.credentialKind === "chaft.workspace-join-request.v1"
    readonly property bool peerEndpointInputVisible: !root.createMode
        && root.credentialSummaryVisible
        && !root.requestOnlyCredential
        && !root.approvalInviteNeedsRequest && !root.secureInviteClaim
        && !root.incomingAccessRequest && (root.restoreCredentialSelected
            || root.credentialEmbeddedPeerEndpoint.length === 0)
    property bool joinRequestPrepared: false
    property string joinRequestPreparedAction: "prepared"
    property string joinRequestPreparedWorkspaceLabel: ""
    property string joinRequestPreparedDisplayName: ""
    property string joinRequestPreparedRequestId: ""
    property string retryingPeerShareableRequestId: ""
    property string stagedJoinRequestId: ""
    readonly property var preparedAccessRequest: root.app && root.joinRequestPrepared
        ? root.app.pendingAccessRequestRowByRequestId(root.joinRequestPreparedRequestId)
        : ({})
    readonly property bool preparedAccessResponseReceived:
        root.preparedAccessRequest.isTerminalStatus === true
        || root.preparedAccessRequest.status === "unverified_response"
    property string joinRequestDirectSubmitError: ""
    property string joinRequestSaveOperationToken: ""
    property string joinRequestSavedPath: ""
    property bool joinRequestNoteExpanded: false
    property bool connectionOptionsExpanded: false
    property bool createOptionsExpanded: false
    property bool recoveryPassphraseVisible: false
    property bool credentialImportPending: false
    property bool createOperationPending: false
    property string createOperationError: ""
    property bool credentialFileOpenFailed: false
    property int credentialSelectionRevision: 0
    property string credentialImportFailureTitle: ""
    property string credentialImportFailureMessage: ""
    property string credentialImportFailureDetail: ""
    readonly property bool handoffOperationPending: root.credentialImportPending
        || root.createOperationPending
        || root.joinRequestPreparedAction === "sending"
    readonly property bool acceptsCredentialReplacement: root.visible
        && !root.createMode && !root.handoffOperationPending

    modal: true
    width: Math.min(root.app.width - 48, 560)
    height: Math.min(implicitHeight, Math.max(280, root.app.height - 32))
    x: Math.round((root.app.width - width) / 2)
    y: Math.max(16, Math.round((root.app.height - height) / 2))
    padding: Tokens.space4
    closePolicy: root.handoffOperationPending
        ? Popup.NoAutoClose
        : Popup.CloseOnEscape

    property alias displayNameField: displayNameField
    property alias joinRequestNoteArea: joinRequestColumn.joinRequestNoteArea

    WorkspaceEntryLogic {
        id: entryLogic
        root: root
    }

    component EntryModeSegment: Rectangle {
        id: segment
        property string label: ""
        property bool active: false
        property Item siblingSegment: null
        signal chosen()

        Layout.fillWidth: true
        implicitHeight: 30
        radius: Tokens.radiusXs
        color: segment.active
            ? Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.2)
            : segmentMouse.containsMouse
                ? Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                : "transparent"
        border.width: segment.activeFocus ? 2 : 0
        border.color: Tokens.accent
        activeFocusOnTab: segment.active
        opacity: segment.enabled ? 1 : 0.5

        Accessible.role: Accessible.RadioButton
        Accessible.name: segment.label
        Accessible.checked: segment.active
        Accessible.description: segment.active ? "Selected mode" : "Switch mode"
        Accessible.onPressAction: segment.choose()

        function choose() {
            if (segment.enabled) {
                segment.forceActiveFocus()
                if (!segment.active) {
                    segment.chosen()
                }
            }
        }

        Text {
            anchors.centerIn: parent
            text: segment.label
            color: segment.active ? Tokens.textStrong : Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            font.weight: segment.active ? Font.Medium : Font.Normal
        }

        MouseArea {
            id: segmentMouse
            anchors.fill: parent
            hoverEnabled: true
            enabled: segment.enabled
            cursorShape: Qt.PointingHandCursor
            onClicked: segment.choose()
        }

        Keys.onPressed: function (event) {
            if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                segment.choose()
                event.accepted = true
            } else if ((event.key === Qt.Key_Left || event.key === Qt.Key_Right)
                    && segment.siblingSegment !== null && segment.enabled) {
                segment.siblingSegment.choose()
                event.accepted = true
            }
        }
    }

    function focusInitialField() {
        if (root.createMode) {
            createNameField.forceFieldFocus()
        } else if (root.joinResponseRecoveryVisible) {
            joinWorkspacePrimary.forceActiveFocus()
        } else if (root.displayNameEditorVisible) {
            displayNameField.forceFieldFocus()
        } else {
            credentialsArea.forceActiveFocus()
        }
    }

    function synchronizeCredentialMode() {
        if (!root.visible || root.createMode || !root.credentialSummaryVisible) {
            return
        }
        var nextIntent = root.credentialIsRecoveryBundle ? "restore" : "join"
        if (root.app.workspaceEntryIntent !== nextIntent) {
            root.app.workspaceEntryIntent = nextIntent
        }
    }

    function chooseEntryMode(mode, intent) {
        if (root.handoffOperationPending) {
            return
        }
        if (intent === "join" && root.credentialIsRecoveryBundle) {
            credentialsArea.text = ""
            recoveryPassphraseField.text = ""
        } else if (intent === "restore" && root.credentialSummaryVisible
                   && !root.credentialIsRecoveryBundle) {
            credentialsArea.text = ""
            recoveryPassphraseField.text = ""
        }
        root.joinRequestPrepared = false
        root.joinRequestPreparedRequestId = ""
        root.joinRequestDirectSubmitError = ""
        root.joinRequestSaveOperationToken = ""
        root.joinRequestSavedPath = ""
        root.joinRequestNoteExpanded = false
        root.connectionOptionsExpanded = false
        root.recoveryPassphraseVisible = false
        root.credentialImportPending = false
        root.createOperationPending = false
        root.createOperationError = ""
        root.displayNameEditing = false
        root.receivedApprovalDisplayNamePreserved = false
        root.clearCredentialImportFailure()
        root.app.workspaceEntryMode = mode
        root.app.workspaceEntryIntent = intent
        entryBodyScroll.contentItem.contentY = 0
    }

    function selectedCredentialTitle() {
        if (root.restoreMode || root.restoreCredentialSelected) {
            return "Decryption key kit selected"
        }
        if (root.workspaceCard !== null) {
            return "Request link selected"
        }
        if (root.approvalInviteNeedsRequest) {
            return "Approval invite selected"
        }
        if (root.secureInviteClaim) {
            return "Secure invite selected"
        }
        if (root.workspaceInviteResponse !== null) {
            return "Secure approval received"
        }
        if (root.workspaceInvite !== null && root.receivedApprovalCredential) {
            return "Approval received"
        }
        return "Invite selected"
    }

    function selectedCredentialReplacementText() {
        if (root.restoreMode || root.restoreCredentialSelected) {
            return "Open another recovery key backup or drop one here to replace it."
        }
        if (root.workspaceCard !== null) {
            return "Open another workspace request link or drop one here to replace it."
        }
        if (root.secureInviteClaim) {
            return "Review this invite, then join from this device."
        }
        if (root.workspaceInviteResponse !== null) {
            return "Review this encrypted approval, then join the workspace."
        }
        if (root.workspaceInvite !== null && root.receivedApprovalCredential) {
            return "Review the invite, then join this workspace when ready."
        }
        return "Open another invite or drop one here to replace it."
    }

    function resetForm() {
        root.retryingPeerShareableRequestId = ""
        createNameField.text = ""
        createChannelField.text = "general"
        createAccessPolicyBox.currentIndex = 0
        displayNameField.text = ""
        root.avatarIdText = ""
        credentialsArea.text = ""
        recoveryPassphraseField.text = ""
        peerEndpointField.text = ""
        joinRequestNoteArea.text = ""
        root.joinRequestPrepared = false
        root.joinRequestPreparedAction = "prepared"
        root.joinRequestPreparedWorkspaceLabel = ""
        root.joinRequestPreparedDisplayName = ""
        root.joinRequestPreparedRequestId = ""
        root.joinRequestDirectSubmitError = ""
        root.joinRequestSaveOperationToken = ""
        root.joinRequestSavedPath = ""
        root.joinRequestNoteExpanded = false
        root.connectionOptionsExpanded = false
        root.createOptionsExpanded = false
        root.recoveryPassphraseVisible = false
        root.displayNameEditing = false
        root.receivedApprovalDisplayNamePreserved = false
        root.credentialImportPending = false
        root.createOperationPending = false
        root.createOperationError = ""
        root.clearCredentialImportFailure()
    }

    function beginReceivedApproval(displayName, requestId) {
        root.retryingPeerShareableRequestId = ""
        // Transition the matching request into its approval step without
        // dropping the identity captured when the request was signed.
        credentialsArea.text = ""
        recoveryPassphraseField.text = ""
        peerEndpointField.text = ""
        joinRequestNoteArea.text = ""
        root.joinRequestPrepared = false
        root.joinRequestPreparedAction = "prepared"
        root.joinRequestPreparedWorkspaceLabel = ""
        root.joinRequestPreparedDisplayName = ""
        root.joinRequestPreparedRequestId = String(requestId || "").trim()
        root.joinRequestDirectSubmitError = ""
        root.joinRequestSaveOperationToken = ""
        root.joinRequestSavedPath = ""
        root.joinRequestNoteExpanded = false
        root.connectionOptionsExpanded = false
        root.recoveryPassphraseVisible = false
        root.displayNameEditing = false
        root.credentialImportPending = false
        root.clearCredentialImportFailure()
        var preservedName = String(displayName || "").trim()
        if (preservedName.length > 0) {
            displayNameField.text = preservedName
        }
        root.bindCredentialIdentity(displayName, requestId, true)
    }

    function bindCredentialIdentity(displayName, requestId, approvalCredential) {
        var wasPreserved = root.receivedApprovalDisplayNamePreserved
        var preservedName = String(displayName || "").trim()
        var preserve = approvalCredential === true && preservedName.length > 0
        root.receivedApprovalDisplayNamePreserved = preserve
        if (approvalCredential === true) {
            root.joinRequestPreparedRequestId = String(requestId || "").trim()
        } else if (wasPreserved) {
            root.joinRequestPreparedRequestId = ""
        }
        if (preserve) {
            displayNameField.text = preservedName
            root.displayNameEditing = false
            return
        }
        if (wasPreserved || displayNameField.text.trim().length === 0) {
            displayNameField.text = root.app
                ? root.app.localDeviceDisplayName()
                : ""
            root.displayNameEditing = displayNameField.text.trim().length === 0
        }
    }

    function resetCredentialSelection() {
        root.retryingPeerShareableRequestId = ""
        root.credentialSelectionRevision += 1
        peerEndpointField.text = ""
        recoveryPassphraseField.text = ""
        root.recoveryPassphraseVisible = false
        joinRequestNoteArea.text = ""
        root.joinRequestNoteExpanded = false
        root.connectionOptionsExpanded = false
        root.joinRequestPrepared = false
        root.joinRequestPreparedAction = "prepared"
        root.joinRequestPreparedWorkspaceLabel = ""
        root.joinRequestPreparedDisplayName = ""
        root.joinRequestPreparedRequestId = ""
        root.joinRequestDirectSubmitError = ""
        root.joinRequestSaveOperationToken = ""
        root.joinRequestSavedPath = ""
        root.clearCredentialImportFailure()
    }

    function clearCredentialImportFailure() {
        root.credentialFileOpenFailed = false
        root.credentialImportFailureTitle = ""
        root.credentialImportFailureMessage = ""
        root.credentialImportFailureDetail = ""
    }

    function showCredentialFileOpenFailure(message, detail) {
        root.credentialFileOpenFailed = true
        root.credentialImportFailureTitle = "Couldn’t open that file"
        root.credentialImportFailureMessage = message
        root.credentialImportFailureDetail = detail
    }

    function showPeerShareableResponseRetry(requestId) {
        credentialsArea.text = ""
        root.retryingPeerShareableRequestId = requestId
        root.clearCredentialImportFailure()
        root.credentialImportFailureTitle = "Checking for workspace access"
        root.credentialImportFailureMessage =
            "Chaft couldn’t verify one reply. Your request is still saved and Chaft will check the listed teammates again."
    }

    function showCredentialImportFailure(source, status) {
        root.credentialFileOpenFailed = false
        var summary = root.app
            ? root.app.credentialImportFailureSummary(source, status)
            : ({
                title: "Couldn't open this item",
                message: "Check the invite, workspace request link, recovery key backup, or access file and try again.",
                detail: String(status || "")
            })
        root.credentialImportFailureTitle = String(summary.title || "")
        root.credentialImportFailureMessage = String(summary.message || "")
        root.credentialImportFailureDetail = String(summary.detail || "")
    }

    function credentialImportSupportText() {
        var title = String(root.credentialImportFailureTitle || "").trim()
        var detail = String(root.credentialImportFailureDetail || "").trim()
        if (title.length === 0 && detail.length === 0) {
            return ""
        }
        if (detail.length === 0) {
            return title
        }
        return title + ": " + detail
    }

    function retryCredentialImportInput() {
        root.clearCredentialImportFailure()
        if (root.credentialIsRecoveryBundle) {
            recoveryPassphraseField.text = ""
            recoveryPassphraseField.forceFieldFocus()
            return
        }
        credentialsArea.forceActiveFocus()
    }

    function joinRequestWorkspaceId() { return entryLogic.joinRequestWorkspaceId() }
    function joinRequestWorkspaceName() { return entryLogic.joinRequestWorkspaceName() }
    function joinRequestTargetLabel() { return entryLogic.joinRequestTargetLabel() }
    function workspaceCardDeliveryDeviceId() { return entryLogic.workspaceCardDeliveryDeviceId() }
    function workspaceCardDeliveryDisplayName() { return entryLogic.workspaceCardDeliveryDisplayName() }
    function workspaceCardDeliveryPeerEndpoint() { return entryLogic.workspaceCardDeliveryPeerEndpoint() }
    function joinRequestSourceType() { return entryLogic.joinRequestSourceType() }
    function joinRequestSourceInviteId() { return entryLogic.joinRequestSourceInviteId() }
    function joinRequestSourceDisplayName() { return entryLogic.joinRequestSourceDisplayName() }
    function joinRequestSourceApprovalPolicy() { return entryLogic.joinRequestSourceApprovalPolicy() }
    function joinRequestDeliveryLabel() { return entryLogic.joinRequestDeliveryLabel() }
    function joinRequestDisplayNameLabel() { return entryLogic.joinRequestDisplayNameLabel() }
    function joinRequestPreparedMessage() { return entryLogic.joinRequestPreparedMessage() }
    function joinRequestPreparedTitle() { return entryLogic.joinRequestPreparedTitle() }
    function prepareJoinRequest(action) { return entryLogic.prepareJoinRequest(action) }
    function joinRequestCanSendDirect() { return entryLogic.joinRequestCanSendDirect() }
    function startWorkspaceAccess() { return entryLogic.startWorkspaceAccess() }
    function sendPreparedJoinRequest() { return entryLogic.sendPreparedJoinRequest() }
    function copyPreparedJoinRequest() { return entryLogic.copyPreparedJoinRequest() }
    function savePreparedJoinRequest() { return entryLogic.savePreparedJoinRequest() }
    function editJoinRequest() { return entryLogic.editJoinRequest() }
    function joinRequestCanEditDetails() { return entryLogic.joinRequestCanEditDetails() }
    function finishPreparedJoinRequest() { return entryLogic.finishPreparedJoinRequest() }

    Connections {
        target: chaftController

        function onJoinRequestDirectSubmitCompleted(requestId, success, message) {
            if (!root.visible || root.joinRequestPreparedAction !== "sending") {
                return
            }
            if (String(requestId || "").trim()
                    !== root.joinRequestPreparedRequestId) {
                return
            }
            var row = root.app.pendingAccessRequestRowByRequestId(requestId)
            if (row.status === "approved") {
                root.joinRequestPreparedAction = "sent"
                root.app.openReceivedApprovalInvite(false, requestId)
                return
            }
            if (root.preparedAccessResponseReceived) {
                root.joinRequestPreparedAction = "sent"
                return
            }
            if (success) {
                if (!root.app.updatePendingAccessRequestStatus(row, "sent", "")) {
                    root.app.pendingAccessRequestSentUnpersistedKey = row.key || ""
                    root.joinRequestDirectSubmitError =
                        "Request sent. Chaft couldn’t save its latest status and can still check for access."
                }
                root.joinRequestPreparedAction = "sent"
                return
            }
            root.joinRequestDirectSubmitError = String(message || "")
            root.app.updatePendingAccessRequestStatus(row, "send_failed", message)
            root.joinRequestPreparedAction = "send-failed"
        }
    }

    Connections {
        target: root.app

        function onKeyTransferFileSaveFinished(success, label, artifactKind,
                                               operationToken, writtenPath) {
            if (!root.visible || !root.joinRequestPrepared) {
                return
            }
            var expectedLabel = root.secureInviteClaim
                ? "join request"
                : "access request"
            var expectedKind = root.secureInviteClaim
                ? "chaft.workspace-invite-claim.v1"
                : "chaft.workspace-join-request.v1"
            if (String(label || "") !== expectedLabel
                    || String(artifactKind || "") !== expectedKind
                    || String(operationToken || "")
                        !== root.joinRequestSaveOperationToken) {
                return
            }
            root.joinRequestSaveOperationToken = ""
            root.joinRequestSavedPath = String(writtenPath || "")
            if (root.joinRequestSavedPath.length === 0) {
                root.joinRequestDirectSubmitError = String(
                    chaftController.syncStatus
                        || (root.secureInviteClaim
                            ? "Could not save the join request file."
                            : "Could not save the request file."))
                root.joinRequestPreparedAction = "save-failed"
                return
            }
            root.joinRequestDirectSubmitError = success ? ""
                : "The file is saved. Chaft couldn’t save its response tracking. Restore disk access before closing."
            root.joinRequestPreparedAction = "save"
        }
    }

    Timer {
        id: credentialIdentityRebindTimer
        interval: 0
        repeat: false
        onTriggered: {
            if (root.visible && root.app) {
                root.app.rebindWorkspaceEntryIdentity(credentialsArea.text)
            }
        }
    }

    function prepareJoinRequestForSmoke() {
        displayNameField.text = "Sam Rivera"
        joinRequestNoteArea.text = "Design team access"
        root.prepareJoinRequest("sent")
    }

    function prepareRecoveryFailureForSmoke() {
        displayNameField.text = "Sam Rivera"
        recoveryPassphraseField.text = "wrong passphrase"
        root.showCredentialImportFailure(
            "recovery",
            "runtime_import_recovery_bundle_failed: crypto open failed")
    }

    contentItem: ColumnLayout {
        spacing: Tokens.space3

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space3

            Rectangle {
                Layout.preferredWidth: 40
                Layout.preferredHeight: 40
                Layout.alignment: Qt.AlignTop
                radius: Tokens.radiusMd
                color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.2)
                border.width: 1
                border.color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.55)

                Text {
                    anchors.centerIn: parent
                    text: root.createMode ? "#" : (root.restoreCredentialSelected ? "↺" : "⇄")
                    color: Tokens.accent
                    font.pixelSize: Tokens.fontSizeLg
                    font.weight: Font.Bold
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                Text {
                    Layout.fillWidth: true
                    text: root.createMode
                        ? "Create a workspace"
                        : (root.restoreCredentialSelected || root.restoreMode
                            ? "Restore a recovery key backup"
                            : "Join a workspace")
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXl
                    font.weight: Font.Bold
                    elide: Text.ElideRight
                }

                Text {
                    Layout.fillWidth: true
                        text: root.createMode
                            ? "Start a private workspace for your team here."
                            : (root.restoreCredentialSelected || root.restoreMode
                                ? "Import saved keys to decrypt matching history available to this device."
                                : "Open an invite, request link, or access file.")
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: modeRow.implicitHeight + 8
            radius: Tokens.radiusSm
            color: Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.04)
            border.width: 1
            border.color: Tokens.borderSubtle

            RowLayout {
                id: modeRow
                anchors.fill: parent
                anchors.margins: 4
                spacing: 4

                EntryModeSegment {
                    id: createModeSegment
                    objectName: "workspaceCreateMode"
                    label: "Create"
                    active: root.createMode
                    siblingSegment: joinModeSegment
                    enabled: !root.handoffOperationPending
                    onChosen: root.chooseEntryMode("create", "create")
                }

                EntryModeSegment {
                    id: joinModeSegment
                    objectName: "workspaceJoinMode"
                    label: "Join or restore"
                    active: !root.createMode
                    siblingSegment: createModeSegment
                    enabled: !root.handoffOperationPending
                    onChosen: root.chooseEntryMode(
                        "join",
                        root.restoreCredentialSelected ? "restore" : "join")
                }
            }
        }

        ScrollView {
            id: entryBodyScroll
            objectName: "workspaceEntryBody"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            Layout.preferredHeight: entryBodyStack.implicitHeight
            clip: true
            contentHeight: entryBodyStack.implicitHeight
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

        ColumnLayout {
            id: entryBodyStack
            width: entryBodyScroll.availableWidth
            spacing: Tokens.space2

            ColumnLayout {
                Layout.fillWidth: true
                visible: !root.createMode
                spacing: Tokens.space2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Text {
                        Layout.fillWidth: true
                        text: root.restoreMode
                            ? "Decryption key kit"
                                : (root.workspaceCard !== null
                                ? "Request link"
                                : "Invite, key kit, or request link")
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }

                    Button {
                        visible: !root.credentialTextSummaryVisible
                        text: "Paste"
                        flat: true
                        enabled: root.app.runtimeAccessReady && root.acceptsCredentialReplacement
                        Accessible.name: "Paste invite or key kit"
                        onClicked: {
                            credentialsArea.text = ""
                            credentialsArea.forceActiveFocus()
                            credentialsArea.paste()
                        }
                    }

                    Button {
                        text: root.restoreMode || root.restoreCredentialSelected
                            ? "Open backup"
                            : "Open file"
                        enabled: root.app.runtimeAccessReady && root.acceptsCredentialReplacement
                        Accessible.name: text
                        Accessible.description: root.restoreMode
                                || root.restoreCredentialSelected
                            ? "Choose a recovery key backup file"
                            : "Choose an invite, recovery key backup, workspace request link, or access file"
                        onClicked: root.app.openWorkspaceCredentialFile()
                    }
                }

                Item {
                    id: credentialsFrame
                    Layout.fillWidth: true
                    visible: !root.credentialTextSummaryVisible
                    Layout.preferredHeight: 132

                    TextArea {
                        id: credentialsArea
                        anchors.fill: parent
                        visible: !root.credentialTextSummaryVisible
                        readOnly: !root.acceptsCredentialReplacement
                        placeholderText: root.restoreMode
                                || root.restoreCredentialSelected
                            ? "Paste a recovery key backup"
                            : "Paste an invite, recovery key backup, or workspace request link"
                        Accessible.name: root.restoreMode
                                || root.restoreCredentialSelected
                            ? "Recovery key backup"
                            : "Workspace invite or workspace request link"
                        color: Tokens.textStrong
                        placeholderTextColor: Tokens.textMuted
                        font.family: Tokens.fontMono
                        font.pixelSize: Tokens.fontSizeSm
                        wrapMode: TextEdit.WrapAnywhere
                        onTextChanged: {
                            root.resetCredentialSelection()
                            if (root.visible) {
                                credentialIdentityRebindTimer.restart()
                            }
                        }

                        background: Rectangle {
                            radius: Tokens.radiusSm
                            color: Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                            border.width: credentialsArea.activeFocus ? 2 : 1
                            border.color: credentialsArea.activeFocus ? Tokens.accent : Tokens.borderSubtle
                        }
                    }

                    DropArea {
                        id: credentialDropArea
                        anchors.fill: parent
                        enabled: root.acceptsCredentialReplacement
                        keys: ["text/uri-list", "text/plain"]
                        onDropped: function (drop) {
                            if (drop.hasUrls && drop.urls.length > 0) {
                                if (root.app.loadWorkspaceCredentialUrl(drop.urls[0])) {
                                    drop.acceptProposedAction()
                                }
                                return
                            }
                            if (drop.hasText
                                    && root.app.loadWorkspaceCredentialText(drop.text)) {
                                drop.acceptProposedAction()
                            }
                        }
                    }

                    Rectangle {
                        anchors.fill: parent
                        visible: credentialDropArea.containsDrag
                        radius: Tokens.radiusSm
                        color: Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.14)
                        border.width: 2
                        border.color: Tokens.accent

                        Text {
                            anchors.centerIn: parent
                            width: parent.width - Tokens.space4 * 2
                            text: root.restoreMode
                                ? "Drop recovery key backup"
                                : "Drop invite, workspace request link, or access file"
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                Rectangle {
                    id: credentialSummaryCard
                    Layout.fillWidth: true
                    visible: root.credentialSummaryVisible
                        && !root.joinRequestPrepared
                    implicitHeight: credentialSummaryColumn.implicitHeight + Tokens.space2 * 2
                    radius: Tokens.radiusSm
                    color: root.credentialSummary.warning
                        ? Tokens.warningSurface
                        : Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.1)
                    border.width: 1
                    border.color: root.credentialSummary.warning
                        ? Tokens.warning
                        : Qt.rgba(Tokens.accent.r, Tokens.accent.g, Tokens.accent.b, 0.44)

                    ColumnLayout {
                        id: credentialSummaryColumn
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
                                text: root.credentialSummary.title
                                color: root.credentialSummary.warning ? Tokens.warningText : Tokens.textStrong
                                font.pixelSize: Tokens.fontSizeSm
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            Button {
                                text: "Clear"
                                flat: true
                                enabled: root.acceptsCredentialReplacement
                                Accessible.name: "Clear selected credential"
                                onClicked: {
                                    credentialsArea.text = ""
                                    credentialsArea.forceActiveFocus()
                                }
                            }
                        }

                        Text {
                            Layout.fillWidth: true
                            text: root.credentialSummary.message
                            color: root.credentialSummary.warning ? Tokens.warningText : Tokens.textMuted
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        Text {
                            Layout.fillWidth: true
                            visible: root.incomingAccessRequest && text.length > 0
                            text: entryLogic.incomingAccessReviewMessage
                            color: Tokens.warningText
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                            Accessible.role: Accessible.AlertMessage
                            Accessible.name: text
                        }

                        Repeater {
                            model: root.credentialSummary.rows

                            delegate: RowLayout {
                                width: credentialSummaryColumn.width
                                spacing: Tokens.space2

                                Text {
                                    Layout.preferredWidth: 92
                                    text: modelData.label
                                    color: root.credentialSummary.warning ? Tokens.warningText : Tokens.textMuted
                                    font.pixelSize: Tokens.fontSizeXs
                                    elide: Text.ElideRight
                                }

                                Text {
                                    Layout.fillWidth: true
                                    text: modelData.value
                                    color: root.credentialSummary.warning ? Tokens.warningText : Tokens.textStrong
                                    font.pixelSize: Tokens.fontSizeXs
                                    font.weight: Font.Medium
                                    elide: Text.ElideRight
                                }
                            }
                        }
                    }
                }
            }

            LabeledField {
                id: createNameField
                Layout.fillWidth: true
                visible: root.createMode
                label: "Workspace name"
                placeholderText: "e.g. Skunkworks"
                enabled: !root.createOperationPending
                onAccepted: {
                    if (root.createIdentityVisible && !root.displayNameReady) {
                        displayNameField.forceFieldFocus()
                    } else {
                        root.app.submitWorkspaceCreate()
                    }
                }
            }

            ColumnLayout {
                id: identityColumn
                Layout.fillWidth: true
                visible: root.identityVisible && !root.joinRequestPrepared
                spacing: Tokens.space1

                AvatarPicker {
                    Layout.fillWidth: true
                    visible: !root.createMode
                    avatarId: root.avatarIdText
                    workspaceId: root.app ? root.app.currentWorkspaceId() : ""
                    identityId: String(chaftController.deviceId || "")
                    displayName: displayNameField.text.trim()
                    usedAvatarIds: root.app ? root.app.usedWorkspaceAvatarIds() : []
                    editable: !root.handoffOperationPending
                    onAvatarChosen: function(nextAvatarId) {
                        root.avatarIdText = nextAvatarId
                    }
                }

                LabeledField {
                    id: displayNameField
                    Layout.fillWidth: true
                    visible: root.displayNameEditorVisible
                    label: root.createMode ? "Your name" : "How teammates will see you"
                    placeholderText: "e.g. Ada Lovelace"
                    requiredField: true
                    maximumLength: 128
                    errorText: text.trim().length > 0
                        ? chaftController.deviceDisplayNameValidationError(text)
                        : ""
                    onAccepted: {
                        if (root.createMode && root.displayNameReady
                                && createNameField.text.trim().length > 0) {
                            root.app.submitWorkspaceCreate()
                        }
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.displayNameEditorVisible && !root.createMode
                    text: "You choose this name. It is not set by the person who invited you."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                RowLayout {
                    Layout.fillWidth: true
                    visible: root.joinIdentityVisible
                        && root.displayNameReady
                        && !root.displayNameEditorVisible
                    spacing: Tokens.space2

                    Text {
                        Layout.fillWidth: true
                        text: "Joining as " + displayNameField.text.trim()
                        color: Tokens.textStrong
                        font.pixelSize: Tokens.fontSizeSm
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }

                    Button {
                        text: "Change"
                        flat: true
                        onClicked: {
                            root.displayNameEditing = true
                            displayNameField.forceFieldFocus()
                        }
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: !root.createMode
                spacing: Tokens.space2

                RowLayout {
                    Layout.fillWidth: true
                    visible: root.restoreCredentialSelected
                    spacing: Tokens.space2

                    LabeledField {
                        id: recoveryPassphraseField
                        Layout.fillWidth: true
                        label: "Kit passphrase"
                        placeholderText: "Passphrase used when this kit was saved"
                        echoMode: root.recoveryPassphraseVisible ? TextInput.Normal : TextInput.Password
                        enabled: !root.handoffOperationPending
                        errorText: root.credentialImportFailureTitle.length > 0
                            && !root.credentialFileOpenFailed
                            ? root.credentialImportFailureMessage
                            : ""
                        onAccepted: root.app.submitWorkspaceJoin()
                    }

                    Button {
                        Layout.alignment: Qt.AlignBottom
                        Layout.bottomMargin: recoveryPassphraseField.errorText.length > 0 ? 18 : 0
                        text: root.recoveryPassphraseVisible ? "Hide" : "Show"
                        flat: true
                        onClicked: root.recoveryPassphraseVisible = !root.recoveryPassphraseVisible
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.restoreCredentialSelected
                    text: "This imports only the saved decryption keys. If this device is not already authorized, it needs an invite before Chaft can show or send workspace content."
                    color: Tokens.warningText
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.AlertMessage
                    Accessible.name: text
                }

                Button {
                    Layout.alignment: Qt.AlignLeft
                    visible: root.peerEndpointInputVisible
                    text: (root.connectionOptionsExpanded ? "▾ " : "▸ ")
                        + "Connection options (optional)"
                    flat: true
                    onClicked: root.connectionOptionsExpanded = !root.connectionOptionsExpanded
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    visible: root.peerEndpointInputVisible && root.connectionOptionsExpanded
                    spacing: Tokens.space1

                    LabeledField {
                        id: peerEndpointField
                        Layout.fillWidth: true
                        label: "Teammate address (optional)"
                        placeholderText: "Paste an address from your teammate"
                        onAccepted: root.app.submitWorkspaceJoin()
                    }

                    Text {
                        Layout.fillWidth: true
                        text: root.restoreCredentialSelected
                            ? "Matching history must already be on this device or come from a reachable teammate. Use a newer kit if recent content remains locked."
                            : "Chaft can save this address for this workspace and fetch history when your teammate is reachable."
                        color: Tokens.textMuted
                        font.pixelSize: Tokens.fontSizeXs
                        wrapMode: Text.WordWrap
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    visible: root.credentialImportFailureTitle.length > 0
                    implicitHeight: credentialImportFailureColumn.implicitHeight + Tokens.space3 * 2
                    radius: Tokens.radiusSm
                    color: Tokens.warningSurface
                    border.width: 1
                    border.color: Tokens.warning

                    ColumnLayout {
                        id: credentialImportFailureColumn
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Tokens.space3
                        spacing: Tokens.space1

                        Text {
                            Layout.fillWidth: true
                            text: root.credentialImportFailureTitle
                            color: Tokens.warningText
                            font.pixelSize: Tokens.fontSizeSm
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        Text {
                            Layout.fillWidth: true
                            text: root.credentialImportFailureMessage
                            color: Tokens.warningText
                            font.pixelSize: Tokens.fontSizeXs
                            wrapMode: Text.WordWrap
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.space2

                            Button {
                                visible: root.restoreMode && !root.credentialFileOpenFailed
                                text: "Re-enter passphrase"
                                onClicked: root.retryCredentialImportInput()
                            }

                            Button {
                                text: root.restoreMode ? "Open another kit" : "Open another file"
                                enabled: root.app.runtimeAccessReady && root.acceptsCredentialReplacement
                                onClicked: root.app.openWorkspaceCredentialFile()
                            }

                            Item {
                                Layout.fillWidth: true
                            }

                            Button {
                                visible: root.credentialImportFailureDetail.length > 0
                                text: "Copy support detail"
                                onClicked: root.app.copyTextToClipboard(
                                    root.credentialImportSupportText(),
                                    "support detail")
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    visible: !root.restoreMode
                        && (!root.credentialSummaryVisible
                            || root.workspaceCard !== null
                            || root.approvalInviteNeedsRequest
                            || root.secureInviteClaim)
                    implicitHeight: joinRequestColumn.implicitHeight + Tokens.space3 * 2
                    radius: Tokens.radiusSm
                    color: root.secureInviteClaim && !root.joinRequestPrepared
                        ? "transparent"
                        : Tokens.surfaceRaised
                    border.width: root.secureInviteClaim && !root.joinRequestPrepared
                        ? 0
                        : 1
                    border.color: Tokens.borderSubtle

                    WorkspaceEntryJoinRequestStep {
                        id: joinRequestColumn
                        root: root
                    }
                }

            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: root.createMode
                spacing: Tokens.space2

                Button {
                    flat: true
                    text: root.createOptionsExpanded ? "Hide workspace options" : "Workspace options"
                    checkable: true
                    checked: root.createOptionsExpanded
                    enabled: !root.createOperationPending
                    onToggled: root.createOptionsExpanded = checked
                }

                LabeledField {
                    id: createChannelField
                    Layout.fillWidth: true
                    visible: root.createOptionsExpanded
                    label: "First room"
                    placeholderText: "general"
                    enabled: !root.createOperationPending
                    onAccepted: root.app.submitWorkspaceCreate()
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.createOptionsExpanded
                    text: "Who can join"
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                ComboBox {
                    id: createAccessPolicyBox

                    Layout.fillWidth: true
                    visible: root.createOptionsExpanded
                    model: root.createAccessPolicyOptions
                    textRole: "label"
                    valueRole: "value"
                    enabled: !root.createOperationPending
                    Accessible.name: "Who can join"
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.createOptionsExpanded
                    text: String(root.createAccessPolicyOptions[
                        Math.max(0, createAccessPolicyBox.currentIndex)
                    ].description || "")
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    visible: root.createOperationError.length > 0
                    text: root.createOperationError
                    color: Tokens.warningText
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                    Accessible.role: Accessible.AlertMessage
                    Accessible.name: root.createOperationError
                }

            }
        }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 1
            color: Tokens.borderSubtle
        }

        RowLayout {
            objectName: "workspaceJoinFooter"
            visible: !root.createMode
            Layout.fillWidth: true
            Layout.topMargin: Tokens.space1
            spacing: Tokens.space2

            Item {
                Layout.fillWidth: true
            }

            Button {
                visible: !root.joinRequestPrepared
                    || (!root.preparedAccessResponseReceived
                        && (root.joinRequestPreparedAction === "send-failed"
                            || root.joinRequestPreparedAction === "save-failed"
                            || root.joinRequestCanEditDetails()))
                text: !root.joinRequestPrepared
                    ? "Cancel"
                    : ((root.joinRequestPreparedAction === "send-failed"
                        || root.joinRequestPreparedAction === "save-failed")
                        ? "Close"
                        : "Edit details")
                enabled: !chaftController.joinRequestSubmitInFlight
                    && !root.credentialImportPending
                onClicked: {
                    if (!root.joinRequestPrepared
                            || root.joinRequestPreparedAction === "send-failed"
                            || root.joinRequestPreparedAction === "save-failed") {
                        root.close()
                    } else {
                        root.editJoinRequest()
                    }
                }
            }

            EntryPrimaryButton {
                id: joinWorkspacePrimary
                objectName: root.incomingAccessRequest ? "reviewIncomingAccessRequest" : "joinWorkspacePrimary"
                visible: root.incomingAccessRequest ? (root.canReviewIncomingAccessRequest || entryLogic.canSwitchToRequestWorkspace)
                    : !root.requestAccessContext || root.workspaceCardAllowsRequests
                        || root.joinResponseRecoveryVisible
                text: root.incomingAccessRequest ? (entryLogic.canSwitchToRequestWorkspace ? "Switch workspace" : "Review request")
                    : root.joinResponseRecoveryVisible ? root.joinResponseRecoveryAction
                    : root.credentialImportPending
                    ? (root.keyKitMode
                        ? "Importing keys..."
                        : "Joining...")
                    : (root.requestAccessContext
                        ? (chaftController.joinRequestSubmitInFlight
                            ? (root.secureInviteClaim ? "Joining..." : "Sending...")
                            : (root.secureInviteClaim ? "Join workspace" : "Request access"))
                        : (root.joinRequestPrepared
                            ? entryLogic.preparedAccessActionLabel()
                            : (root.keyKitMode
                                ? "Import keys"
                                : "Join workspace")))
                enabled: root.incomingAccessRequest ? (root.canReviewIncomingAccessRequest || entryLogic.canSwitchToRequestWorkspace)
                    : root.joinResponseRecoveryVisible
                    ? (!root.handoffOperationPending && !chaftController.keyTransferInFlight
                        && (entryLogic.outgoingAccessResponseBlocksJoin || root.app.runtimeAccessReady))
                    : root.requestAccessContext
                    ? (root.app.runtimeAccessReady
                        && root.displayNameReady
                        && !chaftController.keyTransferInFlight
                        && !chaftController.joinRequestSubmitInFlight)
                    : (root.joinRequestPrepared
                        ? (root.joinRequestPreparedAction !== "sending"
                            && root.app.runtimeAccessReady
                            && !chaftController.keyTransferInFlight
                            && !chaftController.joinRequestSubmitInFlight)
                        : (root.app.runtimeAccessReady
                            && !root.credentialImportPending
                            && (!root.joinIdentityVisible || root.displayNameReady)
                            && root.app.credentialCanSubmit(
                                credentialsArea.text,
                                recoveryPassphraseField.text)))
                onClicked: {
                    if (root.incomingAccessRequest) {
                        entryLogic.reviewIncomingAccessRequest()
                    } else if (root.requestAccessContext) {
                        root.startWorkspaceAccess()
                    } else if (root.joinRequestPrepared) {
                        if (root.preparedAccessResponseReceived
                                || root.joinRequestPreparedAction === "sent"
                                || root.joinRequestPreparedAction === "copied"
                                || root.joinRequestPreparedAction === "save") {
                            root.finishPreparedJoinRequest()
                        } else if (root.joinRequestPreparedAction === "save-failed") {
                            root.savePreparedJoinRequest()
                        } else if (root.joinRequestPreparedAction === "send-failed"
                                || root.joinRequestPreparedAction === "storage-failed" || root.joinRequestCanSendDirect()) {
                            root.sendPreparedJoinRequest()
                        } else {
                            root.copyPreparedJoinRequest()
                        }
                    } else {
                        root.app.submitWorkspaceJoin()
                    }
                }
            }
        }

        RowLayout {
            objectName: "workspaceCreateFooter"
            visible: root.createMode
            Layout.fillWidth: true
            Layout.topMargin: Tokens.space1
            spacing: Tokens.space2

            Item {
                Layout.fillWidth: true
            }

            Button {
                text: "Cancel"
                enabled: !root.createOperationPending
                onClicked: root.close()
            }

            EntryPrimaryButton {
                text: root.createOperationPending
                    ? "Creating..."
                    : "Create workspace"
                enabled: !root.createOperationPending
                    && root.app.runtimeAccessReady
                    && createNameField.text.trim().length > 0
                    && (!root.createIdentityVisible || root.displayNameReady)
                onClicked: root.app.submitWorkspaceCreate()
            }
        }
    }

    onOpened: {
        if (!AvatarCatalog.isValid(root.avatarIdText)) {
            var savedAvatarId = root.app
                ? root.app.avatarIdForDevice(
                    String(chaftController.deviceId || ""))
                : ""
            if (!AvatarCatalog.isValid(savedAvatarId) && root.app) {
                savedAvatarId = AvatarCatalog.deterministicAvatarId(
                    root.app.currentWorkspaceId(),
                    String(chaftController.deviceId || ""))
            }
            root.avatarIdText = AvatarCatalog.isValid(savedAvatarId)
                ? savedAvatarId
                : AvatarCatalog.shuffledAvatarId(
                    "", root.app ? root.app.usedWorkspaceAvatarIds() : [])
        }
        if (displayNameField.text.trim().length === 0) {
            displayNameField.text = root.app.localDeviceDisplayName()
        }
        root.focusInitialField()
    }

    onCredentialSummaryVisibleChanged: {
        root.synchronizeCredentialMode()
        if (root.credentialSummaryVisible
                && !root.joinResponseRecoveryVisible
                && root.joinIdentityVisible
                && !root.displayNameReady) {
            root.displayNameEditing = true
            Qt.callLater(function() {
                if (root.visible && root.displayNameEditorVisible
                        && !createModeSegment.activeFocus && !joinModeSegment.activeFocus) {
                    displayNameField.forceFieldFocus()
                }
            })
        }
    }
    onCredentialIsRecoveryBundleChanged: root.synchronizeCredentialMode()

    onClosed: {
        entryLogic.releaseTrackedJoinRequest()
        root.stagedJoinRequestId = ""
        root.credentialSelectionRevision += 1
        root.resetForm()
    }
}
