import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

Rectangle {
    id: root
    property string title: "Section"
    property string badgeText: ""
    property bool danger: false
    property bool collapsible: true
    property bool defaultExpanded: false
    property bool expanded: root.defaultExpanded
    readonly property bool cardMode: root.title.length > 0
    default property alias contentData: contentColumn.data

    implicitHeight: sectionLayout.implicitHeight + (cardMode ? Tokens.space4 * 2 : 0)
    radius: cardMode ? Tokens.radiusLg : 0
    color: cardMode ? Tokens.surfaceRaised : "transparent"
    border.width: cardMode ? 1 : 0
    border.color: root.danger
        ? Qt.rgba(Tokens.warning.r, Tokens.warning.g, Tokens.warning.b, 0.45)
        : Tokens.cardBorder

    function toggle() {
        if (root.collapsible) {
            root.expanded = !root.expanded
        }
    }

    onCollapsibleChanged: {
        if (!root.collapsible) {
            root.expanded = true
        }
    }

    ColumnLayout {
        id: sectionLayout
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: root.cardMode ? Tokens.space4 : 0
        spacing: root.cardMode ? Tokens.space3 : Tokens.space2

        Rectangle {
            id: sectionHeader
            visible: root.title.length > 0 || root.badgeText.length > 0 || root.collapsible
            Layout.fillWidth: true
            implicitHeight: visible ? Math.max(28, headerRow.implicitHeight + 4) : 0
            radius: Tokens.radiusSm
            color: root.collapsible && headerMouse.containsMouse
                ? Tokens.hoverWash
                : "transparent"
            border.width: sectionHeader.activeFocus ? 2 : 0
            border.color: Tokens.accent
            activeFocusOnTab: root.collapsible

            Accessible.role: root.collapsible ? Accessible.Button : Accessible.StaticText
            Accessible.name: root.title
                + (root.badgeText.length > 0 ? ", " + root.badgeText : "")
            Accessible.description: root.collapsible
                ? (root.expanded ? "Collapse section" : "Expand section")
                : ""
            Accessible.onPressAction: root.toggle()

            Keys.onPressed: function (event) {
                if (event.key === Qt.Key_Return
                        || event.key === Qt.Key_Enter
                        || event.key === Qt.Key_Space) {
                    root.toggle()
                    event.accepted = true
                }
            }

            RowLayout {
                id: headerRow
                anchors.fill: parent
                anchors.leftMargin: root.collapsible ? Tokens.space1 : 0
                anchors.rightMargin: root.collapsible ? Tokens.space1 : 0
                spacing: Tokens.space2

                Text {
                    visible: root.collapsible
                    text: root.expanded ? "▾" : "▸"
                    color: root.danger ? Tokens.warningText : Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                }

                Text {
                    Layout.fillWidth: true
                    text: root.title
                    color: root.danger ? Tokens.warningText : Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeLg
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Rectangle {
                    visible: root.badgeText.length > 0
                    implicitWidth: Math.max(22, badgeLabel.implicitWidth + 12)
                    implicitHeight: 20
                    radius: Tokens.radiusPill
                    color: Tokens.accentSoft
                    border.width: 1
                    border.color: Tokens.accentBorder

                    Text {
                        id: badgeLabel
                        anchors.centerIn: parent
                        text: root.badgeText
                        color: Tokens.accent
                        font.family: Tokens.fontMono
                        font.pixelSize: Tokens.fontSizeXs
                        font.weight: Font.DemiBold
                    }
                }
            }

            MouseArea {
                id: headerMouse
                anchors.fill: parent
                scrollGestureEnabled: false
                hoverEnabled: true
                enabled: root.collapsible
                cursorShape: root.collapsible ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: root.toggle()
            }
        }

        ColumnLayout {
            id: contentColumn
            Layout.fillWidth: true
            visible: !root.collapsible || root.expanded
            spacing: Tokens.space3
        }
    }
}
