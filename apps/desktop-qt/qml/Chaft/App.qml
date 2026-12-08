import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import QtCore
import Chaft

ApplicationWindow {
    id: root

    property alias autoBackupDebounce: syncTimers.autoBackupDebounce
    property alias autoBackupTimer: syncTimers.autoBackupTimer
    property alias autoSyncTimer: syncTimers.autoSyncTimer
    property alias commandPalette: commandPalette
    property alias composerDraftPersistTimer: composerDraftPersistTimer
    property alias confirmDialog: appDialogs.confirmDialog
    property alias reactionDetailsDialog: appDialogs.reactionDetailsDialog
    property alias hostedPeerHintRefreshTimer: syncTimers.hostedPeerHintRefreshTimer
    readonly property alias hostedDirectAddressUnavailable: syncTimers.hostedDirectAddressUnavailable
    readonly property alias localNetworkSettingAvailable: syncTimers.localNetworkSettingAvailable
    property alias hostedRuntimeReconcileTimer: syncTimers.hostedRuntimeReconcileTimer
    property alias immediateSyncDebounce: syncTimers.immediateSyncDebounce
    property alias markReadDebounce: syncTimers.markReadDebounce
    property alias pendingAccessResponseAutoCheckTimer: syncTimers.pendingAccessResponseAutoCheckTimer
    property alias pendingDeleteTimer: pendingDeleteTimer
    property alias pendingEntryDisplayNameRetryTimer: syncTimers.pendingEntryDisplayNameRetryTimer
    property alias searchDebounce: syncTimers.searchDebounce
    property alias shortcutOverlay: shortcutOverlay
    property alias toastHost: toastHost
    property alias windowGeometryPersistTimer: windowGeometryPersistTimer
    property alias workspaceEntryDialog: workspaceEntryDialog
    property alias smokeAddWorkspaceTimer: smokeTimers.smokeAddWorkspaceTimer
    property alias smokeApprovalInvitePackageTimer: smokeTimers.smokeApprovalInvitePackageTimer
    property alias smokeApprovedRequestInviteTimer: smokeTimers.smokeApprovedRequestInviteTimer
    property alias smokeDirectMessageTimer: smokeTimers.smokeDirectMessageTimer
    property alias smokeEntryRequestSentTimer: smokeTimers.smokeEntryRequestSentTimer
    property alias smokeExternalLinkTimer: smokeTimers.smokeExternalLinkTimer
    property alias smokeFirstSyncRecoveryTimer: smokeTimers.smokeFirstSyncRecoveryTimer
    property alias smokeFirstSyncWaitingTimer: smokeTimers.smokeFirstSyncWaitingTimer
    property alias smokeInvitePackageTimer: smokeTimers.smokeInvitePackageTimer
    property alias smokeMemberRolesScrollTimer: smokeTimers.smokeMemberRolesScrollTimer
    property alias smokeRequestReviewTimer: smokeTimers.smokeRequestReviewTimer
    property alias attachmentDialog: appDialogs.attachmentDialog
    property alias externalLinkDialog: appDialogs.externalLinkDialog
    property alias softwareUpdatesDialog: appDialogs.softwareUpdatesDialog
    property alias infoDialog: appDialogs.infoDialog
    property alias pendingAccessRequestSaveDialog: appDialogs.pendingAccessRequestSaveDialog
    property alias postCreateExportDialog: appDialogs.postCreateExportDialog
    property alias saveAttachmentDialog: appDialogs.saveAttachmentDialog
    property alias saveKeyTransferDialog: appDialogs.saveKeyTransferDialog
    property alias workspaceCredentialDialog: appDialogs.workspaceCredentialDialog
    property alias workspaceRequestsDialog: appDialogs.workspaceRequestsDialog
    property alias addWorkspacePopup: workspaceRailPane.addWorkspacePopup
    property alias newChannelPopup: channelSidebarPane.newChannelPopup
    property alias searchField: channelSidebarPane.searchField
    property alias searchResultsPane: conversationPane.searchResultsPane
    property alias channelDetailsPopup: conversationPane.channelDetailsPopup
    property alias draftsSharingDialog: conversationPane.draftsSharingDialog
    property alias composer: conversationPane.composer
    property alias peerEndpointField: conversationPane.peerEndpointField
    property alias setupPanel: conversationPane.setupPanel
    property alias timelineView: conversationPane.timelineView
    property alias inspectorColumn: inspectorPane.inspectorColumn
    property alias inspectorPeopleSectionHeader: inspectorPane.inspectorPeopleSectionHeader
    readonly property alias workspaceStatus: statusLogic
    readonly property alias paletteActions: statusLogic.paletteActions
    readonly property alias shortcutRows: statusLogic.shortcutRows

    AppPeerLogic { id: peerLogic; root: root }
    AppStatusLogic { id: statusLogic; root: root }
    AppProjectionLogic { id: projectionLogic; root: root }
    AppIdentityLogic { id: identityLogic; root: root }
    AppCredentialLogic { id: credentialLogic; root: root }
    AppActionsLogic { id: actionsLogic; root: root }
    AppLifecycleLogic { id: lifecycleLogic; root: root }

    signal keyTransferFileSaveFinished(bool success, string label,
                                       string artifactKind, string operationToken,
                                       string writtenPath)
    signal threadReplyFinished(string workspaceId, string messageId, string text,
                               bool success, string status)
    property int keyTransferFileSaveSequence: 0
    readonly property bool hasSavedWindowPosition: root.hasRestoredWindowPosition()
    width: root.restoredWindowWidth()
    height: root.restoredWindowHeight()
    minimumWidth: Math.min(860, Screen.desktopAvailableWidth > 0 ? Math.round(Screen.desktopAvailableWidth) : 860)
    minimumHeight: Math.min(560, Screen.desktopAvailableHeight > 0 ? Math.round(Screen.desktopAvailableHeight) : 560)
    visible: true
    readonly property string windowBaseTitle: chaftController.instanceLabel.length > 0
        ? "Chaft — " + chaftController.instanceLabel
        : "Chaft"
    title: root.totalUnreadCount > 0
        ? root.windowBaseTitle + " (" + root.unreadCountTitleLabel(root.totalUnreadCount) + ")"
        : root.windowBaseTitle
    color: Tokens.surfaceBase
    readonly property var workspaceSnapshot: root.demoTourActive
        ? statusLogic.demoWorkspaceSnapshot
        : (chaftController.workspaceSnapshot || initialWorkspaceSnapshot)
    readonly property var channels: workspaceSnapshot.channels || []
    readonly property var resolvedChannels: workspaceSnapshot.resolvedChannels || ({})
    readonly property var profiles: workspaceSnapshot.profiles || []
    readonly property var personProfiles: workspaceSnapshot.personProfiles || []
    readonly property var personDeviceLinks: workspaceSnapshot.personDeviceLinks || []
    readonly property var members: workspaceSnapshot.members || []
    readonly property var invites: workspaceSnapshot.invites || []
    readonly property var joinRequests: workspaceSnapshot.joinRequests || []
    readonly property string accessPolicy: root.normalizedWorkspaceAccessPolicy(workspaceSnapshot.accessPolicy)
    readonly property var keyPackages: workspaceSnapshot.keyPackages || []
    readonly property int channelCount: root.countOrLength(workspaceSnapshot.channelCount, channels)
    readonly property int memberCount: root.countOrLength(workspaceSnapshot.memberCount, members)
    readonly property int inviteCount: root.countOrLength(workspaceSnapshot.inviteCount, invites)
    readonly property int joinRequestCount: root.countOrLength(workspaceSnapshot.joinRequestCount, joinRequests)
    readonly property int waitingAccessRequestCount: root.joinRequestStatusCount(
        root.joinRequests, "waiting")
    readonly property int keyPackageCount: root.countOrLength(workspaceSnapshot.keyPackageCount, keyPackages)
    readonly property int peerEndpointCount: root.countOrLength(workspaceSnapshot.peerEndpointCount, workspaceSnapshot.peerEndpoints || [])
    readonly property var peerEndpointHints: root.normalizedPeerEndpointHints()
    readonly property var backupPeerEndpointHints: root.filteredPeerEndpointHints(true)
    readonly property bool hasAutoBackupTargets: (chaftController.backupPeerEndpoints || []).length > 0
        || backupPeerEndpointHints.length > 0
    readonly property alias runtimeAccessReady: statusLogic.runtimeAccessReady
    readonly property alias workspaceDeleted: statusLogic.workspaceDeleted
    readonly property alias workspaceTransportReady: statusLogic.workspaceTransportReady
    readonly property alias runtimeWorkReady: statusLogic.runtimeWorkReady
    readonly property bool workspaceOperationInFlight:
        chaftController.workspaceOperationInFlight
    readonly property alias hasWorkspaceContent: statusLogic.hasWorkspaceContent
    readonly property var timeline: workspaceSnapshot.timeline || []
    readonly property var timelineWindow: workspaceSnapshot.timelineWindow || ({ startIndex: 0, itemCount: timeline.length, totalCount: timeline.length, hasMoreBefore: false, hasMoreAfter: false })
    readonly property string timelineChannelId: root.demoTourActive ? root.selectedChannelId : String(workspaceSnapshot.timelineChannelId || "")
    readonly property var workspaceRailItems: root.workspaceRailItemsForSummaries(
        chaftController.workspaceSummaries || [])
    readonly property int totalUnreadCount: root.windowUnreadCount()
    readonly property var mutedChannels: chaftController.mutedChannels || ({})
    readonly property var pendingAccessRequests: root.pendingAccessRequestRows(
        chaftController.pendingJoinRequests || ({}))
    readonly property var visiblePendingAccessRequests: root.pendingAccessRequests.filter(function(row) {
        return !row.reminderHidden
    })
    property string selectedChannelId: ""
    readonly property var timelineMessageContext: projectionLogic.activeTimelineMessageContext
    property string searchQuery: ""
    readonly property string trimmedSearchQuery: searchQuery.trim()
    readonly property bool searchHasTerms: trimmedSearchQuery.length > 0
    readonly property bool indexedSearchHasTerms:
        chaftController.searchQueryHasTerms(trimmedSearchQuery)
    readonly property string normalizedSearchQuery: searchHasTerms ? trimmedSearchQuery.toLowerCase() : ""
    readonly property var selectedChannel: root.channelById(root.selectedChannelId)
    readonly property string selectedChannelKey: String(selectedChannel.channelId || "")
    readonly property bool selectedChannelPrivate: Boolean(selectedChannel.isPrivate)
    readonly property string selectedChannelAccessState:
        String(selectedChannel.accessState || "").trim().toLowerCase()
    readonly property bool selectedChannelContentReadyExplicit:
        selectedChannel.localContentReady !== undefined
    readonly property bool selectedChannelKeyPending: {
        if (!root.selectedChannelPrivate) {
            return false
        }
        if (root.selectedChannelAccessState === "key_pending"
                || (root.selectedChannelContentReadyExplicit
                    && !Boolean(root.selectedChannel.localContentReady))) {
            return true
        }
        if (root.selectedChannelAccessState === "ready"
                || (root.selectedChannelContentReadyExplicit
                    && Boolean(root.selectedChannel.localContentReady))) {
            return false
        }
        return root.lastKeyPendingWorkspaceId === root.currentWorkspaceId()
            && root.lastKeyPendingChannelId === root.selectedChannelKey
    }
    readonly property bool selectedChannelTimelineReady: timelineChannelId.length > 0
        && timelineChannelId === selectedChannelKey
    readonly property bool channelSearchReady: root.runtimeWorkReady
        && root.indexedSearchHasTerms
        && chaftController.channelSearchQuery === root.trimmedSearchQuery
    property string unreadFilterWorkspaceId: ""
    readonly property bool unreadFilterActive: unreadFilterWorkspaceId.length > 0
        && unreadFilterWorkspaceId === root.currentWorkspaceId()
    readonly property var unreadConversations: root.channels.filter(function(channel) {
        return root.channelIsUnread(channel)
    })
    readonly property var filteredChannels: root.filteredChannelRows().filter(function(channel) {
        return !root.unreadFilterActive || root.channelIsUnread(channel)
            || channel.channelId === root.selectedChannelId
    }).sort(function(left, right) {
        return Number(Boolean(root.roomActivity(right.channelId).favorite))
            - Number(Boolean(root.roomActivity(left.channelId).favorite))
    })
    readonly property var filteredRoomChannels: root.filteredChannels.filter(function(channel) {
        return !root.channelIsDirectMessage(channel) && !root.channelArchived(channel)
    })
    readonly property var filteredArchivedChannels: root.filteredChannels.filter(function(channel) {
        return !root.channelIsDirectMessage(channel) && root.channelArchived(channel)
    })
    readonly property var filteredDirectMessageChannels: root.filteredChannels.filter(function(channel) {
        return root.channelIsDirectMessage(channel)
    })
    readonly property bool runtimeSearchReady: root.runtimeWorkReady
        && root.indexedSearchHasTerms
        && chaftController.messageSearchQuery === root.trimmedSearchQuery
    readonly property bool searchResultsLoading: root.searchHasTerms
        && root.runtimeWorkReady
        && root.indexedSearchHasTerms
        && ((!root.runtimeSearchReady && !root.searchResultsPane.messageSearchFailed)
            || (!root.channelSearchReady && !root.searchResultsPane.channelSearchFailed))
    readonly property var channelTimeline: timeline.filter(function(item) {
        return root.timelineItemInSelectedChannel(item)
    })
    readonly property var runtimeSearchTimeline: (chaftController.messageSearchHits || []).map(function(item) {
        return root.searchTimelineItemWithChannelName(item)
    })
    readonly property var localSearchTimeline: channelTimeline.filter(function(item) {
        return root.timelineItemMatchesSearch(item)
    })
    readonly property bool loadedSearchAvailable: root.runtimeWorkReady
        || chaftController.rawEventStoreMode || root.demoTourActive
    readonly property var selectedTimeline: root.timelineWithUnreadDivider(channelTimeline)
    readonly property var visibleSelectedTimeline: root.timelineWithPendingComposerFeedback()
    property string inspectorItemKey: ""
    property var inspectorSelectedItemSnapshot: ({})
    readonly property var inspectorItem: root.currentInspectorItem()
    readonly property bool selectedChannelDirectMessage: root.channelIsDirectMessage(root.selectedChannel)
    readonly property string selectedChannelDisplayName: root.channelDisplayName(root.selectedChannel)
    readonly property string selectedChannelTopic: String(root.selectedChannel.topic || "").trim()
    readonly property bool selectedChannelMuted: root.channelMuted(root.selectedChannel)
    readonly property bool selectedChannelArchived: root.channelArchived(root.selectedChannel)
    readonly property bool selectedChannelCanArchive: root.runtimeWorkReady
        && root.selectedChannelKey.length > 0 && !root.selectedChannelDirectMessage
        && ["owner", "admin", "member"].indexOf(root.localRole()) !== -1
        && (!root.selectedChannelPrivate
            || root.selectedChannelMemberDeviceIds.indexOf(String(chaftController.deviceId || "")) !== -1)
        && !root.workspaceOperationInFlight
    readonly property int selectedChannelMemberCount: root.channelMemberCount(root.selectedChannel)
    readonly property var selectedChannelMemberDeviceIds: root.channelMemberDeviceIds(root.selectedChannel)
    readonly property var selectedChannelAccessMembers: root.membersWithDeviceIds(root.selectedChannelMemberDeviceIds)
    readonly property var selectedChannelAccessHistory: root.channelAccessHistory(root.selectedChannel)
    property bool channelAccessHistoryExpanded: false
    property bool inspectorAccessHistoryExpanded: false
    readonly property var selectedChannelGrantCandidates: root.privateChannelGrantCandidates()
    readonly property bool selectedChannelCanLeave: root.runtimeWorkReady
        && root.selectedChannelKey.length > 0
        && root.selectedChannelPrivate
        && !root.selectedChannelDirectMessage
        && chaftController.deviceId.length > 0
    readonly property bool selectedChannelCanRefreshKey: root.runtimeWorkReady
        && root.selectedChannelKey.length > 0
        && root.selectedChannelPrivate
        && !root.selectedChannelDirectMessage
        && root.canManageWorkspaceAccess()
        && !chaftController.keyTransferInFlight
    readonly property int channelHeaderHeight: root.selectedChannelTopic.length > 0
        && !root.selectedChannelDirectMessage ? 76 : 58
    readonly property bool inspectorItemIsSelected: inspectorItemKey.length > 0
        && root.timelineItemKey(inspectorItem) === inspectorItemKey
    readonly property int inspectorThreadReplyCount: root.threadReplyCountForItem(inspectorItem)
    readonly property var inspectorThreadReplyPreviews: root.threadReplyPreviewsForItem(inspectorItem)
    readonly property int inspectorAttachmentPreviewLimit: 4
    readonly property int inspectorAttachmentCount: root.attachmentTotalCountForItem(inspectorItem)
    readonly property var inspectorAttachmentPreviews: root.attachmentPreviewsForItem(inspectorItem)
    readonly property string inspectorAttachmentOverflowLabel: root.attachmentOverflowLabelForItem(inspectorItem)
    readonly property int selectedChannelGapCount: root.countMissingHistoryGaps(channelTimeline)
    readonly property int selectedChannelInvalidSignatureCount: root.countInvalidSignatures(channelTimeline)
    readonly property int selectedChannelIssueCount: selectedChannelGapCount + selectedChannelInvalidSignatureCount
    readonly property int selectedChannelLoadedMessageCount: root.countLoadedMessages(channelTimeline)
    readonly property int selectedChannelLockedMessageCount: root.countLockedMessages(channelTimeline)
    readonly property int recentChannelAttachmentLimit: 6
    readonly property var recentChannelAttachments: root.attachmentsFromTimeline(
        channelTimeline,
        recentChannelAttachmentLimit
    )
    property var editingTarget: ({})
    readonly property string editingMessageId: String(editingTarget.messageId || "")
    property var replyTarget: ({})
    readonly property string replyTargetMessageId: String(replyTarget.messageId || "")
    property var composerDrafts: ({})
    property var composerReplyDrafts: ({})
    property var composerThreadDrafts: ({})
    property var composerEditDrafts: ({})
    readonly property var pausedMessageEdit: projectionLogic.latestMessageEditDraft()
    property bool composerDraftsDirty: false
    property bool composerDraftSaveFailed: false
    property bool closeWithUnsavedDrafts: false
    property string pendingComposerOperationKind: ""
    property string pendingComposerOperationWorkspaceId: ""
    property string pendingComposerOperationChannelId: ""
    property string pendingComposerOperationReplyToMessageId: ""
    property string pendingComposerOperationMessageId: ""
    property string pendingComposerOperationText: ""
    property var pendingComposerOperationFilePaths: []
    property int pendingComposerSequence: 0
    property string lastKeyPendingWorkspaceId: ""
    property string lastKeyPendingChannelId: ""
    property bool suppressComposerDraftSave: false
    readonly property bool composerOperationPending:
        pendingComposerOperationKind.length > 0
    readonly property bool composerContextBusy: composerOperationPending
    property string pendingDraftRestoreWorkspaceId: ""
    property string mainDestination: "conversation"
    property Item mainDestinationEntryFocus: null
    property string settingsCategory: "profile"
    readonly property bool compactAppChrome: root.width < 1120
    readonly property bool pinnedInspectorAvailable: root.width >= 1280
    property bool compactInspectorOpen: false
    readonly property bool inspectorVisible: root.conversationDestination
        && root.hasWorkspaceContent && !root.searchHasTerms
        && (root.inspectorItemKey.length > 0 || root.compactInspectorOpen
            || (root.pinnedInspectorAvailable && chaftController.inspectorPinned))
    readonly property bool compactInspectorVisible:
        root.inspectorVisible && !root.pinnedInspectorAvailable
    property Item compactInspectorPreviousFocus: null
    readonly property int workspaceRailWidth: compactAppChrome ? 62 : 68
    readonly property int navigationSidebarWidth: root.width < 980
        ? 208
        : (compactAppChrome ? 228 : 252)
    readonly property int inspectorPanelWidth: root.width >= 1500
        ? 312
        : (root.width >= 1280 ? 280 : 264)
    readonly property bool conversationDestination: mainDestination === "conversation"
    readonly property bool settingsDestination: mainDestination === "settings"
    readonly property bool peopleAccessDestination: mainDestination === "peopleAccess"
    readonly property bool autoSyncEnabled: chaftController.automaticSyncEnabled
    property bool immediateSyncPending: false
    property bool autoBackupEnabled: chaftController.autoBackupEnabled
    property bool runtimeUnlockDismissed: false
    property string workspaceEntryMode: "join"
    property string workspaceEntryIntent: "join"
    property bool pendingPostCreateExport: false
    property string pendingPostCreateWorkspaceId: ""
    property string pendingWorkspaceCreateDisplayName: ""
    property string pendingWorkspaceCreateAvatarId: ""
    property string pendingEntryDisplayName: ""
    property string pendingEntryAvatarId: ""
    property string pendingEntryDisplayNameWorkspaceId: ""
    property string pendingEntryDisplayNameRequestId: ""
    property string pendingEntryDisplayNameRequestKey: ""
    property bool pendingEntryDisplayNameUpdateInFlight: false
    property string pendingEntryDisplayNameUpdateName: ""
    property string pendingEntryDisplayNameUpdateAvatarId: ""
    property string pendingEntryDisplayNameUpdateWorkspaceId: ""
    property bool pendingEntryDisplayNameWriteSucceeded: false
    property int pendingEntryDisplayNameRetryAttempt: 0
    property int pendingEntryDisplayNameReconcileAttempt: 0
    property bool closeAfterWorkspaceExport: false
    readonly property int pendingEntryDisplayNameRetryLimit: 5
    property var pendingJoinPeerEndpoints: ({})
    property string pendingJoinPullWorkspaceId: ""
    property bool hostedRuntimeReconcileDue: true
    property bool controllerIdleWorkPending: false
    property bool controllerIdleWorkScheduled: false
    readonly property alias privateRoomRecovery: privateRoomRecovery
    PrivateRoomRecovery { id: privateRoomRecovery; root: root }
    readonly property var pendingFirstHistory:
        (chaftController.pendingFirstHistory || ({}))[root.currentWorkspaceId()] || ({})
    property bool pendingWorkspaceImportActive: false
    property string pendingWorkspaceImportWorkspaceId: ""
    property string pendingWorkspaceImportRequestId: ""
    property bool pendingWorkspaceImportUsesRuntimeProfile: false
    property string pendingWorkspaceImportPeerEndpoint: ""
    property string pendingWorkspaceImportSource: ""
    property string pendingWorkspaceImportInboxArtifact: ""
    property string pendingExternalLink: ""
    property string externalLinkError: ""
    property string pendingAccessRequestSaveText: ""
    property string pendingAccessRequestSaveKey: ""
    property string pendingAccessRequestSaveLabel: "access request"
    property string pendingAccessRequestSendingKey: ""
    property string pendingAccessRequestSentUnpersistedKey: ""
    property string pendingAccessResponseAutoCheckLastKey: ""
    property string peerEndpointFormError: ""
    readonly property var notificationUnreadSnapshot: statusLogic.unreadNotificationSnapshot()
    property var lastNotificationUnreadSnapshot: ({ workspaceId: "", sources: {} })
    readonly property double notificationSessionStartedAt: Date.now()
    property bool unreadNotificationsReady: false
    property string accessRequestNotificationWorkspaceId: ""
    property int accessRequestNotificationBaseline: 0
    property bool accessRequestNotificationsReady: false
    property bool pendingSmokeArchivedChannelSelection: false
    property bool pendingSmokePrivateChannelDetailsSelection: false
    property bool pendingSmokeSetupRoomAccessSelection: false
    property bool pendingSmokePrivateChannelInspectorSelection: false
    property bool pendingSmokePrivateChannelRepairFailedSelection: false
    property bool pendingSmokePrivateChannelRepairFailedSavedAddress: false
    property real inspectorSmokeScrollOffsetY: 0
    readonly property bool smokePrivateRoomRepairFailureActive:
        chaftController.smokeUiState === "private-channel-repair-failed"
        || chaftController.smokeUiState === "private-channel-repair-saved"
    readonly property bool smokePrivateRoomRepairSavedAddressActive:
        chaftController.smokeUiState === "private-channel-repair-saved"
    readonly property bool joinWaitingForPeerBannerVisible: root.hasWorkspaceContent
        && root.runtimeWorkReady
        && root.pendingFirstHistory.source !== undefined

    readonly property bool systemThemeMode: chaftController.themeMode === "system"
    readonly property bool systemPrefersDark: Application.styleHints.colorScheme !== Qt.ColorScheme.Light
    readonly property string resolvedDarkThemeId: chaftController.darkThemeId.length > 0
        ? chaftController.darkThemeId
        : Themes.defaultThemeId
    readonly property string resolvedLightThemeId: chaftController.lightThemeId.length > 0
        ? chaftController.lightThemeId
        : Themes.defaultLightThemeId

    Binding {
        target: Tokens
        property: "activeThemeId"
        value: root.systemThemeMode
            ? (root.systemPrefersDark ? root.resolvedDarkThemeId : root.resolvedLightThemeId)
            : (chaftController.themeId.length > 0 ? chaftController.themeId : Themes.defaultThemeId)
    }

    Binding {
        target: Tokens
        property: "motionEnabled"
        value: !chaftController.reducedMotionEnabled
    }

    Binding {
        target: Tokens
        property: "textScale"
        value: Number(chaftController.textSizePercent || 100) / 100
    }

    property var pendingDeletes: []
    property var pendingDeleteWrites: ({})
    property var messageDeleteErrors: ({})
    readonly property var pendingDeleteIds: root.pendingDeleteIdsForRows()
    property bool syncDrawerOpen: false
    property bool syncAdvancedToolsOpen: false
    property bool customReachableAddressOpen: false
    property bool channelAccessToolsOpen: false
    property bool inspectorDetailsOpen: false
    property bool demoTourActive: false

    onSyncDrawerOpenChanged: {
        if (!root.syncDrawerOpen) {
            root.syncAdvancedToolsOpen = false
            root.customReachableAddressOpen = false
        }
    }

    readonly property int channelCryptoExceptionCount: {
        var rows = root.selectedTimeline || []
        var count = 0
        for (var i = 0; i < rows.length; ++i) {
            var kind = String(rows[i].kind || "")
            var deleted = rows[i].deleted === true
            var locked = kind === "encrypted_message" && rows[i].bodyDecrypted !== true && !deleted
            var plaintext = kind === "message" && rows[i].encrypted !== true && !deleted
            if (locked || plaintext) {
                count += 1
            }
        }
        return count
    }
    readonly property string syncPillLabel: {
        if (chaftController.rawEventStoreMode) {
            return "Read-only history"
        }
        if (!chaftController.hasRuntimeWorkspace) {
            return "No workspace"
        }
        if (chaftController.runtimeLocked) {
            return "Locked"
        }
        if (chaftController.syncInFlight) {
            return "Updating"
        }
        if (chaftController.timelineLoadInFlight) {
            return "Loading messages"
        }
        if (chaftController.hostedStoreRefreshPending) {
            return "Receiving updates"
        }
        var endpoint = root.preferredSyncPeerEndpoint()
        var state = String(chaftController.peerUpdateState || "idle")
        if (state === "catching_up") {
            return "Catching up"
        }
        if (state === "history_unavailable") {
            return "History unavailable"
        }
        if (endpoint.length === 0) {
            if (state === "queued") {
                return "Saved locally"
            }
            return chaftController.hostedPeerLoopbackOnly ? "This Mac only"
                : (chaftController.peerHosting && !root.hostedDirectAddressUnavailable ? "Ready for incoming sync" : "No teammate address")
        }
        if (!root.autoSyncEnabled) {
            return "Updates paused"
        }
        if (root.immediateSyncPending || state === "queued") {
            return "Changes queued"
        }
        if (state === "failed") {
            return "Update failed"
        }
        if (state === "up_to_date") {
            return "History checked"
        }
        if (state === "shared") {
            return "Changes shared"
        }
        return "Ready to update"
    }

    readonly property color syncPillTone: {
        if (chaftController.runtimeLocked) {
            return Tokens.warning
        }
        if (root.workspaceOperationInFlight) {
            return Tokens.textMuted
        }
        if (root.selectedChannelKeyPending
                || String(chaftController.peerUpdateState || "") === "failed") {
            return Tokens.warning
        }
        if (root.immediateSyncPending
                || String(chaftController.peerUpdateState || "") === "queued"
                || String(chaftController.peerUpdateState || "") === "catching_up") {
            return Tokens.accent
        }
        if (String(chaftController.peerUpdateState || "") === "up_to_date"
                || String(chaftController.peerUpdateState || "") === "shared") {
            return Tokens.success
        }
        return Tokens.textMuted
    }

    readonly property string syncPillDetail: {
        if (root.selectedChannelKeyPending) {
            return "This private room is waiting for its message key. Check for updates from a teammate."
        }
        var detail = String(chaftController.peerUpdateDetail || "").trim()
        if (detail.length > 0) {
            return detail
        }
        if (chaftController.peerHosting && root.preferredSyncPeerEndpoint().length === 0) {
            return root.hostedDirectAddressUnavailable ? "The shared address has changed. Open connection settings."
                : (chaftController.hostedPeerLoopbackOnly ? "The hosted address works only on this device." : "Your incoming address is active. Add a teammate address to check for updates.")
        }
        return String(chaftController.syncStatus
                      || root.workspaceSnapshot.syncStatus || "")
    }

    function syncDrawerSummaryText() { return statusLogic.syncDrawerSummaryText() }
    Timer {
        id: pendingDeleteTimer
        repeat: false
        onTriggered: root.flushExpiredPendingDeletes()
    }

    CommandPalette {
        id: commandPalette
        parent: Overlay.overlay
        app: root
        actions: root.paletteActions
    }

    ShortcutOverlay {
        id: shortcutOverlay
        parent: Overlay.overlay
        app: root
        rows: root.shortcutRows
    }

    ToastHost {
        id: toastHost
        parent: Overlay.overlay
        anchors.top: parent ? parent.top : undefined
        anchors.topMargin: 60
        anchors.right: parent ? parent.right : undefined
        anchors.rightMargin: Tokens.space4
        width: Math.min(340, parent ? Math.max(220, parent.width - Tokens.space4 * 2) : 340)
        onFocusedActionIdChanged: root.schedulePendingDeleteTimer()
        onActionTriggered: function (actionId) {
            var id = String(actionId || "")
            if (id.indexOf("undo-delete:") === 0) {
                root.undoMessageDelete(id.slice("undo-delete:".length))
            } else if (id.indexOf("open-received-approval:") === 0) {
                root.openReceivedApprovalInvite(true, id.slice("open-received-approval:".length))
            } else if (id === "open-access-requests") {
                root.openAccessRequestsPanel()
            } else if (id === "invite-after-create") {
                root.openPeopleAccess(true)
            } else if (id.indexOf("open-message-key-backup:") === 0) {
                root.openMessageKeyBackup(decodeURIComponent(id.slice("open-message-key-backup:".length)))
            } else if (id.indexOf("check-private-room-key:") === 0) {
                lifecycleLogic.openPrivateRoomKeyCheck(id.slice("check-private-room-key:".length))
            } else if (id === "keep-open-during-workspace-export") {
                root.closeAfterWorkspaceExport = false
            } else if (id.indexOf("reveal-saved-attachment:") === 0) {
                var filePath = decodeURIComponent(id.slice("reveal-saved-attachment:".length))
                if (!chaftController.revealSavedAttachment(filePath)) {
                    root.showAttachmentSaveResult(filePath, false, chaftController.syncStatus)
                }
            } else if (id.indexOf("open-workspace-export-folder:") === 0) {
                var outputPath = decodeURIComponent(
                    id.slice("open-workspace-export-folder:".length))
                chaftController.openContainingFolder(outputPath)
            } else if (id.indexOf("review-workspace-export:") === 0) {
                var workspaceId = decodeURIComponent(
                    id.slice("review-workspace-export:".length))
                var selectedWorkspaceId = String(
                    chaftController.selectedWorkspaceId || "")
                if (workspaceId.length > 0
                        && workspaceId !== selectedWorkspaceId) {
                    if (!root.selectWorkspaceId(workspaceId)) {
                        toastHost.show(
                            "warning",
                            "Couldn’t switch to the export’s workspace. Finish any current message action, then try again.",
                            "Try again",
                            id,
                            8000)
                        return
                    }
                    Qt.callLater(function() {
                        root.openSettings("data")
                    })
                } else {
                    root.openSettings("data")
                }
            }
        }
    }

    Timer {
        id: composerDraftPersistTimer
        interval: 450
        repeat: false
        onTriggered: statusLogic.queueComposerDraftSave()
    }

    Timer {
        id: windowGeometryPersistTimer
        interval: 800
        repeat: false
        onTriggered: root.persistWindowGeometry()
    }

    AppSmokeTimers {
        id: smokeTimers
        root: root
    }

    onWidthChanged: root.scheduleWindowGeometryPersist()
    onHeightChanged: root.scheduleWindowGeometryPersist()
    onXChanged: root.scheduleWindowGeometryPersist()
    onYChanged: root.scheduleWindowGeometryPersist()
    onActiveChanged: {
        if (root.active) {
            root.updateUnreadNotificationBaseline()
            root.scheduleMarkSelectedChannelRead()
        }
    }
    onNotificationUnreadSnapshotChanged: root.handleUnreadNotificationCountChanged()
    onClosing: function(closeEvent) {
        var exportJob = chaftController.workspaceExportJob || ({})
        if (String(exportJob.state || "idle") === "running") {
            closeEvent.accepted = false
            if (!root.closeAfterWorkspaceExport) {
                root.closeAfterWorkspaceExport = true
                toastHost.show(
                    "info",
                    "Finishing the workspace export. The window will close when it’s done.",
                    "Keep open",
                    "keep-open-during-workspace-export",
                    2147483647)
            }
            return
        }
        if (!root.closeWithUnsavedDrafts && !root.persistComposerDrafts()) {
            closeEvent.accepted = false
            root.confirmDialog.ask(
                "Close without saving drafts?",
                "Chaft couldn’t save your latest drafts to this device.",
                "Close anyway", "close-with-unsaved-drafts", true)
            return
        }
        root.persistWindowGeometry()
        root.flushPendingDeletes()
    }

    function showInfo(title, message) { appDialogs.showInfo(title, message) }
    function openSoftwareUpdates(checkNow) { appDialogs.openSoftwareUpdates(checkNow) }
    function runDesktopMenuAction(action) { appDialogs.runDesktopMenuAction(action) }
    function requestExternalLink(link) { appDialogs.requestExternalLink(link) }
    function openPendingExternalLink() { appDialogs.openPendingExternalLink() }
    function confirmSetupAction(title, message, confirmLabel, actionId) {
        appDialogs.confirmSetupAction(title, message, confirmLabel, actionId)
    }

    readonly property var publishQueue: chaftController.publishQueue || ({})
    readonly property var publishQueueSummary: publishQueue.summary || ({})
    readonly property int queuedPublishableEventCount: publishQueueSummary.publishableEventCount === undefined
        ? (publishQueue.publishableEventIds || []).length
        : Number(publishQueueSummary.publishableEventCount || 0)
    readonly property int queuedBackupEventCount: publishQueueSummary.backupEventCount === undefined
        ? (publishQueue.backupEventIds || []).length
        : Number(publishQueueSummary.backupEventCount || 0)
    readonly property int queuedAvailableBlobCount: publishQueueSummary.availableBlobCount === undefined
        ? (publishQueue.availableBlobHashes || []).length
        : Number(publishQueueSummary.availableBlobCount || 0)
    readonly property int queuedMissingBlobCount: publishQueueSummary.missingBlobCount === undefined
        ? (publishQueue.missingBlobHashes || []).length
        : Number(publishQueueSummary.missingBlobCount || 0)
    readonly property int queuedSkippedGapCount: publishQueueSummary.skippedGapCount === undefined
        ? (publishQueue.skippedGaps || []).length
        : Number(publishQueueSummary.skippedGapCount || 0)
    readonly property int publishQueueIssueCount: queuedMissingBlobCount + queuedSkippedGapCount
    readonly property string publishQueueError: String(publishQueue.error || "")
    readonly property var storageHealth: chaftController.workspaceStorageHealth || ({})
    readonly property bool storageHealthKnown: storageHealth.workspaceId !== undefined
        || storageHealth.error !== undefined
    readonly property string storageHealthError: String(storageHealth.error || "")
    readonly property int storageTotalEventCount: Number(storageHealth.totalEventCount || 0)
    readonly property int storageServableEventCount: Number(storageHealth.servableEventCount || 0)
    readonly property int storageCorruptEventCount: Number(storageHealth.corruptEventCount || 0)
    readonly property int storagePoisonedMetadataCount: Number(storageHealth.poisonedServableMetadataCount || 0)
    readonly property int storagePromotableMetadataCount: Number(storageHealth.promotableServableMetadataCount || 0)
    readonly property int storageNonServableParseableEventCount: Number(storageHealth.nonServableParseableEventCount || 0)
    readonly property int storageHealthAttentionCount: storageCorruptEventCount
        + storageNonServableParseableEventCount
        + storagePoisonedMetadataCount
        + storagePromotableMetadataCount
    readonly property bool storageMetadataRepairSuggested: storagePoisonedMetadataCount > 0
        || storagePromotableMetadataCount > 0
    readonly property bool storageHealthHasIssue: storageHealthError.length > 0
        || storageHealthAttentionCount > 0


    function countOrLength(value, rows) { return peerLogic.countOrLength(value, rows) }
    function joinRequestStatusCount(rows, status) { return peerLogic.joinRequestStatusCount(rows, status) }
    function accessRequestCountLabel(count) { return peerLogic.accessRequestCountLabel(count) }
    function accessRequestBadgeLabel(count) { return peerLogic.accessRequestBadgeLabel(count) }
    function normalizedSettingsCategory(categoryId) { return peerLogic.normalizedSettingsCategory(categoryId) }
    function openSettings(categoryId) { return peerLogic.openSettings(categoryId) }
    function openPeopleAccess(focusInvite) { return peerLogic.openPeopleAccess(focusInvite) }
    function closeMainDestination(focusComposerAfterClose) { return peerLogic.closeMainDestination(focusComposerAfterClose) }
    function resetAccessRequestNotificationBaseline() { return peerLogic.resetAccessRequestNotificationBaseline() }
    function handleAccessRequestNotification() { return peerLogic.handleAccessRequestNotification() }
    function openAccessRequestsPanel() { return peerLogic.openAccessRequestsPanel() }
    function backupPeerTimeLabel(timestamp) { return peerLogic.backupPeerTimeLabel(timestamp) }
    function physicalMsTimeLabel(physicalMs) { return peerLogic.physicalMsTimeLabel(physicalMs) }
    function pendingAccessRequestReceiptLabel(row) { return peerLogic.pendingAccessRequestReceiptLabel(row) }
    function pendingAccessRequestStatusMessage(row) { return peerLogic.pendingAccessRequestStatusMessage(row) }
    function backupPeerSuspectScore(status) { return peerLogic.backupPeerSuspectScore(status) }
    function backupPeerStatusText(peerEndpoint) { return peerLogic.backupPeerStatusText(peerEndpoint) }
    function backupPeerStateLabel(peerEndpoint) { return peerLogic.backupPeerStateLabel(peerEndpoint) }
    function backupPeerStateColor(peerEndpoint) { return peerLogic.backupPeerStateColor(peerEndpoint) }
    function normalizedPeerEndpointHints() { return peerLogic.normalizedPeerEndpointHints() }
    function isPeerEndpointExpired(peer) { return peerLogic.isPeerEndpointExpired(peer) }
    function filteredPeerEndpointHints(backupOnly) { return peerLogic.filteredPeerEndpointHints(backupOnly) }
    function peerEndpointHintIsSupported(peer) { return peerLogic.peerEndpointHintIsSupported(peer) }
    function containsAsciiWhitespace(value) { return peerLogic.containsAsciiWhitespace(value) }
    function splitHostPort(address) { return peerLogic.splitHostPort(address) }
    function validTcpPort(port) { return peerLogic.validTcpPort(port) }
    function validDirectTcpHost(host, bracketedIpv6) { return peerLogic.validDirectTcpHost(host, bracketedIpv6) }
    function validNativeIrohAddrHost(host, bracketedIpv6) { return peerLogic.validNativeIrohAddrHost(host, bracketedIpv6) }
    function directTcpAddressIsValid(address) { return peerLogic.directTcpAddressIsValid(address) }
    function nativeIrohDirectAddrIsValid(address) { return peerLogic.nativeIrohDirectAddrIsValid(address) }
    function nativeIrohEndpointIdSyntaxIsValid(endpointId) { return peerLogic.nativeIrohEndpointIdSyntaxIsValid(endpointId) }
    function nativeIrohRelayUrlIsValid(relayUrl) { return peerLogic.nativeIrohRelayUrlIsValid(relayUrl) }
    function supportedPeerEndpointRouteKind(endpoint) { return peerLogic.supportedPeerEndpointRouteKind(endpoint) }
    function preferredSyncPeerEndpoint(unavailable) { return peerLogic.preferredSyncPeerEndpoint(unavailable) }
    function workspaceClosurePeerEndpoints(workspaceId) { return peerLogic.workspaceClosurePeerEndpoints(workspaceId) }
    function syncTeammateOptions() { return peerLogic.syncTeammateOptions() }
    function lastPeerContactLabel() { return peerLogic.lastPeerContactLabel() }
    function preferredInvitePeerEndpoint() { return peerLogic.preferredInvitePeerEndpoint() }
    function preferredManualBackupPeerEndpoint() { return peerLogic.preferredManualBackupPeerEndpoint() }
    function preferredRetryPeerEndpoint() { return peerLogic.preferredRetryPeerEndpoint() }
    function preferredBackupPeerEndpoint() { return peerLogic.preferredBackupPeerEndpoint() }
    function endpointRouteKind(endpoint) { return peerLogic.endpointRouteKind(endpoint) }
    function endpointRouteLabel(endpoint) { return peerLogic.endpointRouteLabel(endpoint) }
    function endpointIsBackupPeer(endpoint) { return peerLogic.endpointIsBackupPeer(endpoint) }
    function activePeerRouteLabel() { return peerLogic.activePeerRouteLabel() }
    function activePeerRouteDetail() { return peerLogic.activePeerRouteDetail() }
    function activePeerRouteIsWarning() { return peerLogic.activePeerRouteIsWarning() }
    function shortDeviceId(deviceId) { return peerLogic.shortDeviceId(deviceId) }
    function supportDeviceCodeLabel(deviceId) { return peerLogic.supportDeviceCodeLabel(deviceId) }
    function peerEndpointKindLabel(peer) { return peerLogic.peerEndpointKindLabel(peer) }
    function peerEndpointDetailLabel(peer) { return peerLogic.peerEndpointDetailLabel(peer) }
    function peerEndpointExpiryLabel(expiresAtMs) { return peerLogic.peerEndpointExpiryLabel(expiresAtMs) }
    function isBackupPeerSaved(peerEndpoint) { return peerLogic.isBackupPeerSaved(peerEndpoint) }
    function peerEndpointFormValue() { return peerLogic.peerEndpointFormValue() }
    function peerEndpointFormIsValid() { return peerLogic.peerEndpointFormIsValid() }
    function savePeerEndpointFromField() { return peerLogic.savePeerEndpointFromField() }
    function connectPeerEndpointFromField() { return peerLogic.connectPeerEndpointFromField() }
    function currentWorkspaceId() { return peerLogic.currentWorkspaceId() }
    function channelMuteKey(workspaceId, channelId) { return peerLogic.channelMuteKey(workspaceId, channelId) }
    function channelIdMuted(workspaceId, channelId) { return peerLogic.channelIdMuted(workspaceId, channelId) }
    function channelMuted(channel) { return peerLogic.channelMuted(channel) }
    function channelArchived(channel) { return peerLogic.channelArchived(channel) }
    function channelMemberCount(channel) { return peerLogic.channelMemberCount(channel) }
    function channelMemberDeviceIds(channel) { return peerLogic.channelMemberDeviceIds(channel) }
    function channelDirectMessageParticipantDeviceIds(channel) { return peerLogic.channelDirectMessageParticipantDeviceIds(channel) }
    function deviceIdListContains(deviceIds, deviceId) { return peerLogic.deviceIdListContains(deviceIds, deviceId) }
    function memberByDeviceId(deviceId) { return peerLogic.memberByDeviceId(deviceId) }
    function memberAvatarId(member) { return peerLogic.memberAvatarId(member) }
    function avatarIdForDevice(deviceId) { return peerLogic.avatarIdForDevice(deviceId) }
    function usedWorkspaceAvatarIds() { return peerLogic.usedWorkspaceAvatarIds() }
    function directMessageParticipantDeviceId(channel) { return peerLogic.directMessageParticipantDeviceId(channel) }
    function directMessageAvatarId(channel) { return peerLogic.directMessageAvatarId(channel) }
    function memberAccessRow(member, deviceId) { return peerLogic.memberAccessRow(member, deviceId) }
    function membersWithDeviceIds(deviceIds) { return peerLogic.membersWithDeviceIds(deviceIds) }
    function channelAccessHistory(channel) { return peerLogic.channelAccessHistory(channel) }
    function recentChannelAccessHistory(limit) { return peerLogic.recentChannelAccessHistory(limit) }
    function channelAccessHistoryRows(limit, expanded) { return peerLogic.channelAccessHistoryRows(limit, expanded) }
    function channelAccessHistoryToggleText(limit, expanded) { return statusLogic.channelAccessHistoryToggleText(limit, expanded) }
    function channelAccessHistoryActorText(row) { return statusLogic.channelAccessHistoryActorText(row) }
    function privateChannelGrantCandidates() { return statusLogic.privateChannelGrantCandidates() }
    function peopleCountLabel(count) { return statusLogic.peopleCountLabel(count) }
    function humanList(labels) { return statusLogic.humanList(labels) }
    function privateRoomAccessMemberLabels(limit, includeLocal) { return statusLogic.privateRoomAccessMemberLabels(limit, includeLocal) }
    function privateRoomAccessPeopleText() { return statusLogic.privateRoomAccessPeopleText() }
    function selectedChannelPeopleSummary() { return statusLogic.selectedChannelPeopleSummary() }
    function selectedConversationNoun() { return statusLogic.selectedConversationNoun() }
    function selectedMuteAccessibleName() { return statusLogic.selectedMuteAccessibleName() }
    function selectedMuteTooltip() { return statusLogic.selectedMuteTooltip() }
    function selectedTimelineEmptyText() { return statusLogic.selectedTimelineEmptyText() }
    function privateRoomKeyRefreshText() { return statusLogic.privateRoomKeyRefreshText() }
    function privateRoomKeyRefreshUnavailableReason() { return statusLogic.privateRoomKeyRefreshUnavailableReason() }
    function confirmRefreshSelectedPrivateRoomKey() { return statusLogic.confirmRefreshSelectedPrivateRoomKey() }
    function grantSelectedPrivateRoomAccess(comboBox) { return statusLogic.grantSelectedPrivateRoomAccess(comboBox) }
    function confirmRevokeSelectedChannelMember(deviceId, displayLabel) { return statusLogic.confirmRevokeSelectedChannelMember(deviceId, displayLabel) }
    function toggleSelectedChannelMuted() { return statusLogic.toggleSelectedChannelMuted() }
    function toggleSelectedChannelArchived() { return statusLogic.toggleSelectedChannelArchived() }
    function confirmLeaveSelectedPrivateRoom() { return statusLogic.confirmLeaveSelectedPrivateRoom() }
    function composerDraftKey(workspaceId, channelId) { return statusLogic.composerDraftKey(workspaceId, channelId) }
    function selectedComposerDraftKey() { return statusLogic.selectedComposerDraftKey() }
    function draftTextForChannel(channelId) { return statusLogic.draftTextForChannel(channelId) }
    function draftPreviewForChannel(channelId) { return statusLogic.draftPreviewForChannel(channelId) }
    function channelSidebarLabel(channel) { return statusLogic.channelSidebarLabel(channel) }
    function channelIsDirectMessage(channel) { return statusLogic.channelIsDirectMessage(channel) }
    function channelDisplayName(channel) { return statusLogic.channelDisplayName(channel) }
    function directMessageParticipantLabel(channel) { return statusLogic.directMessageParticipantLabel(channel) }
    function directMessageParticipantDeviceLabel(channel) { return statusLogic.directMessageParticipantDeviceLabel(channel) }
    function startDirectMessage(deviceId, displayLabel, source) { return statusLogic.startDirectMessage(deviceId, displayLabel, source) }
    function titleCaseLabel(label) { return statusLogic.titleCaseLabel(label) }
    function existingDirectMessageChannel(deviceId) { return statusLogic.existingDirectMessageChannel(deviceId) }
    function syncStatusColor(status) { return statusLogic.syncStatusColor(status) }
    function positiveUnreadCount(value) { return statusLogic.positiveUnreadCount(value) }
    function unreadCountFromRows(rows, workspaceId) { return statusLogic.unreadCountFromRows(rows, workspaceId) }
    function workspaceSummaryUnreadCount(summary) { return statusLogic.workspaceSummaryUnreadCount(summary) }
    function workspaceRailUnreadCount(workspace) { return statusLogic.workspaceRailUnreadCount(workspace) }
    function windowUnreadCount() { return statusLogic.windowUnreadCount() }
    function unreadCountTitleLabel(count) { return statusLogic.unreadCountTitleLabel(count) }
    function openNotificationTarget(workspaceId, channelId, messageId) { actionsLogic.openNotificationTarget(workspaceId, channelId, messageId) }
    readonly property alias notificationNavigation: actionsLogic
    function canOpenNotificationTarget() {
        return !appDialogs.overlayHasFocus() && !root.composerContextChangeBlocked()
    }
    function notificationWorkspaceScopeLabel() { return statusLogic.notificationWorkspaceScopeLabel() }
    function notificationScopeText() { return statusLogic.notificationScopeText() }
    function notificationQuietRoomsText() { return statusLogic.notificationQuietRoomsText() }
    function updateUnreadNotificationBaseline() { return statusLogic.updateUnreadNotificationBaseline() }
    function handleUnreadNotificationCountChanged() { return statusLogic.handleUnreadNotificationCountChanged() }
    function screenAvailableWidthLimit() { return statusLogic.screenAvailableWidthLimit() }
    function screenAvailableHeightLimit() { return statusLogic.screenAvailableHeightLimit() }
    function restoredWindowDimension(key, fallback, minimum, maximum) { return statusLogic.restoredWindowDimension(key, fallback, minimum, maximum) }
    function restoredWindowWidth() { return statusLogic.restoredWindowWidth() }
    function restoredWindowHeight() { return statusLogic.restoredWindowHeight() }
    function hasRestoredWindowPosition() { return statusLogic.hasRestoredWindowPosition() }
    function restoredWindowX() { return statusLogic.restoredWindowX() }
    function restoredWindowY() { return statusLogic.restoredWindowY() }
    function persistWindowGeometry() { return statusLogic.persistWindowGeometry() }
    function scheduleWindowGeometryPersist() { return statusLogic.scheduleWindowGeometryPersist() }

    function closeInspectorDetails() {
        if (root.compactInspectorVisible) {
            root.inspectorItemKey = ""
            root.compactInspectorOpen = false
        } else if (root.inspectorItemKey.length > 0) {
            root.inspectorItemKey = ""
        } else {
            root.compactInspectorOpen = false
        }
    }

    function toggleConversationInspector() {
        if (root.compactInspectorVisible || root.inspectorItemKey.length > 0
                || root.compactInspectorOpen) {
            root.closeInspectorDetails()
        } else if (root.pinnedInspectorAvailable) {
            chaftController.inspectorPinned = !chaftController.inspectorPinned
        } else {
            root.compactInspectorOpen = true
        }
    }
    function openConversationOverview() {
        root.inspectorItemKey = ""
        inspectorPane.activeSection = "room"
        if (root.pinnedInspectorAvailable) {
            chaftController.inspectorPinned = true
        } else {
            root.compactInspectorOpen = true
        }
    }

    function openNextUnreadConversation() {
        if (!root.runtimeWorkReady || root.unreadConversations.length === 0) {
            return false
        }
        var currentIndex = root.unreadConversations.findIndex(function(channel) {
            return channel.channelId === root.selectedChannelId
        })
        var next = root.unreadConversations[(currentIndex + 1) % root.unreadConversations.length]
        var channelId = String(next.channelId || "")
        if (channelId.length === 0) {
            return false
        }
        if (channelId === root.selectedChannelId) {
            root.clearMarkedUnread(channelId)
            root.timelineView.scrollToUnreadStartOrLatest()
            root.timelineView.forceActiveFocus()
            return true
        }
        if (!root.selectChannelId(channelId, false)) {
            return false
        }
        Qt.callLater(function() {
            if (root.selectedChannelId === channelId && root.conversationDestination) {
                root.timelineView.forceActiveFocus()
            }
        })
        return true
    }

    function roomActivity(channelId) {
        return (chaftController.roomActivityPreferences || ({}))[
            root.currentWorkspaceId() + "::" + String(channelId || "")] || ({})
    }

    function channelIsUnread(channel) {
        return !root.channelArchived(channel) && (Number(channel.unreadCount || 0) > 0
            || Boolean(root.roomActivity(channel.channelId).markedUnread))
    }

    function clearMarkedUnread(channelId) {
        if (root.roomActivity(channelId).markedUnread) {
            chaftController.setRoomActivityPreference(channelId, "markedUnread", false)
        }
    }

    function toggleRoomActivityPreference(preference) {
        var channelId = root.selectedChannelId
        if (!chaftController.setRoomActivityPreference(
                channelId, preference, !root.roomActivity(channelId)[preference])) {
            root.toastHost.show("error", "Couldn’t save this conversation preference.")
        }
    }
    function loadPersistedComposerDrafts() { return statusLogic.loadPersistedComposerDrafts() }
    function persistComposerDrafts() { return statusLogic.persistComposerDrafts() }
    function scheduleComposerDraftPersist() { return statusLogic.scheduleComposerDraftPersist() }
    function clearComposerDraftView() { return statusLogic.clearComposerDraftView() }
    function startDemoTour() { return statusLogic.startDemoTour() }
    function exitDemoTour() { return statusLogic.exitDemoTour() }
    function applyThemeChoice(themeId) { return statusLogic.applyThemeChoice(themeId) }
    function applyPendingSmokeArchivedChannelSelection() { return statusLogic.applyPendingSmokeArchivedChannelSelection() }
    function applyPendingSmokePrivateChannelDetailsSelection() { return statusLogic.applyPendingSmokePrivateChannelDetailsSelection() }
    function applyPendingSmokeSetupRoomAccessSelection() { return statusLogic.applyPendingSmokeSetupRoomAccessSelection() }
    function applyPendingSmokePrivateChannelInspectorSelection() { return statusLogic.applyPendingSmokePrivateChannelInspectorSelection() }
    function applySmokeUiState() { return projectionLogic.applySmokeUiState() }
    function openSmokeMemberRoles() { return projectionLogic.openSmokeMemberRoles() }
    function smokeMemberRolesFallbackOffset() { return projectionLogic.smokeMemberRolesFallbackOffset() }
    function scrollInspectorToPeople() { return projectionLogic.scrollInspectorToPeople() }
    function queueMessageDelete(messageId) { return projectionLogic.queueMessageDelete(messageId) }
    function pendingDeleteIdsForRows() { return projectionLogic.pendingDeleteIdsForRows() }
    function schedulePendingDeleteTimer() { return projectionLogic.schedulePendingDeleteTimer() }
    function undoMessageDelete(messageId) { return projectionLogic.undoMessageDelete(messageId) }
    function dispatchMessageDelete(pending) { return projectionLogic.dispatchMessageDelete(pending) }
    function completeMessageDelete(workspaceId, messageId, success, message) { return projectionLogic.completeMessageDelete(workspaceId, messageId, success, message) }
    function flushExpiredPendingDeletes() { return projectionLogic.flushExpiredPendingDeletes() }
    function flushPendingDeletes() { return projectionLogic.flushPendingDeletes() }
    function isIncomingTimelineMessage(item) { return projectionLogic.isIncomingTimelineMessage(item) }
    function copyTimelineItem(item) { return projectionLogic.copyTimelineItem(item) }
    function timelineWithUnreadDivider(items) { return projectionLogic.timelineWithUnreadDivider(items) }
    function saveDraftForKey(key, text) { return projectionLogic.saveDraftForKey(key, text) }
    function saveSelectedDraftText(text) { return projectionLogic.saveSelectedDraftText(text) }
    function saveCurrentDraft() { return projectionLogic.saveCurrentDraft() }
    function messageEditDraftKey(workspaceId, channelId, messageId) { return projectionLogic.messageEditDraftKey(workspaceId, channelId, messageId) }
    function saveMessageEditDraft(target, text) { return projectionLogic.saveMessageEditDraft(target, text) }
    function discardMessageEditDraft(target) { return projectionLogic.discardMessageEditDraft(target) }
    function restoreSelectedDraft(focusDraft) { return projectionLogic.restoreSelectedDraft(focusDraft) }
    function clearDraftForChannel(channelId) { return projectionLogic.clearDraftForChannel(channelId) }
    function clearDraftForWorkspaceChannel(workspaceId, channelId) { return projectionLogic.clearDraftForWorkspaceChannel(workspaceId, channelId) }
    function saveComposerReplyDraft(workspaceId, channelId, item) { return projectionLogic.saveComposerReplyDraft(workspaceId, channelId, item) }
    function pendingAttachmentName(filePath) { return projectionLogic.pendingAttachmentName(filePath) }
    function timelineWithPendingComposerFeedback() { return projectionLogic.timelineWithPendingComposerFeedback() }
    function beginComposerOperation(kind, workspaceId, channelId, replyToMessageId, messageId, text, filePaths) { return projectionLogic.beginComposerOperation(kind, workspaceId, channelId, replyToMessageId, messageId, text, filePaths) }
    function clearPendingComposerOperation() { return projectionLogic.clearPendingComposerOperation() }
    function pendingComposerContextMatches(kind, workspaceId, channelId, replyToMessageId, messageId) { return projectionLogic.pendingComposerContextMatches(kind, workspaceId, channelId, replyToMessageId, messageId) }
    function isPrivateRoomKeyPendingError(message) { return projectionLogic.isPrivateRoomKeyPendingError(message) }
    function friendlyComposerFailure(message, fallback) { return projectionLogic.friendlyComposerFailure(message, fallback) }
    function rememberPrivateRoomKeyPending(workspaceId, channelId, message) { return projectionLogic.rememberPrivateRoomKeyPending(workspaceId, channelId, message) }
    function completePendingMessageSend(workspaceId, channelId, replyToMessageId, success, message) { return projectionLogic.completePendingMessageSend(workspaceId, channelId, replyToMessageId, success, message) }
    function completePendingMessageEdit(workspaceId, messageId, success, message) { return projectionLogic.completePendingMessageEdit(workspaceId, messageId, success, message) }
    function completePendingAttachmentSend(workspaceId, channelId, replyToMessageId, sentPaths, message) { return projectionLogic.completePendingAttachmentSend(workspaceId, channelId, replyToMessageId, sentPaths, message) }
    function queueCountLabel(value, singular, plural) { return projectionLogic.queueCountLabel(value, singular, plural) }
    function publishQueueStatusText() { return projectionLogic.publishQueueStatusText() }
    function publishQueueDetailText() { return projectionLogic.publishQueueDetailText() }
    function storageHealthStatusText() { return projectionLogic.storageHealthStatusText() }
    function storageHealthDetailText() { return projectionLogic.storageHealthDetailText() }
    function backupDeviceReviewCount() { return projectionLogic.backupDeviceReviewCount() }
    function safetyChatStatusText() { return projectionLogic.safetyChatStatusText() }
    function safetyNextActionText() { return projectionLogic.safetyNextActionText() }
    function safetySupportDetailText() { return projectionLogic.safetySupportDetailText() }
    function safetySupportCopyText() { return projectionLogic.safetySupportCopyText() }
    function channelActivityLabel(channel) { return projectionLogic.channelActivityLabel(channel) }
    function compactInlineText(value, fallback) { return projectionLogic.compactInlineText(value, fallback) }
    function replyTargetLabel(item) { return projectionLogic.replyTargetLabel(item) }
    function threadReplyCountForItem(item) { return projectionLogic.threadReplyCountForItem(item) }
    function threadReplyPreviewsForItem(item) { return projectionLogic.threadReplyPreviewsForItem(item) }
    function byteSizeLabel(byteLen) { return projectionLogic.byteSizeLabel(byteLen) }
    function attachmentDetailLabel(attachment) { return projectionLogic.attachmentDetailLabel(attachment) }
    function timelineItemKey(item) { return projectionLogic.timelineItemKey(item) }
    function currentInspectorItem() { return projectionLogic.currentInspectorItem() }
    function selectInspectorItem(item) { return projectionLogic.selectInspectorItem(item) }
    function timelineMessageItemById(messageId) { return projectionLogic.timelineMessageItemById(messageId) }
    function positionTimelineMessageById(messageId) { return projectionLogic.positionTimelineMessageById(messageId) }
    function selectedTimelineContainsMessageId(messageId) { return projectionLogic.selectedTimelineContainsMessageId(messageId) }
    function openTimelineMessageById(messageId) { return projectionLogic.openTimelineMessageById(messageId) }
    function dismissSelectedSendIssue() { projectionLogic.setSendIssue(root.selectedComposerDraftKey(), null) }
    function showMessageSendFailure(workspaceId, channelId, message) { projectionLogic.showMessageSendFailure(workspaceId, channelId, message) }
    readonly property var selectedSendIssue: projectionLogic.sendIssues[root.selectedComposerDraftKey()] || null
    function clearTimelineMessageContext() { projectionLogic.messageContext = null }
    function returnToLatestTimeline() {
        if (chaftController.loadChannelTimelineLatest(root.selectedChannelId)) {
            clearTimelineMessageContext()
            root.timelineView.resetToLatestOnNextModel()
        }
    }
    function countMissingHistoryGaps(items) { return projectionLogic.countMissingHistoryGaps(items) }
    function countInvalidSignatures(items) { return projectionLogic.countInvalidSignatures(items) }
    function countLoadedMessages(items) { return projectionLogic.countLoadedMessages(items) }
    function countLockedMessages(items) { return projectionLogic.countLockedMessages(items) }
    function attachmentsFromTimeline(items, limit) { return projectionLogic.attachmentsFromTimeline(items, limit) }
    function reactionTotal(reactions) { return projectionLogic.reactionTotal(reactions) }
    function openMessageReactionDetails(item, reaction, source) { return reactionDetailsDialog.present(item, reaction, source) }
    function reactionKeyCount(reactions) { return identityLogic.reactionKeyCount(reactions) }
    function reactionDistinctCountForItem(item) { return identityLogic.reactionDistinctCountForItem(item) }
    function itemAuthorLabel(item) { return identityLogic.itemAuthorLabel(item) }
    function timelineKindLabel(item) { return identityLogic.timelineKindLabel(item) }
    function timelineItemInSelectedChannel(item) { return identityLogic.timelineItemInSelectedChannel(item) }
    function timelineItemMatchesSearch(item) { return identityLogic.timelineItemMatchesSearch(item) }
    function channelMatchesSearch(channel) { return identityLogic.channelMatchesSearch(channel) }
    function filteredChannelRows() { return identityLogic.filteredChannelRows() }
    function loadedChannelById(channelId) { return identityLogic.loadedChannelById(channelId) }
    function resolvedChannelById(channelId) { return identityLogic.resolvedChannelById(channelId) }
    function searchChannelById(channelId) { return identityLogic.searchChannelById(channelId) }
    function channelSearchResultById(channelId) { return identityLogic.channelSearchResultById(channelId) }
    function channelById(channelId) { return identityLogic.channelById(channelId) }
    function loadedChannelId(channelId) { return identityLogic.loadedChannelId(channelId) }
    function hasChannelId(channelId) { return identityLogic.hasChannelId(channelId) }
    function requestChannelPageForId(channelId) { return identityLogic.requestChannelPageForId(channelId) }
    function requestChannelTimelineForId(channelId) { return identityLogic.requestChannelTimelineForId(channelId) }
    function requestSelectedChannelTimelineIfNeeded() { return identityLogic.requestSelectedChannelTimelineIfNeeded() }
    function scheduleControllerIdleWork() { return identityLogic.scheduleControllerIdleWork() }
    function ensureSelectedChannelInSnapshot() { return identityLogic.ensureSelectedChannelInSnapshot() }
    function channelNameForId(channelId) { return identityLogic.channelNameForId(channelId) }
    function searchTimelineItemWithChannelName(item) { return identityLogic.searchTimelineItemWithChannelName(item) }
    function messageSearchHitCountLabel() { return identityLogic.messageSearchHitCountLabel() }
    function searchStatusText() { return identityLogic.searchStatusText() }
    function localDeviceDisplayName() { return identityLogic.localDeviceDisplayName() }
    function localDeviceAvatarId() { return identityLogic.localDeviceAvatarId() }
    function localLinkedPersonDisplayName() { return identityLogic.localLinkedPersonDisplayName() }
    function localLinkedPersonAvatarId() { return identityLogic.localLinkedPersonAvatarId() }
    function localDeviceMembershipReady() { return identityLogic.localDeviceMembershipReady() }
    function pendingEntryDisplayNameConfirmed() { return identityLogic.pendingEntryDisplayNameConfirmed() }
    function pendingEntryDisplayNameRequestForCurrentWorkspace() { return identityLogic.pendingEntryDisplayNameRequestForCurrentWorkspace() }
    function persistPendingEntryDisplayNameState(status) { return identityLogic.persistPendingEntryDisplayNameState(status) }
    function clearPendingEntryDisplayNamePersistence(key, requestId) { return identityLogic.clearPendingEntryDisplayNamePersistence(key, requestId) }
    function restorePendingEntryDisplayNameFromRequests() { return identityLogic.restorePendingEntryDisplayNameFromRequests() }
    function schedulePendingEntryDisplayNameRetry() { return identityLogic.schedulePendingEntryDisplayNameRetry() }
    function schedulePendingEntryDisplayNameReconciliation() { return identityLogic.schedulePendingEntryDisplayNameReconciliation() }
    function reconcilePendingEntryDisplayName() { return identityLogic.reconcilePendingEntryDisplayName() }
    function applyPendingEntryDisplayName() { return identityLogic.applyPendingEntryDisplayName() }
    function handleDeviceProfileUpdateFinished(workspaceId, displayName, success, message) { return identityLogic.handleDeviceProfileUpdateFinished(workspaceId, displayName, success, message) }
    function completePendingEntryDisplayName() { return identityLogic.completePendingEntryDisplayName() }
    function clearPendingEntryDisplayName() { return identityLogic.clearPendingEntryDisplayName() }
    function memberLabel(member) { return identityLogic.memberLabel(member) }
    function unnamedPersonLabel(deviceId) { return identityLogic.unnamedPersonLabel(deviceId) }
    function memberInitial(member) { return identityLogic.memberInitial(member) }
    function normalizedRole(role) { return identityLogic.normalizedRole(role) }
    function normalizedWorkspaceAccessPolicy(policy) { return identityLogic.normalizedWorkspaceAccessPolicy(policy) }
    function workspaceAccessPolicyLabel(policy) { return identityLogic.workspaceAccessPolicyLabel(policy) }
    function workspaceAccessPolicyDescription(policy) { return identityLogic.workspaceAccessPolicyDescription(policy) }
    function workspaceAccessPolicyAllowsRequests(policy) { return identityLogic.workspaceAccessPolicyAllowsRequests(policy) }
    function roleLabel(role) { return identityLogic.roleLabel(role) }
    function roleDescription(role) { return identityLogic.roleDescription(role) }
    function localMember() { return identityLogic.localMember() }
    function localRole() { return identityLogic.localRole() }
    function canManageWorkspaceAccess() { return identityLogic.canManageWorkspaceAccess() }
    function canManageWorkspaceOwners() { return identityLogic.canManageWorkspaceOwners() }
    function workspaceAccessUnavailableReason() { return identityLogic.workspaceAccessUnavailableReason() }
    function memberRoleOptions(member) { return identityLogic.memberRoleOptions(member) }
    function canChangeMemberRole(member) { return identityLogic.canChangeMemberRole(member) }
    function memberRoleUnavailableReason(member) { return identityLogic.memberRoleUnavailableReason(member) }
    function canRemoveMember(member) { return identityLogic.canRemoveMember(member) }
    function memberRemovalUnavailableReason(member) { return identityLogic.memberRemovalUnavailableReason(member) }
    function confirmMemberRemoval(deviceId, displayLabel, member, expectedMembershipEventId) { return identityLogic.confirmMemberRemoval(deviceId, displayLabel, member, expectedMembershipEventId) }
    function confirmMemberRoleChange(deviceId, displayLabel, role, member) { return credentialLogic.confirmMemberRoleChange(deviceId, displayLabel, role, member) }
    function inviteExpiresAtIso(days) { return credentialLogic.inviteExpiresAtIso(days) }
    function inviteExpiryLabel(expiresAt) { return credentialLogic.inviteExpiryLabel(expiresAt) }
    function inviteExpired(expiresAt) { return credentialLogic.inviteExpired(expiresAt) }
    function inviteIsPeerShareable(invite) { return credentialLogic.inviteIsPeerShareable(invite) }
    function inviteMaxClaims(invite) { return credentialLogic.inviteMaxClaims(invite) }
    function inviteClaimCount(invite) { return credentialLogic.inviteClaimCount(invite) }
    function inviteRemainingClaims(invite) { return credentialLogic.inviteRemainingClaims(invite) }
    function inviteClaimLimitLabel(invite) { return credentialLogic.inviteClaimLimitLabel(invite) }
    function inviteClaimAvailabilityLabel(invite) { return credentialLogic.inviteClaimAvailabilityLabel(invite) }
    function inviteClaimUsageLabel(invite) { return credentialLogic.inviteClaimUsageLabel(invite) }
    function inviteApprovalLabel(policy) { return credentialLogic.inviteApprovalLabel(policy) }
    function inviteApprovalBlocksJoin(policy) { return credentialLogic.inviteApprovalBlocksJoin(policy) }
    function inviteSyncExpectation(invite, fallbackPeerEndpoint) { return credentialLogic.inviteSyncExpectation(invite, fallbackPeerEndpoint) }
    function inviteSyncExpectationLabel(invite, fallbackPeerEndpoint) { return credentialLogic.inviteSyncExpectationLabel(invite, fallbackPeerEndpoint) }
    function inviteSyncExpectationMessage(invite, fallbackPeerEndpoint) { return credentialLogic.inviteSyncExpectationMessage(invite, fallbackPeerEndpoint) }
    function isOpenMlsKeyPackage(keyPackage) { return credentialLogic.isOpenMlsKeyPackage(keyPackage) }
    function workspaceInitial(workspace) { return credentialLogic.workspaceInitial(workspace) }
    function workspaceDisplayName(workspace) { return credentialLogic.workspaceDisplayName(workspace) }
    function workspaceRailItemsForSummaries(summaries) { return credentialLogic.workspaceRailItemsForSummaries(summaries) }
    function openWorkspaceEntry(mode, intent) { return credentialLogic.openWorkspaceEntry(mode, intent) }
    function readyApprovalRequestIdForInvite(invite) { return credentialLogic.readyApprovalRequestIdForInvite(invite) }
    function openReceivedApprovalInvite(forceOpen, requestId, fromInviteForm) { return credentialLogic.openReceivedApprovalInvite(forceOpen, requestId, fromInviteForm) }
    function openWorkspaceRequests() {
        root.addWorkspacePopup.close()
        root.workspaceRequestsDialog.open()
    }
    function openAddWorkspaceChooser() { return credentialLogic.openAddWorkspaceChooser() }
    function chooseWorkspaceEntry(mode, intent) { return credentialLogic.chooseWorkspaceEntry(mode, intent) }
    function chooseDemoWorkspace() { return credentialLogic.chooseDemoWorkspace() }
    function openWorkspaceCredentialFile() { return credentialLogic.openWorkspaceCredentialFile() }
    function parsedJsonObject(text) { return credentialLogic.parsedJsonObject(text) }
    function artifactPayloadFromLink(text) { return credentialLogic.artifactPayloadFromLink(text) }
    function credentialObjectFromArtifactObject(parsed) { return credentialLogic.credentialObjectFromArtifactObject(parsed) }
    function credentialPayloadText(credentials) { return credentialLogic.credentialPayloadText(credentials) }
    function parsedCredentialObject(credentials) { return credentialLogic.parsedCredentialObject(credentials) }
    function credentialJsonForImport(credentials, passphrase) { return credentialLogic.credentialJsonForImport(credentials, passphrase) }
    function credentialUsesWorkspaceKey(credentials) { return credentialLogic.credentialUsesWorkspaceKey(credentials) }
    function credentialPeerEndpoint(credentials) { return credentialLogic.credentialPeerEndpoint(credentials) }
    function credentialWorkspaceId(credentials) { return credentialLogic.credentialWorkspaceId(credentials) }
    function credentialRecoveryBundleObject(parsed) { return credentialLogic.credentialRecoveryBundleObject(parsed) }
    function credentialWorkspaceKeyObject(parsed) { return credentialLogic.credentialWorkspaceKeyObject(parsed) }
    function shortAccessIdentifier(value) { return credentialLogic.shortAccessIdentifier(value) }
    function credentialSummaryRow(label, value) { return credentialLogic.credentialSummaryRow(label, value) }
    function workspaceCardAdminLabel(card) { return credentialLogic.workspaceCardAdminLabel(card) }
    function workspaceCardRequestRouteLabel(card) { return credentialLogic.workspaceCardRequestRouteLabel(card) }
    function credentialImportSummary(credentials, peerEndpoint, passphrase) { return credentialLogic.credentialImportSummary(credentials, peerEndpoint, passphrase) }
    function credentialCanSubmit(credentials, passphrase) { return credentialLogic.credentialCanSubmit(credentials, passphrase) }
    function credentialImportFailureSummary(source, status) { return credentialLogic.credentialImportFailureSummary(source, status) }
    function clearPendingWorkspaceImport() { return credentialLogic.clearPendingWorkspaceImport() }
    function handleWorkspaceCredentialImportFinished(source, workspaceId, success, message, bootstrapRoutes, errorCode, profileReceipt) { return credentialLogic.handleWorkspaceCredentialImportFinished(source, workspaceId, success, message, bootstrapRoutes, errorCode, profileReceipt) }
    function workspaceCredentialApprovalContext(credentials) { return credentialLogic.workspaceCredentialApprovalContext(credentials) }
    function rebindWorkspaceEntryIdentity(credentials) { return credentialLogic.rebindWorkspaceEntryIdentity(credentials) }
    function loadWorkspaceCredentialText(text) { return credentialLogic.loadWorkspaceCredentialText(text) }
    function loadWorkspaceCredentialUrl(fileUrl) { return credentialLogic.loadWorkspaceCredentialUrl(fileUrl) }
    function submitWorkspaceCreate() { return credentialLogic.submitWorkspaceCreate() }
    function handleWorkspaceCreateFinished(workspaceId, success, selected, message) { return credentialLogic.handleWorkspaceCreateFinished(workspaceId, success, selected, message) }
    function keyKitReminderPending(workspaceId) { return credentialLogic.keyKitReminderPending(workspaceId) }
    function setKeyKitReminder(workspaceId, pending) { return actionsLogic.setKeyKitReminder(workspaceId, pending) }
    function openPostCreateCheckpointIfReady() { return actionsLogic.openPostCreateCheckpointIfReady() }
    function openPostCreateBackupPrompt() { return actionsLogic.openPostCreateBackupPrompt() }
    function showMessageKeyBackupReminder(workspaceId) { return actionsLogic.showMessageKeyBackupReminder(workspaceId) }
    function openMessageKeyBackup(workspaceId) { return actionsLogic.openMessageKeyBackup(workspaceId) }
    function submitWorkspaceJoin() { return actionsLogic.submitWorkspaceJoin() }
    function selectedChannelIndex() { return actionsLogic.selectedChannelIndex() }
    function composerContextChangeBlocked(requireIdle) { return actionsLogic.composerContextChangeBlocked(requireIdle) }
    function lockWorkspace() { return actionsLogic.lockWorkspace() }
    function selectChannelAtIndex(channelIndex, focusDraft) { return actionsLogic.selectChannelAtIndex(channelIndex, focusDraft) }
    function selectChannelId(channelId, focusDraft) { return actionsLogic.selectChannelId(channelId, focusDraft) }
    function selectChannelByOffset(offset) { return actionsLogic.selectChannelByOffset(offset) }
    function selectedWorkspaceIndex() { return actionsLogic.selectedWorkspaceIndex() }
    function selectWorkspaceAtIndex(workspaceIndex) { return actionsLogic.selectWorkspaceAtIndex(workspaceIndex) }
    function selectWorkspaceId(workspaceId) { return actionsLogic.selectWorkspaceId(workspaceId) }
    function selectWorkspaceByOffset(offset) { return actionsLogic.selectWorkspaceByOffset(offset) }
    function focusSearch() { return actionsLogic.focusSearch() }
    function focusComposer() { return actionsLogic.focusComposer() }
    function resetTimelineForChannelContext() { return actionsLogic.resetTimelineForChannelContext() }
    function activateSearchResult() { return actionsLogic.activateSearchResult() }
    function dismissFocusedState() { return actionsLogic.dismissFocusedState() }
    function scheduleMarkSelectedChannelRead() { return actionsLogic.scheduleMarkSelectedChannelRead() }
    function markSelectedChannelRead() { return actionsLogic.markSelectedChannelRead() }
    function beginEditMessage(messageId, body) { return actionsLogic.beginEditMessage(messageId, body) }
    function cancelEditMessage() { return actionsLogic.cancelEditMessage() }
    function resumeMessageEdit() { return actionsLogic.resumeMessageEdit() }
    function leaveMessageEditor(focusDraft) { return actionsLogic.leaveMessageEditor(focusDraft) }
    function beginReplyMessage(item) { return actionsLogic.beginReplyMessage(item) }
    function cancelReplyMessage() { return actionsLogic.cancelReplyMessage() }
    function localPathFromUrl(fileUrl) { return actionsLogic.localPathFromUrl(fileUrl) }
    function copyTextToClipboard(text, label) { return actionsLogic.copyTextToClipboard(text, label) }
    function keyTransferObject() { return actionsLogic.keyTransferObject() }
    function keyTransferIsInvitePackage() { return actionsLogic.keyTransferIsInvitePackage() }
    function keyTransferIsInviteResponse() { return actionsLogic.keyTransferIsInviteResponse() }
    function keyTransferIsJoinRequest() { return actionsLogic.keyTransferIsJoinRequest() }
    function keyTransferIsWorkspaceCard() { return actionsLogic.keyTransferIsWorkspaceCard() }
    function workspaceCardObjectFromCredentials(credentials) { return actionsLogic.workspaceCardObjectFromCredentials(credentials) }
    function workspaceCardLabel(card) { return actionsLogic.workspaceCardLabel(card) }
    function keyTransferIsRecoveryBundle() { return actionsLogic.keyTransferIsRecoveryBundle() }
    function keyTransferIsAccessFile() { return actionsLogic.keyTransferIsAccessFile() }
    function keyTransferLabel() { return actionsLogic.keyTransferLabel() }
    function inviteArtifactObject(invite) { return actionsLogic.inviteArtifactObject(invite) }
    function joinRequestArtifactObject(request) { return actionsLogic.joinRequestArtifactObject(request) }
    function workspaceCardArtifactObject(card) { return actionsLogic.workspaceCardArtifactObject(card) }
    function keyTransferArtifactObject() { return actionsLogic.keyTransferArtifactObject() }
    function credentialArtifactForFileText(text) { return actionsLogic.credentialArtifactForFileText(text) }
    function artifactLink(prefix, artifact) { return actionsLogic.artifactLink(prefix, artifact) }
    function keyTransferCopyText() { return actionsLogic.keyTransferCopyText() }
    function keyTransferCopyLabel() { return actionsLogic.keyTransferCopyLabel() }
    function keyTransferFileText() { return actionsLogic.keyTransferFileText() }
    function keyTransferFileExtension(label) { return actionsLogic.keyTransferFileExtension(label) }
    function keyTransferNameFilters(label) { return actionsLogic.keyTransferNameFilters(label) }
    function workspaceCredentialNameFilters(restoreMode) { return actionsLogic.workspaceCredentialNameFilters(restoreMode) }
    function fileNameSegment(value, fallback, maxLength) { return actionsLogic.fileNameSegment(value, fallback, maxLength) }
    function artifactSuggestedFileName(artifact, label) { return actionsLogic.artifactSuggestedFileName(artifact, label) }
    function keyTransferSuggestedFileName(label) { return actionsLogic.keyTransferSuggestedFileName(label) }
    function fileUrlFromLocalPath(path) { return actionsLogic.fileUrlFromLocalPath(path) }
    function keyTransferSuggestedFileUrl(label) { return actionsLogic.keyTransferSuggestedFileUrl(label) }
    function credentialSuggestedFileUrl(text, label) { return actionsLogic.credentialSuggestedFileUrl(text, label) }
    function suggestedFileUrl(fileName) { return actionsLogic.suggestedFileUrl(fileName) }
    function joinRequestSourceLabel(request) { return actionsLogic.joinRequestSourceLabel(request) }
    function copyMap(source) { return actionsLogic.copyMap(source) }
    function pendingAccessRequestRows(requests) { return actionsLogic.pendingAccessRequestRows(requests) }
    function pendingAccessRequestRowByKey(key) { return actionsLogic.pendingAccessRequestRowByKey(key) }
    function pendingAccessRequestRowByRequestId(requestId) { return actionsLogic.pendingAccessRequestRowByRequestId(requestId) }
    function recordPendingAccessRequestFromArtifact(status, artifactText, selectedAvatarId) { return lifecycleLogic.recordPendingAccessRequestFromArtifact(status, artifactText, selectedAvatarId) }
    function recordPendingAccessRequestFromCurrentJoinRequest(status, autoJoin) { return lifecycleLogic.recordPendingAccessRequestFromCurrentJoinRequest(status, autoJoin) }
    function pendingAccessRequestCopyText(row) { return lifecycleLogic.pendingAccessRequestCopyText(row) }
    function copyPendingAccessRequest(row) { return lifecycleLogic.copyPendingAccessRequest(row) }
    function openSavePendingAccessRequestDialog(row) { return lifecycleLogic.openSavePendingAccessRequestDialog(row) }
    function pendingAccessRequestPayload(row) { return lifecycleLogic.pendingAccessRequestPayload(row) }
    function updatePendingAccessRequestStatus(row, status, error) { return lifecycleLogic.updatePendingAccessRequestStatus(row, status, error) }
    function sendPendingAccessRequest(row) { return lifecycleLogic.sendPendingAccessRequest(row) }
    function pullPendingAccessRequestResponse(row, userInitiated) { return lifecycleLogic.pullPendingAccessRequestResponse(row, userInitiated) }
    function checkPendingAccessRequestResponse(row) { return lifecycleLogic.checkPendingAccessRequestResponse(row) }
    function autoCheckPendingAccessRequestResponse() { return lifecycleLogic.autoCheckPendingAccessRequestResponse() }
    function setPendingAccessRequestReminderHidden(row, hidden) { return lifecycleLogic.setPendingAccessRequestReminderHidden(row, hidden) }
    function dismissPendingAccessRequest(row) { return lifecycleLogic.dismissPendingAccessRequest(row) }
    function confirmDismissPendingAccessRequest(row) { return lifecycleLogic.confirmDismissPendingAccessRequest(row) }
    function clearPendingAccessRequestForRequestId(requestId) { return lifecycleLogic.clearPendingAccessRequestForRequestId(requestId) }
    function clearPendingAccessRequestForWorkspace(workspaceId) { return lifecycleLogic.clearPendingAccessRequestForWorkspace(workspaceId) }
    function outputPathWithExtension(path, extension) { return lifecycleLogic.outputPathWithExtension(path, extension) }
    function copyKeyTransferArtifact(label) { return lifecycleLogic.copyKeyTransferArtifact(label) }
    function nextKeyTransferFileSaveToken() { return lifecycleLogic.nextKeyTransferFileSaveToken() }
    function openSaveKeyTransferDialog(label, operationToken, trackPendingAccessRequest) { return lifecycleLogic.openSaveKeyTransferDialog(label, operationToken, trackPendingAccessRequest) }
    function inspectorBodyCopyText() { return lifecycleLogic.inspectorBodyCopyText() }
    function copyInspectorBody() { return lifecycleLogic.copyInspectorBody() }
    function copyInspectorEventId() { return lifecycleLogic.copyInspectorEventId() }
    function copyInspectorMessageId() { return lifecycleLogic.copyInspectorMessageId() }
    function attachmentSelectorFor(attachment) { return lifecycleLogic.attachmentSelectorFor(attachment) }
    function copyAttachmentSelector(attachment) { return lifecycleLogic.copyAttachmentSelector(attachment) }
    function attachmentPreviewsForItem(item) { return lifecycleLogic.attachmentPreviewsForItem(item) }
    function attachmentTotalCountForItem(item) { return lifecycleLogic.attachmentTotalCountForItem(item) }
    function attachmentOverflowLabelForItem(item) { return lifecycleLogic.attachmentOverflowLabelForItem(item) }
    function openSaveAttachmentDialog(messageId, attachment) { return lifecycleLogic.openSaveAttachmentDialog(messageId, attachment) }
    function attachmentFetchState(messageId, selector) { return lifecycleLogic.attachmentFetchState(messageId, selector) }
    function fetchAttachment(messageId, attachment, address, catalog) { return lifecycleLogic.fetchAttachment(messageId, attachment, address, catalog) }
    function finishAttachmentFetch(workspaceId, outcome, receivedBlobHashes) { return lifecycleLogic.finishAttachmentFetch(workspaceId, outcome, receivedBlobHashes) }
    function showAttachmentSaveResult(outputPath, success, message) { return lifecycleLogic.showAttachmentSaveResult(outputPath, success, message) }
    function syncSelectedPeerIfReady() { return lifecycleLogic.syncSelectedPeerIfReady() }
    function scheduleImmediatePeerSync() { return lifecycleLogic.scheduleImmediatePeerSync() }
    function flushImmediatePeerSync() { return lifecycleLogic.flushImmediatePeerSync() }
    function reconcileHostedRuntimeIfReady() { return lifecycleLogic.reconcileHostedRuntimeIfReady() }
    function rememberJoinWaitingForPeer(workspaceId, notify, source, privateRoomCount, bootstrapRoutes, primaryEndpoint) { return lifecycleLogic.rememberJoinWaitingForPeer(workspaceId, notify, source, privateRoomCount, bootstrapRoutes, primaryEndpoint) }
    function clearJoinWaitingForPeer(workspaceId) { return lifecycleLogic.clearJoinWaitingForPeer(workspaceId) }
    function historySyncStatusSucceeded(status) { return lifecycleLogic.historySyncStatusSucceeded(status) }
    function firstSyncWaitingTitleText() { return lifecycleLogic.firstSyncWaitingTitleText() }
    function recoveryPrivateRoomRestoreText() { return lifecycleLogic.recoveryPrivateRoomRestoreText() }
    function firstSyncWaitingDetailText() { return lifecycleLogic.firstSyncWaitingDetailText() }
    function firstSyncWaitingActionLabel() { return lifecycleLogic.firstSyncWaitingActionLabel() }
    function firstSyncWaitingHelpNeedText() { return lifecycleLogic.firstSyncWaitingHelpNeedText() }
    function firstSyncWaitingHelpCopyText() { return lifecycleLogic.firstSyncWaitingHelpCopyText() }
    function copyFirstSyncWaitingHelpNote() { return lifecycleLogic.copyFirstSyncWaitingHelpNote() }
    function confirmHideFirstSyncWaiting() { return lifecycleLogic.confirmHideFirstSyncWaiting() }
    function focusPeerAddressField() { return lifecycleLogic.focusPeerAddressField() }
    function handleFirstSyncWaitingAction() { return lifecycleLogic.handleFirstSyncWaitingAction() }
    function pendingJoinPeerEndpointTargetsCurrentWorkspace() { return lifecycleLogic.pendingJoinPeerEndpointTargetsCurrentWorkspace() }
    function pullPendingJoinPeerIfReady() { return lifecycleLogic.pullPendingJoinPeerIfReady() }
    function handleFirstHistoryCheckFinished(workspaceId, outcome) { return lifecycleLogic.handleFirstHistoryCheckFinished(workspaceId, outcome) }
    function repairHistoryFromPeer() { return lifecycleLogic.repairHistoryFromPeer() }
    function syncWorkspaceFromPreferredPeer() { return lifecycleLogic.syncWorkspaceFromPreferredPeer() }
    function checkSelectedPrivateRoomKey() { return lifecycleLogic.checkSelectedPrivateRoomKey() }
    function publishWorkspaceToPreferredPeer() { return lifecycleLogic.publishWorkspaceToPreferredPeer() }
    function backupWorkspaceToPreferredPeer() { return lifecycleLogic.backupWorkspaceToPreferredPeer() }
    function pullWorkspaceFromPreferredPeer() { return lifecycleLogic.pullWorkspaceFromPreferredPeer() }
    function retryBlobTransfersWithPreferredPeers() { return lifecycleLogic.retryBlobTransfersWithPreferredPeers() }
    function repairStorageMetadata() { return lifecycleLogic.repairStorageMetadata() }
    function messageShareTarget(eventId) { return lifecycleLogic.messageShareTarget(eventId) }
    function confirmMessageShare(target) { return lifecycleLogic.confirmMessageShare(target) }
    function backupConfiguredPeerIfReady() { return lifecycleLogic.backupConfiguredPeerIfReady() }


    onSelectedChannelIdChanged: {
        root.editingTarget = ({})
        root.inspectorItemKey = ""
        root.channelAccessHistoryExpanded = false
        root.inspectorAccessHistoryExpanded = false
        root.restoreSelectedDraft(false)
        root.resetTimelineForChannelContext()
        root.scheduleControllerIdleWork()
        root.scheduleMarkSelectedChannelRead()
    }
    onNormalizedSearchQueryChanged: {
        if (root.normalizedSearchQuery.length === 0) {
            root.resetTimelineForChannelContext()
            root.scheduleControllerIdleWork()
            root.scheduleMarkSelectedChannelRead()
        } else {
            root.markReadDebounce.stop()
        }
    }
    onInspectorItemKeyChanged: {
        if (root.inspectorItemKey.length === 0) {
            root.inspectorSelectedItemSnapshot = ({})
        }
    }
    onChannelsChanged: {
        root.applyPendingSmokeArchivedChannelSelection()
        root.applyPendingSmokePrivateChannelDetailsSelection()
        root.applyPendingSmokePrivateChannelInspectorSelection()
    }
    Component.onCompleted: {
        if (root.hasSavedWindowPosition) {
            root.x = root.restoredWindowX()
            root.y = root.restoredWindowY()
        }
        root.loadPersistedComposerDrafts()
        root.updateUnreadNotificationBaseline()
        root.ensureSelectedChannelInSnapshot()
        root.restorePendingEntryDisplayNameFromRequests()
        root.restoreSelectedDraft(false)
        root.resetTimelineForChannelContext()
        root.scheduleControllerIdleWork()
        root.scheduleMarkSelectedChannelRead()
        root.applySmokeUiState()
        Qt.callLater(function() {
            root.updateUnreadNotificationBaseline()
            root.unreadNotificationsReady = true
            root.openPostCreateCheckpointIfReady()
        })
    }
    onAutoSyncEnabledChanged: {
        if (autoSyncEnabled) {
            root.syncSelectedPeerIfReady()
            root.scheduleControllerIdleWork()
        } else {
            if (root.immediateSyncDebounce) {
                root.immediateSyncDebounce.stop()
            }
            root.immediateSyncPending = false
        }
    }
    onAutoBackupEnabledChanged: {
        chaftController.autoBackupEnabled = autoBackupEnabled
        if (autoBackupEnabled) {
            root.backupConfiguredPeerIfReady()
        }
    }
    onHasAutoBackupTargetsChanged: {
        if (!root.hasAutoBackupTargets) {
            root.autoBackupEnabled = false
        } else if (root.autoBackupEnabled) {
            root.backupConfiguredPeerIfReady()
        }
    }
    onRuntimeWorkReadyChanged: {
        if (!runtimeWorkReady) {
            root.searchDebounce.stop()
            root.markReadDebounce.stop()
            root.updateUnreadNotificationBaseline()
            return
        }
        root.updateUnreadNotificationBaseline()
        root.hostedRuntimeReconcileDue = true
        root.restorePendingEntryDisplayNameFromRequests()
        root.applyPendingEntryDisplayName()
        var pendingJoinPullStarted = root.pullPendingJoinPeerIfReady()
        root.scheduleControllerIdleWork()
        root.scheduleMarkSelectedChannelRead()
        if (root.indexedSearchHasTerms) {
            root.searchDebounce.restart()
        }
        if (root.autoSyncEnabled && !pendingJoinPullStarted
                && !root.pendingJoinPeerEndpointTargetsCurrentWorkspace()) {
            root.syncSelectedPeerIfReady()
        }
        if (root.autoBackupEnabled) {
            root.backupConfiguredPeerIfReady()
        }
        Qt.callLater(function() {
            root.openPostCreateCheckpointIfReady()
        })
    }

    AppSyncTimers {
        id: syncTimers
        root: root
    }

    AppShortcuts {
        id: appShortcuts
        root: root
    }

    AppControllerConnections {
        id: controllerConnections
        root: root
    }

    WorkspaceEntryDialog {
        id: workspaceEntryDialog
        app: root
    }


    AppDialogs {
        id: appDialogs
        root: root
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0
        Keys.onEscapePressed: event => { event.accepted = root.dismissFocusedState() }

        WorkspaceRailPane {
            id: workspaceRailPane
            root: root
            visible: root.hasWorkspaceContent || root.workspaceDeleted || root.workspaceRailItems.length > 0
        }

        ChannelSidebarPane {
            id: channelSidebarPane
            root: root
            visible: root.hasWorkspaceContent
        }

        ConversationPane {
            id: conversationPane
            objectName: "conversationPane"
            root: root
        }

        Item {
            id: inspectorDock
            visible: root.inspectorVisible && root.pinnedInspectorAvailable
            Layout.fillHeight: true
            Layout.preferredWidth: root.inspectorPanelWidth
            Layout.minimumWidth: root.inspectorPanelWidth
        }
    }

    Popup {
        id: compactInspectorPopup
        objectName: "compactInspectorPopup"
        parent: conversationPane
        x: Math.max(Tokens.space2, parent.width - width - Tokens.space2)
        y: root.channelHeaderHeight + Tokens.space2
        width: Math.min(352, Math.max(0, parent.width - 2 * Tokens.space2))
        height: Math.max(0, parent.height - y - Tokens.space2
            - (root.composer.visible ? root.composer.height : 0))
        padding: 0
        margins: Tokens.space2
        background: null
        focus: true
        modal: false
        closePolicy: Popup.NoAutoClose
        visible: root.compactInspectorVisible

        onAboutToShow: root.compactInspectorPreviousFocus = root.activeFocusItem
        onOpened: inspectorPane.focusCloseButton()
        onClosed: {
            var previous = root.compactInspectorPreviousFocus
            root.compactInspectorPreviousFocus = null
            if (!root.pinnedInspectorAvailable && root.conversationDestination
                    && !root.searchHasTerms
                    && previous && previous.visible && previous.enabled) {
                previous.forceActiveFocus(Qt.TabFocusReason)
            }
        }
    }

    function showRoomFiles() { return appDialogs.showRoomFiles() }
    function supportsAttachmentPreview(attachment) {
        return appDialogs.supportsAttachmentPreview(attachment)
    }
    function showAttachmentPreview(messageId, attachment) {
        return appDialogs.showAttachmentPreview(messageId, attachment)
    }

    InspectorPane {
        id: inspectorPane
        objectName: "conversationInspectorPane"
        parent: root.pinnedInspectorAvailable
            ? inspectorDock : compactInspectorPopup.contentItem
        anchors.fill: parent
        root: root
    }
}
