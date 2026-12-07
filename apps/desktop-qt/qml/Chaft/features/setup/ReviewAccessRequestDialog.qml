import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Dialog {
    id: root

    property var app
    property var request: ({})
    property var roleOptions: []
    required property var expiryOptions
    property string actionError: ""
    property string pendingRequestId: ""
    property bool verificationCodeCopied: false
    readonly property bool actionPending: root.pendingRequestId.length > 0
        || chaftController.keyTransferInFlight
    readonly property bool canManageAccess: root.app
        && root.app.runtimeWorkReady
        && root.app.canManageWorkspaceAccess()
    readonly property bool formEditable: !root.actionPending && root.canManageAccess
    readonly property bool highRiskApproval:
        String(roleBox.currentValue || "member") === "admin"
    readonly property bool approvalNeverExpires: expiryBox.currentIndex >= 0
        && expiryBox.currentValue === 0
    signal approveRequested(string role, int days)
    signal declineRequested()

    parent: Overlay.overlay
    modal: true
    focus: true
    width: Math.min(480, Math.max(0, (parent ? parent.width : 528) - 32))
    height: Math.min(implicitHeight, parent ? Math.max(280, parent.height - 32) : implicitHeight)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.max(16, Math.round((parent.height - height) / 2)) : 0
    padding: Tokens.space4
    closePolicy: root.actionPending ? Popup.NoAutoClose : Popup.CloseOnEscape

    function requesterName() {
        var value = String(root.request.displayName
            || root.request.requesterDisplayName || "").trim()
        return value.length > 0 ? value : "Name not provided"
    }

    function requesterDeviceId() {
        return String(root.request.deviceId
            || root.request.requesterDeviceId || "").trim()
    }

    function requestWorkspaceLabel() {
        return String(root.request.workspaceName || "").trim()
    }

    function requestedRole() {
        var invite = root.request.invite || ({})
        return String(root.request.requestedRole
            || root.request.role || invite.role || "member").trim()
    }

    function roleIndexFor(value) {
        for (var i = 0; i < root.roleOptions.length; i += 1) {
            if (String(root.roleOptions[i].role || "") === value) {
                return i
            }
        }
        for (var fallback = 0; fallback < root.roleOptions.length; fallback += 1) {
            if (String(root.roleOptions[fallback].role || "") === "member") {
                return fallback
            }
        }
        return 0
    }

    onOpened: {
        roleBox.currentIndex = root.roleIndexFor(root.requestedRole())
        expiryBox.currentIndex = expiryBox.indexOfValue(7)
        highRiskConfirmation.checked = false
        root.actionError = ""
        root.pendingRequestId = ""
        root.verificationCodeCopied = false
        Qt.callLater(function() {
            if (copyVerificationCodeButton.enabled) {
                copyVerificationCodeButton.forceActiveFocus()
            } else {
                roleBox.forceActiveFocus()
            }
        })
    }

    function finishApprovalIfReady() {
        if (root.pendingRequestId.length === 0 || chaftController.keyTransferInFlight) {
            return
        }
        var requestId = root.pendingRequestId
        root.pendingRequestId = ""
        var approval = root.app.keyTransferObject()
        if (approval && approval.kind === "chaft.workspace-invite.v1"
                && String(approval.requestId || "") === requestId) {
            root.close()
            return
        }
        root.actionError = String(chaftController.syncStatus
            || "Could not prepare this approval. Try again.")
    }

    Connections {
        target: chaftController

        function onKeyTransferInFlightChanged() {
            if (root.pendingRequestId.length > 0 && !chaftController.keyTransferInFlight) {
                Qt.callLater(root.finishApprovalIfReady)
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: Tokens.space3

        Text {
            Layout.fillWidth: true
            text: "Review join request"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeXl
            font.weight: Font.Bold
        }

        ScrollView {
            id: reviewBodyScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: reviewBodyColumn.implicitHeight
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            ColumnLayout {
                id: reviewBodyColumn
                width: reviewBodyScroll.availableWidth
                spacing: Tokens.space3

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: requesterCardColumn.implicitHeight + Tokens.space3 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceRaised
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: requesterCardColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space3
                spacing: Tokens.space1

                Text {
                    Layout.fillWidth: true
                    text: root.requesterName()
                    textFormat: Text.PlainText
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                }

                Text {
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: root.requestWorkspaceLabel()
                    textFormat: Text.PlainText
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.Wrap
                }

                Text {
                    Layout.fillWidth: true
                    text: "Compare the verification code with the requester in a conversation you already trust. They can copy their support code from their Chaft profile."
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: root.requesterDeviceId().length > 0
                        ? "Verification code" : "Verification code unavailable"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }

                TextEdit {
                    objectName: "requestVerificationCode"
                    Layout.fillWidth: true
                    visible: text.length > 0
                    readOnly: true
                    selectByMouse: true
                    text: root.requesterDeviceId()
                    textFormat: TextEdit.PlainText
                    color: Tokens.textStrong
                    font.family: Tokens.fontMono
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: TextEdit.WrapAnywhere
                    Accessible.name: "Requester verification code"
                }

                Button {
                    id: copyVerificationCodeButton
                    objectName: "copyRequestVerificationCode"
                    Layout.alignment: Qt.AlignLeft
                    visible: root.requesterDeviceId().length > 0
                    enabled: visible && root.app && !root.actionPending
                    text: root.verificationCodeCopied ? "Code copied" : "Copy code"
                    Accessible.name: "Copy requester verification code"
                    onClicked: root.verificationCodeCopied = root.app.copyTextToClipboard(
                        root.requesterDeviceId(), "verification code")
                }

                Text {
                    Layout.fillWidth: true
                    visible: String(root.request.note || "").trim().length > 0
                    text: "Note · " + String(root.request.note || "")
                    textFormat: Text.PlainText
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeSm
                    wrapMode: Text.WordWrap
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                Text {
                    text: "Access role"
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
                    Accessible.name: "Approved role"
                    onActivated: highRiskConfirmation.checked = false
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.space1

                Text {
                    text: "Approval valid for"
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.DemiBold
                }

                ComboBox {
                    id: expiryBox
                    Layout.fillWidth: true
                    model: root.expiryOptions
                    textRole: "label"
                    valueRole: "days"
                    currentIndex: indexOfValue(7)
                    enabled: root.formEditable
                    Accessible.name: "Approval validity"
                    onActivated: highRiskConfirmation.checked = false
                }
            }
        }

        Text {
            Layout.fillWidth: true
            text: "When the approval is ready, you can copy the link or save a file for this device. The expiry applies to opening the approval."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: root.highRiskApproval
            text: root.approvalNeverExpires
                ? "This grants admin access and the approval never expires. Prefer a shorter validity period."
                : "This grants admin access. Admins can invite or remove people and manage workspace access."
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        CheckBox {
            id: highRiskConfirmation
            Layout.fillWidth: true
            visible: root.highRiskApproval
            enabled: root.formEditable
            text: root.approvalNeverExpires
                ? "I understand this device will receive admin access from a non-expiring approval"
                : "I understand this device will receive admin access"
            Accessible.name: text
        }

        Text {
            Layout.fillWidth: true
            visible: !root.canManageAccess
            text: root.app ? root.app.workspaceAccessUnavailableReason() : "Only owners and admins can approve or decline requests."
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: root.actionError.length > 0
            text: root.actionError
            color: Tokens.warningText
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                visible: root.canManageAccess
                text: "Decline"
                enabled: root.formEditable
                Accessible.name: "Decline join request"
                onClicked: root.declineRequested()
            }

            Item {
                Layout.fillWidth: true
            }

            Button {
                text: "Cancel"
                enabled: !root.actionPending
                onClicked: root.close()
            }

            Button {
                highlighted: true
                text: root.pendingRequestId.length > 0 ? "Preparing…" : "Approve"
                enabled: root.formEditable && root.requesterDeviceId().length > 0
                    && expiryBox.currentIndex >= 0
                    && (!root.highRiskApproval || highRiskConfirmation.checked)
                onClicked: {
                    root.actionError = ""
                    root.approveRequested(
                        String(roleBox.currentValue || "member"),
                        Number(expiryBox.currentValue))
                }
            }
        }
    }
}
