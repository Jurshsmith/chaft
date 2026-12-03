import QtQuick
import QtQuick.Templates as T
import Chaft

T.Menu {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            contentWidth + leftPadding + rightPadding)
    implicitHeight: Math.min(
        control.parent && control.parent.Window.window
            ? Math.max(120, control.parent.Window.window.height - Tokens.space4 * 2)
            : 360,
        Math.max(implicitBackgroundHeight + topInset + bottomInset,
                 contentHeight + topPadding + bottomPadding))

    margins: 0
    padding: 5
    overlap: 2

    delegate: MenuItem {}

    contentItem: ListView {
        implicitHeight: contentHeight
        model: control.contentModel
        interactive: contentHeight + control.topPadding + control.bottomPadding > control.height
        currentIndex: control.currentIndex
        clip: true

        T.ScrollBar.vertical: ScrollBar {
            policy: T.ScrollBar.AsNeeded
        }
    }

    background: Rectangle {
        implicitWidth: 184
        radius: Tokens.radiusMd
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.cardBorder
    }

    T.Overlay.modal: Item {}
}
