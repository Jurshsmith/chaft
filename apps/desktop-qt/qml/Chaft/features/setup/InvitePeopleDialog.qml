import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root

    property var app
    property var roleOptions: []
    property bool creationPending: false
    property bool creationDispatching: false
    property string creationError: ""
    property bool createdStepActive: false
    property bool createdInviteCopied: false
    property bool customClaimLimitTouched: false
    property string createdInviteLink: ""
    property string inviteMode: "single"
    readonly property bool formEditable: !root.creationPending
        && !chaftController.keyTransferInFlight
    readonly property var expiryDays: [1, 7, 30, 0]
    readonly property var groupClaimLimitOptions: [
        { label: "5", value: 5 },
        { label: "10", value: 10 },
        { label: "20", value: 20 },
        { label: "25", value: 25 },
        { label: "Custom", value: 0 }
    ]
    property int selectedGroupClaimLimit: 10
    readonly property bool groupInvite: root.inviteMode === "group"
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
    readonly property bool secureRouteReady: root.app
        && root.app.preferredInvitePeerEndpoint().length > 0
    readonly property bool adminInvite:
        String(roleBox.currentValue || "member") === "admin"
    readonly property bool reusableInvite: root.groupInvite
    readonly property bool inviteNeverExpires: expiryBox.currentIndex === 3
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

    onHighRiskInviteChanged: {
        if (!root.highRiskInvite) {
            highRiskConfirmation.checked = false
        }
    }

    parent: Overlay.overlay
    modal: true
    width: Math.min(480, Math.max(0, (parent ? parent.width : 528) - 32))
    height: Math.min(implicitHeight, parent ? Math.max(280, parent.height - 32) : implicitHeight)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.max(16, Math.round((parent.height - height) / 2)) : 0
    padding: Tokens.space4
    closePolicy: root.creationPending
        ? Popup.NoAutoClose
        : Popup.CloseOnEscape

    function resetForm() {
        inviteLabelField.text = ""
        roleBox.currentIndex = 0
        expiryBox.currentIndex = 1
        root.inviteMode = "single"
        root.selectedGroupClaimLimit = 10
        customClaimLimitField.text = ""
        root.customClaimLimitTouched = false
        root.createdStepActive = false
        root.createdInviteCopied = false
        root.createdInviteLink = ""
        highRiskConfirmation.checked = false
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
        if (String(chaftController.smokeUiState || "")
                === "setup-invite-dialog") {
            root.inviteMode = "group"
            root.selectedGroupClaimLimit = 25
            expiryBox.currentIndex = 3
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
        if (root.groupInvite) {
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
            root.createdInviteLink = root.app ? root.app.keyTransferCopyText() : ""
            root.createdInviteCopied = false
            root.createdStepActive = true
            return
        }
        root.creationPending = false
        root.creationError = String(chaftController.syncStatus
            || "Could not create the invite. Try again.")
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
            text: root.createdStepActive
                ? "Send this private invite link or file to the people you want to add."
                : "Choose the access, expiry, and join limit."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        Rectangle {
            Layout.fillWidth: true
            visible: root.createdStepActive
            implicitHeight: inviteShareColumn.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: inviteShareColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space3
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: (root.groupInvite
                        ? "Group invite (up to " + root.selectedMaxClaims + " joins)"
                        : "Single-use invite")
                        + (inviteLabelField.text.trim().length > 0
                            ? " · " + inviteLabelField.text.trim()
                            : "")
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: "No workspace key is inside this link. Recipient access is verified when they join."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                TextArea {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 68
                    visible: root.createdInviteLink.length > 0
                    readOnly: true
                    selectByMouse: true
                    text: root.createdInviteLink
                    color: Tokens.textMuted
                    font.family: Tokens.fontMono
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: TextEdit.WrapAnywhere
                    background: Rectangle {
                        radius: Tokens.radiusSm
                        color: Tokens.surfaceBase
                        border.width: 1
                        border.color: Tokens.borderSubtle
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.space2

                    Button {
                        Layout.fillWidth: true
                        highlighted: !root.createdInviteCopied
                        text: root.createdInviteCopied ? "Copied link" : "Copy link"
                        onClicked: {
                            if (root.app && root.app.copyKeyTransferArtifact("invite")) {
                                root.createdInviteCopied = true
                            }
                        }
                    }

                    Button {
                        Layout.fillWidth: true
                        text: "Save file"
                        onClicked: {
                            if (root.app) {
                                root.app.openSaveKeyTransferDialog("invite")
                            }
                        }
                    }
                }
            }
        }

        ScrollView {
            id: inviteFormScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: inviteFormColumn.implicitHeight
            visible: !root.createdStepActive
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
                    checked: !root.groupInvite
                    enabled: root.formEditable
                    ButtonGroup.group: inviteTypeButtonGroup
                    Accessible.role: Accessible.RadioButton
                    Accessible.name: "Single-use invite"
                    Accessible.description: checked
                        ? "Selected"
                        : "Allow one device to join"
                    onClicked: {
                        root.inviteMode = "single"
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
                        root.inviteMode = "group"
                        highRiskConfirmation.checked = false
                    }
                    Keys.onLeftPressed: {
                        root.inviteMode = "single"
                        highRiskConfirmation.checked = false
                        singleUseInviteButton.forceActiveFocus()
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                text: root.groupInvite
                    ? "Share one invite privately with the intended people."
                    : "Send this invite privately. One device can use it."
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
                    Layout.fillWidth: true
                    model: root.roleOptions
                    textRole: "label"
                    valueRole: "role"
                    enabled: root.formEditable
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
                    Layout.fillWidth: true
                    model: ["1 day", "7 days", "30 days", "Never"]
                    currentIndex: 1
                    enabled: root.formEditable
                    Accessible.name: "Invite expiry"
                    onActivated: highRiskConfirmation.checked = false
                }
            }
        }

        Text {
            Layout.fillWidth: true
            text: root.app ? root.app.roleDescription(String(roleBox.currentValue || "member")) : ""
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
                        checkable: true
                        checked: root.selectedGroupClaimLimit
                            === claimLimitButton.claimLimitValue
                        enabled: root.formEditable
                        activeFocusOnTab: true
                        Accessible.name: claimLimitButton.claimLimitValue === 0
                            ? "Custom maximum joins"
                            : claimLimitButton.text + " maximum joins"
                        Accessible.description: checked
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
                text: root.maximumJoinsHelperText()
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
            Layout.fillWidth: true
            label: "Invite label (optional)"
            placeholderText: "e.g. Design team"
            supportText: "For your invite list. Each joiner chooses their own name."
            maximumLength: 80
            enabled: root.formEditable
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: routeRow.implicitHeight + Tokens.space2 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.borderSubtle

            RowLayout {
                id: routeRow
                anchors.fill: parent
                anchors.margins: Tokens.space2
                spacing: Tokens.space2

                StatusChip {
                    text: root.secureRouteReady
                        ? "Automatic delivery"
                        : "Manual fallback"
                    secure: true
                    warning: !root.secureRouteReady
                    minWidth: 132
                    maxWidth: 168
                }

                Text {
                    Layout.fillWidth: true
                    text: root.secureRouteReady
                        ? "Join requests can be delivered automatically while this device is reachable."
                        : "If automatic delivery is unavailable, the joiner can transfer the request manually."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: root.creationError.length > 0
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
                highlighted: true
                text: "Done"
                onClicked: root.close()
            }

            Button {
                visible: !root.createdStepActive
                highlighted: true
                text: root.creationPending || chaftController.keyTransferInFlight
                    ? "Creating..."
                    : "Create invite"
                enabled: root.app && root.app.runtimeWorkReady
                    && root.app.canManageWorkspaceAccess()
                    && (!root.highRiskInvite || highRiskConfirmation.checked)
                    && root.customClaimLimitValid
                    && !root.creationPending
                    && !chaftController.keyTransferInFlight
                onClicked: {
                    root.creationError = ""
                    var role = String(roleBox.currentValue || "member")
                    var days = root.expiryDays[expiryBox.currentIndex]
                    root.creationPending = true
                    root.creationDispatching = true
                    var accepted = chaftController.prepareClaimableWorkspaceInviteWithMaxClaims(
                            inviteLabelField.text.trim(),
                            role,
                            root.app.preferredInvitePeerEndpoint(),
                            root.app.inviteExpiresAtIso(days),
                            root.selectedMaxClaims)
                    root.creationDispatching = false
                    if (accepted) {
                        if (!chaftController.keyTransferInFlight) {
                            Qt.callLater(root.finishCreationIfReady)
                        }
                        return
                    } else {
                        root.creationPending = false
                        root.creationError = String(chaftController.syncStatus
                            || "Could not create the invite. Try again.")
                    }
                }
            }
        }
    }
}
