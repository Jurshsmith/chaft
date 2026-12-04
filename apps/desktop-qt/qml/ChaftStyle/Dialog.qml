import QtQuick
import QtQuick.Templates as T
import Chaft

T.Dialog {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            contentWidth + leftPadding + rightPadding,
                            implicitHeaderWidth,
                            implicitFooterWidth)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             contentHeight + topPadding + bottomPadding
                             + (implicitHeaderHeight > 0 ? implicitHeaderHeight + spacing : 0)
                             + (implicitFooterHeight > 0 ? implicitFooterHeight + spacing : 0))

    padding: Tokens.space5
    spacing: Tokens.space3
    margins: Tokens.space4
    focus: modal

    background: Rectangle {
        radius: Tokens.radiusLg
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.cardBorder
        clip: true
        Accessible.role: Accessible.Pane
        Accessible.name: control.title
    }

    header: Text {
        text: control.title
        visible: control.title.length > 0
        wrapMode: Text.WordWrap
        font.pixelSize: Tokens.fontSizeLg
        font.weight: Font.Bold
        color: Tokens.textStrong
        leftPadding: Tokens.space5
        rightPadding: Tokens.space5
        topPadding: Tokens.space5
        bottomPadding: 0
    }

    T.Overlay.modal: Rectangle {
        color: Tokens.modalScrim
    }

    T.Overlay.modeless: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.25) // style-lint-allow
    }
}
