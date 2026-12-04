import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Item {
    id: root
    property string label: ""
    property string secondaryLabel: ""
    property bool selected: false
    property int unreadCount: 0
    property bool markedUnread: false
    property bool favorite: false
    property bool privateChannel: false
    property bool directMessage: false
    property string avatarId: ""
    property string avatarWorkspaceId: ""
    property string avatarIdentityId: ""
    property bool hasDraft: false
    property bool muted: false
    property bool archived: false
    property bool actionable: true
    readonly property bool hasSecondaryLabel: secondaryLabel.length > 0
    readonly property bool showPrivateAffordance: privateChannel && !directMessage
    readonly property string itemPrefix: directMessage ? "" : "# "
    readonly property string channelKindLabel: archived
        ? "Archived room"
        : (directMessage ? "Direct message" : (privateChannel ? "Private room" : "Room"))
    readonly property string selectedLabel: selected
        ? (directMessage ? "Current direct message" : "Current room")
        : (directMessage ? "Open direct message" : "Open room")
    readonly property string unreadLabel: unreadCount > 0 ? String(unreadCount) + " unread"
        : markedUnread ? "Marked unread" : "No unread messages"
    readonly property string mutedLabel: muted ? ". Muted" : ""
    implicitWidth: 220
    implicitHeight: hasSecondaryLabel ? 50 : 36
    Layout.fillWidth: true
    Layout.preferredHeight: implicitHeight
    activeFocusOnTab: root.actionable
    opacity: channelMouse.enabled ? (root.muted || root.archived ? 0.78 : 1) : 0.58
    signal activated

    Accessible.role: Accessible.Button
    Accessible.name: (directMessage ? "Direct message with " : channelKindLabel + " ") + label
    Accessible.description: selectedLabel + ". " + unreadLabel + mutedLabel
        + (favorite ? ". Favorite" : "") + (hasDraft ? ". Draft saved" : "")
    Accessible.onPressAction: {
        if (channelMouse.enabled) {
            root.activated();
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: Tokens.radiusMd
        color: root.selected
            ? Tokens.sidebarActive
            : channelMouse.containsMouse && channelMouse.enabled
                ? Qt.rgba(Tokens.sidebarActive.r, Tokens.sidebarActive.g, Tokens.sidebarActive.b, 0.55)
                : "transparent"
        border.color: root.activeFocus ? Tokens.accent : "transparent"
        border.width: root.activeFocus ? 2 : 0

        Behavior on color {
            enabled: Tokens.motionEnabled
            ColorAnimation { duration: Tokens.motionQuickMs; easing.type: Easing.OutCubic }
        }

        Rectangle {
            visible: root.selected
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            width: 3
            height: root.hasSecondaryLabel ? 24 : 18
            radius: 2
            color: Tokens.accent
        }
    }

    AvatarMark {
        id: directAvatar
        visible: root.directMessage
        anchors.left: parent.left
        anchors.leftMargin: 8
        anchors.verticalCenter: parent.verticalCenter
        width: 26
        height: 26
        avatarId: root.avatarId
        workspaceId: root.avatarWorkspaceId
        identityId: root.avatarIdentityId
        displayName: root.label
    }

    Column {
        anchors.left: parent.left
        anchors.right: privateLock.visible
            ? privateLock.left
            : (unreadBadge.visible ? unreadBadge.left : parent.right)
        anchors.leftMargin: root.directMessage ? 42 : 10
        anchors.rightMargin: 8
        anchors.verticalCenter: parent.verticalCenter
        spacing: 1

        Text {
            width: parent.width
            text: (root.favorite ? "★ " : "") + root.itemPrefix + root.label
            color: root.selected
                ? Tokens.sidebarTextStrong
                : (root.muted || root.archived ? Tokens.sidebarTextMuted : Tokens.sidebarText)
            font.pixelSize: Tokens.fontSizeMd
            font.weight: (root.selected || (root.unreadCount > 0 && !root.muted && !root.archived))
                ? Font.DemiBold
                : Font.Normal
            elide: Text.ElideRight
        }

        Text {
            visible: root.hasSecondaryLabel
            width: parent.width
            text: (root.hasDraft ? "✎ " : "") + root.secondaryLabel
            color: root.hasDraft
                ? (root.selected ? Tokens.sidebarTextStrong : Tokens.sidebarTextSoft)
                : (root.selected ? Tokens.sidebarTextSoft : Tokens.sidebarTextMuted)
            font.pixelSize: Tokens.fontSizeXs
            font.weight: root.hasDraft ? Font.DemiBold : Font.Normal
            elide: Text.ElideRight
        }
    }

    Item {
        id: privateLock
        visible: root.showPrivateAffordance
        anchors.verticalCenter: parent.verticalCenter
        anchors.right: unreadBadge.visible ? unreadBadge.left : parent.right
        anchors.rightMargin: 8
        width: 13
        height: 15

        Accessible.role: Accessible.StaticText
        Accessible.name: "Private room"

        Rectangle {
            x: 3
            y: 0
            width: 7
            height: 8
            radius: height / 2
            color: "transparent"
            border.width: 1
            border.color: Tokens.secure
        }

        Rectangle {
            x: 1
            y: 6
            width: 11
            height: 9
            radius: 2
            color: Tokens.secure
        }

        Rectangle {
            x: 5
            y: 9
            width: 3
            height: 3
            radius: 2
            color: root.selected ? Tokens.sidebarActive : Tokens.sidebar
        }
    }

    Rectangle {
        id: unreadBadge
        visible: root.unreadCount > 0 || root.markedUnread
        anchors.verticalCenter: parent.verticalCenter
        anchors.right: parent.right
        anchors.rightMargin: 8
        width: root.unreadCount > 0 ? Math.max(22, unreadCountText.implicitWidth + 10) : 8
        height: root.unreadCount > 0 ? 20 : 8
        radius: Tokens.radiusPill
        color: root.muted ? Tokens.surfaceRaised : Tokens.accent
        border.width: root.muted ? 1 : 0
        border.color: root.muted ? Tokens.borderSubtle : "transparent"

        Text {
            id: unreadCountText
            visible: root.unreadCount > 0
            anchors.centerIn: parent
            text: String(root.unreadCount)
            color: root.muted ? Tokens.sidebarTextMuted : Tokens.textOnAccent
            font.pixelSize: Tokens.fontSizeXs
            font.weight: root.muted ? Font.Normal : Font.DemiBold
        }
    }

    MouseArea {
        id: channelMouse
        anchors.fill: parent
        scrollGestureEnabled: false
        enabled: root.actionable
        hoverEnabled: true
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.activated()
    }

    ToolTip.visible: channelMouse.containsMouse
    ToolTip.text: root.label
        + (root.archived ? " (archived)" : "")
        + (root.muted ? " (muted)" : "")

    Keys.onPressed: function (event) {
        if (!root.actionable) {
            return;
        }
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
            root.activated();
            event.accepted = true;
        }
    }
}
