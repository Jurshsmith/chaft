import QtQuick
import Chaft

Item {
    required property var root
    visible: false
    property alias searchDebounce: searchDebounce
    property alias markReadDebounce: markReadDebounce
    property alias pendingEntryDisplayNameRetryTimer: pendingEntryDisplayNameRetryTimer
    property alias immediateSyncDebounce: immediateSyncDebounce
    property alias autoSyncTimer: autoSyncTimer
    property alias hostedRuntimeReconcileTimer: hostedRuntimeReconcileTimer
    property alias autoBackupTimer: autoBackupTimer
    property alias autoBackupDebounce: autoBackupDebounce
    property alias hostedPeerHintRefreshTimer: hostedPeerHintRefreshTimer
    property alias pendingAccessResponseAutoCheckTimer: pendingAccessResponseAutoCheckTimer
    property var runtimeMonitor: typeof desktopRuntimeMonitor === "undefined" ? null : desktopRuntimeMonitor
    readonly property var updatePolicyController: typeof updateController === "undefined" ? null : updateController
    readonly property bool hostedDirectAddressUnavailable: runtimeMonitor !== null
        && runtimeMonitor.networkRevision >= 0 && chaftController.peerHosting
        && runtimeMonitor.directListenerAddressUnavailable(chaftController.hostedPeerEndpoint)
    readonly property bool localNetworkSettingAvailable: runtimeMonitor !== null
        && runtimeMonitor.localNetworkSettingAvailable

    function recoverRuntimeAfterNetworkChange() {
        if (!root.runtimeWorkReady) {
            return
        }
        if (chaftController.peerHosting) {
            root.hostedRuntimeReconcileDue = true
        }
        if ((!root.autoSyncEnabled || !root.scheduleImmediatePeerSync()) && chaftController.peerHosting) {
            root.reconcileHostedRuntimeIfReady()
        }
    }

    Connections {
        target: runtimeMonitor
        function onRecoveryRequested() { recoverRuntimeAfterNetworkChange() }
    }

    Timer {
        id: searchDebounce
        interval: 250
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady) {
                return
            }
            if (root.indexedSearchHasTerms) {
                chaftController.searchWorkspaceMessages(root.searchQuery)
                chaftController.searchWorkspaceChannels(root.searchQuery)
            } else {
                chaftController.searchWorkspaceMessages("")
                chaftController.searchWorkspaceChannels("")
            }
        }
    }

    Timer {
        id: markReadDebounce
        interval: 900
        repeat: false
        onTriggered: root.markSelectedChannelRead()
    }

    Timer {
        id: pendingEntryDisplayNameRetryTimer
        interval: 1000
        repeat: false
        onTriggered: {
            if (root.pendingEntryDisplayNameWriteSucceeded) {
                root.reconcilePendingEntryDisplayName()
            } else {
                root.applyPendingEntryDisplayName()
            }
        }
    }

    Timer {
        id: immediateSyncDebounce
        interval: 180
        repeat: false
        onTriggered: root.flushImmediatePeerSync()
    }

    Timer {
        id: autoSyncTimer
        // Recovery fallback. Confirmed local mutations sync through the
        // debounce above instead of waiting for this timer.
        interval: Qt.platform.os !== "osx" || (root.visible && Qt.application.state === Qt.ApplicationActive)
            ? 3000 : 10000
        repeat: true
        running: root.workspaceTransportReady && root.autoSyncEnabled
        onTriggered: root.syncSelectedPeerIfReady()
    }

    Timer {
        id: hostedRuntimeReconcileTimer
        // QFileSystemWatcher drives normal hosted refreshes. This protects
        // against dropped platform notifications and removable WAL files.
        interval: 30000
        repeat: true
        running: root.workspaceTransportReady && chaftController.peerHosting
        onTriggered: root.reconcileHostedRuntimeIfReady()
    }

    Timer {
        id: autoBackupTimer
        interval: 15000
        repeat: true
        running: root.autoBackupEnabled && root.workspaceTransportReady
            && root.hasAutoBackupTargets
        onTriggered: root.backupConfiguredPeerIfReady()
    }

    Timer {
        id: autoBackupDebounce
        interval: 1200
        repeat: false
        onTriggered: root.backupConfiguredPeerIfReady()
    }

    Timer {
        id: hostedPeerHintRefreshTimer
        interval: 300000
        repeat: true
        running: chaftController.peerHosting && root.runtimeWorkReady && !hostedDirectAddressUnavailable
        onTriggered: chaftController.refreshHostedPeerEndpointHint()
    }

    Timer {
        id: pendingAccessResponseAutoCheckTimer
        interval: 5000
        repeat: true
        running: root.runtimeAccessReady
            && root.pendingAccessRequests.length > 0
            && !chaftController.accessEnvelopePullInFlight
        onTriggered: root.autoCheckPendingAccessRequestResponse()
    }
}
