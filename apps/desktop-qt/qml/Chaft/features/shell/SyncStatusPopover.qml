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

    property var selectedRoute: null
    property string addressRequestTeammateKey: ""
    property string copiedTeammateKey: ""
    property string actionError: ""
    property string hostingError: ""
    property bool triedSessionRelay: false
    readonly property var teammateOptions: visible ? panel.root.syncTeammateOptions() : []
    readonly property var syncRoutes: panel.teammateOptions.filter(function(option) { return option.endpoint.length > 0 })
    readonly property var teammatesWithoutAddresses: panel.teammateOptions.filter(function(option) { return option.endpoint.length === 0 })
    readonly property var selectedTeammate: panel.selectedRoute
        ? panel.syncRoutes.find(function(option) {
            return option.key === panel.selectedRoute.key && option.endpoint === panel.selectedRoute.endpoint
        }) || null
        : panel.syncRoutes[0] || null
    readonly property var addressRequestTeammate: panel.addressRequestTeammateKey.length > 0
        ? panel.teammatesWithoutAddresses.find(function(option) {
            return option.key === panel.addressRequestTeammateKey
        }) || null
        : panel.teammatesWithoutAddresses[0] || null

    Connections {
        target: chaftController
        function onRelayHostingFinished(success, detail) {
            panel.triedSessionRelay = success
            panel.hostingError = success ? "" : String(detail || "Couldn’t enable a public relay. Try again.")
        }
        function onSelectedWorkspaceChanged() {
            panel.selectedRoute = null
            panel.addressRequestTeammateKey = ""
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

    function syncWithTeammate() {
        var selected = panel.selectedTeammate
        var current = selected && panel.root.syncTeammateOptions().find(function(option) {
            return option.key === selected.key && option.endpoint === selected.endpoint
        })
        panel.actionError = ""
        if (!current || current.endpoint.length === 0) {
            panel.actionError = "That address changed. Choose a teammate to sync with."
            return
        }
        if (!chaftController.syncWorkspace(current.endpoint)) {
            panel.actionError = String(chaftController.syncStatus || "Could not start syncing with this teammate.")
        }
    }

    function copyRequestForTeammate() {
        var teammate = panel.addressRequestTeammate
        if (!teammate) {
            return
        }
        var greeting = teammate.name ? "Hi " + teammate.name + ", " : "Hi, "
        var workspace = panel.root.workspaceDisplayName(panel.root.workspaceSnapshot)
        if (panel.root.copyTextToClipboard(greeting + "could you open Chaft and share your address for "
                    + workspace + "? I’d like to exchange messages.", "address request")) {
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
            visible: panel.syncRoutes.length > 0

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                ComboBox {
                    objectName: "syncTeammateSelector"
                    Layout.fillWidth: true
                    visible: panel.syncRoutes.length > 1 || panel.selectedTeammate === null
                    model: panel.syncRoutes
                    textRole: "choiceLabel"
                    valueRole: "key"
                    currentIndex: panel.selectedTeammate
                        ? panel.syncRoutes.indexOf(panel.selectedTeammate) : -1
                    displayText: panel.selectedTeammate ? currentText : "Choose a teammate"
                    Accessible.name: "Teammate to sync with"
                    onActivated: function(index) {
                        var option = panel.syncRoutes[index]
                        panel.selectedRoute = { key: option.key, endpoint: option.endpoint }
                        panel.actionError = ""
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: panel.syncRoutes.length === 1 && panel.selectedTeammate !== null
                    text: panel.selectedTeammate ? panel.selectedTeammate.choiceLabel : ""
                    textFormat: Text.PlainText
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                }

                Text {
                    Layout.fillWidth: true
                    text: panel.selectedTeammate ? panel.selectedTeammate.detail
                        : "The selected address changed. Choose a teammate to continue."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }

            Button {
                objectName: "syncWithTeammateButton"
                highlighted: true
                text: chaftController.syncInFlight ? "Syncing…" : "Sync with teammate"
                enabled: panel.selectedTeammate !== null
                    && panel.root.runtimeWorkReady && !panel.root.workspaceOperationInFlight
                ToolTip.visible: hovered
                ToolTip.text: "Send and receive available messages once using this address."
                Accessible.description: ToolTip.text
                onClicked: panel.syncWithTeammate()
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.space1
            visible: panel.teammatesWithoutAddresses.length > 0

            Text {
                Layout.fillWidth: true
                text: "Teammates without addresses"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space2

                ComboBox {
                    objectName: "addressRequestTeammateSelector"
                    Layout.fillWidth: true
                    visible: panel.teammatesWithoutAddresses.length > 1 || panel.addressRequestTeammate === null
                    model: panel.teammatesWithoutAddresses
                    textRole: "choiceLabel"
                    valueRole: "key"
                    currentIndex: panel.addressRequestTeammate
                        ? panel.teammatesWithoutAddresses.indexOf(panel.addressRequestTeammate) : -1
                    displayText: panel.addressRequestTeammate ? currentText : "Choose a teammate"
                    Accessible.name: "Teammate to ask for an address"
                    onActivated: function(index) {
                        panel.addressRequestTeammateKey = panel.teammatesWithoutAddresses[index].key
                        panel.copiedTeammateKey = ""
                    }
                }

                Text {
                    Layout.fillWidth: true
                    visible: panel.teammatesWithoutAddresses.length === 1 && panel.addressRequestTeammate !== null
                    text: panel.addressRequestTeammate ? panel.addressRequestTeammate.choiceLabel : ""
                    textFormat: Text.PlainText
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.Wrap
                }

                Button {
                    objectName: "copyTeammateAddressRequest"
                    highlighted: panel.syncRoutes.length === 0
                    text: panel.addressRequestTeammate && panel.copiedTeammateKey === panel.addressRequestTeammate.key
                        ? "Request copied" : "Copy address request"
                    Accessible.name: panel.addressRequestTeammate ? text + " for " + panel.addressRequestTeammate.choiceLabel : text
                    enabled: panel.addressRequestTeammate !== null && panel.root.runtimeWorkReady
                    onClicked: panel.copyRequestForTeammate()
                }
            }

            Text {
                Layout.fillWidth: true
                text: "Send the request to your teammate, then paste the address they share in Addresses & options."
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.Wrap
            }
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
                        return "This device no longer has the shared address. Stop sharing to choose a current address."
                    }
                    if (chaftController.hostedPeerLoopbackOnly) {
                        return "The current address works on this device only."
                    }
                    if (chaftController.peerHosting && panel.root.supportedPeerEndpointRouteKind(
                            chaftController.hostedPeerEndpoint) === "iroh-relay") {
                        return panel.triedSessionRelay
                            ? "Public relay active for this session. Incoming connections stay on after relaunch."
                            : "Public relay active under this device’s network settings."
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

        Button {
            visible: panel.root.hostedDirectAddressUnavailable
            text: "Stop sharing this address"
            enabled: !chaftController.peerHostingInFlight
            onClicked: {
                panel.hostingError = ""
                if (chaftController.stopLocalPeer()) {
                    panel.root.syncAdvancedToolsOpen = true
                    panel.root.customReachableAddressOpen = true
                } else {
                    panel.hostingError = String(chaftController.syncStatus || "Couldn’t stop sharing. Try again.")
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: panel.hostingError.length > 0
            text: panel.hostingError
            textFormat: Text.PlainText
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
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
                text: "Use public relay this session"
                enabled: panel.root.runtimeWorkReady && !chaftController.peerHostingInFlight
                ToolTip.visible: hovered
                ToolTip.text: "Allow incoming connections through a public relay until you quit Chaft."
                onClicked: {
                    panel.hostingError = ""
                    if (!chaftController.startLocalIrohPeer()) {
                        panel.hostingError = String(chaftController.syncStatus || "Couldn’t enable a public relay. Try again.")
                    }
                }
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
