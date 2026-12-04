pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Item {
    id: root
    property int maxVisible: 4
    property var entries: []
    property bool syncingModel: false
    property int focusedToastId: 0
    property string focusedActionId: ""

    implicitWidth: 320
    implicitHeight: toastColumn.implicitHeight

    ListModel {
        id: toastModel
    }

    onEntriesChanged: {
        if (root.syncingModel) {
            return
        }
        toastModel.clear()
        var list = root.entries || []
        for (var i = 0; i < list.length; ++i) {
            var item = list[i] || ({})
            toastModel.append({
                toastId: Number(item.toastId || root.nextToastId++),
                severity: String(item.severity || "info"),
                message: String(item.message || ""),
                actionLabel: String(item.actionLabel || ""),
                actionId: String(item.actionId || ""),
                timeoutMs: Number(item.timeoutMs || 4500)
            })
        }
    }

    function syncEntriesSnapshot() {
        root.syncingModel = true
        var snapshot = []
        for (var i = 0; i < toastModel.count; ++i) {
            var item = toastModel.get(i)
            snapshot.push({
                toastId: item.toastId,
                severity: item.severity,
                message: item.message,
                actionLabel: item.actionLabel,
                actionId: item.actionId,
                timeoutMs: item.timeoutMs
            })
        }
        root.entries = snapshot
        root.syncingModel = false
    }

    function show(severity, message, actionLabel, actionId, timeoutMs) {
        var normalizedMessage = String(message || "").slice(0, 400)
        if (normalizedMessage.length === 0) {
            return
        }
        while (toastModel.count >= Math.max(1, root.maxVisible)) {
            var evictionIndex = 0
            while (evictionIndex < toastModel.count
                    && toastModel.get(evictionIndex).toastId === root.focusedToastId) {
                evictionIndex += 1
            }
            if (evictionIndex === toastModel.count) {
                return
            }
            toastModel.remove(evictionIndex)
        }
        var normalizedSeverity = String(severity || "info")
        toastModel.append({
            toastId: root.nextToastId++,
            severity: normalizedSeverity,
            message: normalizedMessage,
            actionLabel: String(actionLabel || ""),
            actionId: String(actionId || ""),
            timeoutMs: Math.max(1500, Number(timeoutMs) > 0 ? Number(timeoutMs) : 4500)
        })
        root.syncEntriesSnapshot()
        if (root.visible) {
            Accessible.announce(
                normalizedMessage,
                (normalizedSeverity === "warning" || normalizedSeverity === "error")
                    ? Accessible.Assertive
                    : Accessible.Polite)
        }
    }

    function dismiss(toastId) {
        for (var i = toastModel.count - 1; i >= 0; --i) {
            if (toastModel.get(i).toastId === toastId) {
                toastModel.remove(i)
            }
        }
        root.syncEntriesSnapshot()
    }

    function trackKeyboardFocus(toastId, actionId, focused) {
        if (focused) {
            focusedToastId = toastId
            focusedActionId = actionId
        } else if (focusedToastId === toastId) {
            focusedToastId = 0
            focusedActionId = ""
        }
    }

    property int nextToastId: 1
    signal actionTriggered(string actionId)

    Column {
        id: toastColumn
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: Tokens.space2

        Repeater {
            model: toastModel

            delegate: Rectangle {
                id: toastDelegate
                required property int toastId
                required property string severity
                required property string message
                required property string actionLabel
                required property string actionId
                required property int timeoutMs

                readonly property bool warningLike: toastDelegate.severity === "warning"
                    || toastDelegate.severity === "error"
                readonly property bool hasKeyboardFocus: toastClose.activeFocus || toastAction.activeFocus

                onHasKeyboardFocusChanged: root.trackKeyboardFocus(
                    toastId, actionId, hasKeyboardFocus)
                Component.onDestruction: root.trackKeyboardFocus(toastId, actionId, false)

                width: toastColumn.width
                implicitHeight: toastLayout.implicitHeight + Tokens.space3 * 2
                radius: Tokens.radiusLg
                color: warningLike ? Tokens.warningSurface : Tokens.surfaceRaised
                border.width: 1
                border.color: warningLike ? Tokens.warning : Tokens.cardBorder
                clip: true

                Rectangle {
                    anchors.left: parent.left
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    width: 3
                    color: toastDelegate.warningLike ? Tokens.warning : Tokens.accent
                }

                NumberAnimation on opacity {
                    running: Tokens.motionEnabled
                    from: 0
                    to: 1
                    duration: Tokens.motionQuickMs
                    easing.type: Easing.OutCubic
                }

                Accessible.role: Accessible.AlertMessage
                Accessible.name: toastDelegate.message

                HoverHandler {
                    id: toastHover
                }

                Timer {
                    interval: toastDelegate.timeoutMs
                    running: !toastHover.hovered && !toastDelegate.hasKeyboardFocus
                    repeat: false
                    onTriggered: root.dismiss(toastDelegate.toastId)
                }

                ColumnLayout {
                    id: toastLayout
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: Tokens.space3 + 2
                    anchors.rightMargin: Tokens.space2
                    spacing: Tokens.space2

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.space2

                        Text {
                            Layout.fillWidth: true
                            text: toastDelegate.message
                            color: toastDelegate.warningLike ? Tokens.warningText : Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            wrapMode: Text.Wrap
                            maximumLineCount: 4
                            elide: Text.ElideRight
                        }

                        Button {
                            id: toastClose
                            flat: true
                            text: "✕"
                            padding: 0
                            horizontalPadding: 0
                            implicitWidth: 32
                            implicitHeight: 32
                            Layout.alignment: Qt.AlignTop
                            Accessible.name: "Dismiss notification"
                            onClicked: root.dismiss(toastDelegate.toastId)
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        visible: toastDelegate.actionLabel.length > 0

                        Button {
                            id: toastAction
                            objectName: "toastActionButton"
                            text: toastDelegate.actionLabel
                            onClicked: {
                                var aid = toastDelegate.actionId
                                var tid = toastDelegate.toastId
                                root.actionTriggered(aid)
                                root.dismiss(tid)
                            }
                        }

                        Item {
                            Layout.fillWidth: true
                        }
                    }
                }
            }
        }
    }
}
