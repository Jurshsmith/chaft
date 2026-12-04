import QtQuick
import QtQuick.Controls.Basic as Basic
import Chaft

Basic.DialogButtonBox {
    padding: Tokens.space3
    spacing: Tokens.space2
    alignment: Qt.AlignRight
    background: null
    delegate: Button {}
}
