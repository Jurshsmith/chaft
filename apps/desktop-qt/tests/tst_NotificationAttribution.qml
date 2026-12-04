import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "NotificationAttribution"

    property bool unreadNotificationsReady: true
    property bool active: false
    property bool runtimeWorkReady: true
    property var workspaceSnapshot: ({ workspaceId: "workspace-a" })
    property var channels: []
    property var lastNotificationUnreadSnapshot: ({ workspaceId: "", sources: {}, total: 0 })
    readonly property var notificationUnreadSnapshot: logic.unreadNotificationSnapshot()
    property AppStatusLogic logic: AppStatusLogic { root: testCase }

    property QtObject chaftController: QtObject {
        property string selectedWorkspaceId: "workspace-a"
        property var workspaceSummaries: []
        property bool notificationPreviewEnabled: true
        property bool notificationSoundEnabled: true
        property bool notificationsEnabled: true
        property string lastAlert: ""

        function showDesktopNotification(_title, message, _playSound) {
            lastAlert = message
        }
    }

    function positiveUnreadCount(value) { return logic.positiveUnreadCount(value) }
    function channelMuted(channel) { return channel.muted === true }
    function channelArchived(channel) { return channel.archived === true }
    function channelDisplayName(channel) { return channel.name }
    function workspaceSummaryUnreadCount(summary) { return summary.unreadCount }
    function workspaceDisplayName(summary) { return summary.name }

    function init() {
        chaftController.lastAlert = ""
        chaftController.notificationPreviewEnabled = true
        chaftController.selectedWorkspaceId = "workspace-a"
        chaftController.workspaceSummaries = []
        channels = [
            {channelId: "old-room", name: "Old room", unreadCount: 1},
            {channelId: "new-room", name: "New room", unreadCount: 0},
        ]
        logic.updateUnreadNotificationBaseline()
    }

    function test_alert_names_the_room_with_new_unread() {
        channels = [channels[0], {channelId: "new-room", name: "New room", unreadCount: 1}]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.lastAlert, "1 new message in New room")
    }

    function test_alert_names_the_other_workspace_when_its_unread_grows() {
        chaftController.workspaceSummaries = [{workspaceId: "workspace-b", name: "Nearby", unreadCount: 0}]
        logic.updateUnreadNotificationBaseline()
        chaftController.workspaceSummaries = [{workspaceId: "workspace-b", name: "Nearby", unreadCount: 3}]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.lastAlert, "3 new messages in Nearby")
    }

    function test_multiple_sources_or_hidden_previews_use_a_generic_alert() {
        channels = [
            {channelId: "old-room", name: "Old room", unreadCount: 2},
            {channelId: "new-room", name: "New room", unreadCount: 1},
        ]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.lastAlert, "2 new messages")
        chaftController.notificationPreviewEnabled = false
        channels = [channels[0], {channelId: "new-room", name: "New room", unreadCount: 2}]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.lastAlert, "1 new message. Open Chaft to read it.")
    }

    function test_workspace_switch_does_not_present_old_messages_as_new() {
        chaftController.selectedWorkspaceId = "workspace-b"
        channels = [{channelId: "historic-room", name: "History", unreadCount: 5}]
        logic.handleUnreadNotificationCountChanged()
        compare(chaftController.lastAlert, "")
    }
}
