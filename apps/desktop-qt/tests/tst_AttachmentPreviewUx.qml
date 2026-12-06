import QtQuick
import QtQuick.Window
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "AttachmentPreviewUx"
    when: windowShown
    width: 430
    height: 400

    property string workspaceId: "wrk_one"
    property string selectedChannelId: "chn_one"
    property bool runtimeWorkReady: true
    readonly property var localImage: ({
        displayName: "Preview.png", mediaType: "image/png", byteLen: 230, localBlobAvailable: true
    })
    readonly property string imageUrl: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAKAAAABkCAIAAACO1KzYAAAAsklEQVR42u3RQQ0AAAjEsFOCHOTg/4kNQppMwZrq0eNiAWABFmABFmABFmDAAizAAizAAizAgAVYgAVYgAVYgAUYsAALsAALsAALMGABFmABFmABFmDAAizAAizAAizAAgxYgAVYgAVYgAUYsAALsAALsAALMGAXAAuwAAuwAAuwAAMWYAEWYAEWYAEGLMACLMACLMACLMCABViABViABViAAQuwAAuwAAuwAAMWYAHWvRa1RUf+LDmzywAAAABJRU5ErkJggg=="
    property var saveRequest: null

    property QtObject chaftController: QtObject {
        property bool runtimeLocked: false
        property int previewRequest: 0
        signal runtimeUnlockChanged()
        signal attachmentPreviewFinished(string workspaceId, int requestId, var preview, string error)

        function previewAttachment(messageId, selector, requestId) {
            testCase.compare(messageId, "msg_one")
            testCase.compare(selector, "exact-file")
            previewRequest = requestId
            return true
        }
    }

    AttachmentPreviewDialog { id: dialog; app: testCase }

    function currentWorkspaceId() { return workspaceId }
    function attachmentSelectorFor(file) { return "exact-file" }
    function openSaveAttachmentDialog(messageId, file) { saveRequest = [messageId, file] }

    function init() {
        selectedChannelId = "chn_one"
        workspaceId = "wrk_one"
        saveRequest = null
        chaftController.runtimeLocked = false
    }

    function cleanup() {
        dialog.close()
        tryCompare(dialog, "visible", false)
    }

    function openImage() {
        verify(dialog.showFile("msg_one", localImage))
        tryCompare(dialog, "opened", true)
        chaftController.attachmentPreviewFinished(workspaceId, chaftController.previewRequest,
                                                    { image: imageUrl }, "")
        const image = findChild(dialog.contentItem, "attachmentPreviewImage")
        verify(image)
        tryCompare(image, "status", Image.Ready)
        return image
    }

    function test_keyboard_zoom_pan_and_fit() {
        const image = openImage()
        const viewport = findChild(dialog.contentItem, "attachmentPreviewViewport")
        const fit = findChild(dialog.contentItem, "attachmentPreviewFit")
        const zoomIn = findChild(dialog.contentItem, "attachmentPreviewZoomIn")
        const zoomOut = findChild(dialog.contentItem, "attachmentPreviewZoomOut")
        tryCompare(image, "width", 160)
        compare(fit.enabled, false)
        verify(zoomIn.enabled)
        verify(viewport.activeFocusOnTab)
        viewport.forceActiveFocus()
        tryCompare(viewport, "activeFocus", true)
        keyClick(Qt.Key_Plus)
        compare(image.width, 240)
        keyClick(Qt.Key_Equal)
        compare(image.width, 320)
        keyClick(Qt.Key_Plus)
        compare(image.width, 480)
        verify(viewport.contentX > 0)
        verify(viewport.contentY > 0)
        const centerX = viewport.contentX
        keyClick(Qt.Key_Right)
        verify(viewport.contentX > centerX)
        const centerY = viewport.contentY
        keyClick(Qt.Key_Down)
        verify(viewport.contentY > centerY)
        keyClick(Qt.Key_Plus)
        keyClick(Qt.Key_Plus)
        compare(image.width, 640)
        compare(zoomIn.enabled, false)
        keyClick(Qt.Key_Minus)
        compare(image.width, 480)
        keyClick(Qt.Key_0)
        compare(image.width, 160)
        compare(viewport.contentX, 0)
        compare(viewport.contentY, 0)
        compare(zoomOut.enabled, false)
        compare(saveRequest, null)
        keyClick(Qt.Key_Escape)
        tryCompare(dialog, "visible", false)
    }

    function test_zoom_resets_when_opening_another_preview() {
        openImage()
        const viewport = findChild(dialog.contentItem, "attachmentPreviewViewport")
        const fit = findChild(dialog.contentItem, "attachmentPreviewFit")
        const zoomIn = findChild(dialog.contentItem, "attachmentPreviewZoomIn")
        const previewWindow = viewport.Window.window

        verify(waitForPolish(previewWindow))
        mouseClick(zoomIn)
        compare(viewport.zoomStep, 1)

        tryCompare(fit, "enabled", true)
        verify(waitForPolish(previewWindow))
        mouseClick(fit)
        compare(viewport.zoomStep, 0)

        verify(waitForPolish(previewWindow))
        mouseClick(zoomIn)
        compare(viewport.zoomStep, 1)
        const previousRequest = chaftController.previewRequest
        selectedChannelId = "chn_two"
        tryCompare(dialog, "visible", false)
        chaftController.attachmentPreviewFinished(workspaceId, previousRequest, { image: imageUrl }, "")
        compare(dialog.imageUrl, "")
        openImage()
        compare(viewport.zoomStep, 0)
        compare(viewport.contentX, 0)
        compare(viewport.contentY, 0)
        chaftController.runtimeLocked = true
        chaftController.runtimeUnlockChanged()
        tryCompare(dialog, "visible", false)
        compare(dialog.imageUrl, "")
        compare(saveRequest, null)
    }

    function test_workspace_switch_ignores_pending_image_and_text_keeps_its_own_preview() {
        verify(dialog.showFile("msg_one", localImage))
        tryCompare(dialog, "opened", true)
        const previousRequest = chaftController.previewRequest
        workspaceId = "wrk_two"
        tryCompare(dialog, "visible", false)
        const localText = { displayName: "Preview.txt", mediaType: "text/plain", byteLen: 230,
                           localBlobAvailable: true }
        verify(dialog.showFile("msg_one", localText))
        tryCompare(dialog, "opened", true)
        chaftController.attachmentPreviewFinished("wrk_one", previousRequest, { image: imageUrl }, "")
        compare(dialog.imageUrl, "")
        verify(dialog.loading)
        chaftController.attachmentPreviewFinished(workspaceId, chaftController.previewRequest,
                                                    { text: "Local plain text" }, "")
        const text = findChild(dialog.contentItem, "attachmentPreviewText")
        tryCompare(text, "visible", true)
        compare(text.text, "Local plain text")
        compare(findChild(dialog.contentItem, "attachmentPreviewZoomIn").visible, false)
        compare(saveRequest, null)
    }
}
