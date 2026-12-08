import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root

    property var app
    property var roleOptions: []
    required property var expiryOptions
    property bool pendingAccessResponse: false
    signal reviewAccessResponseRequested()
    readonly property bool accessResponseBlocksCreation: root.pendingAccessResponse
        && !root.createdStepActive
    property bool creationPending: false
    property bool creationDispatching: false
    property string creationError: ""
    property bool createdStepActive: false
    property bool createdInviteCopied: false
    property bool customClaimLimitTouched: false
    property var createdInvite: ({})
    property string createdInviteLink: ""
    property string inviteSaveToken: ""
    property string savedInvitePath: ""
    property var peerEndpointHints: []
    readonly property bool noExpectedTeammateRoute: root.peerShareableInvite && root.app
        && !root.peerEndpointHints.some(function(peer) {
            var member = root.app.memberByDeviceId(peer.deviceId)
            return !peer.isBackupPeer && peer.deviceId !== chaftController.deviceId
                && Number(peer.expiresAtMs) > Date.now()
                && chaftController.peerAddressAvailableForSync(peer.endpoint, true)
                && member && ["owner", "admin", "member"].includes(member.role)
        })
    readonly property bool noExpectedPeerRoute: root.noExpectedTeammateRoute
        && !root.app.preferredInvitePeerEndpoint()
    property string inviteMode: "single"
    readonly property bool formEditable: !root.creationPending
        && !chaftController.keyTransferInFlight
    readonly property var peerInviteExpiryOptions: [
        { label: "24 hours", days: 1 },
        { label: "48 hours", days: 2 },
        { label: "3 days", days: 3 },
        { label: "7 days", days: 7 }
    ]
    readonly property var groupClaimLimitOptions: [
        { label: "5", value: 5 },
        { label: "10", value: 10 },
        { label: "20", value: 20 },
        { label: "25", value: 25 },
        { label: "Custom", value: 0 }
    ]
    property int selectedGroupClaimLimit: 10
    readonly property bool groupInvite: root.inviteMode === "group"
    readonly property bool peerShareableInvite: root.inviteMode === "peer_shareable"
    readonly property bool customClaimLimit: root.groupInvite
        && root.selectedGroupClaimLimit === 0
    readonly property bool customClaimLimitValid: !root.customClaimLimit
        || customClaimLimitField.acceptableInput
    readonly property int selectedMaxClaims: {
        if (!root.groupInvite) {
            return 1
        }
        if (root.customClaimLimit) {
            return root.customClaimLimitValid
                ? Number(customClaimLimitField.text)
                : 0
        }
        return root.selectedGroupClaimLimit || 10
    }
    readonly property bool adminInvite:
        String(roleBox.currentValue || "member") === "admin"
    readonly property bool reusableInvite: root.groupInvite
    readonly property bool inviteNeverExpires: expiryBox.currentIndex >= 0
        && expiryBox.currentValue === 0
    readonly property bool reusableNeverExpires: root.reusableInvite
        && root.inviteNeverExpires
    readonly property bool expandedCapacityInvite: root.reusableInvite
        && root.selectedMaxClaims > 20
    readonly property bool highRiskInvite: root.adminInvite
    readonly property bool inviteRiskWarningVisible: root.highRiskInvite
        || root.reusableNeverExpires
        || root.expandedCapacityInvite

    ButtonGroup {
        id: inviteTypeButtonGroup
    }

    onAccessResponseBlocksCreationChanged: {
        if (root.accessResponseBlocksCreation) {
            root.creationError = ""
        }
    }

    onHighRiskInviteChanged: {
        if (!root.highRiskInvite) {
            highRiskConfirmation.checked = false
        }
    }

    parent: Overlay.overlay
    modal: true
    focus: true
    width: Math.min(480, Math.max(0, (parent ? parent.width : 528) - 32))
    height: Math.min(implicitHeight, parent ? Math.max(280, parent.height - 32) : implicitHeight)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.max(16, Math.round((parent.height - height) / 2)) : 0
    padding: Tokens.space4
    closePolicy: root.creationPending || root.createdStepActive
        ? Popup.NoAutoClose : Popup.CloseOnEscape

    Shortcut {
        sequence: "Escape"
        enabled: root.visible && root.createdStepActive && !chaftController.keyTransferInFlight
        onActivated: root.finishCreatedInvite()
    }

    function finishCreatedInvite() {
        if (chaftController.finishWorkspaceInviteHandoff(String(root.createdInvite.inviteId || ""))) {
            root.close()
        } else {
            root.creationError = chaftController.syncStatus
        }
    }

    property var requestedPeerShareableLabel: null

    function openPeerShareableInvite(label) {
        root.requestedPeerShareableLabel = String(label || "")
        root.open()
    }

    function resetForm() {
        inviteLabelField.text = ""
        root.inviteMode = "single"
        roleBox.currentIndex = 0
        expiryBox.currentIndex = expiryBox.indexOfValue(7)
        root.selectedGroupClaimLimit = 10
        customClaimLimitField.text = ""
        root.customClaimLimitTouched = false
        root.createdStepActive = false
        root.createdInviteCopied = false
        root.createdInvite = ({})
        root.createdInviteLink = ""
        root.inviteSaveToken = ""
        root.savedInvitePath = ""
        highRiskConfirmation.checked = false
        peerShareableCompatibilityConfirmation.checked = false
    }

    function selectPeerShareableInvite() {
        root.inviteMode = "peer_shareable"
        var memberIndex = roleBox.indexOfValue("member")
        if (memberIndex >= 0) {
            roleBox.currentIndex = memberIndex
        }
        expiryBox.currentIndex = expiryBox.indexOfValue(2)
        highRiskConfirmation.checked = false
        peerShareableCompatibilityConfirmation.checked = false
    }

    function selectGroupClaimLimit(value) {
        var nextValue = Number(value)
        if (nextValue !== 0 && nextValue !== 5 && nextValue !== 10
                && nextValue !== 20 && nextValue !== 25) {
            return
        }
        var previousLimit = root.selectedMaxClaims
        root.selectedGroupClaimLimit = nextValue
        root.customClaimLimitTouched = false
        if (nextValue === 0 || nextValue > previousLimit) {
            highRiskConfirmation.checked = false
        }
        if (nextValue === 0) {
            Qt.callLater(function() {
                customClaimLimitField.forceActiveFocus()
            })
        }
    }

    function maximumJoinsHelperText() {
        if (!root.customClaimLimitValid) {
            return "Each device uses one join. Enter a whole number from 2 to 100."
        }
        if (root.inviteNeverExpires) {
            return "Each device uses one join. It stops after all "
                + root.selectedMaxClaims + " joins are used or it is revoked."
        }
        return "Each device uses one join. It stops when it expires, all "
            + root.selectedMaxClaims + " joins are used, or it is revoked."
    }

    function groupInviteAudienceText() {
        return root.customClaimLimitValid
            ? root.selectedMaxClaims + " devices"
            : "multiple devices"
    }

    function inviteRiskWarningText() {
        var warning = ""
        if (root.highRiskInvite) {
            if (root.reusableInvite && root.inviteNeverExpires) {
                warning = "This invite can grant admin access to "
                    + root.groupInviteAudienceText()
                    + " and never expires. Use fewer joins and a shorter expiry when possible."
            } else if (root.reusableInvite) {
                warning = "This invite can grant admin access to "
                    + root.groupInviteAudienceText()
                    + ". Send it only to the intended people."
            } else if (root.inviteNeverExpires) {
                warning = "This admin invite never expires. Prefer a short expiry and send it privately."
            } else {
                warning = "This invite grants admin access. Admins can invite or remove people and manage workspace access."
            }
        } else if (root.reusableNeverExpires) {
            warning = "This group invite never expires. Anyone with it can use a remaining join until you revoke it."
        }
        if (root.expandedCapacityInvite) {
            if (warning.length > 0) {
                warning += " "
            }
            warning += "Invite limits above 20 require every workspace device to be updated first."
        }
        return warning
    }

    function highRiskConfirmationText() {
        var text = root.reusableInvite
            ? "I understand this invite can grant admin access to "
                + root.groupInviteAudienceText()
            : "I understand this invite grants admin access to one device"
        return root.inviteNeverExpires ? text + " and never expires" : text
    }

    onOpened: {
        root.resetForm()
        if (root.requestedPeerShareableLabel !== null) {
            root.selectPeerShareableInvite()
            inviteLabelField.text = root.requestedPeerShareableLabel
            root.requestedPeerShareableLabel = null
        } else if (String(chaftController.smokeUiState || "")
                === "setup-invite-dialog") {
            root.inviteMode = "group"
            root.selectedGroupClaimLimit = 25
            expiryBox.currentIndex = expiryBox.indexOfValue(0)
            for (var index = 0; index < root.roleOptions.length; index += 1) {
                if (String(root.roleOptions[index].role || "") === "admin") {
                    roleBox.currentIndex = index
                    break
                }
            }
        }
        root.creationPending = false
        root.creationDispatching = false
        root.creationError = ""
        if (root.accessResponseBlocksCreation) {
            reviewAccessResponseButton.forceActiveFocus()
        } else if (root.groupInvite) {
            groupInviteButton.forceActiveFocus()
        } else {
            singleUseInviteButton.forceActiveFocus()
        }
    }

    function finishCreationIfReady() {
        if (!root.creationPending || root.creationDispatching
                || chaftController.keyTransferInFlight) {
            return
        }
        var parsed = null
        try {
            parsed = JSON.parse(String(chaftController.keyTransferJson || ""))
        } catch (error) {
            parsed = null
        }
        if (parsed !== null
                && String(parsed.kind || "") === "chaft.workspace-invite.v2") {
            root.creationPending = false
            root.createdInvite = parsed
            root.createdInviteLink = root.app.keyTransferCopyText()
            root.createdInviteCopied = false
            root.createdStepActive = true
            copyInviteButton.forceActiveFocus()
            return
        }
        root.creationPending = false
        if (!root.accessResponseBlocksCreation) {
            root.creationError = String(chaftController.syncStatus
                || "Could not create the invite. Try again.")
        }
    }

    function createdInviteSummary() {
        var maximum = root.app.inviteMaxClaims(root.createdInvite)
        var expiry = String(root.createdInvite.expiresAt || "")
        var expiryDate = new Date(expiry)
        var details = [
            { text: "Workspace", value: false },
            { text: String(root.createdInvite.workspaceName || root.createdInvite.workspaceId), value: true },
            { text: "Role", value: false },
            { text: root.app.roleLabel(root.createdInvite.role || "member"), value: true },
            { text: "Expires", value: false },
            { text: isNaN(expiryDate.getTime()) ? root.app.inviteExpiryLabel(expiry)
                : Qt.formatDateTime(expiryDate, "MMM d, yyyy h:mm AP"), value: true }
        ]
        if (root.createdInvite.peerSharing) {
            details.push({ text: "Link type", value: false },
                { text: "Peer-shareable", value: true })
        } else {
            details.push({ text: "Capacity", value: false },
                { text: maximum === 1 ? "1 device" : "Up to " + maximum + " devices", value: true })
        }
        return details
    }

    function createdInviteDeliveryMessage() {
        var endpoint = String(root.createdInvite.peerEndpoint || "")
        if (root.createdInvite.peerSharing) {
            var routes = chaftController.accessHandoffPeerEndpoints(root.createdInvite, endpoint)
            if (routes.length === 0) {
                return "This link has no usable teammate address. Recipients can still send you a join request link or file."
            }
            var teammate = (root.createdInvite.peerSharing.routes || []).some(function(route) {
                return route.deviceId !== root.createdInvite.inviterDeviceId && routes.includes(route.endpoint)
            })
            return teammate ? "Recipients can join while you or a listed teammate is reachable."
                : "This link can join automatically while this Mac is reachable. Create a new link after a teammate shares an address to enable joining when you’re away."
        }
        return endpoint.length > 0
            ? "The recipient can join automatically while this Mac is reachable. If it’s offline or unreachable, they can send you a join request link or file."
            : "The recipient will need to send you a join request link or file. You can open it in People & Access → Requests."
    }

    function saveCreatedInvite() {
        var inviteId = String(root.createdInvite.inviteId || "")
        var stagedInvite = root.app.keyTransferObject()
        var stagedInviteId = String((stagedInvite && stagedInvite.inviteId) || "")
        var token = root.app.nextKeyTransferFileSaveToken()
        if (inviteId.length === 0 || (stagedInviteId !== inviteId
                && !chaftController.stageWorkspaceInviteArtifact(inviteId))
                || !root.app.openSaveKeyTransferDialog("invite", token)) {
            root.creationError = "Could not prepare this invite file. Try again or copy the link."
            return
        }
        root.inviteSaveToken = token
        root.creationError = ""
    }

    Connections {
        target: root.app

        function onKeyTransferFileSaveFinished(success, label, kind, token, writtenPath) {
            if (!root.visible || !root.createdStepActive || !root.inviteSaveToken
                    || token !== root.inviteSaveToken || label !== "invite"
                    || kind !== "chaft.workspace-invite.v2") {
                return
            }
            root.inviteSaveToken = ""
            root.savedInvitePath = success ? writtenPath : ""
            root.creationError = success ? ""
                : "Couldn’t save this invite. Choose another location or copy the link."
        }
    }

    Connections {
        target: chaftController

        function onKeyTransferJsonChanged() {
            root.finishCreationIfReady()
        }

        function onKeyTransferInFlightChanged() {
            if (root.creationPending && !chaftController.keyTransferInFlight) {
                Qt.callLater(root.finishCreationIfReady)
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: Tokens.space3

        Text {
            Layout.fillWidth: true
            text: root.createdStepActive ? "Invite ready to share" : "Invite people"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeXl
            font.weight: Font.Bold
        }

        Text {
            Layout.fillWidth: true
            visible: !root.accessResponseBlocksCreation
            text: root.createdStepActive
                ? "Send the link or file privately to the intended recipients."
                : "Choose how people can use the link and when it expires."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        ScrollView {
            id: inviteReviewScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: inviteReviewColumn.implicitHeight
            visible: root.createdStepActive
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            ColumnLayout {
                id: inviteReviewColumn
                width: inviteReviewScroll.availableWidth
                spacing: Tokens.space3

                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: inviteReviewRows.implicitHeight + Tokens.space3 * 2
                    radius: Tokens.radiusSm
                    color: Tokens.surfaceRaised
                    border.width: 1
                    border.color: Tokens.borderSubtle

                    GridLayout {
                        id: inviteReviewRows
                        anchors.fill: parent
                        anchors.margins: Tokens.space3
                        columns: 2
                        columnSpacing: Tokens.space3
                        rowSpacing: Tokens.space2

                        Repeater {
                            model: root.createdStepActive ? root.createdInviteSummary() : []

                            delegate: Text {
                                required property var modelData
                                Layout.fillWidth: modelData.value
                                Layout.alignment: Qt.AlignTop
                                text: modelData.text
                                textFormat: Text.PlainText
                                color: modelData.value ? Tokens.textStrong : Tokens.textMuted
                                font.pixelSize: Tokens.fontSizeSm
                                font.weight: modelData.value ? Font.DemiBold : Font.Normal
                                wrapMode: Text.Wrap
                            }
                        }
                    }
                }

                Text {
                    objectName: "inviteReviewDelivery"
                    Layout.fillWidth: true
                    text: root.createdInviteDeliveryMessage()
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }
            }
        }

        ScrollView {
            id: inviteFormScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: inviteFormColumn.implicitHeight
            visible: !root.createdStepActive && !root.accessResponseBlocksCreation
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            ColumnLayout {
                id: inviteFormColumn
                width: inviteFormScroll.availableWidth
                spacing: Tokens.space3

        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.space1

            Text {
                text: "Invite type"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                Button {
                    id: singleUseInviteButton
                    Layout.fillWidth: true
                    text: "Single-use"
                    checkable: true
                    checked: root.inviteMode === "single"
                    enabled: root.formEditable
                    ButtonGroup.group: inviteTypeButtonGroup
                    Accessible.role: Accessible.RadioButton
                    Accessible.name: "Single-use invite"
                    Accessible.description: checked
                        ? "Selected"
                        : "Allow one device to join"
                    onClicked: {
                        var fromPeerShareable = root.peerShareableInvite
                        root.inviteMode = "single"
                        if (fromPeerShareable) {
                            expiryBox.currentIndex = expiryBox.indexOfValue(7)
                        }
                        highRiskConfirmation.checked = false
                    }
                    Keys.onRightPressed: {
                        root.inviteMode = "group"
                        highRiskConfirmation.checked = false
                        groupInviteButton.forceActiveFocus()
                    }
                }

                Button {
                    id: groupInviteButton
                    Layout.fillWidth: true
                    text: "Group"
                    checkable: true
                    checked: root.groupInvite
                    enabled: root.formEditable
                    ButtonGroup.group: inviteTypeButtonGroup
                    Accessible.role: Accessible.RadioButton
                    Accessible.name: "Group invite"
                    Accessible.description: checked
                        ? "Selected"
                        : "Allow multiple devices to join"
                    onClicked: {
                        var fromPeerShareable = root.peerShareableInvite
                        root.inviteMode = "group"
                        if (fromPeerShareable) {
                            expiryBox.currentIndex = expiryBox.indexOfValue(7)
                        }
                        highRiskConfirmation.checked = false
                    }
                    Keys.onRightPressed: {
                        root.selectPeerShareableInvite()
                        peerShareableInviteButton.forceActiveFocus()
                    }
                    Keys.onLeftPressed: {
                        root.inviteMode = "single"
                        highRiskConfirmation.checked = false
                        singleUseInviteButton.forceActiveFocus()
                    }
                }

                Button {
                    id: peerShareableInviteButton
                    objectName: "peerShareableInviteButton"
                    Layout.fillWidth: true
                    text: "Peer-shareable"
                    checkable: true
                    checked: root.peerShareableInvite
                    enabled: root.formEditable
                    ButtonGroup.group: inviteTypeButtonGroup
                    Accessible.role: Accessible.RadioButton
                    Accessible.name: "Peer-shareable invite"
                    Accessible.description: "Let reachable teammates complete Member joins"
                    onClicked: root.selectPeerShareableInvite()
                    Keys.onLeftPressed: {
                        root.inviteMode = "group"
                        expiryBox.currentIndex = expiryBox.indexOfValue(7)
                        groupInviteButton.forceActiveFocus()
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                text: root.peerShareableInvite
                    ? "Anyone with the active link can join as a Member while a listed teammate is reachable. Share it privately."
                    : (root.groupInvite
                        ? "Multiple devices can use the link. Automatic joins need this Mac to be reachable."
                        : "One device can use the link. Automatic joins need this Mac to be reachable.")
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                Text {
                    text: "Role"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                }

                ComboBox {
                    id: roleBox
                    objectName: "inviteRoleComboBox"
                    Layout.fillWidth: true
                    model: root.roleOptions
                    textRole: "label"
                    valueRole: "role"
                    enabled: root.formEditable && !root.peerShareableInvite
                    Accessible.name: "Invited role"
                    onActivated: highRiskConfirmation.checked = false
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                Text {
                    text: "Expires after"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                }

                ComboBox {
                    id: expiryBox
                    objectName: "inviteExpiryComboBox"
                    Layout.fillWidth: true
                    model: root.peerShareableInvite ? root.peerInviteExpiryOptions : root.expiryOptions
                    textRole: "label"
                    valueRole: "days"
                    currentIndex: indexOfValue(7)
                    enabled: root.formEditable
                    Accessible.name: "Invite expiry"
                    onActivated: highRiskConfirmation.checked = false
                }
            }
        }

        Text {
            Layout.fillWidth: true
            text: {
                if (root.peerShareableInvite) {
                    return "Peer-shareable links grant Member access. An owner can change the role after the person joins."
                }
                if (!root.app) {
                    return ""
                }
                var description = root.app.roleDescription(String(roleBox.currentValue || "member"))
                return root.app.canManageWorkspaceOwners()
                    ? description
                    : description + " Only workspace owners can invite Admins."
            }
            visible: text.length > 0
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: root.groupInvite
            spacing: Tokens.space1

            Text {
                text: "Maximum joins"
                color: Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
            }

            RowLayout {
                id: groupClaimLimitChoices

                Layout.fillWidth: true
                spacing: Tokens.space1

                Repeater {
                    id: groupClaimLimitRepeater

                    model: root.groupClaimLimitOptions

                    delegate: Button {
                        id: claimLimitButton

                        required property var modelData
                        required property int index
                        readonly property int claimLimitValue:
                            Number(claimLimitButton.modelData.value || 0)

                        Layout.fillWidth: true
                        Layout.preferredWidth: claimLimitButton.claimLimitValue === 0
                            ? 92
                            : 56
                        text: String(claimLimitButton.modelData.label || "")
                        selected: root.selectedGroupClaimLimit === claimLimitButton.claimLimitValue
                        Accessible.role: Accessible.RadioButton
                        Accessible.checkable: true
                        Accessible.checked: selected
                        enabled: root.formEditable
                        activeFocusOnTab: true
                        Accessible.name: claimLimitButton.claimLimitValue === 0
                            ? "Custom maximum joins"
                            : claimLimitButton.text + " maximum joins"
                        Accessible.description: selected
                            ? "Selected"
                            : "Choose this join limit"
                        onClicked: root.selectGroupClaimLimit(
                            claimLimitButton.claimLimitValue)
                    }
                }
            }

            TextField {
                id: customClaimLimitField
                Layout.fillWidth: true
                visible: root.customClaimLimit
                placeholderText: "Enter a custom limit from 2 to 100"
                maximumLength: 3
                inputMethodHints: Qt.ImhDigitsOnly
                enabled: root.formEditable
                validator: IntValidator {
                    bottom: 2
                    top: 100
                }
                Accessible.name: "Custom maximum joins"
                Accessible.description: root.customClaimLimitValid
                    ? "Maximum number of devices that can join"
                    : "Enter a whole number from 2 to 100"
                onTextEdited: {
                    root.customClaimLimitTouched = true
                    highRiskConfirmation.checked = false
                }
            }

            Text {
                Layout.fillWidth: true
                text: root.maximumJoinsHelperText() + (root.expandedCapacityInvite
                    ? "" : " Choose 20 or fewer if any workspace device uses an older version.")
                color: !root.customClaimLimitValid
                    && (root.customClaimLimitTouched || customClaimLimitField.text.length > 0)
                    ? Tokens.warningText
                    : Tokens.textMuted
                font.pixelSize: Tokens.fontSizeXs
                wrapMode: Text.WordWrap
            }
        }

        LabeledField {
            id: inviteLabelField
            objectName: "inviteLabelInput"
            Layout.fillWidth: true
            label: "Invite label (optional)"
            placeholderText: "e.g. Design team"
            supportText: "For your invite list. Each joiner chooses their own name."
            maximumLength: 80
            enabled: root.formEditable
        }

        Text {
            Layout.fillWidth: true
            visible: !root.createdStepActive && root.creationError.length > 0
            text: root.creationError
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: root.inviteRiskWarningVisible
            text: root.inviteRiskWarningText()
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: !root.createdStepActive && root.noExpectedTeammateRoute
            text: root.noExpectedPeerRoute
                ? "No usable address is available. Recipients may need to send you a join request."
                : "This link can use your address. Have a teammate share an address before creating it if people need to join while you’re away."
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        CheckBox {
            id: peerShareableCompatibilityConfirmation
            objectName: "peerShareableCompatibilityConfirmation"
            Layout.fillWidth: true
            visible: root.peerShareableInvite
            enabled: root.formEditable
            text: "Every workspace device runs a version that supports peer-shareable invites"
            wrapText: true
            Accessible.name: text
        }

        CheckBox {
            id: highRiskConfirmation
            Layout.fillWidth: true
            visible: root.highRiskInvite
            text: root.highRiskConfirmationText()
            enabled: root.formEditable
            wrapText: true
            Accessible.name: text
        }
            }
        }

        Text {
            objectName: "inviteAccessResponseNotice"
            Layout.fillWidth: true
            visible: root.accessResponseBlocksCreation
            text: "Finish the waiting access response before creating another invite."
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        Text {
            Layout.fillWidth: true
            visible: root.createdStepActive && root.creationError.length > 0
            text: root.creationError
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Item {
                Layout.fillWidth: true
            }

            Button {
                visible: !root.createdStepActive
                text: "Cancel"
                enabled: !root.creationPending
                    && !chaftController.keyTransferInFlight
                ToolTip.visible: hovered && !enabled
                ToolTip.text: "Wait for invite creation to finish"
                onClicked: root.close()
            }

            Button {
                visible: root.createdStepActive
                text: "Done"
                enabled: !chaftController.keyTransferInFlight
                onClicked: root.finishCreatedInvite()
            }

            Button {
                visible: root.createdStepActive
                text: "Save invite file"
                onClicked: root.saveCreatedInvite()
            }

            Button {
                visible: root.createdStepActive && root.savedInvitePath.length > 0
                text: Qt.platform.os === "osx" ? "Show in Finder" : "Open folder"
                onClicked: {
                    if (!chaftController.revealSavedAttachment(root.savedInvitePath)) {
                        root.creationError = String(chaftController.syncStatus || "Couldn’t show the saved file.")
                    }
                }
            }

            Button {
                id: copyInviteButton
                objectName: "inviteReviewCopyLink"
                visible: root.createdStepActive
                highlighted: true
                text: root.createdInviteCopied ? "Copied link" : "Copy link"
                onClicked: {
                    root.createdInviteCopied = root.app.copyTextToClipboard(
                        root.createdInviteLink, "invite link")
                }
            }

            Button {
                id: reviewAccessResponseButton
                objectName: "reviewPendingAccessResponse"
                visible: root.accessResponseBlocksCreation
                highlighted: true
                text: "Review access response"
                enabled: root.formEditable
                onClicked: root.reviewAccessResponseRequested()
            }

            Button {
                objectName: "createInviteButton"
                visible: !root.createdStepActive && !root.accessResponseBlocksCreation
                highlighted: true
                text: root.creationPending || chaftController.keyTransferInFlight
                    ? "Creating..."
                    : root.noExpectedPeerRoute ? "Create anyway" : "Create invite"
                enabled: !root.accessResponseBlocksCreation
                    && root.app && root.app.runtimeWorkReady
                    && root.app.canManageWorkspaceAccess()
                    && (!root.highRiskInvite || highRiskConfirmation.checked)
                    && (!root.peerShareableInvite || peerShareableCompatibilityConfirmation.checked)
                    && root.customClaimLimitValid
                    && expiryBox.currentIndex >= 0
                    && !root.creationPending
                    && !chaftController.keyTransferInFlight
                onClicked: {
                    root.creationError = ""
                    var role = root.peerShareableInvite ? "member" : String(roleBox.currentValue || "member")
                    var days = Number(expiryBox.currentValue)
                    root.creationPending = true
                    root.creationDispatching = true
                    var accepted = chaftController.prepareClaimableWorkspaceInviteWithMaxClaims(
                            inviteLabelField.text.trim(),
                            role,
                            root.app.preferredInvitePeerEndpoint(),
                            root.app.inviteExpiresAtIso(days),
                            root.selectedMaxClaims,
                            root.peerShareableInvite)
                    root.creationDispatching = false
                    if (accepted) {
                        if (!chaftController.keyTransferInFlight) {
                            Qt.callLater(root.finishCreationIfReady)
                        }
                        return
                    } else {
                        root.creationPending = false
                        if (!root.accessResponseBlocksCreation) {
                            root.creationError = String(chaftController.syncStatus
                                || "Could not create the invite. Try again.")
                        }
                    }
                }
            }
        }
    }
}
