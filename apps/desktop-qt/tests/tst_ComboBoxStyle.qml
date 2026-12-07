import QtQuick
import QtTest
import "../qml/ChaftStyle" as Style

Item {
    width: 460
    height: 500

    Style.ComboBox {
        id: roleBox
        x: 20
        y: 20
        width: 200
        textRole: "label"
        valueRole: "role"
        model: [
            { label: "Member", role: "member" },
            { label: "Admin", role: "admin" },
            { label: "Guest", role: "guest" }
        ]
    }

    Style.ComboBox {
        id: expiryBox
        x: 240
        y: 20
        width: 200
        currentIndex: 1
        model: ["1 day", "7 days", "30 days", "Never"]
    }

    Style.ComboBox {
        id: longListBox
        x: 20
        y: 400
        width: 200
        model: Array.from({ length: 20 }, (_, index) => "Option " + (index + 1))
    }

    TestCase {
        name: "ComboBoxStyle"
        when: windowShown

        function cleanup() {
            roleBox.popup.close()
            expiryBox.popup.close()
            longListBox.popup.close()
            roleBox.currentIndex = 0
            expiryBox.currentIndex = 1
        }

        function visibleOption(box, index, label) {
            var list = box.popup.contentItem
            tryVerify(function () { return list.itemAtIndex(index) !== null })
            var option = list.itemAtIndex(index)
            verify(option.height > 0)
            compare(option.Accessible.name, label)
            return option
        }

        function test_mouse_selects_labeled_object_model_option() {
            compare(roleBox.currentText, "Member")
            mouseClick(roleBox, roleBox.width - 10, roleBox.height / 2)
            tryCompare(roleBox.popup, "visible", true)
            verify(roleBox.popup.contentItem.height > 0)
            visibleOption(roleBox, 0, "Member")
            visibleOption(roleBox, 1, "Admin")
            var guest = visibleOption(roleBox, 2, "Guest")
            mouseClick(guest, guest.width / 2, guest.height / 2)
            tryCompare(roleBox.popup, "visible", false)
            compare(roleBox.currentText, "Guest")
            compare(roleBox.currentValue, "guest")
        }

        function test_keyboard_selects_labeled_string_model_option() {
            compare(expiryBox.currentText, "7 days")
            expiryBox.forceActiveFocus()
            keyClick(Qt.Key_Space)
            tryCompare(expiryBox.popup, "visible", true)
            verify(expiryBox.popup.contentItem.height > 0)
            visibleOption(expiryBox, 0, "1 day")
            visibleOption(expiryBox, 1, "7 days")
            visibleOption(expiryBox, 2, "30 days")
            visibleOption(expiryBox, 3, "Never")
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Return)
            tryCompare(expiryBox.popup, "visible", false)
            compare(expiryBox.currentText, "30 days")
        }

        function test_long_popup_is_bounded_and_scrollable() {
            mouseClick(longListBox, longListBox.width / 2, longListBox.height / 2)
            tryCompare(longListBox.popup, "visible", true)
            var list = longListBox.popup.contentItem
            tryVerify(function () {
                return list.height > 0 && list.contentHeight > list.height
            })
            verify(longListBox.popup.height <= 260)
            visibleOption(longListBox, 0, "Option 1")
            list.positionViewAtEnd()
            visibleOption(longListBox, 19, "Option 20")
        }
    }
}
