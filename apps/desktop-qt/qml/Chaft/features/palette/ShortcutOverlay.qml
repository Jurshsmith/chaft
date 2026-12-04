pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Popup {
    id: overlay

    // Shortcut registry rows: { label, keys }. Set by App.qml from the single
    // shortcutRows source shared with the command palette labels.
    property var app: null
    property var rows: []
    property var previousFocusItem: null

    width: Math.min(460, parent ? Math.max(260, parent.width - Tokens.space4 * 2) : 460)
    height: Math.min(
        overlayColumn.implicitHeight + padding * 2,
        parent ? Math.max(220, parent.height - Tokens.space4 * 2) : 480)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.max(Tokens.space2, Math.round((parent.height - height) / 2)) : 0
    modal: true
    focus: true
    padding: Tokens.space3
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    onOpened: {
        overlay.previousFocusItem = overlay.app ? overlay.app.activeFocusItem : null
        shortcutScroll.forceActiveFocus()
    }

    onClosed: {
        if (overlay.previousFocusItem && overlay.previousFocusItem.forceActiveFocus) {
            var target = overlay.previousFocusItem
            Qt.callLater(function() {
                target.forceActiveFocus()
            })
        }
        overlay.previousFocusItem = null
    }

    background: Rectangle {
        radius: Tokens.radiusMd
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.borderSubtle
    }

    contentItem: ColumnLayout {
        id: overlayColumn
        spacing: Tokens.space2

        Text {
            Layout.fillWidth: true
            text: "Keyboard shortcuts"
            color: Tokens.textStrong
            font.pixelSize: Tokens.fontSizeLg
            font.weight: Font.Bold
            elide: Text.ElideRight

            Accessible.role: Accessible.Heading
            Accessible.name: "Keyboard shortcuts"
        }

        ScrollView {
            id: shortcutScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: shortcutRowsColumn.implicitHeight
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ScrollBar.vertical.policy: ScrollBar.AsNeeded

            Accessible.role: Accessible.List
            Accessible.name: "Keyboard shortcuts list"

            ColumnLayout {
                id: shortcutRowsColumn
                width: shortcutScroll.availableWidth
                spacing: Tokens.space1

                Repeater {
                    model: overlay.rows

                    delegate: RowLayout {
                        id: shortcutRow
                        required property var modelData

                        Layout.fillWidth: true
                        Layout.minimumHeight: 28
                        spacing: Tokens.space2

                        Accessible.role: Accessible.ListItem
                        Accessible.name: shortcutRow.modelData.label + ", "
                            + shortcutRow.modelData.keys

                        Text {
                            Layout.fillWidth: true
                            text: shortcutRow.modelData.label
                            color: Tokens.textStrong
                            font.pixelSize: Tokens.fontSizeSm
                            elide: Text.ElideRight
                        }

                        Rectangle {
                            implicitWidth: keyLabel.implicitWidth + 12
                            implicitHeight: 22
                            radius: Tokens.radiusXs
                            color: Tokens.surfaceBase
                            border.width: 1
                            border.color: Tokens.borderSubtle

                            Text {
                                id: keyLabel
                                anchors.centerIn: parent
                                text: shortcutRow.modelData.keys
                                color: Tokens.textStrong
                                font.family: Tokens.fontMono
                                font.pixelSize: Tokens.fontSizeXs
                            }
                        }
                    }
                }
            }
        }

        Text {
            Layout.fillWidth: true
            Layout.topMargin: Tokens.space1
            text: "Press Esc, ?, or " + (Qt.platform.os === "osx" ? "⌘" : "Ctrl+") + "/ to close"
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            elide: Text.ElideRight
        }
    }
}
