import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "DirectMessageRouting"

    property var channels: []
    property var members: []
    property string selectedChannelId: ""
    readonly property bool runtimeWorkReady: true

    QtObject {
        id: chaftController
        readonly property string deviceId: "dev_local"
        property string createdFor: ""

        function createDirectMessage(device, label) {
            createdFor = device
            return true
        }
    }

    AppStatusLogic {
        id: statusLogic
        root: testCase
    }

    AppPeerLogic {
        id: peerLogic
        root: testCase
    }

    function channelIsDirectMessage(channel) {
        return statusLogic.channelIsDirectMessage(channel)
    }

    function existingDirectMessageChannel(deviceId) {
        return statusLogic.existingDirectMessageChannel(deviceId)
    }

    function channelDirectMessageParticipantDeviceIds(channel) {
        return peerLogic.channelDirectMessageParticipantDeviceIds(channel)
    }

    function channelMemberDeviceIds(channel) {
        return peerLogic.channelMemberDeviceIds(channel)
    }

    function currentWorkspaceId() { return "workspace" }

    function selectChannelId(channelId, focusDraft) {
        selectedChannelId = channelId
        return true
    }

    function memberByDeviceId(deviceId) {
        return members.find(function(member) {
            return member.deviceId === deviceId
        }) || null
    }

    function conversation(id, name, members, directParticipants) {
        return {
            channelId: id,
            name: name,
            isPrivate: true,
            memberDeviceIds: members,
            directMessage: directParticipants !== undefined,
            directMessageParticipantDeviceIds: directParticipants || []
        }
    }

    function init() {
        channels = []
        members = []
        selectedChannelId = ""
        chaftController.createdFor = ""
        statusLogic.directMessageAttempt = ({})
    }

    function test_twinned_names_and_group_choose_exact_participants() {
        members = [
            { deviceId: "dev_first", displayName: "Casey Lee" },
            { deviceId: "dev_second", displayName: "Casey Lee" }
        ]
        channels = [
            conversation("group", "planning", ["dev_local", "dev_first", "dev_second"]),
            conversation("first", "dm-casey-lee", ["dev_local", "dev_first"], ["dev_local", "dev_first"]),
            conversation("second", "dm-casey-lee", ["dev_local", "dev_second"], ["dev_local", "dev_second"])
        ]

        verify(statusLogic.startDirectMessage("dev_second", "Casey Lee"))
        compare(selectedChannelId, "second")
        compare(statusLogic.directMessageParticipantLabel(channels[2]), "Casey Lee · v_second")
        compare(chaftController.createdFor, "")
    }

    function test_prefix_and_incomplete_or_expanded_participants_fail_closed() {
        var namedRoom = conversation("room", "dm-casey-lee", ["dev_local", "dev_second"])
        channels = [
            namedRoom,
            conversation("missing", "dm-casey-lee", ["dev_local", "dev_second"], []),
            conversation("expanded", "dm-casey-lee", ["dev_local", "dev_first", "dev_second"], ["dev_local", "dev_second"])
        ]

        verify(!statusLogic.channelIsDirectMessage(namedRoom))
        verify(statusLogic.startDirectMessage("dev_second", "Casey Lee"))
        compare(selectedChannelId, "")
        compare(chaftController.createdFor, "dev_second")
    }

    function test_async_failure_stays_with_target_for_retry() {
        verify(statusLogic.startDirectMessage("dev_second", "Casey Lee"))
        compare(statusLogic.directMessageAttempt.outcome, "opening")
        statusLogic.finishDirectMessage("other-workspace", "dev_second", "", "failed")
        compare(statusLogic.directMessageAttempt.outcome, "opening")
        statusLogic.finishDirectMessage("workspace", "dev_second", "", "failed")
        compare(statusLogic.directMessageAttempt.outcome, "failed")
        compare(statusLogic.directMessageAttempt.deviceId, "dev_second")
        compare(selectedChannelId, "")
    }

    function test_notes_use_the_device_scoped_projection() {
        var sameNameRoom = conversation("room", "dm-you", ["dev_local"])
        var notes = conversation("notes", "dm-you", ["dev_local"])
        notes.personalNotes = true
        channels = [sameNameRoom, notes]

        verify(!statusLogic.channelIsDirectMessage(sameNameRoom))
        verify(statusLogic.startDirectMessage("dev_local", "You"))
        compare(selectedChannelId, "notes")
        compare(chaftController.createdFor, "")
    }
}
