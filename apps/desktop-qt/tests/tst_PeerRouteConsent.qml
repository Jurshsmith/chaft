import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "PeerRouteConsent"

    readonly property string savedAddress: "direct+tcp://192.0.2.10:4100"
    readonly property string draftAddress: "direct+tcp://192.0.2.20:4100"
    readonly property string knownAddress: "direct+tcp://192.0.2.30:4100"
    readonly property string backupAddress: "direct+tcp://192.0.2.40:4100"

    property QtObject peerEndpointField: QtObject {
        property string text: ""
    }
    property QtObject chaftController: QtObject {
        signal selectedWorkspaceChanged
        signal workspaceSyncRouteFinished(string workspaceId, string endpoint, bool reachedPeer)
        property string deviceId: "local-device"
        property string defaultPeerEndpoint: ""
        property string shareableHostedPeerEndpoint: ""
        property var backupPeerEndpoints: []
        property bool peerHosting: false
        property string syncStatus: ""
        property string unavailableAddress: ""
        property var lastPeerContact: ({})
        property string lastSyncEndpoint: ""
        property string sharedEventId: ""
        property string sharedEventEndpoint: ""
        property bool saveAllowed: true
        property var privateRoomHistoryRecovery: ({})

        function pullPrivateRoomHistory(_workspaceId, _channelId, endpoint) { return pullWorkspace(endpoint) }
        function savePrivateRoomHistoryRecovery(_workspaceId, _channelId, _phase) { return true }

        function peerAddressAvailableForSync(endpoint, _discovered) {
            return endpoint.length > 0 && endpoint !== unavailableAddress
                && testCase.supportedPeerEndpointRouteKind(endpoint) !== "unsupported"
        }

        function syncWorkspace(endpoint) {
            lastSyncEndpoint = endpoint
            return true
        }

        function syncWorkspaceIfIdle(endpoint) {
            return syncWorkspace(endpoint)
        }

        function pullWorkspace(endpoint) {
            return syncWorkspace(endpoint)
        }

        function publishEventWithTrustSnapshot(eventId, endpoint) {
            sharedEventId = eventId
            sharedEventEndpoint = endpoint
            return true
        }

        function saveDefaultPeerEndpoint(endpoint) {
            if (!saveAllowed) {
                syncStatus = "Could not save the teammate address."
                return false
            }
            defaultPeerEndpoint = endpoint
            return true
        }
    }

    property QtObject toastHost: QtObject {
        property string lastMessage: ""

        function show(_tone, message, _actionLabel, _actionId, _timeout) {
            lastMessage = message
        }
    }

    property bool smokePrivateRoomRepairSavedAddressActive: false
    property bool runtimeWorkReady: !workspaceDeleted
    property bool workspaceDeleted: false
    readonly property bool workspaceTransportReady: runtimeWorkReady || workspaceDeleted
    property bool workspaceOperationInFlight: false
    property bool pendingEntryDisplayNameUpdateInFlight: false
    property bool autoSyncEnabled: true
    property var pendingFirstHistory: ({})
    property var pendingJoinPeerEndpoints: ({})
    property string pendingJoinPullWorkspaceId: ""
    property bool idleWorkScheduled: false
    property var peerEndpointHints: []
    property var backupPeerEndpointHints: []
    property var workspaceSnapshot: ({workspaceId: "workspace-one"})
    property var members: []
    property var selectedChannelAccessMembers: []
    property bool selectedChannelPrivate: true
    property bool selectedChannelDirectMessage: false
    property bool selectedChannelKeyPending: true
    property int selectedChannelLockedMessageCount: 0
    property bool selectedChannelTimelineReady: true
    property string selectedChannelDisplayName: "Private room"
    property string selectedChannelKey: "room-one"
    property var channelTimeline: []
    property bool compactInspectorVisible: false
    property string peerEndpointFormError: ""
    property string selectedWorkspace: "workspace-one"
    property string lastInfo: ""

    property AppPeerLogic peerLogic: AppPeerLogic { root: testCase }
    property AppLifecycleLogic lifecycleLogic: AppLifecycleLogic { root: testCase }
    property PrivateRoomRecovery privateHistory: PrivateRoomRecovery { root: testCase }

    function syncTeammateOptions() { return peerLogic.syncTeammateOptions() }
    function preferredManualBackupPeerEndpoint() { return peerLogic.preferredManualBackupPeerEndpoint() }
    function channelMuteKey(workspaceId, channelId) { return workspaceId + "/" + channelId }
    function channelById(channelId) { return {channelId: channelId, isPrivate: true} }
    function selectChannelId(channelId, _focus) { selectedChannelKey = channelId; return true }
    function attachmentSelectorFor(file) { return file.attachmentId }
    function timelineMessageItemById(_messageId) { return null }

    function supportedPeerEndpointRouteKind(endpoint) {
        return peerLogic.supportedPeerEndpointRouteKind(endpoint)
    }

    function directTcpAddressIsValid(address) {
        return peerLogic.directTcpAddressIsValid(address)
    }

    function splitHostPort(address) {
        return peerLogic.splitHostPort(address)
    }

    function validTcpPort(port) {
        return peerLogic.validTcpPort(port)
    }

    function validDirectTcpHost(host, bracketedIpv6) {
        return peerLogic.validDirectTcpHost(host, bracketedIpv6)
    }

    function containsAsciiWhitespace(value) {
        return peerLogic.containsAsciiWhitespace(value)
    }

    function isPeerEndpointExpired(peer) {
        return peerLogic.isPeerEndpointExpired(peer)
    }

    function preferredSyncPeerEndpoint(unavailable) {
        return peerLogic.preferredSyncPeerEndpoint(unavailable)
    }

    function preferredBackupPeerEndpoint() {
        return peerLogic.preferredBackupPeerEndpoint()
    }

    function peerEndpointFormValue() {
        return peerLogic.peerEndpointFormValue()
    }

    function peerEndpointFormIsValid() {
        return peerLogic.peerEndpointFormIsValid()
    }

    function memberByDeviceId(deviceId) {
        return members.find(function(member) { return member.deviceId === deviceId }) || null
    }

    function shortDeviceId(deviceId) { return peerLogic.shortDeviceId(deviceId) }
    function physicalMsTimeLabel(value) { return value > 0 ? "Today" : "" }
    function pendingJoinPeerEndpointTargetsCurrentWorkspace() {
        return lifecycleLogic.pendingJoinPeerEndpointTargetsCurrentWorkspace()
    }
    function pullPendingJoinPeerIfReady() { return lifecycleLogic.pullPendingJoinPeerIfReady() }
    function scheduleControllerIdleWork() { idleWorkScheduled = true }
    function currentWorkspaceId() { return selectedWorkspace }
    function messageShareTarget(eventId) { return lifecycleLogic.messageShareTarget(eventId) }
    function peerEndpointDetailLabel(peer) { return peer.displayName }
    function showInfo(title, _message) { lastInfo = title }

    function init() {
        workspaceDeleted = false
        chaftController.defaultPeerEndpoint = savedAddress
        chaftController.shareableHostedPeerEndpoint = ""
        chaftController.backupPeerEndpoints = [backupAddress]
        chaftController.lastSyncEndpoint = ""
        chaftController.sharedEventId = ""
        chaftController.sharedEventEndpoint = ""
        chaftController.saveAllowed = true
        chaftController.syncStatus = ""
        chaftController.unavailableAddress = ""
        chaftController.lastPeerContact = ({})
        toastHost.lastMessage = ""
        peerEndpointField.text = draftAddress
        peerEndpointFormError = ""
        peerEndpointHints = []
        backupPeerEndpointHints = []
        selectedWorkspace = "workspace-one"
        workspaceSnapshot = {workspaceId: selectedWorkspace}
        members = []
        selectedChannelAccessMembers = []
        selectedChannelKey = "room-one"
        privateHistory.results = ({})
        privateHistory.addressDrafts = ({})
        privateHistory.routeSelections = ({})
        privateHistory.attempt = null
        lifecycleLogic.attachmentFetchFailures = ({})
        lifecycleLogic.attachmentFetchJob = ({})
        lastInfo = ""
        autoSyncEnabled = true
        pendingFirstHistory = ({})
        pendingJoinPeerEndpoints = ({})
        pendingJoinPullWorkspaceId = ""
        idleWorkScheduled = false
        lifecycleLogic.firstHistoryAttemptWorkspaceId = ""
        lifecycleLogic.firstHistoryRequestedWorkspaceId = ""
        lifecycleLogic.attemptedFirstHistoryEndpoints = []
        lifecycleLogic.firstHistoryRetryAt = 0
    }

    function test_room_history_alternate_routes_require_room_membership() {
        selectedChannelAccessMembers = [
            {deviceId: "mira", displayLabel: "Mira", supportLabel: ""},
            {deviceId: "sam", displayLabel: "Sam", supportLabel: ""}
        ]
        peerEndpointHints = [
            {deviceId: "mira", displayName: "Mira", endpoint: knownAddress, physicalMs: 3},
            {deviceId: "outside", displayName: "Outside room", endpoint: savedAddress, physicalMs: 2},
            {deviceId: "sam", displayName: "Sam", endpoint: backupAddress, physicalMs: 1}
        ]
        compare(privateHistory.address, knownAddress)
        verify(privateHistory.runAction())
        privateHistory.finishFetch("other-workspace", selectedChannelKey, "failed", [])
        verify(privateHistory.isCurrentAttempt)
        privateHistory.finishFetch(selectedWorkspace, selectedChannelKey, "failed", [])
        verify(privateHistory.canChooseTeammate)
        privateHistory.chooseTeammate()
        compare(privateHistory.address, backupAddress)
        privateHistory.chooseAddress()
        compare(privateHistory.address, "")
        verify(!privateHistory.actionEnabled)
        privateHistory.updateAddress(draftAddress)
        verify(privateHistory.runAction())
        compare(chaftController.lastSyncEndpoint, draftAddress)
    }

    function test_file_fetch_uses_the_next_route_and_correlates_blob_arrival() {
        let file = {attachmentId: "file-one", blobHash: "blob-one", displayName: "sample.txt", localBlobAvailable: false}
        peerEndpointHints = [{deviceId: "mira", displayName: "Mira", endpoint: knownAddress}]
        verify(lifecycleLogic.fetchAttachment("message-one", file))
        compare(chaftController.lastSyncEndpoint, savedAddress)
        lifecycleLogic.finishAttachmentFetch("other-workspace", "failed", [])
        compare(lifecycleLogic.attachmentFetchState("message-one", "file-one"), "fetching")
        lifecycleLogic.finishAttachmentFetch(selectedWorkspace, "failed", [])
        compare(lifecycleLogic.attachmentFetchState("message-one", "file-one"), "alternate")
        verify(lifecycleLogic.fetchAttachment("message-one", file))
        compare(chaftController.lastSyncEndpoint, knownAddress)
        lifecycleLogic.finishAttachmentFetch(selectedWorkspace, "checked", ["blob-one"])
        compare(lifecycleLogic.attachmentFetchState("message-one", "file-one"), "")
        verify(toastHost.lastMessage.includes("sample.txt is ready to save"))
    }

    function test_key_check_keeps_original_room_and_workspace_scope() {
        verify(!lifecycleLogic.openPrivateRoomKeyCheck("other-workspace::original-room"))
        compare(selectedChannelKey, "room-one")
        compare(chaftController.lastSyncEndpoint, "")
        verify(lifecycleLogic.openPrivateRoomKeyCheck("workspace-one::original-room"))
        compare(selectedChannelKey, "original-room")
        compare(chaftController.lastSyncEndpoint, savedAddress)
    }

    function test_preissued_access_retries_history_via_another_member() {
        chaftController.defaultPeerEndpoint = ""
        pendingFirstHistory = {
            source: "access",
            primaryEndpoint: savedAddress,
            bootstrapRoutes: [
                {endpoint: backupAddress, expiresAtMs: 1},
                {endpoint: knownAddress, expiresAtMs: Date.now() + 60000}
            ]
        }
        verify(lifecycleLogic.pullPendingJoinPeerIfReady())
        compare(chaftController.lastSyncEndpoint, savedAddress)
        lifecycleLogic.handleFirstHistoryCheckFinished(selectedWorkspace, "failed")
        verify(idleWorkScheduled)

        verify(lifecycleLogic.pullPendingJoinPeerIfReady())
        compare(chaftController.lastSyncEndpoint, knownAddress)
        pendingFirstHistory = ({})
        lifecycleLogic.handleFirstHistoryCheckFinished(selectedWorkspace, "checked")
        compare(chaftController.defaultPeerEndpoint, "")
        verify(!lifecycleLogic.pendingJoinPeerEndpointTargetsCurrentWorkspace())
    }

    function test_manual_fetch_prefers_the_saved_address_and_tries_another_member() {
        autoSyncEnabled = false
        pendingFirstHistory = {
            source: "access",
            primaryEndpoint: draftAddress,
            bootstrapRoutes: [{endpoint: knownAddress, expiresAtMs: Date.now() + 60000}]
        }
        verify(!lifecycleLogic.pullPendingJoinPeerIfReady())
        verify(lifecycleLogic.handleFirstSyncWaitingAction())
        compare(chaftController.lastSyncEndpoint, savedAddress)
        lifecycleLogic.handleFirstHistoryCheckFinished(selectedWorkspace, "failed")
        verify(lifecycleLogic.pullPendingJoinPeerIfReady())
        compare(chaftController.lastSyncEndpoint, draftAddress)
        lifecycleLogic.handleFirstHistoryCheckFinished(selectedWorkspace, "failed")
        verify(lifecycleLogic.pullPendingJoinPeerIfReady())
        compare(chaftController.lastSyncEndpoint, knownAddress)
        lifecycleLogic.handleFirstHistoryCheckFinished(selectedWorkspace, "failed")
        verify(!lifecycleLogic.pullPendingJoinPeerIfReady())
    }

    function test_closure_routes_are_scoped_and_exclude_self_expired_and_duplicate_addresses() {
        chaftController.shareableHostedPeerEndpoint = "direct+tcp://192.0.2.41:4100"
        chaftController.lastPeerContact = { deviceId: "recent-device", contactedAtMs: 50 }
        var otherAddress = "direct+tcp://192.0.2.42:4100"
        peerEndpointHints = [
            { deviceId: "first-device", endpoint: savedAddress },
            { deviceId: "second-device", endpoint: otherAddress, physicalMs: 75 },
            { deviceId: "recent-device", endpoint: knownAddress, physicalMs: 50 },
            { deviceId: "same-route", endpoint: knownAddress },
            { deviceId: "local-device", endpoint: draftAddress },
            { deviceId: "self-address", endpoint: chaftController.shareableHostedPeerEndpoint },
            { deviceId: "retired-device", endpoint: "direct+tcp://192.0.2.43:4100", expiresAtMs: 1 }
        ]
        compare(peerLogic.workspaceClosurePeerEndpoints(selectedWorkspace),
                [savedAddress, knownAddress, otherAddress])
        compare(peerLogic.workspaceClosurePeerEndpoints("another-workspace"), [])
        selectedWorkspace = "another-workspace"
        compare(peerLogic.workspaceClosurePeerEndpoints(selectedWorkspace), [])
    }

    function test_unavailable_saved_route_does_not_block_other_closure_recipients() {
        chaftController.unavailableAddress = savedAddress
        peerEndpointHints = [
            { deviceId: "unavailable-device", endpoint: savedAddress },
            { deviceId: "recipient-one", endpoint: knownAddress },
            { deviceId: "recipient-two", endpoint: draftAddress }
        ]
        compare(peerLogic.workspaceClosurePeerEndpoints(selectedWorkspace),
                [knownAddress, draftAddress])
        verify(!peerLogic.workspaceClosurePeerEndpoints(selectedWorkspace).includes(backupAddress))
    }

    function test_selected_deleted_workspace_keeps_its_saved_transport() {
        workspaceDeleted = true
        chaftController.defaultPeerEndpoint = savedAddress
        verify(!runtimeWorkReady)
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, savedAddress)
    }

    function test_automatic_sync_tries_a_teammate_after_saved_address_fails() {
        lifecycleLogic.unavailableSyncRoutes.clear()
        peerEndpointHints = [{ deviceId: "teammate", endpoint: knownAddress }]
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, savedAddress)
        chaftController.workspaceSyncRouteFinished("other-workspace", savedAddress, false)
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, savedAddress)
        chaftController.workspaceSyncRouteFinished(selectedWorkspace, savedAddress, false)
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, knownAddress)
        compare(peerLogic.preferredSyncPeerEndpoint(), savedAddress)
        lifecycleLogic.unavailableSyncRoutes.clear()
    }

    function test_sync_and_backup_use_saved_addresses_while_editing() {
        compare(peerLogic.preferredSyncPeerEndpoint(), savedAddress)
        compare(peerLogic.preferredManualBackupPeerEndpoint(), backupAddress)
        compare(peerLogic.preferredRetryPeerEndpoint(), "")
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, savedAddress)

        peerEndpointField.text = "invalid address"
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, savedAddress)
        compare(peerLogic.preferredManualBackupPeerEndpoint(), backupAddress)
    }

    function test_draft_does_not_create_a_route() {
        chaftController.defaultPeerEndpoint = ""
        chaftController.backupPeerEndpoints = []
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, "")
        compare(peerLogic.preferredManualBackupPeerEndpoint(), "")
        compare(peerLogic.preferredRetryPeerEndpoint(), "")

        peerEndpointHints = [{endpoint: knownAddress, deviceId: "known-teammate"}]
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, knownAddress)
    }

    function test_teammate_choices_use_current_workspace_sources() {
        chaftController.defaultPeerEndpoint = ""
        members = [
            {deviceId: "local-device", displayName: "You", role: "owner"},
            {deviceId: "teammate-device", displayName: "Mira Chen", role: "admin"}
        ]
        peerEndpointHints = [
            {deviceId: "local-device", endpoint: backupAddress},
            {deviceId: "teammate-device", endpoint: draftAddress, expiresAtMs: 1},
            {deviceId: "teammate-device", endpoint: knownAddress}
        ]
        var choices = peerLogic.syncTeammateOptions()
        compare(choices.length, 1)
        compare(choices[0].label, "Mira Chen")
        compare(choices[0].endpoint, knownAddress)

        chaftController.unavailableAddress = knownAddress
        compare(peerLogic.preferredSyncPeerEndpoint(), "")
        choices = peerLogic.syncTeammateOptions()
        compare(choices.length, 1)
        compare(choices[0].label, "Mira Chen")
        compare(choices[0].endpoint, "")
        compare(chaftController.defaultPeerEndpoint, "")
        chaftController.lastPeerContact = {deviceId: "teammate-device", contactedAtMs: 42}
        compare(peerLogic.lastPeerContactLabel(), "Last contact Today via Mira Chen’s address")
        selectedWorkspace = "workspace-two"
        compare(peerLogic.syncTeammateOptions().length, 0)
    }

    function test_available_routes_keep_teammates_without_addresses_visible() {
        members = [
            {deviceId: "local-device", displayName: "You"},
            {deviceId: "device-with-route", displayName: "Mira Chen"},
            {deviceId: "device-without-route", displayName: "Riley Chen"},
            {deviceId: "device-with-expired-route", displayName: "Taylor Chen"}
        ]
        peerEndpointHints = [
            {deviceId: "device-with-route", endpoint: knownAddress},
            {deviceId: "device-with-expired-route", endpoint: backupAddress, expiresAtMs: 1}
        ]

        var choices = peerLogic.syncTeammateOptions()
        compare(choices.map(function(choice) { return choice.key }),
            ["saved", "device-with-route", "device-without-route", "device-with-expired-route"])
        compare(choices.map(function(choice) { return choice.endpoint }),
            [savedAddress, knownAddress, "", ""])
        compare(choices[2].name, "Riley Chen")
        compare(choices[3].name, "Taylor Chen")

        peerEndpointHints = peerEndpointHints.concat([
            {deviceId: "device-without-route", endpoint: draftAddress}
        ])
        choices = peerLogic.syncTeammateOptions()
        compare(choices.filter(function(choice) { return choice.key === "device-without-route" }).length, 1)
        compare(choices.find(function(choice) { return choice.key === "device-without-route" }).endpoint, draftAddress)
        compare(chaftController.defaultPeerEndpoint, savedAddress)
    }

    function test_sync_once_and_save_have_distinct_effects() {
        verify(peerLogic.connectPeerEndpointFromField())
        compare(chaftController.lastSyncEndpoint, draftAddress)
        compare(chaftController.defaultPeerEndpoint, savedAddress)
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, savedAddress)

        verify(peerLogic.savePeerEndpointFromField())
        compare(chaftController.defaultPeerEndpoint, draftAddress)
        lifecycleLogic.syncSelectedPeerIfReady()
        compare(chaftController.lastSyncEndpoint, draftAddress)
    }

    function test_save_error_preserves_draft_and_previous_route() {
        chaftController.saveAllowed = false
        verify(!peerLogic.savePeerEndpointFromField())
        compare(chaftController.defaultPeerEndpoint, savedAddress)
        compare(peerEndpointField.text, draftAddress)
        compare(peerEndpointFormError, chaftController.syncStatus)
        compare(toastHost.lastMessage, "")
    }

    function test_message_share_preview_requires_confirmation_of_the_same_target() {
        peerEndpointHints = [{endpoint: savedAddress, displayName: "Test teammate"}]
        var preview = messageShareTarget("test-event")
        compare(preview.endpoint, savedAddress)
        compare(preview.label, "Test teammate")
        compare(chaftController.sharedEventId, "")

        chaftController.defaultPeerEndpoint = knownAddress
        verify(!lifecycleLogic.confirmMessageShare(preview))
        compare(chaftController.sharedEventId, "")
        compare(lastInfo, "Peer changed")

        chaftController.defaultPeerEndpoint = savedAddress
        selectedWorkspace = "workspace-two"
        verify(!lifecycleLogic.confirmMessageShare(preview))
        compare(chaftController.sharedEventId, "")

        selectedWorkspace = "workspace-one"
        verify(lifecycleLogic.confirmMessageShare(preview))
        compare(chaftController.sharedEventId, "test-event")
        compare(chaftController.sharedEventEndpoint, savedAddress)
    }
}
