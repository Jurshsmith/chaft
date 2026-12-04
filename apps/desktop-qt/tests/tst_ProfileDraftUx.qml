import QtQuick
import QtTest
import Chaft

TestCase {
    id: testCase
    name: "ProfileDraftUx"

    readonly property string originalAvatar: AvatarCatalog.deterministicAvatarId("profile", "device-a")
    readonly property string draftAvatar: AvatarCatalog.deterministicAvatarId("profile", "device-b", [originalAvatar])

    QtObject {
        id: chaftController
        property string lastName: ""
        property string lastAvatar: ""

        function updateDeviceProfileWithAvatar(name, avatar) {
            lastName = name
            lastAvatar = avatar
            return true
        }

        function deviceDisplayNameValidationError(name) {
            return name.trim().length > 0 ? "" : "Enter the name teammates should see."
        }
    }

    LabeledField {
        id: displayNameField
    }

    QtObject {
        id: setup
        property alias displayNameField: displayNameField
        property string profileDraftWorkspaceId: ""
        property string profileDraftAvatarId: ""
        property string profileSavedAvatarId: ""
        property string profileSaveError: ""
        property string profileSaveStatus: ""
        property var profileWorkspaceDrafts: ({})
        property var profileSaveAttempt: null
        readonly property bool profileSavePending: profileSaveAttempt !== null
            && profileSaveAttempt.workspaceId === profileDraftWorkspaceId

        property QtObject app: QtObject {
            property string workspaceId: "workspace-a"
            property bool runtimeWorkReady: true
            function currentWorkspaceId() { return workspaceId }
            function localDeviceDisplayName() {
                return workspaceId === "workspace-a" ? "Original profile" : "Other workspace profile"
            }
        }

        function localProfileAvatarId() { return testCase.originalAvatar }
        function profileDraftDirty() { return logic.profileDraftDirty() }
        function syncDisplayNameDraft(force) { return logic.syncDisplayNameDraft(force) }
    }

    SetupPanelLogic {
        id: logic
        setupScroll: setup
    }

    function init() {
        setup.app.workspaceId = "workspace-a"
        setup.profileDraftWorkspaceId = ""
        setup.profileSaveAttempt = null
        setup.profileWorkspaceDrafts = ({})
        setup.displayNameField.text = ""
        setup.displayNameField.markClean()
        setup.profileDraftAvatarId = originalAvatar
        setup.profileSavedAvatarId = originalAvatar
        setup.syncDisplayNameDraft(true)
        setup.displayNameField.text = "Edited profile"
        setup.profileDraftAvatarId = draftAvatar
    }

    function test_save_stays_pending_until_correlated_completion() {
        verify(logic.saveDisplayNameDraft())
        verify(setup.profileDraftDirty())
        verify(setup.profileSavePending)
        compare(chaftController.lastName, "Edited profile")
        compare(chaftController.lastAvatar, draftAvatar)
        verify(!logic.saveDisplayNameDraft())

        logic.finishDisplayNameSave("workspace-b", "Edited profile", true, "")
        verify(setup.profileSavePending)
        logic.finishDisplayNameSave("workspace-a", "Edited profile", true, "")
        verify(!setup.profileSavePending)
        verify(!setup.profileDraftDirty())
        compare(setup.profileSaveStatus, "Profile saved")
    }

    function test_failure_keeps_draft_and_error() {
        verify(logic.saveDisplayNameDraft())
        logic.finishDisplayNameSave("workspace-a", "Edited profile", false, "Disk full")
        verify(!setup.profileSavePending)
        verify(setup.profileDraftDirty())
        compare(setup.displayNameField.text, "Edited profile")
        compare(setup.profileDraftAvatarId, draftAvatar)
        compare(setup.profileSaveError, "Disk full")
    }

    function test_failed_save_after_switches_restores_the_original_workspace_draft() {
        verify(logic.saveDisplayNameDraft())
        setup.app.workspaceId = "workspace-b"
        setup.syncDisplayNameDraft(false)
        logic.finishDisplayNameSave("workspace-a", "Edited profile", false, "Disk full")
        compare(setup.displayNameField.text, "Other workspace profile")
        compare(setup.profileSaveError, "")

        setup.app.workspaceId = "workspace-a"
        setup.syncDisplayNameDraft(false)
        compare(setup.displayNameField.text, "Edited profile")
        compare(setup.profileDraftAvatarId, draftAvatar)
        compare(setup.profileSaveError, "Disk full")
        verify(setup.profileDraftDirty())
    }
}
