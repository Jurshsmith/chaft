import QtQuick
import QtQuick.Templates as T
import Chaft

T.MenuSeparator {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: visible ? (implicitContentHeight + topPadding + bottomPadding) : 0
    height: visible ? implicitHeight : 0

    topPadding: visible ? 4 : 0
    bottomPadding: visible ? 4 : 0
    leftPadding: 8
    rightPadding: 8

    contentItem: Rectangle {
        implicitWidth: 164
        implicitHeight: 1
        color: Tokens.borderSubtle
    }
}
