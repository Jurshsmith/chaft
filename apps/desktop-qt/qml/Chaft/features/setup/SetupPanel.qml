import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Chaft

ScrollView {
    id: setupScroll

    // The App root window. Set by App.qml at the single instantiation site.
    property var app
    property string category: "profile"
    signal categoryRequested(string categoryId)

    readonly property var darkThemes: Themes.catalog.filter(function (theme) {
        return theme.dark === true
    })
    readonly property var lightThemes: Themes.catalog.filter(function (theme) {
        return theme.dark !== true
    })
    readonly property var standardInviteExpiryOptions: [
        { label: "1 day", days: 1 },
        { label: "3 days", days: 3 },
        { label: "7 days", days: 7 },
        { label: "30 days", days: 30 },
        { label: "Never", days: 0 }
    ]
    readonly property var primaryWorkspaceAccessPolicyOptions: [
        { label: "Invite only", value: "invite_only" },
        { label: "People can request access", value: "request_access" }
    ]
    property string loadedJoinRequestText: ""
    property string accessRequestImportError: ""
    property string pendingJoinRequestFileText: ""
    property string pendingReplacementInviteId: ""
    property string pendingReplacementInviteDeviceId: ""
    property string pendingReplacementInviteRole: "member"
    property string pendingReplacementInviteDisplayName: ""
    property string pendingReplacementInviteRequestId: ""
    property string pendingReplacementInviteApprovalPolicy: "preapproved"
    property int pendingReplacementInviteMaxClaims: 1
    property bool pendingReplacementInviteClaimable: false
    property bool pendingReplacementInviteWaitingForClose: false
    property bool updatingInviteDeviceField: false
    property bool approvalInviteModeEnabled: false
    property string peopleAccessTab: "members"
    property bool inviteComposerVisible: false
    property bool inviteReadyDismissed: false
    property bool secureAccessReadyDismissed: false
    property bool manualInviteClaimPending: false
    property string manualInviteClaimError: ""
    property bool secureResponseDiscardPending: false
    property var reviewAccessRequest: ({})
    property bool showRequestHistory: false
    property bool showInviteHistory: false
    property bool advancedAccessToolsOpen: false
    property bool addAnotherDeviceGuideVisible: false
    property bool addAnotherDeviceOpenSaveWhenReady: false
    property double messageKeyBackupPreparedAtMs: 0
    property string messageKeyBackupError: ""
    property string autoLoadedKeyTransferText: ""
    property string profileSaveError: ""
    property string profileDraftWorkspaceId: ""
    property string profileDraftAvatarId: ""
    property string profileSavedAvatarId: ""
    property var profileWorkspaceDrafts: ({})
    property var profileSaveAttempt: null
    property string profileSaveStatus: ""
    readonly property bool profileSavePending: profileSaveAttempt !== null
        && profileSaveAttempt.workspaceId === profileDraftWorkspaceId
    readonly property string standardAccessUpdateProtocol: "openmls/key-package"
    readonly property int decryptionKitPassphraseMinimumLength: 12

    onAdvancedAccessToolsOpenChanged: {
        if (!setupScroll.advancedAccessToolsOpen) {
            setupScroll.clearRecoveryPassphraseDrafts()
        }
    }

    onAddAnotherDeviceGuideVisibleChanged: {
        if (!setupScroll.addAnotherDeviceGuideVisible) {
            addDeviceRecoveryPassphraseField.text = ""
            addDeviceRecoveryPassphraseConfirmationField.text = ""
            setupScroll.addAnotherDeviceOpenSaveWhenReady = false
            setupScroll.messageKeyBackupError = ""
        }
    }

    onCategoryChanged: Qt.callLater(function() {
        if (setupScroll.contentItem !== null) {
            setupScroll.contentItem.contentY = 0
        }
    })

    property alias setupColumn: setupColumn
    property alias joinRequestDialog: joinRequestDialog
    property alias pasteJoinRequestDialog: pasteJoinRequestDialog
    property alias keyPackageDialog: keyPackageDialog
    property alias invitePeopleDialog: invitePeopleDialog
    property alias reviewAccessRequestDialog: reviewAccessRequestDialog
    property alias saveTrackedJoinRequestDialog: saveTrackedJoinRequestDialog
    property alias identityProfileSection: profilePrefsPage.identityProfileSection
    property alias displayNameField: profilePrefsPage.displayNameField
    property alias profileAvatarPicker: profilePrefsPage.profileAvatarPicker
    property alias peopleAccessSection: peopleAccessPage
    property alias accessRequestsColumn: peopleAccessPage.accessRequestsColumn
    property alias accessRequestsPanel: peopleAccessPage.accessRequestsPanel
    property alias accessRequestsRepeater: peopleAccessPage.accessRequestsRepeater
    property alias inviteHistoryPanel: peopleAccessPage.inviteHistoryPanel
    property alias inviteReadyPanel: peopleAccessPage.inviteReadyPanel
    property alias advancedAccessSection: devicesKeysPage
    property alias addAnotherDeviceRecoveryPanel: devicesKeysPage.addAnotherDeviceRecoveryPanel
    property alias addDeviceRecoveryPassphraseConfirmationField: devicesKeysPage.addDeviceRecoveryPassphraseConfirmationField
    property alias addDeviceRecoveryPassphraseField: devicesKeysPage.addDeviceRecoveryPassphraseField
    property alias recoveryPassphraseConfirmationField: devicesKeysPage.recoveryPassphraseConfirmationField
    property alias recoveryPassphraseField: devicesKeysPage.recoveryPassphraseField
    property alias workspaceKeyField: devicesKeysPage.workspaceKeyField
    property alias hostingBackupSection: backupSafetyPage.hostingBackupSection
    property alias securityToolsSection: backupSafetyPage.securityToolsSection

    SetupPanelLogic {
        id: panelLogic
        setupScroll: setupScroll
    }

    SetupAccessLogic {
        id: accessLogic
        setupScroll: setupScroll
    }

    function requestCategory(categoryId) { return panelLogic.requestCategory(categoryId) }
    function startAddAnotherDeviceFlow() { return panelLogic.startAddAnotherDeviceFlow() }
    function createAddAnotherDeviceRecoveryKit() { return panelLogic.createAddAnotherDeviceRecoveryKit() }
    function clearRecoveryPassphraseDrafts() { return panelLogic.clearRecoveryPassphraseDrafts() }
    function localPersonDeviceLink() { return panelLogic.localPersonDeviceLink() }
    function localProfileName() { return panelLogic.localProfileName() }
    function localProfileStatusText() { return panelLogic.localProfileStatusText() }
    function localProfileAvatarId() { return panelLogic.localProfileAvatarId() }
    function profileDraftDirty() { return panelLogic.profileDraftDirty() }
    function openProfileAvatarPicker() { return panelLogic.openProfileAvatarPicker() }
    function syncDisplayNameDraft(force) { return panelLogic.syncDisplayNameDraft(force) }
    function saveDisplayNameDraft() { return panelLogic.saveDisplayNameDraft() }
    function localDeviceLinkStatusText() { return panelLogic.localDeviceLinkStatusText() }
    function workspaceAccessPolicyIndex(policy) { return panelLogic.workspaceAccessPolicyIndex(policy) }
    function workspaceAccessPolicyOptionsForPolicy(policy) { return panelLogic.workspaceAccessPolicyOptionsForPolicy(policy) }
    function updateWorkspaceAccessPolicy(policy) { return panelLogic.updateWorkspaceAccessPolicy(policy) }
    function workspaceAccessPolicy() { return panelLogic.workspaceAccessPolicy() }
    function workspacePolicyEncouragesRequests() { return panelLogic.workspacePolicyEncouragesRequests() }
    function canShareWorkspaceCard() { return panelLogic.canShareWorkspaceCard() }
    function workspaceCardUnavailableReason() { return panelLogic.workspaceCardUnavailableReason() }
    function copyRequestOnlyInvite() { return panelLogic.copyRequestOnlyInvite() }
    function saveRequestOnlyInvite() { return panelLogic.saveRequestOnlyInvite() }
    function peopleAccessPolicyHintText() { return panelLogic.peopleAccessPolicyHintText() }
    function createInviteActionLabel() { return panelLogic.createInviteActionLabel() }
    function inviteRoleOptions() { return panelLogic.inviteRoleOptions() }
    function applyThemeChoice(themeId) { return panelLogic.applyThemeChoice(themeId) }
    function keyTransferObject() { return panelLogic.keyTransferObject() }
    function keyTransferIsInvitePackage() { return panelLogic.keyTransferIsInvitePackage() }
    function invitePackageObject() { return panelLogic.invitePackageObject() }
    function invitePackageIsClaimable() { return panelLogic.invitePackageIsClaimable() }
    function workspaceInviteUsesClaims(invite) { return panelLogic.workspaceInviteUsesClaims(invite) }
    function workspaceInviteMaxClaims(invite) { return panelLogic.workspaceInviteMaxClaims(invite) }
    function workspaceInviteClaimAvailabilityLabel(invite) { return panelLogic.workspaceInviteClaimAvailabilityLabel(invite) }
    function invitePackageClaimLimitLabel() { return panelLogic.invitePackageClaimLimitLabel() }
    function invitePackageId() { return panelLogic.invitePackageId() }
    function invitePackageRequestId() { return panelLogic.invitePackageRequestId() }
    function invitePackageRecipientLabel() { return panelLogic.invitePackageRecipientLabel() }
    function invitePackageRoleLabel() { return panelLogic.invitePackageRoleLabel() }
    function inviteExpiryDays() { return panelLogic.inviteExpiryDays() }
    function inviteExpiryChoiceLabel() { return panelLogic.inviteExpiryChoiceLabel() }
    function invitePackageExpiryLabel() { return panelLogic.invitePackageExpiryLabel() }
    function invitePackageApprovalLabel() { return panelLogic.invitePackageApprovalLabel() }
    function invitePackageRequiresApproval() { return panelLogic.invitePackageRequiresApproval() }
    function invitePackageReadySummaryText() { return panelLogic.invitePackageReadySummaryText() }
    function inviteAccessModeText() { return panelLogic.inviteAccessModeText() }
    function invitePackagePeerEndpoint() { return panelLogic.invitePackagePeerEndpoint() }
    function invitePackageHasSyncSource() { return panelLogic.invitePackageHasSyncSource() }
    function invitePackageSyncExpectationLabel() { return panelLogic.invitePackageSyncExpectationLabel() }
    function invitePackageSyncExpectationMessage() { return panelLogic.invitePackageSyncExpectationMessage() }
    function keyTransferIsJoinRequest() { return panelLogic.keyTransferIsJoinRequest() }
    function keyTransferIsInviteResponse() { return panelLogic.keyTransferIsInviteResponse() }
    function hasUnreturnedInviteResponse() { return panelLogic.hasUnreturnedInviteResponse() }
    function unreturnedInviteResponseReason() { return panelLogic.unreturnedInviteResponseReason() }
    function discardSecureInviteResponse() { return panelLogic.discardSecureInviteResponse() }
    function confirmDiscardSecureInviteResponse() { return panelLogic.confirmDiscardSecureInviteResponse() }
    function keyTransferIsWorkspaceCard() { return panelLogic.keyTransferIsWorkspaceCard() }
    function keyTransferIsWorkspaceKey() { return panelLogic.keyTransferIsWorkspaceKey() }
    function keyTransferIsAccessFile() { return panelLogic.keyTransferIsAccessFile() }
    function keyTransferIsRecoveryBundle() { return panelLogic.keyTransferIsRecoveryBundle() }
    function keyTransferRecoveryBundleObject() { return panelLogic.keyTransferRecoveryBundleObject() }
    function keyTransferIsCurrentWorkspaceRecoveryBundle() { return panelLogic.keyTransferIsCurrentWorkspaceRecoveryBundle() }
    function keyTransferCopyLabel() { return panelLogic.keyTransferCopyLabel() }
    function keyTransferDisplayLabel() { return panelLogic.keyTransferDisplayLabel() }
    function joinRequestObjectFromText(text) { return panelLogic.joinRequestObjectFromText(text) }
    function joinRequestIsSecureClaim(request) { return panelLogic.joinRequestIsSecureClaim(request) }
    function loadedJoinRequestIsSecureClaim() { return panelLogic.loadedJoinRequestIsSecureClaim() }
    function secureClaimTargetsThisDevice(request) { return panelLogic.secureClaimTargetsThisDevice(request) }
    function secureClaimCanBeAccepted(request) { return panelLogic.secureClaimCanBeAccepted(request) }
    function secureClaimInvite(request) { return panelLogic.secureClaimInvite(request) }
    function secureClaimAccessLabel(request) { return panelLogic.secureClaimAccessLabel(request) }
    function secureClaimExpiryLabel(request) { return panelLogic.secureClaimExpiryLabel(request) }
    function secureClaimIsKnownExpired(request) { return panelLogic.secureClaimIsKnownExpired(request) }
    function secureClaimIssuerLabel(request) { return panelLogic.secureClaimIssuerLabel(request) }
    function loadedJoinRequestObject() { return panelLogic.loadedJoinRequestObject() }
    function loadedJoinRequestLabel() { return panelLogic.loadedJoinRequestLabel() }
    function loadedJoinRequestDeviceLabel() { return panelLogic.loadedJoinRequestDeviceLabel() }
    function loadedJoinRequestNote() { return panelLogic.loadedJoinRequestNote() }
    function loadedJoinRequestId() { return panelLogic.loadedJoinRequestId() }
    function joinRequestId(request) { return panelLogic.joinRequestId(request) }
    function joinRequestDeviceId(request) { return panelLogic.joinRequestDeviceId(request) }
    function shortDeviceCode(deviceId) { return panelLogic.shortDeviceCode(deviceId) }
    function joinRequestDisplayName(request) { return panelLogic.joinRequestDisplayName(request) }
    function joinRequestNoteText(request) { return panelLogic.joinRequestNoteText(request) }
    function joinRequestCompactContextLabel(request) { return panelLogic.joinRequestCompactContextLabel(request) }
    function joinRequestNoteSummary(request) { return panelLogic.joinRequestNoteSummary(request) }
    function joinRequestWorkspaceId(request) { return panelLogic.joinRequestWorkspaceId(request) }
    function joinRequestWorkspaceName(request) { return panelLogic.joinRequestWorkspaceName(request) }
    function joinRequestWorkspaceLabel(request) { return panelLogic.joinRequestWorkspaceLabel(request) }
    function joinRequestSourceLabel(request) { return panelLogic.joinRequestSourceLabel(request) }
    function joinRequestTargetsCurrentWorkspace(request) { return panelLogic.joinRequestTargetsCurrentWorkspace(request) }
    function joinRequestLabel(request) { return panelLogic.joinRequestLabel(request) }
    function joinRequestStatusLabel(status) { return panelLogic.joinRequestStatusLabel(status) }
    function joinRequestResolvedByLabel(request) { return panelLogic.joinRequestResolvedByLabel(request) }
    function joinRequestStatusDetail(request) { return panelLogic.joinRequestStatusDetail(request) }
    function joinRequestNextActionText(request) { return panelLogic.joinRequestNextActionText(request) }
    function joinRequestReceiptLabel(request) { return panelLogic.joinRequestReceiptLabel(request) }
    function workspaceInviteLabel(invite) { return accessLogic.workspaceInviteLabel(invite) }
    function workspaceInviteTrackingLabel(invite) { return accessLogic.workspaceInviteTrackingLabel(invite) }
    function workspaceInviteAccessLabel(invite) { return accessLogic.workspaceInviteAccessLabel(invite) }
    function workspaceInviteExpirySummary(invite) { return accessLogic.workspaceInviteExpirySummary(invite) }
    function workspaceInviteStatus(invite) { return accessLogic.workspaceInviteStatus(invite) }
    function workspaceInviteRequiresApproval(invite) { return accessLogic.workspaceInviteRequiresApproval(invite) }
    function workspaceInviteStatusLabel(invite) { return accessLogic.workspaceInviteStatusLabel(invite) }
    function workspaceInviteStatusDetail(invite) { return accessLogic.workspaceInviteStatusDetail(invite) }
    function workspaceInviteNextActionText(invite) { return accessLogic.workspaceInviteNextActionText(invite) }
    function joinRequestInviteRecoveryLabel(request) { return accessLogic.joinRequestInviteRecoveryLabel(request) }
    function workspaceInviteRecoveryLabel(invite) { return accessLogic.workspaceInviteRecoveryLabel(invite) }
    function canShareCurrentWorkspaceInvite(invite) { return accessLogic.canShareCurrentWorkspaceInvite(invite) }
    function stageWorkspaceInviteForSharing(invite) { return accessLogic.stageWorkspaceInviteForSharing(invite) }
    function copyCurrentWorkspaceInvite(invite) { return accessLogic.copyCurrentWorkspaceInvite(invite) }
    function saveCurrentWorkspaceInvite(invite) { return accessLogic.saveCurrentWorkspaceInvite(invite) }
    function workspaceInviteById(inviteId) { return accessLogic.workspaceInviteById(inviteId) }
    function canShareCurrentInviteForJoinRequest(request) { return accessLogic.canShareCurrentInviteForJoinRequest(request) }
    function copyCurrentInviteForJoinRequest(request) { return accessLogic.copyCurrentInviteForJoinRequest(request) }
    function saveCurrentInviteForJoinRequest(request) { return accessLogic.saveCurrentInviteForJoinRequest(request) }
    function workspaceInviteForJoinRequest(request) { return accessLogic.workspaceInviteForJoinRequest(request) }
    function canCreateReplacementInviteForJoinRequest(request) { return accessLogic.canCreateReplacementInviteForJoinRequest(request) }
    function replacementInviteForJoinRequestUnavailableReason(request) { return accessLogic.replacementInviteForJoinRequestUnavailableReason(request) }
    function hasLostInviteForJoinRequest(request) { return accessLogic.hasLostInviteForJoinRequest(request) }
    function canReplaceLostInviteForJoinRequest(request) { return accessLogic.canReplaceLostInviteForJoinRequest(request) }
    function replaceLostInviteForJoinRequestUnavailableReason(request) { return accessLogic.replaceLostInviteForJoinRequestUnavailableReason(request) }
    function confirmReplaceLostInviteForJoinRequest(request) { return accessLogic.confirmReplaceLostInviteForJoinRequest(request) }
    function createReplacementInviteForJoinRequest(request) { return accessLogic.createReplacementInviteForJoinRequest(request) }
    function canCreateReplacementWorkspaceInvite(invite) { return accessLogic.canCreateReplacementWorkspaceInvite(invite) }
    function replacementWorkspaceInviteUnavailableReason(invite) { return accessLogic.replacementWorkspaceInviteUnavailableReason(invite) }
    function createWorkspaceInviteWithPolicy(deviceId, role, displayName, expiresAt, approvalPolicy, requestId) { return accessLogic.createWorkspaceInviteWithPolicy(deviceId, role, displayName, expiresAt, approvalPolicy, requestId) }
    function createReplacementWorkspaceInvite(invite) { return accessLogic.createReplacementWorkspaceInvite(invite) }
    function canReplaceLostWorkspaceInvite(invite) { return accessLogic.canReplaceLostWorkspaceInvite(invite) }
    function replaceLostWorkspaceInviteUnavailableReason(invite) { return accessLogic.replaceLostWorkspaceInviteUnavailableReason(invite) }
    function clearPendingWorkspaceInviteReplacement() { return accessLogic.clearPendingWorkspaceInviteReplacement() }
    function rememberPendingWorkspaceInviteReplacement(invite) { return accessLogic.rememberPendingWorkspaceInviteReplacement(invite) }
    function confirmReplaceLostWorkspaceInvite(invite) { return accessLogic.confirmReplaceLostWorkspaceInvite(invite) }
    function startPendingWorkspaceInviteReplacement(inviteId) { return accessLogic.startPendingWorkspaceInviteReplacement(inviteId) }
    function maybeCompletePendingWorkspaceInviteReplacement() { return accessLogic.maybeCompletePendingWorkspaceInviteReplacement() }
    function canRevokeWorkspaceInvite(invite) { return accessLogic.canRevokeWorkspaceInvite(invite) }
    function revokeWorkspaceInviteUnavailableReason(invite) { return accessLogic.revokeWorkspaceInviteUnavailableReason(invite) }
    function confirmRevokeWorkspaceInvite(invite) { return accessLogic.confirmRevokeWorkspaceInvite(invite) }
    function joinRequestAlreadyTracked(request) { return accessLogic.joinRequestAlreadyTracked(request) }
    function trackLoadedJoinRequest() { return accessLogic.trackLoadedJoinRequest() }
    function acceptLoadedWorkspaceInviteClaim() { return accessLogic.acceptLoadedWorkspaceInviteClaim() }
    function joinRequestPayloadObject(request) { return accessLogic.joinRequestPayloadObject(request) }
    function joinRequestArtifactObject(request) { return accessLogic.joinRequestArtifactObject(request) }
    function joinRequestArtifactText(request) { return accessLogic.joinRequestArtifactText(request) }
    function canShareJoinRequest(request) { return accessLogic.canShareJoinRequest(request) }
    function shareJoinRequestUnavailableReason(request) { return accessLogic.shareJoinRequestUnavailableReason(request) }
    function copyJoinRequest(request) { return accessLogic.copyJoinRequest(request) }
    function saveJoinRequest(request) { return accessLogic.saveJoinRequest(request) }
    function focusInviteForm() { return accessLogic.focusInviteForm() }
    function openPeopleAccessSection() { return accessLogic.openPeopleAccessSection() }
    function openAccessRequestsSection() { return accessLogic.openAccessRequestsSection() }
    function openInvitationsSection() { return accessLogic.openInvitationsSection() }
    function loadJoinRequestForInvite(request) { return accessLogic.loadJoinRequestForInvite(request) }
    function canApproveJoinRequest(request) { return accessLogic.canApproveJoinRequest(request) }
    function approveJoinRequestUnavailableReason(request) { return accessLogic.approveJoinRequestUnavailableReason(request) }
    function openJoinRequestReview(request) { return accessLogic.openJoinRequestReview(request) }
    function openFirstWaitingJoinRequestReview() { return accessLogic.openFirstWaitingJoinRequestReview() }
    function approveJoinRequestWithOptions(request, role, expiryDays) { return accessLogic.approveJoinRequestWithOptions(request, role, expiryDays) }
    function waitingJoinRequests() { return accessLogic.waitingJoinRequests() }
    function resolvedJoinRequests() { return accessLogic.resolvedJoinRequests() }
    function activeWorkspaceInvites() { return accessLogic.activeWorkspaceInvites() }
    function resolvedWorkspaceInvites() { return accessLogic.resolvedWorkspaceInvites() }
    function canResolveJoinRequest(request) { return accessLogic.canResolveJoinRequest(request) }
    function resolveJoinRequestUnavailableReason(request) { return accessLogic.resolveJoinRequestUnavailableReason(request) }
    function confirmDeclineJoinRequest(request) { return accessLogic.confirmDeclineJoinRequest(request) }
    function confirmRevokeJoinRequest(request) { return accessLogic.confirmRevokeJoinRequest(request) }
    function loadedJoinRequestFieldLabel(request) { return accessLogic.loadedJoinRequestFieldLabel(request) }
    function applyJoinRequestText(text) { return accessLogic.applyJoinRequestText(text) }
    function applyJoinRequestFileText(text) { return accessLogic.applyJoinRequestFileText(text) }
    function inviteDeviceCodeFromText(text) { return accessLogic.inviteDeviceCodeFromText(text) }
    function inviteDisplayNameFromText(text) { return accessLogic.inviteDisplayNameFromText(text) }
    function approvalInviteModeAvailable() { return accessLogic.approvalInviteModeAvailable() }
    function approvalInviteMode() { return accessLogic.approvalInviteMode() }
    function canCreateWorkspaceInvite() { return accessLogic.canCreateWorkspaceInvite() }
    function inviteCreateUnavailableReason() { return accessLogic.inviteCreateUnavailableReason() }
    function loadedJoinRequestStatusText() { return accessLogic.loadedJoinRequestStatusText() }
    function smokeAccessRequestTargetY(rowIndex) { return accessLogic.smokeAccessRequestTargetY(rowIndex) }

    clip: true
    contentWidth: availableWidth
    contentHeight: setupColumn.implicitHeight
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
    ScrollBar.vertical.policy: ScrollBar.AsNeeded

    Timer {
        id: smokeSetupInviteScrollTimer
        interval: 350
        repeat: false
        onTriggered: {
            var state = String(chaftController.smokeUiState || "")
            var handledState = state === "setup-invite"
                || state === "setup-approval-invite"
                || state === "setup-invite-lost"
                || state === "setup-identity"
                || state === "setup-add-device"
                || state === "setup-access-updates"
                || state === "setup-request"
                || state === "setup-request-approved"
                || state === "setup-request-lost"
                || state === "setup-request-reinvite"
                || state === "setup-security"
                || state === "setup-backup"
            if (!handledState || setupScroll.contentItem === null) {
                return
            }
            if (state === "setup-add-device") {
                addDeviceRecoveryPassphraseField.text = "visual smoke key kit"
                addDeviceRecoveryPassphraseConfirmationField.text =
                    addDeviceRecoveryPassphraseField.text
                setupScroll.startAddAnotherDeviceFlow()
                return
            }
            if (state === "setup-access-updates") {
                advancedAccessSection.expanded = true
                setupScroll.advancedAccessToolsOpen = true
            } else if (state === "setup-security") {
                securityToolsSection.expanded = true
            } else if (state === "setup-backup") {
                hostingBackupSection.expanded = true
                chaftController.addBackupPeerEndpoint("127.0.0.1:44944")
            } else {
                peopleAccessSection.expanded = true
            }
            if (state === "setup-request") {
                setupScroll.applyJoinRequestText(JSON.stringify({
                    kind: "chaft.workspace-join-request.v1",
                    schemaVersion: 1,
                    deviceId: "dev_visual_smoke_joiner",
                    displayName: "Sam Rivera",
                    note: "Joining the product team workspace",
                    sourceType: "workspace_card",
                    sourceDisplayName: "Mira Chen",
                    createdAt: new Date().toISOString()
                }, null, 2))
            }
            Qt.callLater(function() {
                var targetY = state === "setup-security"
                    ? securityToolsSection.y - Tokens.space2
                    : peopleAccessSection.y - Tokens.space2
                if (state === "setup-access-updates") {
                    targetY = advancedAccessSection.y - Tokens.space2
                }
                if (state === "setup-backup") {
                    targetY = hostingBackupSection.y - Tokens.space2
                }
                if (state === "setup-identity") {
                    targetY = identityProfileSection.y - Tokens.space2
                } else if (state === "setup-approval-invite" && inviteReadyPanel.visible) {
                    targetY = peopleAccessSection.y + inviteReadyPanel.y - Tokens.space2
                } else if ((state === "setup-invite" || state === "setup-invite-lost")
                        && inviteHistoryPanel.visible) {
                    targetY = peopleAccessSection.y + inviteHistoryPanel.y - Tokens.space2
                } else if (state === "setup-invite" && inviteReadyPanel.visible) {
                    targetY = peopleAccessSection.y + inviteReadyPanel.y - Tokens.space2
                } else if ((state === "setup-request-lost"
                        || state === "setup-request-reinvite")
                        && accessRequestsPanel.visible) {
                    targetY = setupScroll.smokeAccessRequestTargetY(1)
                } else if ((state === "setup-request" || state === "setup-request-approved")
                        && accessRequestsPanel.visible) {
                    targetY = setupScroll.smokeAccessRequestTargetY(0)
                }
                setupScroll.contentItem.contentY = Math.max(0, targetY)
            })
        }
    }

    Component.onCompleted: {
        var state = String(chaftController.smokeUiState || "")
        if (state === "setup-request"
                || state === "setup-identity"
                || state === "setup-add-device"
                || state === "setup-request-approved"
                || state === "setup-request-lost"
                || state === "setup-request-reinvite"
                || state === "setup-approval-invite"
                || state === "setup-invite-lost"
                || state === "setup-access-updates"
                || state === "setup-security"
                || state === "setup-backup") {
            smokeSetupInviteScrollTimer.restart()
        }
    }

    Connections {
        target: chaftController
        function onDeviceProfileUpdateFinished(workspaceId, displayName, success, message) {
            panelLogic.finishDisplayNameSave(workspaceId, displayName, success, message)
        }
        function onRuntimeUnlockChanged() {
            if (!chaftController.runtimeUnlocked) {
                workspaceKeyField.text = ""
                setupScroll.autoLoadedKeyTransferText = ""
                recoveryPassphraseField.text = ""
                recoveryPassphraseConfirmationField.text = ""
                addDeviceRecoveryPassphraseField.text = ""
                addDeviceRecoveryPassphraseConfirmationField.text = ""
                setupScroll.addAnotherDeviceOpenSaveWhenReady = false
                setupScroll.manualInviteClaimPending = false
                setupScroll.manualInviteClaimError = ""
                setupScroll.secureResponseDiscardPending = false
            }
        }
        function onKeyTransferJsonChanged() {
            var transferText = String(chaftController.keyTransferJson || "")
            setupScroll.messageKeyBackupPreparedAtMs =
                setupScroll.keyTransferIsRecoveryBundle() ? Date.now() : 0
            if (transferText.length > 0) {
                workspaceKeyField.text = transferText
                setupScroll.autoLoadedKeyTransferText = transferText
            } else {
                if (String(workspaceKeyField.text || "").trim()
                        === setupScroll.autoLoadedKeyTransferText.trim()) {
                    workspaceKeyField.text = ""
                }
                setupScroll.autoLoadedKeyTransferText = ""
            }
            if (setupScroll.addAnotherDeviceOpenSaveWhenReady
                    && setupScroll.keyTransferIsCurrentWorkspaceRecoveryBundle()) {
                setupScroll.addAnotherDeviceOpenSaveWhenReady = false
                setupScroll.app.openSaveKeyTransferDialog(
                    "recovery key backup")
            } else if (setupScroll.addAnotherDeviceOpenSaveWhenReady
                    && setupScroll.keyTransferIsRecoveryBundle()) {
                setupScroll.addAnotherDeviceOpenSaveWhenReady = false
            }
            if (setupScroll.keyTransferIsInvitePackage()
                    && !(setupScroll.peopleAccessTab === "requests"
                        && setupScroll.waitingJoinRequests().length > 0)) {
                setupScroll.peopleAccessTab = "invites"
                setupScroll.inviteReadyDismissed = false
                smokeSetupInviteScrollTimer.restart()
            } else if (setupScroll.keyTransferIsInviteResponse()) {
                setupScroll.peopleAccessTab = "requests"
                setupScroll.secureAccessReadyDismissed = false
            }
        }
        function onKeyTransferInFlightChanged() {
            if (chaftController.keyTransferInFlight
                    || !setupScroll.addAnotherDeviceOpenSaveWhenReady) {
                return
            }
            Qt.callLater(function() {
                if (!chaftController.keyTransferInFlight
                        && setupScroll.addAnotherDeviceOpenSaveWhenReady) {
                    setupScroll.addAnotherDeviceOpenSaveWhenReady = false
                    setupScroll.messageKeyBackupError = String(chaftController.syncStatus
                        || "Could not prepare the message key backup. Try again.")
                }
            })
        }
        function onWorkspaceInviteClaimFinished(success, message) {
            setupScroll.manualInviteClaimPending = false
            if (!success) {
                setupScroll.manualInviteClaimError = String(
                    message || "Could not approve this join request.")
                return
            }
            setupScroll.manualInviteClaimError = ""
            setupScroll.loadedJoinRequestText = ""
            setupScroll.updatingInviteDeviceField = false
            setupScroll.peopleAccessTab = "requests"
            setupScroll.secureAccessReadyDismissed = false
        }
        function onJoinResponseInboxEntryAcknowledged(success, message) {
            if (!setupScroll.secureResponseDiscardPending) {
                return
            }
            setupScroll.secureResponseDiscardPending = false
            if (!success) {
                setupScroll.manualInviteClaimError = String(
                    message || "Could not clear the received response. Try again.")
                return
            }
            setupScroll.manualInviteClaimError = ""
            setupScroll.secureAccessReadyDismissed = true
        }
        function onWorkspaceSnapshotChanged() {
            setupScroll.syncDisplayNameDraft(false)
            setupScroll.maybeCompletePendingWorkspaceInviteReplacement()
            var state = String(chaftController.smokeUiState || "")
            if (state === "setup-invite"
                    || state === "setup-approval-invite"
                    || state === "setup-invite-lost") {
                Qt.callLater(function() {
                    if (setupScroll.app && setupScroll.app.invites.length > 0) {
                        smokeSetupInviteScrollTimer.restart()
                    }
                })
            }
        }
        function onDeviceIdChanged() {
            setupScroll.syncDisplayNameDraft(false)
        }
    }

    FileDialog {
        id: keyPackageDialog
        property string pendingProtocol: "openmls/key-package"
        title: "Share access file"
        fileMode: FileDialog.OpenFile
        onAccepted: {
            var filePath = app.localPathFromUrl(selectedFile)
            chaftController.publishDeviceKeyPackage(pendingProtocol, filePath)
        }
    }

    InvitePeopleDialog {
        id: invitePeopleDialog
        app: setupScroll.app
        roleOptions: setupScroll.inviteRoleOptions()
        expiryOptions: setupScroll.standardInviteExpiryOptions
    }

    ReviewAccessRequestDialog {
        id: reviewAccessRequestDialog
        app: setupScroll.app
        request: setupScroll.reviewAccessRequest
        roleOptions: setupScroll.inviteRoleOptions()
        expiryOptions: setupScroll.standardInviteExpiryOptions
        onApproveRequested: function(role, days) {
            var request = setupScroll.reviewAccessRequest
            if (!setupScroll.approveJoinRequestWithOptions(request, role, days)) {
                reviewAccessRequestDialog.actionError = String(
                    chaftController.syncStatus
                        || "Could not prepare this approval. Try again.")
                return
            }
            reviewAccessRequestDialog.pendingRequestId = setupScroll.joinRequestId(request)
            reviewAccessRequestDialog.finishApprovalIfReady()
        }
        onDeclineRequested: {
            reviewAccessRequestDialog.close()
            setupScroll.confirmDeclineJoinRequest(setupScroll.reviewAccessRequest)
        }
    }

    FileDialog {
        id: joinRequestDialog
        title: "Open join request"
        fileMode: FileDialog.OpenFile
        nameFilters: [
            "Chaft access requests (*.chaftrequest)",
            "Older support files (*.json)",
            "All files (*)"
        ]
        onAccepted: {
            var text = chaftController.readCredentialFile(
                setupScroll.app.localPathFromUrl(selectedFile))
            if (setupScroll.applyJoinRequestFileText(text)) {
                setupScroll.peopleAccessTab = "requests"
            }
        }
    }

    Dialog {
        id: pasteJoinRequestDialog
        parent: Overlay.overlay
        modal: true
        width: Math.min(560, Math.max(0, (parent ? parent.width : 608) - 32))
        x: parent ? Math.round((parent.width - width) / 2) : 0
        y: parent ? Math.max(16, Math.round((parent.height - height) / 2)) : 0
        padding: Tokens.space4
        closePolicy: Popup.CloseOnEscape

        onOpened: {
            setupScroll.accessRequestImportError = ""
            pastedJoinRequestArea.text = ""
            pastedJoinRequestArea.forceActiveFocus()
        }
        onClosed: {
            setupScroll.accessRequestImportError = ""
            pastedJoinRequestArea.text = ""
        }

        contentItem: ColumnLayout {
            spacing: Tokens.space3

            Text {
                Layout.fillWidth: true
                text: "Paste join request"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeLg
                font.weight: Font.Bold
            }

            Text {
                Layout.fillWidth: true
                text: "Paste the join request exactly as the recipient sent it."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            TextArea {
                id: pastedJoinRequestArea
                Layout.fillWidth: true
                Layout.preferredHeight: 180
                placeholderText: "chaft-request:… or join-request JSON"
                Accessible.name: "Join request"
                wrapMode: TextEdit.WrapAnywhere
                selectByMouse: true
                onTextChanged: setupScroll.accessRequestImportError = ""
            }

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

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                Item { Layout.fillWidth: true }

                Button {
                    text: "Cancel"
                    onClicked: pasteJoinRequestDialog.close()
                }

                Button {
                    text: "Open handoff"
                    enabled: pastedJoinRequestArea.text.trim().length > 0
                    onClicked: {
                        if (setupScroll.applyJoinRequestFileText(
                                    pastedJoinRequestArea.text)) {
                            setupScroll.peopleAccessTab = "requests"
                            pasteJoinRequestDialog.close()
                        }
                    }
                }
            }
        }
    }

    FileDialog {
        id: saveTrackedJoinRequestDialog
        title: "Save access request"
        fileMode: FileDialog.SaveFile
        nameFilters: [
            "Chaft access requests (*.chaftrequest)",
            "Older support files (*.json)",
            "All files (*)"
        ]
        onAccepted: {
            var outputPath = setupScroll.app.outputPathWithExtension(
                setupScroll.app.localPathFromUrl(selectedFile),
                ".chaftrequest")
            chaftController.saveTextFile(
                outputPath,
                setupScroll.pendingJoinRequestFileText,
                "access request")
            setupScroll.pendingJoinRequestFileText = ""
        }
        onRejected: setupScroll.pendingJoinRequestFileText = ""
    }

    Item {
        width: setupScroll.availableWidth
        height: setupColumn.implicitHeight

        ColumnLayout {
            id: setupColumn
            width: parent.width
            spacing: Tokens.space2

            SetupProfilePreferencesPage {
                id: profilePrefsPage
                setupScroll: setupScroll
            }

            SetupPeopleAccessPage {
                id: peopleAccessPage
                setupScroll: setupScroll
            }

            SetupDevicesKeysPage {
                id: devicesKeysPage
                setupScroll: setupScroll
            }

            SetupBackupSafetyPage {
                id: backupSafetyPage
                setupScroll: setupScroll
            }

            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: Tokens.space4 * 6
            }
        }
    }
}
