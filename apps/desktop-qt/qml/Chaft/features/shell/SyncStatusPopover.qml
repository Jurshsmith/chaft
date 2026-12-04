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

    property string selectedTeammateKey: ""
    property string copiedTeammateKey: ""
    property string actionError: ""
    readonly property var teammateOptions: visible ? panel.root.syncTeammateOptions() : []
    readonly property var selectedTeammate: panel.teammateOptions.find(function(option) {
        return option.key === panel.selectedTeammateKey
    }) || panel.teammateOptions[0] || null

    Connections {
        target: chaftController
        function onSelectedWorkspaceChanged() {
            panel.selectedTeammateKey = ""
            panel.copiedTeammateKey = ""
            panel.actionError = ""
        }
    }

    onVisibleChanged: {
        if (!visible) {
            panel.copiedTeammateKey = ""
            panel.actionError = ""
        }
    }

    function checkWithTeammate() {
        var selected = panel.selectedTeammate
        var current = selected && panel.root.syncTeammateOptions().find(function(option) {
            return option.key === selected.key && option.endpoint === selected.endpoint
        })
        panel.actionError = ""
        if (!current || current.endpoint.length === 0) {
            panel.actionError = "That address changed. Choose a teammate and try again."
            return
        }
        if (!chaftController.pullWorkspace(current.endpoint)) {
            panel.actionError = String(chaftController.syncStatus || "Could not start checking for messages.")
        }
    }

    function copyRequestForTeammate() {
        var teammate = panel.selectedTeammate
        if (!teammate || teammate.endpoint.length > 0) {
            return
        }
        var greeting = teammate.name ? "Hi " + teammate.name + ", " : "Hi, "
        var workspace = panel.root.workspaceDisplayName(panel.root.workspaceSnapshot)
        if (panel.root.copyTextToClipboard(greeting + "could you open Chaft and share your address for "
                + workspace + "? I’d like to check for new messages.", "address request")) {
            panel.copiedTeammateKey = teammate.key
        }
    }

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
                text: "Close"
                Accessible.name: "Close sync panel"
                onClicked: panel.root.syncDrawerOpen = false
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2
            visible: panel.selectedTeammate !== null

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                ComboBox {
                    objectName: "syncTeammateSelector"
                    Layout.fillWidth: true
                    visible: panel.teammateOptions.length > 1
                    model: panel.teammateOptions
                    textRole: "choiceLabel"
                    valueRole: "key"
                    currentIndex: panel.selectedTeammate
                        ? panel.teammateOptions.indexOf(panel.selectedTeammate) : -1
                    Accessible.name: "Teammate for this check"
                    onActivated: function(index) {
                        panel.selectedTeammateKey = panel.teammateOptions[index].key
                        panel.actionError = ""
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: panel.teammateOptions.length === 1
                    text: panel.selectedTeammate ? panel.selectedTeammate.label : ""
                    textFormat: Text.PlainText
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                }

                Text {
                    Layout.fillWidth: true
                    text: panel.selectedTeammate ? panel.selectedTeammate.detail : ""
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }

            Button {
                objectName: "checkForPeerMessages"
                visible: panel.selectedTeammate !== null && panel.selectedTeammate.endpoint.length > 0
                highlighted: true
                text: chaftController.syncInFlight ? "Checking…" : "Check for new messages"
                enabled: panel.root.runtimeWorkReady && !panel.root.workspaceOperationInFlight
                onClicked: panel.checkWithTeammate()
            }

            Button {
                objectName: "copyTeammateAddressRequest"
                visible: panel.selectedTeammate !== null && panel.selectedTeammate.endpoint.length === 0
                highlighted: true
                text: panel.selectedTeammate && panel.copiedTeammateKey === panel.selectedTeammate.key
                    ? "Request copied" : "Copy address request"
                Accessible.name: panel.selectedTeammate ? text + " for " + panel.selectedTeammate.label : text
                enabled: panel.root.runtimeWorkReady
                onClicked: panel.copyRequestForTeammate()
            }
        }

        Text {
            Layout.fillWidth: true
            visible: panel.selectedTeammate !== null && panel.selectedTeammate.endpoint.length === 0
            text: panel.selectedTeammate
                ? "Send the request to " + (panel.selectedTeammate.name || "this teammate")
                    + ", then paste the address they share in Addresses & options."
                : ""
            textFormat: Text.PlainText
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.Wrap
        }

        Button {
            visible: panel.teammateOptions.length === 0 && panel.root.canManageWorkspaceAccess()
            text: "Invite someone"
            enabled: panel.root.runtimeWorkReady
            onClicked: {
                panel.root.syncDrawerOpen = false
                panel.root.openPeopleAccess(true)
            }
        }

        Text {
            objectName: "lastPeerContact"
            Layout.fillWidth: true
            text: panel.visible ? panel.root.lastPeerContactLabel() : ""
            textFormat: Text.PlainText
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.Wrap
        }

        Text {
            Layout.fillWidth: true
            visible: panel.actionError.length > 0
            text: panel.actionError
            textFormat: Text.PlainText
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.Wrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        Text {
            Layout.fillWidth: true
            visible: panel.root.localNetworkSettingAvailable && chaftController.peerUpdateState === "failed"
                && panel.selectedTeammate !== null
                && ["direct-tcp", "iroh-direct"].indexOf(panel.root.supportedPeerEndpointRouteKind(panel.selectedTeammate.endpoint)) >= 0
            text: "For a nearby teammate, make sure you’re on the same network. Check that Chaft is allowed in System Settings › Privacy & Security › Local Network."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Flow {
            Layout.fillWidth: true
            spacing: Tokens.space2

            CheckBox {
                id: liveUpdatesCheckBox
                objectName: "automaticSyncCheckBox"
                enabled: panel.root.runtimeWorkReady
                text: "Automatically exchange messages"
                checked: panel.root.autoSyncEnabled
                onToggled: {
                    if (!chaftController.setAutomaticSyncEnabled(checked)) {
                        checked = Qt.binding(function() { return panel.root.autoSyncEnabled })
                        panel.root.toastHost.show("warning", chaftController.syncStatus, "", "", 5000)
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: "This device starts outgoing connections when a teammate address is available. You can still check manually."
            }

            Button {
                objectName: "syncAddressOptionsButton"
                text: panel.root.syncAdvancedToolsOpen ? "Hide addresses & options" : "Addresses & options"
                checkable: true
                checked: panel.root.syncAdvancedToolsOpen
                onToggled: {
                    panel.root.syncAdvancedToolsOpen = checked
                    if (!checked) {
                        panel.root.customReachableAddressOpen = false
                    }
                }
            }
        }

        Flow {
            Layout.fillWidth: true
            visible: panel.root.syncAdvancedToolsOpen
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

            Button {
                objectName: "syncPeerOnceButton"
                highlighted: true
                enabled: panel.root.runtimeWorkReady
                    && !panel.root.workspaceOperationInFlight
                    && (panel.enteredAddress.length > 0
                        ? panel.root.peerEndpointFormIsValid()
                        : panel.root.preferredSyncPeerEndpoint().length > 0)
                text: chaftController.syncInFlight ? "Syncing…" : "Sync once"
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
                text: "Sync & backup settings"
                Accessible.name: "Open Backup settings"
                onClicked: {
                    panel.root.syncDrawerOpen = false
                    panel.root.openSettings("backup")
                }
            }
        }

        Text {
            visible: panel.root.syncAdvancedToolsOpen && panel.root.peerEndpointFormError.length > 0
            Layout.fillWidth: true
            text: panel.root.peerEndpointFormError
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            visible: panel.root.syncAdvancedToolsOpen && panel.addressDraft && panel.enteredAddress.length > 0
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
                            : "This device can still start a connection."
                    }
                    if (panel.root.hostedDirectAddressUnavailable) {
                        return "This Mac no longer has the shared address. Open Addresses & options to stop sharing and choose a current address."
                    }
                    if (chaftController.hostedPeerLoopbackOnly) {
                        return "The current address works on this device only."
                    }
                    return chaftController.peerHosting
                        ? (Qt.platform.os === "osx"
                            ? "Teammates can try connecting while Chaft is running, even with this window closed."
                            : "Teammates can try connecting while Chaft is open.")
                        : "No incoming address is ready yet. Choose how to share in Addresses & options."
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
                enabled: !panel.root.hostedDirectAddressUnavailable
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
