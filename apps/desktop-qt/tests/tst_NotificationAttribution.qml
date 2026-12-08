import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "NotificationAttribution"

    property bool unreadNotificationsReady: true
    property bool active: false
    property bool runtimeWorkReady: true
    readonly property bool workspaceDeleted: logic.workspaceDeleted
    property double notificationSessionStartedAt: 100
    property var workspaceSnapshot: ({ workspaceId: "workspace-a" })
    property var channels: []
    property var mutedChannels: ({})
    property var lastNotificationUnreadSnapshot: ({ workspaceId: "", sources: {} })
    readonly property var notificationUnreadSnapshot: logic.unreadNotificationSnapshot()
    property AppStatusLogic logic: AppStatusLogic { root: testCase }
    readonly property var workspaceStatus: logic
    property AppActionsLogic navigation: AppActionsLogic { root: testCase }
    property bool canNavigate: false
    property bool conversationDestination: true
    property bool searchHasTerms: false
    property bool selectedChannelTimelineReady: true
    property bool workspaceOperationInFlight: false
    property string selectedChannelKey: "new-room"
    property var timelineMessageContext: null
    property string openedNotificationMessage: ""
    readonly property int channelCount: channels.length
    function canOpenNotificationTarget() { return canNavigate }
    function hasChannelId(channelId) { return channels.some(function(channel) { return channel.channelId === channelId }) }
    function openTimelineMessageById(messageId) {
        openedNotificationMessage = messageId
        return true
    }


    property QtObject chaftController: QtObject {
        property string selectedWorkspaceId: "workspace-a"
        property var workspaceSummaries: []
        property bool notificationPreviewEnabled: true
        property bool notificationSoundEnabled: true
        property bool notificationsEnabled: true
        property var alerts: []

        function showDesktopNotification(_title, message, _playSound, workspaceId, channelId, messageId, eventId) {
            alerts = alerts.concat([{ message: message, workspaceId: workspaceId,
                channelId: channelId, messageId: messageId, eventId: eventId }])
        }
    }

    function currentWorkspaceId() { return chaftController.selectedWorkspaceId }
    function channelDisplayName(channel) { return channel.name }
    function channelMuteKey(workspaceId, channelId) { return workspaceId + "/" + channelId }
    function event(id, name, timestamp) {
        return { eventId: "event-" + id, messageId: "message-" + id,
            authorDisplayName: name, physicalMs: timestamp }
    }
    function room(id, name, events, isPrivate) {
        return { channelId: id, name: name, unreadNotificationEvents: events,
            isPrivate: isPrivate === true }
    }

    function init() {
        navigation.notificationTargets = []
        navigation.openingNotification = null
        canNavigate = false
        openedNotificationMessage = ""
        chaftController.alerts = []
        chaftController.notificationPreviewEnabled = true
        chaftController.selectedWorkspaceId = "workspace-a"
        chaftController.workspaceSummaries = []
        workspaceSnapshot = { workspaceId: "workspace-a" }
        mutedChannels = ({})
        channels = [room("old-room", "Old room", [event("older", "Yuki", 80)]),
            room("new-room", "New room", [])]
        logic.updateUnreadNotificationBaseline()
    }

    function test_blocked_destinations_wait_for_explicit_resume_without_replacing_each_other() {
        navigation.enqueueNotification("workspace-a", "new-room", "first")
        navigation.enqueueNotification("workspace-a", "new-room", "second")
        compare(navigation.notificationTargets.length, 2)
        compare(navigation.notificationTargets[0].status, "blocked")
        compare(navigation.openingNotification, null)
        canNavigate = true
        navigation.continueNotificationOpen()
        compare(openedNotificationMessage, "")
        navigation.resumeNotification(navigation.notificationTargets[0])
        compare(openedNotificationMessage, "first")
        compare(navigation.notificationTargets.length, 1)
        compare(navigation.notificationTargets[0].messageId, "second")
    }

    function test_exact_event_survives_old_room_becoming_read() {
        channels = [room("old-room", "Old room", []),
            room("new-room", "New room", [event("new", "Mira", 105)])]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts, [{ message: "New message from Mira in New room",
            workspaceId: "workspace-a", channelId: "new-room", messageId: "message-new", eventId: "event-new" }])
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts.length, 1)
    }

    function test_coalesces_actual_events_per_conversation() {
        channels = [room("old-room", "Old room", [event("older", "Yuki", 80),
            event("one", "Riley", 105), event("two", "Riley", 107)]),
            room("new-room", "New room", [event("three", "Mira", 106)])]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts.length, 2)
        compare(chaftController.alerts[0].message, "New messages in Old room")
        compare(chaftController.alerts[0].eventId, "event-two")
        compare(chaftController.alerts[1].channelId, "new-room")
    }

    function test_other_workspace_retains_the_actual_room_destination() {
        chaftController.workspaceSummaries = [{workspaceId: "workspace-b", unreadChannels: [
            room("offscreen-room", "Nearby room", [event("remote", "Sam", 110)])]}]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts, [{ message: "New message from Sam in Nearby room",
            workspaceId: "workspace-b", channelId: "offscreen-room", messageId: "message-remote", eventId: "event-remote" }])
    }

    function test_deleted_workspace_retains_history_without_sending_alerts() {
        chaftController.workspaceSummaries = [{ workspaceId: "workspace-b", deleted: true,
            unreadChannels: [room("offscreen-room", "Nearby room", [event("retained", "Sam", 110)])] }]
        workspaceSnapshot = { workspaceId: "workspace-a", deleted: true }
        channels = [room("previous-room", "Previous room", [event("previous", "Mira", 112)])]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts.length, 0)
        compare(Object.keys(logic.unreadNotificationSnapshot().sources).length, 0)
    }

    function test_private_alert_hides_identity_and_retains_destination() {
        channels = [channels[0], room("new-room", "Private name", [event("private", "Mira", 110)], true)]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts[0].message, "New message")
        compare(chaftController.alerts[0].channelId, "new-room")
        chaftController.notificationPreviewEnabled = false
        channels = [channels[0], room("new-room", "Public name", [event("other", "Riley", 112)])]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts[1].message, "New message")
    }

    function test_muting_and_unmuting_does_not_replay_an_event() {
        mutedChannels = {"workspace-a/new-room": true}
        channels = [channels[0], room("new-room", "Muted room", [event("muted", "Mira", 110)])]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts.length, 0)
        mutedChannels = ({})
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts.length, 0)
    }

    function test_workspace_switch_does_not_present_history_as_new() {
        chaftController.selectedWorkspaceId = "workspace-b"
        workspaceSnapshot = { workspaceId: "workspace-b" }
        channels = [room("historic-room", "History", [event("historic", "Sam", 70)])]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.alerts.length, 0)
    }
}
