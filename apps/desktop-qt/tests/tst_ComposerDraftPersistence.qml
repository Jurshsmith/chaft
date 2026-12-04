import QtQuick
import QtTest
import Chaft

TestCase {
    id: tests
    name: "ComposerDraftPersistence"

    property bool composerDraftsDirty: true
    property bool composerDraftSaveFailed: false

    AppStatusLogic {
        id: drafts
        root: tests
    }

    function init() {
        drafts.composerDraftRevision = 8
        composerDraftsDirty = true
        composerDraftSaveFailed = false
    }

    function test_previous_save_does_not_acknowledge_newer_typing() {
        drafts.finishComposerDraftSave(7, true)
        verify(composerDraftsDirty)
        verify(!composerDraftSaveFailed)
        drafts.finishComposerDraftSave(8, true)
        verify(!composerDraftsDirty)
        verify(!composerDraftSaveFailed)
    }

    function test_only_current_revision_changes_the_save_failure_status() {
        drafts.finishComposerDraftSave(7, false)
        verify(!composerDraftSaveFailed)
        drafts.finishComposerDraftSave(8, false)
        verify(composerDraftsDirty)
        verify(composerDraftSaveFailed)
        drafts.finishComposerDraftSave(7, true)
        verify(composerDraftsDirty)
        verify(composerDraftSaveFailed)
    }
}
