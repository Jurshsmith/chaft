import QtQuick
import Chaft

Item {
    required property var root
    visible: false

    function focusInTextInput() {
        var f = root.activeFocusItem
        return f !== null
            && (f.cursorPosition !== undefined
                || f.echoMode !== undefined
                || f.selectByMouse !== undefined)
    }

    Shortcut {
        sequence: "Ctrl+K"
        context: Qt.ApplicationShortcut
        onActivated: root.commandPalette.opened
            ? root.commandPalette.close()
            : root.commandPalette.open()
    }

    Shortcut {
        sequence: "Ctrl+F"
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.focusSearch()
    }

    Shortcut {
        sequence: "Ctrl+/"
        context: Qt.ApplicationShortcut
        onActivated: root.shortcutOverlay.opened
            ? root.shortcutOverlay.close()
            : root.shortcutOverlay.open()
    }

    Shortcut {
        sequence: "?"
        context: Qt.ApplicationShortcut
        enabled: !focusInTextInput()
        onActivated: root.shortcutOverlay.opened
            ? root.shortcutOverlay.close()
            : root.shortcutOverlay.open()
    }

    Shortcut {
        sequence: "Ctrl+Shift+M"
        context: Qt.ApplicationShortcut
        enabled: root.runtimeWorkReady
        onActivated: root.focusComposer()
    }

    Shortcut {
        sequence: "Ctrl+Alt+Up"
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.selectChannelByOffset(-1)
    }

    Shortcut {
        sequence: "Ctrl+Alt+Down"
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.selectChannelByOffset(1)
    }

    Shortcut {
        sequence: "Ctrl+Shift+U"
        context: Qt.ApplicationShortcut
        enabled: root.conversationDestination && root.unreadConversations.length > 0
        onActivated: root.openNextUnreadConversation()
    }

    Shortcut {
        sequence: "Ctrl+Shift+["
        context: Qt.ApplicationShortcut
        onActivated: root.selectWorkspaceByOffset(-1)
    }

    Shortcut {
        sequence: "Ctrl+Shift+]"
        context: Qt.ApplicationShortcut
        onActivated: root.selectWorkspaceByOffset(1)
    }

    Shortcut {
        sequence: "Ctrl+O"
        context: Qt.ApplicationShortcut
        enabled: root.runtimeWorkReady && root.editingMessageId.length === 0
        onActivated: root.composer.attachDraft()
    }

    Shortcut {
        sequence: "Alt+Home"
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.timelineView.scrollToOldest()
    }

    Shortcut {
        sequence: "Alt+End"
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.timelineView.scrollToLatest()
    }

    Shortcut {
        sequence: "Ctrl+Shift+C"
        context: Qt.ApplicationShortcut
        enabled: root.inspectorBodyCopyText().length > 0
        onActivated: root.copyInspectorBody()
    }

    Shortcut {
        sequence: "Esc"
        context: Qt.ApplicationShortcut
        onActivated: root.dismissFocusedState()
    }
}
