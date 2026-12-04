import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: panel
    required property var root
    property alias peerEndpointField: peerEndpointField
    readonly property string savedAddress: String(chaftController.defaultPeerEndpoint || "").trim()
    readonly property string enteredAddress: panel.root.peerEndpointFormValue()
    readonly property bool addressDraft: enteredAddress !== savedAddress

    Layout.fillWidth: true
    Layout.preferredHeight: visible
        ? syncControlsFlow.implicitHeight + Tokens.space3 * 2
        : 0
    visible: chaftController.hasRuntimeWorkspace && panel.root.syncDrawerOpen
    clip: true
    color: Tokens.surfaceRaised

    Rectangle {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: 1
        color: Tokens.hairlineBorder
    }

    ColumnLayout {
        id: syncControlsFlow
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: Tokens.space4
        anchors.rightMargin: Tokens.space4
        anchors.topMargin: Tokens.space3
        spacing: Tokens.space2

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: panel.root.syncDrawerSummaryText()
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            Button {
                flat: true
                text: "Sync & backup settings"
                Accessible.name: "Open Backup and Safety settings"
                onClicked: {
                    panel.root.syncDrawerOpen = false
                    panel.root.openSettings("backup")
                }
            }

            Button {
                flat: true
                text: "Close"
                Accessible.name: "Close sync panel"
                onClicked: panel.root.syncDrawerOpen = false
            }
        }

        Flow {
            Layout.fillWidth: true
            spacing: Tokens.space2

            TextField {
                id: peerEndpointField
                objectName: "syncPeerAddressField"
                property bool edited: false
                width: 240
                placeholderText: "Paste a teammate address"
                color: Tokens.textStrong
                placeholderTextColor: Tokens.textMuted
                Component.onCompleted: text = panel.savedAddress
                onTextEdited: {
                    edited = panel.addressDraft
                    panel.root.peerEndpointFormError = ""
                }
                Accessible.name: "Teammate address"
                Accessible.description: panel.root.peerEndpointFormError
                background: Rectangle {
                    radius: Tokens.radiusMd
                    color: Tokens.surfaceBase
                    border.color: Tokens.borderSubtle
                }

                Connections {
                    target: chaftController
                    function onDefaultPeerEndpointChanged() {
                        if (!peerEndpointField.edited || !panel.addressDraft) {
                            peerEndpointField.text = panel.savedAddress
                            peerEndpointField.edited = false
                        }
                    }
                    function onSelectedWorkspaceChanged() {
                        peerEndpointField.text = panel.savedAddress
                        peerEndpointField.edited = false
                        panel.root.peerEndpointFormError = ""
                    }
                }
            }

            Button {
                objectName: "savePeerAddressButton"
                text: "Save address"
                enabled: panel.root.runtimeWorkReady
                    && panel.root.peerEndpointFormIsValid()
                    && panel.addressDraft
                onClicked: panel.root.savePeerEndpointFromField()
                ToolTip.visible: hovered && !enabled
                ToolTip.text: panel.root.peerEndpointFormIsValid()
                    ? "This address is already saved"
                    : "Enter a valid teammate address"
            }

            CheckBox {
                id: liveUpdatesCheckBox
                objectName: "automaticSyncCheckBox"
                enabled: panel.root.runtimeWorkReady
                text: "Automatic sync"
                checked: panel.root.autoSyncEnabled
                onToggled: {
                    if (!chaftController.setAutomaticSyncEnabled(checked)) {
                        checked = Qt.binding(function() { return panel.root.autoSyncEnabled })
                        panel.root.toastHost.show("warning", chaftController.syncStatus, "", "", 5000)
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: "Applies to workspaces on this device. You can still sync manually when paused."
            }

            Button {
                objectName: "syncPeerOnceButton"
                highlighted: true
                enabled: panel.root.runtimeWorkReady
                    && !panel.root.workspaceOperationInFlight
                    && (panel.enteredAddress.length > 0
                        ? panel.root.peerEndpointFormIsValid()
                        : panel.root.preferredSyncPeerEndpoint().length > 0)
                text: chaftController.syncInFlight
                    ? "Syncing..."
                    : panel.addressDraft && panel.enteredAddress.length > 0
                        ? "Sync once" : "Sync now"
                onClicked: panel.root.connectPeerEndpointFromField()
            }

            Button {
                visible: panel.root.storageMetadataRepairSuggested
                enabled: panel.root.runtimeWorkReady
                    && !panel.root.workspaceOperationInFlight
                text: "Fix history"
                onClicked: panel.root.repairStorageMetadata()
            }

            Button {
                text: panel.root.syncAdvancedToolsOpen
                    ? "Hide options"
                    : "More options"
                checkable: true
                checked: panel.root.syncAdvancedToolsOpen
                onToggled: {
                    panel.root.syncAdvancedToolsOpen = checked
                    if (!checked) {
                        panel.root.customReachableAddressOpen = false
                    }
                }
                Accessible.name: text
            }
        }

        Text {
            visible: panel.root.peerEndpointFormError.length > 0
            Layout.fillWidth: true
            text: panel.root.peerEndpointFormError
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            visible: panel.addressDraft && panel.enteredAddress.length > 0
                && panel.root.peerEndpointFormError.length === 0
            Layout.fillWidth: true
            text: "Save the address for future syncs, or use it for one exchange."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            CheckBox {
                objectName: "incomingPeerConnectionsCheckBox"
                text: "Allow incoming peer connections"
                checked: chaftController.incomingPeerConnectionsAllowed
                enabled: panel.root.runtimeWorkReady || chaftController.peerHosting
                onToggled: {
                    if (!chaftController.setIncomingPeerConnectionsAllowed(checked)) {
                        checked = Qt.binding(function() { return chaftController.incomingPeerConnectionsAllowed })
                        panel.root.toastHost.show("warning", chaftController.syncStatus, "", "", 5000)
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                text: {
                    if (!chaftController.incomingPeerConnectionsAllowed) {
                        if (chaftController.peerHostingInFlight) {
                            return "Stopping incoming connections…"
                        }
                        return chaftController.peerHosting
                            ? "Still sharing. Try Stop sharing again in More options."
                            : "Outgoing and manual sync are still available."
                    }
                    if (chaftController.hostedPeerLoopbackOnly) {
                        return "The current address works on this device only."
                    }
                    return chaftController.peerHosting
                        ? "Teammates can connect while Chaft is open."
                        : "No incoming address is ready yet."
                }
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        Flow {
            Layout.fillWidth: true
            visible: panel.root.syncAdvancedToolsOpen
                || panel.root.publishQueueIssueCount > 0
                || panel.root.publishQueueError.length > 0
                || panel.root.storageHealthHasIssue
                || panel.root.activePeerRouteIsWarning()
            spacing: Tokens.space2

            StatusChip {
                visible: panel.root.publishQueueIssueCount > 0
                    || panel.root.publishQueueError.length > 0
                    || panel.root.syncAdvancedToolsOpen
                text: panel.root.publishQueueStatusText()
                description: panel.root.publishQueueDetailText()
                warning: panel.root.publishQueueIssueCount > 0
                    || panel.root.publishQueueError.length > 0
                secure: false
                maxWidth: 260
            }

            StatusChip {
                visible: panel.root.storageHealthKnown
                    && (panel.root.storageHealthHasIssue || panel.root.syncAdvancedToolsOpen)
                text: panel.root.storageHealthStatusText()
                description: panel.root.storageHealthDetailText()
                warning: panel.root.storageHealthHasIssue
            }

            PeerRouteChip {
                visible: panel.root.syncAdvancedToolsOpen
                    || panel.root.activePeerRouteIsWarning()
                label: panel.root.activePeerRouteLabel()
                detail: panel.root.activePeerRouteDetail()
                warning: panel.root.activePeerRouteIsWarning()
            }

            Button {
                objectName: "sharePeerAddressButton"
                visible: panel.root.syncAdvancedToolsOpen
                enabled: !chaftController.peerHostingInFlight
                    && (chaftController.peerHosting || panel.root.runtimeWorkReady)
                text: chaftController.peerHosting
                    ? "Stop sharing"
                    : localPeerListenField.text.trim().length > 0 ? "Host direct address" : "Host locally"
                ToolTip.visible: hovered
                ToolTip.text: chaftController.peerHosting
                    ? "Turn off incoming connections on this device, including after relaunch."
                    : (localPeerListenField.text.trim().length > 0
                        ? "Turn on incoming connections and host the address you entered."
                        : "Turn on incoming connections and host an address for this device only.")
                onClicked: {
                    if (chaftController.peerHosting) {
                        chaftController.stopLocalPeer()
                    } else {
                        var listenAddress = localPeerListenField.text.trim()
                        chaftController.startLocalPeer(
                            listenAddress.length > 0 ? listenAddress : "127.0.0.1:0")
                    }
                }
            }

            Button {
                visible: panel.root.syncAdvancedToolsOpen && !chaftController.peerHosting
                text: "Use public relay"
                enabled: panel.root.runtimeWorkReady && !chaftController.peerHostingInFlight
                ToolTip.visible: hovered
                ToolTip.text: "Allow incoming connections through a public relay. Discovery can share this address when enabled."
                onClicked: chaftController.startLocalIrohPeer()
            }

            Button {
                visible: panel.root.syncAdvancedToolsOpen && !chaftController.peerHosting
                text: panel.root.customReachableAddressOpen
                    ? "Hide custom address"
                    : "Custom address"
                checkable: true
                checked: panel.root.customReachableAddressOpen
                onToggled: panel.root.customReachableAddressOpen = checked
            }

            TextField {
                id: localPeerListenField
                visible: panel.root.syncAdvancedToolsOpen
                    && panel.root.customReachableAddressOpen
                    && !chaftController.peerHosting
                width: 148
                enabled: !chaftController.peerHostingInFlight
                placeholderText: "Host:port"
                Accessible.name: "Custom connection address"
                color: Tokens.textStrong
                placeholderTextColor: Tokens.textMuted
            }

            Text {
                width: 132
                height: 30
                visible: panel.root.syncAdvancedToolsOpen && chaftController.peerHosting
                text: chaftController.hostedPeerLoopbackOnly
                    ? (Qt.platform.os === "osx" ? "This Mac only" : "This computer only")
                    : chaftController.hostedPeerEndpoint
                color: Tokens.textMuted
                font.family: Tokens.fontMono
                font.pixelSize: Tokens.fontSizeSm
                elide: Text.ElideMiddle
                verticalAlignment: Text.AlignVCenter
            }

            Button {
                visible: panel.root.syncAdvancedToolsOpen
                    && chaftController.peerHosting
                    && chaftController.hostedPeerEndpoint.length > 0
                text: chaftController.hostedPeerLoopbackOnly ? "Copy local address" : "Copy address"
                onClicked: panel.root.copyTextToClipboard(
                    chaftController.hostedPeerEndpoint,
                    chaftController.hostedPeerLoopbackOnly ? "local address" : "sharing address")
            }

            Button {
                id: syncMaintenanceButton
                visible: panel.root.syncAdvancedToolsOpen
                text: "Maintenance"
                Accessible.name: "Sync maintenance actions"
                onClicked: syncMaintenanceMenu.open()

                Menu {
                    id: syncMaintenanceMenu
                    y: syncMaintenanceButton.height

                    MenuItem {
                        text: "Share history"
                        enabled: panel.root.runtimeWorkReady
                            && !panel.root.workspaceOperationInFlight
                            && panel.root.preferredSyncPeerEndpoint().length > 0
                        onTriggered: panel.root.publishWorkspaceToPreferredPeer()
                    }

                    MenuItem {
                        text: "Back up now"
                        enabled: panel.root.runtimeWorkReady
                            && !panel.root.workspaceOperationInFlight
                            && panel.root.preferredManualBackupPeerEndpoint().length > 0
                        onTriggered: panel.root.backupWorkspaceToPreferredPeer()
                    }

                    MenuItem {
                        text: "Retry files"
                        enabled: panel.root.runtimeWorkReady
                            && !panel.root.workspaceOperationInFlight
                            && (panel.root.preferredRetryPeerEndpoint().length > 0
                                || (chaftController.backupPeerEndpoints || []).length > 0)
                        onTriggered: panel.root.retryBlobTransfersWithPreferredPeers()
                    }

                    MenuItem {
                        text: "Fetch history"
                        enabled: panel.root.runtimeWorkReady
                            && !panel.root.workspaceOperationInFlight
                            && panel.root.preferredSyncPeerEndpoint().length > 0
                        onTriggered: panel.root.pullWorkspaceFromPreferredPeer()
                    }

                    MenuSeparator {}

                    MenuItem {
                        text: "Clean up local files"
                        enabled: panel.root.runtimeWorkReady
                            && !panel.root.workspaceOperationInFlight
                        onTriggered: chaftController.pruneBlobs()
                    }
                }
            }
        }
    }
}
