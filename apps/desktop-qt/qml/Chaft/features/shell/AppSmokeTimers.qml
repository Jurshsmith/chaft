import QtQuick
import Chaft

Item {
    required property var root
    visible: false
    property alias smokeAddWorkspaceTimer: smokeAddWorkspaceTimer
    property alias smokeApprovalInvitePackageTimer: smokeApprovalInvitePackageTimer
    property alias smokeApprovedRequestInviteTimer: smokeApprovedRequestInviteTimer
    property alias smokeDirectMessageTimer: smokeDirectMessageTimer
    property alias smokeEntryRequestSentTimer: smokeEntryRequestSentTimer
    property alias smokeExternalLinkTimer: smokeExternalLinkTimer
    property alias smokeFirstSyncRecoveryTimer: smokeFirstSyncRecoveryTimer
    property alias smokeFirstSyncWaitingTimer: smokeFirstSyncWaitingTimer
    property alias smokeInvitePackageTimer: smokeInvitePackageTimer
    property alias smokeMemberRolesScrollTimer: smokeMemberRolesScrollTimer
    property alias smokeRequestReviewTimer: smokeRequestReviewTimer

    Timer {
        id: smokeInvitePackageTimer
        interval: 450
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady || chaftController.keyTransferInFlight) {
                restart()
                return
            }
            chaftController.prepareClaimableWorkspaceInvite(
                "Sam Rivera",
                "member",
                root.preferredInvitePeerEndpoint(),
                root.inviteExpiresAtIso(7))
        }
    }

    Timer {
        id: smokeApprovalInvitePackageTimer
        interval: 450
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady || chaftController.keyTransferInFlight) {
                restart()
                return
            }
            chaftController.prepareApprovalInvitePackage(
                "dev_visual_smoke_joiner",
                "member",
                root.preferredInvitePeerEndpoint(),
                "Sam Rivera",
                root.inviteExpiresAtIso(7))
        }
    }

    Timer {
        id: smokeApprovedRequestInviteTimer
        interval: 450
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady || chaftController.keyTransferInFlight) {
                restart()
                return
            }
            chaftController.prepareWorkspaceInvitePackage(
                "dev_visual_smoke_joiner",
                "member",
                root.preferredInvitePeerEndpoint(),
                "Sam Rivera",
                root.inviteExpiresAtIso(7),
                "preapproved",
                "req_visual_smoke_joiner")
        }
    }

    Timer {
        id: smokeRequestReviewTimer
        interval: 450
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady
                    || !root.setupPanel.openFirstWaitingJoinRequestReview()) {
                restart()
            }
        }
    }

    Timer {
        id: smokeEntryRequestSentTimer
        interval: 450
        repeat: false
        onTriggered: {
            if (!root.runtimeAccessReady || chaftController.deviceId.length === 0
                    || chaftController.keyTransferInFlight) {
                restart()
                return
            }
            root.workspaceEntryDialog.prepareJoinRequestForSmoke()
        }
    }

    Timer {
        id: smokeExternalLinkTimer
        interval: 850
        repeat: false
        onTriggered: root.requestExternalLink("https://example.com/chaft-smoke")
    }

    Timer {
        id: smokeAddWorkspaceTimer
        interval: 850
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady) {
                restart()
                return
            }
            root.openAddWorkspaceChooser()
        }
    }

    Timer {
        id: smokeDirectMessageTimer
        interval: 450
        repeat: false
        onTriggered: {
            if (root.runtimeWorkReady && !root.workspaceOperationInFlight
                    && root.currentWorkspaceId().length > 0
                    && root.startDirectMessage("dev_visual_smoke_member", "Mina Park")) {
                return
            }
            restart()
        }
    }

    Timer {
        id: smokeMemberRolesScrollTimer
        interval: 350
        repeat: false
        onTriggered: root.scrollInspectorToPeople()
    }

    Timer {
        id: smokeFirstSyncWaitingTimer
        interval: 350
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady || root.currentWorkspaceId().length === 0) {
                restart()
                return
            }
            root.rememberJoinWaitingForPeer(root.currentWorkspaceId(), false, "access")
        }
    }

    Timer {
        id: smokeFirstSyncRecoveryTimer
        interval: 350
        repeat: false
        onTriggered: {
            if (!root.runtimeWorkReady || root.currentWorkspaceId().length === 0) {
                restart()
                return
            }
            root.rememberJoinWaitingForPeer(
                root.currentWorkspaceId(),
                false,
                "recovery",
                2)
        }
    }
}
