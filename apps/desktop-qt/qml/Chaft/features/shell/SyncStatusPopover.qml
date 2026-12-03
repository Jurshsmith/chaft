import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: panel
    required property var root
    property alias peerEndpointField: peerEndpointField

    Layout.fillWidth: true
    Layout.preferredHeight: visible
        ? syncControlsFlow.childrenRect.height + Tokens.space3 * 2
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
                width: 240
                placeholderText: "Paste a teammate address"
                color: Tokens.textStrong
                placeholderTextColor: Tokens.textMuted
                Component.onCompleted: text = chaftController.defaultPeerEndpoint
                onTextEdited: panel.root.peerEndpointFormError = ""
                onAccepted: panel.root.connectPeerEndpointFromField()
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
                        if (!peerEndpointField.activeFocus) {
                            peerEndpointField.text = chaftController.defaultPeerEndpoint
                        }
                    }
                }
            }

            Button {
                text: "Save address"
                enabled: panel.root.peerEndpointFormIsValid()
                    && panel.root.peerEndpointFormValue()
                        !== String(chaftController.defaultPeerEndpoint || "").trim()
                onClicked: panel.root.savePeerEndpointFromField()
                ToolTip.visible: hovered && !enabled
                ToolTip.text: panel.root.peerEndpointFormIsValid()
                    ? "This address is already saved"
                    : "Enter a valid teammate address"
            }

            CheckBox {
                id: liveUpdatesCheckBox
                enabled: root.autoSyncEnabled
                    || (root.runtimeWorkReady
                        && root.peerEndpointFormIsValid())
                text: "Automatic updates"
                checked: root.autoSyncEnabled
                onToggled: root.autoSyncEnabled = checked
                ToolTip.visible: hovered
                ToolTip.text: root.peerEndpointFormIsValid()
                    ? "Periodically update from the saved teammate address"
                    : root.autoSyncEnabled
                        ? "Turn off automatic updates or enter a valid teammate address"
                        : "Enter a valid teammate address before enabling automatic updates"
            }

            Button {
                highlighted: true
                enabled: panel.root.runtimeWorkReady
                    && !panel.root.workspaceOperationInFlight
                    && panel.root.peerEndpointFormIsValid()
                text: chaftController.syncInFlight
                    ? "Updating..."
                    : "Update now"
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
                visible: panel.root.syncAdvancedToolsOpen
                enabled: !chaftController.peerHostingInFlight
                    && (chaftController.peerHosting || panel.root.runtimeWorkReady)
                text: chaftController.peerHosting ? "Stop sharing" : "Host direct address"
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
                placeholderText: "Optional address"
                Accessible.name: "Custom connection address"
                color: Tokens.textStrong
                placeholderTextColor: Tokens.textMuted
            }

            Text {
                width: 132
                height: 30
                visible: panel.root.syncAdvancedToolsOpen && chaftController.peerHosting
                text: chaftController.hostedPeerEndpoint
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
                text: "Copy"
                width: 58
                onClicked: panel.root.copyTextToClipboard(
                    chaftController.hostedPeerEndpoint,
                    "sharing address")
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
