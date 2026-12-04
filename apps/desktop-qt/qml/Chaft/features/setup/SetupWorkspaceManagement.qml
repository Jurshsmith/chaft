import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

SetupSection {
    id: management
    objectName: "workspaceManagement"
    required property var app
    readonly property string workspaceId: app ? app.currentWorkspaceId() : ""
    readonly property string workspaceName: app ? app.workspaceDisplayName(app.workspaceSnapshot) : ""
    readonly property string sessionKey: workspaceId + "|" + chaftController.deviceId
        + "|" + chaftController.currentRuntimeProfileDir
    readonly property bool ready: visible && app && app.runtimeWorkReady
    readonly property bool isOwner: ready && app.canManageWorkspaceOwners()
    readonly property var candidates: !isOwner ? [] : app.members.filter(function (member) {
        return String(member.deviceId || "") !== String(chaftController.deviceId)
            && String(member.membershipEventId || "").length > 0
            && app.normalizedRole(member.role) !== "owner"
    }).map(function (member) {
        return {
            label: app.memberLabel(member) + " · " + app.shortDeviceId(member.deviceId),
            deviceId: String(member.deviceId),
            membershipEventId: String(member.membershipEventId)
        }
    })
    readonly property string membershipRevision: !ready ? "" : app.members.map(function (member) {
        return String(member.membershipEventId || "")
    }).join(",")
    property var ownership: ({})
    property var review: null
    property var verification: null
    property int requestSequence: 0
    property string pendingRequest: ""
    property string statusMessage: ""
    property string errorMessage: ""
    readonly property bool busy: pendingRequest.length > 0
    title: "Workspace management"
    defaultExpanded: true
    collapsible: false

    function labelFor(deviceId) {
        var member = app.memberByDeviceId(deviceId)
        return member ? app.memberLabel(member) : "Device " + app.shortDeviceId(deviceId)
    }

    function submit(command) {
        if (!ready || busy) {
            return
        }
        management.requestSequence += 1
        management.pendingRequest = String(management.requestSequence)
        if (command.action !== "status") {
            management.errorMessage = ""
        }
        if (!chaftController.runWorkspaceOwnership(workspaceId, pendingRequest, command)) {
            management.pendingRequest = ""
            management.errorMessage = "Workspace management is unavailable. Reopen the workspace and try again."
        }
    }

    function refresh() {
        if (ready) {
            ownershipRefresh.restart()
        }
    }

    function beginReview() {
        if (isOwner && candidatePicker.currentIndex >= 0) {
            management.review = candidates[candidatePicker.currentIndex]
            management.statusMessage = ""
            management.errorMessage = ""
            Qt.callLater(function () { confirmOwner.forceActiveFocus() })
        }
    }

    function grantOwnership() {
        if (!isOwner || review === null) {
            return
        }
        submit({
            action: "grant",
            deviceId: review.deviceId,
            expectedMembershipEventId: review.membershipEventId
        })
    }

    function verifyAcknowledgement() {
        if (!isOwner || verification === null || acknowledgementField.text.trim().length === 0) {
            return
        }
        management.statusMessage = ""
        submit({
            action: "verify",
            deviceId: verification.deviceId,
            grantEventId: verification.grantEventId,
            receipt: acknowledgementField.text.trim()
        })
    }

    onSessionKeyChanged: {
        ownership = ({})
        review = null
        verification = null
        pendingRequest = ""
        statusMessage = ""
        errorMessage = ""
        if (acknowledgementField) {
            acknowledgementField.text = ""
        }
        refresh()
    }
    onReadyChanged: refresh()
    onMembershipRevisionChanged: refresh()

    Timer {
        id: ownershipRefresh
        interval: 150
        onTriggered: {
            if (management.busy) {
                restart()
            } else {
                management.submit({ action: "status" })
            }
        }
    }

    Connections {
        target: chaftController
        function onWorkspaceOwnershipFinished(workspaceId, requestId, result, error) {
            if (workspaceId !== management.workspaceId || requestId !== management.pendingRequest) {
                return
            }
            management.pendingRequest = ""
            if (error.length > 0) {
                management.errorMessage = error
                return
            }
            switch (result.action) {
            case "status":
                management.ownership = result
                break
            case "grant":
                management.review = null
                management.statusMessage = "Co-owner role saved for " + management.labelFor(result.grant.deviceId)
                    + ". Ask them to sync and send an acknowledgement from Workspace settings."
                management.refresh()
                break
            case "acknowledge":
                management.app.copyTextToClipboard(result.receipt, "ownership acknowledgement")
                management.statusMessage = "Acknowledgement copied. Send it to "
                    + management.labelFor(result.grant.grantedByDeviceId) + "."
                break
            case "verify":
                management.statusMessage = "Acknowledgement verified for " + management.labelFor(result.grant.deviceId)
                    + " · " + management.app.shortDeviceId(result.grant.deviceId) + "."
                management.verification = null
                acknowledgementField.text = ""
                management.refresh()
                break
            }
        }
    }

    Text {
        Layout.fillWidth: true
        text: management.workspaceName
        color: Tokens.textStrong
        font.pixelSize: Tokens.fontSizeSm
        font.weight: Font.DemiBold
        wrapMode: Text.WordWrap
    }

    Text {
        Layout.fillWidth: true
        visible: Boolean(management.ownership.primaryOwnerDeviceId)
        text: visible ? "Primary owner · " + management.labelFor(management.ownership.primaryOwnerDeviceId) : ""
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeXs
        wrapMode: Text.WordWrap
    }

    Text {
        Layout.fillWidth: true
        visible: management.isOwner
        text: "A co-owner can manage members, invitations and security settings. Existing owners keep their roles."
        color: Tokens.textMuted
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
    }

    RowLayout {
        Layout.fillWidth: true
        visible: management.isOwner && management.review === null
        ComboBox {
            id: candidatePicker
            objectName: "coOwnerDevicePicker"
            Layout.fillWidth: true
            model: management.candidates
            textRole: "label"
            currentIndex: -1
            displayText: currentIndex >= 0 ? currentText : "Choose a teammate’s device"
            Accessible.name: "Choose a device to grant co-ownership"
        }
        Button {
            id: reviewOwner
            objectName: "reviewCoOwner"
            text: "Review"
            enabled: !management.busy && candidatePicker.currentIndex >= 0
            onClicked: management.beginReview()
        }
    }

    Button {
        visible: management.isOwner && management.review === null
            && management.app.memberCount > management.app.members.length
        text: "Load more members"
        onClicked: chaftController.loadMoreMembers()
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: management.review !== null && management.isOwner

        Text {
            Layout.fillWidth: true
            text: visible ? "Add " + management.review.label + " as co-owner of "
                + management.workspaceName + "?" : ""
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            text: "Compare the full support code with your teammate. After adding this device, ask them to sync and send you their signed acknowledgement."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            text: management.review ? management.review.deviceId : ""
            color: Tokens.textStrong
            font.family: Tokens.fontMono
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WrapAnywhere
            Accessible.name: "Device support code " + text
        }
        RowLayout {
            Layout.fillWidth: true
            Button {
                text: "Copy support code"
                enabled: !management.busy
                onClicked: management.app.copyTextToClipboard(management.review.deviceId, "support code")
            }
            Item { Layout.fillWidth: true }
            Button {
                text: "Cancel"
                enabled: !management.busy
                onClicked: {
                    management.review = null
                    reviewOwner.forceActiveFocus()
                }
            }
            Button {
                id: confirmOwner
                objectName: "confirmCoOwner"
                text: "Add co-owner"
                highlighted: true
                enabled: !management.busy
                onClicked: management.grantOwnership()
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: management.isOwner && Boolean(management.ownership.incoming)

        Text {
            Layout.fillWidth: true
            text: visible ? management.labelFor(management.ownership.incoming.grantedByDeviceId)
                + " granted ownership to this device. When you’re ready to manage the workspace, send them your acknowledgement." : ""
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Button {
            objectName: "copyOwnershipAcknowledgement"
            text: "Acknowledge and copy"
            enabled: !management.busy
            onClicked: management.submit({
                action: "acknowledge",
                grantEventId: management.ownership.incoming.grantEventId
            })
        }
    }

    Repeater {
        model: management.isOwner ? management.ownership.outgoing || [] : []
        delegate: RowLayout {
            id: grantRow
            required property var modelData
            Layout.fillWidth: true
            Text {
                Layout.fillWidth: true
                text: management.labelFor(grantRow.modelData.deviceId) + " · "
                    + management.app.shortDeviceId(grantRow.modelData.deviceId)
                    + (grantRow.modelData.acknowledgementVerified
                        ? " · Acknowledged" : " · Awaiting acknowledgement")
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }
            Button {
                objectName: "reviewOwnershipAcknowledgement"
                visible: !grantRow.modelData.acknowledgementVerified
                text: "Verify acknowledgement"
                enabled: !management.busy
                onClicked: {
                    management.verification = grantRow.modelData
                    management.statusMessage = ""
                    management.errorMessage = ""
                    acknowledgementField.text = ""
                    acknowledgementField.forceFieldFocus()
                }
            }
        }
    }

    ColumnLayout {
        visible: management.verification !== null && management.isOwner
        Layout.fillWidth: true

        LabeledField {
            id: acknowledgementField
            objectName: "ownershipAcknowledgementField"
            Layout.fillWidth: true
            label: management.verification
                ? "Acknowledgement from " + management.labelFor(management.verification.deviceId) : ""
            placeholderText: "Paste acknowledgement"
            maximumLength: 4096
            onAccepted: management.verifyAcknowledgement()
        }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            Button {
                text: "Cancel"
                enabled: !management.busy
                onClicked: {
                    management.verification = null
                    acknowledgementField.text = ""
                }
            }
            Button {
                objectName: "verifyOwnershipAcknowledgement"
                text: "Verify"
                highlighted: true
                enabled: !management.busy && acknowledgementField.text.trim().length > 0
                onClicked: management.verifyAcknowledgement()
            }
        }
    }

    Text {
        Layout.fillWidth: true
        visible: text.length > 0
        text: management.errorMessage || management.statusMessage
        color: management.errorMessage.length > 0 ? Tokens.dangerText : Tokens.textStrong
        font.pixelSize: Tokens.fontSizeSm
        wrapMode: Text.WordWrap
        Accessible.role: Accessible.StaticText
    }

    SetupSection {
        Layout.fillWidth: true
        title: "Leaving and other workspace changes"

        Text {
            Layout.fillWidth: true
            text: management.ownership.primaryOwnerDeviceId === chaftController.deviceId
                ? "This device holds primary ownership. A primary ownership transfer is required before this device can be removed."
                : "To end access for this device, ask a workspace owner to remove it. To rejoin, get a new invitation. Any data already stored on this Mac stays here."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            text: "Primary ownership transfer, workspace rename and archive, and removal of an individual local workspace copy are unavailable on desktop."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
    }
}
