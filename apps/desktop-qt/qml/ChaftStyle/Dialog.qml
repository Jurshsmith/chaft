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

    padding: 20
    spacing: 12

    background: Rectangle {
        radius: Tokens.radiusLg
        color: Tokens.surfaceRaised
        border.width: 1
        border.color: Tokens.cardBorder
    }

    header: Text {
        text: control.title
        visible: control.title.length > 0
        elide: Text.ElideRight
        font.pixelSize: Tokens.fontSizeLg
        font.weight: Font.Bold
        color: Tokens.textStrong
        padding: 20
        bottomPadding: 0
    }

    T.Overlay.modal: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.45)
    }

    T.Overlay.modeless: Rectangle {
        color: Qt.rgba(0, 0, 0, 0.25)
    }
}
