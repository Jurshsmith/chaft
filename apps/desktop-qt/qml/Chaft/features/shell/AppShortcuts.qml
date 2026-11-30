import QtQuick
import Chaft

Item {
    required property var root
    visible: false

    Shortcut {
        sequences: ["Ctrl+K", "Meta+K"]
        context: Qt.ApplicationShortcut
        onActivated: root.commandPalette.open()
    }

    Shortcut {
        sequences: ["Ctrl+F", "Meta+F"]
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.focusSearch()
    }

    Shortcut {
        sequences: ["Ctrl+/", "Meta+/"]
        context: Qt.ApplicationShortcut
        onActivated: root.shortcutOverlay.open()
    }

    Shortcut {
        sequences: ["Ctrl+M", "Meta+M"]
        context: Qt.ApplicationShortcut
        enabled: root.runtimeWorkReady
        onActivated: root.focusComposer()
    }

    Shortcut {
        sequence: "Alt+Up"
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.selectChannelByOffset(-1)
    }

    Shortcut {
        sequence: "Alt+Down"
        context: Qt.ApplicationShortcut
        enabled: root.hasWorkspaceContent
        onActivated: root.selectChannelByOffset(1)
    }

    Shortcut {
        sequence: "Alt+Left"
        context: Qt.ApplicationShortcut
        onActivated: root.selectWorkspaceByOffset(-1)
    }

    Shortcut {
        sequence: "Alt+Right"
        context: Qt.ApplicationShortcut
        onActivated: root.selectWorkspaceByOffset(1)
    }

    Shortcut {
        sequences: ["Ctrl+O", "Meta+O"]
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
        sequences: ["Ctrl+Shift+C", "Meta+Shift+C"]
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
