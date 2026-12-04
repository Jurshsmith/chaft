import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: profilePrefsRoot
    required property var setupScroll
    readonly property var app: setupScroll.app
    property alias identityProfileSection: identityProfileSection
    property alias displayNameField: displayNameField
    property alias profileAvatarPicker: profileAvatarPicker
    property string startupSettingsStatus: ""
    readonly property string profileNameValidationError: displayNameField.text.trim().length > 0
        ? chaftController.deviceDisplayNameValidationError(displayNameField.text) : ""
    Layout.fillWidth: true
    spacing: Tokens.space4

    SetupSection {
        id: identityProfileSection
        Layout.fillWidth: true
        visible: setupScroll.category === "profile"
        title: "Identity & Profile"
        collapsible: false
        defaultExpanded: true

        AvatarPicker {
            id: profileAvatarPicker
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
            avatarId: setupScroll.profileDraftAvatarId
            workspaceId: app ? app.currentWorkspaceId() : ""
            identityId: String(chaftController.deviceId || "")
            displayName: displayNameField.text.trim()
            usedAvatarIds: app ? app.usedWorkspaceAvatarIds() : []
            editable: app && app.runtimeWorkReady && !setupScroll.profileSavePending
            onAvatarChosen: function(nextAvatarId) {
                setupScroll.profileDraftAvatarId = nextAvatarId
                setupScroll.profileSaveError = ""
                setupScroll.profileSaveStatus = ""
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
            spacing: Tokens.space2

            LabeledField {
                id: displayNameField
                objectName: "profileDisplayNameField"
                Layout.fillWidth: true
                label: "Your name"
                placeholderText: "e.g. Ada Lovelace"
                requiredField: true
                maximumLength: 128
                enabled: !setupScroll.profileSavePending
                supportText: "Teammates in this workspace see this name."
                errorText: setupScroll.profileSaveError || profilePrefsRoot.profileNameValidationError
                Component.onCompleted: setupScroll.syncDisplayNameDraft(true)
                onEdited: {
                    setupScroll.profileSaveError = ""
                    setupScroll.profileSaveStatus = ""
                }
                onAccepted: setupScroll.saveDisplayNameDraft()
            }
        }

        Rectangle {
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
                && (setupScroll.profileDraftDirty() || setupScroll.profileSavePending)
            implicitHeight: profileDirtyRow.implicitHeight + Tokens.space2 * 2
            radius: Tokens.radiusSm
            color: Tokens.accentSoft
            border.width: 1
            border.color: Tokens.accentBorder

            RowLayout {
                id: profileDirtyRow
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space2
                spacing: Tokens.space2

                Text {
                    Layout.fillWidth: true
                    text: setupScroll.profileSavePending ? "Saving profile…" : "You have unsaved profile changes."
                    color: Tokens.textStrong
                    font.pixelSize: Tokens.fontSizeXs
                    font.weight: Font.Medium
                    wrapMode: Text.WordWrap
                }

                Button {
                    flat: true
                    text: "Discard"
                    enabled: !setupScroll.profileSavePending
                    onClicked: setupScroll.syncDisplayNameDraft(true)
                }

                Button {
                    objectName: "saveProfileButton"
                    highlighted: true
                    text: "Save"
                    enabled: app && app.runtimeWorkReady
                        && setupScroll.profileSaveAttempt === null
                        && displayNameField.text.trim().length > 0
                        && profilePrefsRoot.profileNameValidationError.length === 0
                    onClicked: setupScroll.saveDisplayNameDraft()
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: setupScroll.profileSaveStatus.length > 0
            text: setupScroll.profileSaveStatus
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }

        Rectangle {
            Layout.fillWidth: true
            visible: chaftController.hasRuntimeWorkspace
            implicitHeight: profileStatusLayout.implicitHeight + Tokens.space2 * 2
            radius: Tokens.radiusSm
            color: Tokens.surfaceBase
            border.width: 1
            border.color: Tokens.borderSubtle

            ColumnLayout {
                id: profileStatusLayout
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.space2
                spacing: Tokens.space1

                Text {
                    Layout.fillWidth: true
                    text: setupScroll.localProfileStatusText()
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }

                Text {
                    Layout.fillWidth: true
                    text: setupScroll.localDeviceLinkStatusText()
                    color: Tokens.textMuted
                    font.pixelSize: Tokens.fontSizeXs
                    wrapMode: Text.WordWrap
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: chaftController.deviceId.length > 0
            text: "Support code"
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }

        RowLayout {
            Layout.fillWidth: true
            visible: chaftController.deviceId.length > 0
            spacing: Tokens.space2

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 26
                radius: Tokens.radiusXs
                color: Qt.rgba(Tokens.textStrong.r, Tokens.textStrong.g, Tokens.textStrong.b, 0.06)
                border.width: 1
                border.color: Tokens.borderSubtle

                Text {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    text: "Code " + setupScroll.app.shortDeviceId(chaftController.deviceId)
                    color: Tokens.textMuted
                    font.family: Tokens.fontMono
                    font.pixelSize: Tokens.fontSizeXs
                    elide: Text.ElideRight
                }
            }

            Button {
                text: "Copy"
                Layout.preferredWidth: 64
                Accessible.name: "Copy support code"
                onClicked: setupScroll.app.copyTextToClipboard(chaftController.deviceId, "support code")
            }
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "workspace"
            && chaftController.hasRuntimeWorkspace
        title: "Workspace lock"
        collapsible: false
        defaultExpanded: true

        Text {
            Layout.fillWidth: true
            text: chaftController.runtimeUnlocked
                ? "Lock Chaft to clear the saved passphrase from memory until you unlock it again."
                : "This workspace is currently locked."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Button {
            Layout.fillWidth: true
            visible: chaftController.runtimeUnlocked
            text: "Lock workspace"
            enabled: chaftController.runtimeUnlockClearable
                && !chaftController.keyTransferInFlight
                && !chaftController.workspaceOperationInFlight
                && setupScroll.app
                && !setupScroll.app.composerContextBusy
            onClicked: setupScroll.app.lockWorkspace()
            ToolTip.visible: hovered
            ToolTip.text: !chaftController.runtimeUnlockClearable
                ? "Passphrase is provided by environment"
                : (setupScroll.app
                    && setupScroll.app.composerContextBusy
                    ? "Finish the current message operation first"
                    : "Forget the saved workspace passphrase")
        }

        Button {
            Layout.fillWidth: true
            visible: chaftController.runtimeLocked
            text: "Unlock workspace"
            highlighted: true
            enabled: !chaftController.keyTransferInFlight
                && !chaftController.workspaceOperationInFlight
            onClicked: chaftController.requestRuntimeUnlock()
            ToolTip.visible: hovered
            ToolTip.text: "Show the workspace passphrase prompt"
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "workspace"
            && chaftController.hasRuntimeWorkspace
        title: "Workspace Access"
        collapsible: false
        defaultExpanded: true

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Text {
                Layout.fillWidth: true
                text: "Who can join"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeXs
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }

            StatusChip {
                text: app ? app.workspaceAccessPolicyLabel(app.accessPolicy) : "Invite only"
                description: "Workspace access policy"
                warning: app && app.accessPolicy !== "invite_only"
                secure: app && app.accessPolicy === "invite_only"
                minWidth: 104
                maxWidth: 168
            }
        }

        ComboBox {
            id: workspaceAccessPolicyBox

            Layout.fillWidth: true
            model: setupScroll.workspaceAccessPolicyOptionsForPolicy(
                app ? app.accessPolicy : "")
            textRole: "label"
            valueRole: "value"
            currentIndex: setupScroll.workspaceAccessPolicyIndex(app ? app.accessPolicy : "")
            enabled: app && app.runtimeWorkReady && app.canManageWorkspaceAccess()
            Accessible.name: "Who can join this workspace"
            ToolTip.visible: hovered && !enabled
            ToolTip.text: app && app.canManageWorkspaceAccess()
                ? "Open a workspace before changing access."
                : (app ? app.workspaceAccessUnavailableReason()
                       : "Workspace access unavailable.")
            onActivated: {
                var nextValue = currentValue
                currentIndex = Qt.binding(function () {
                    return setupScroll.workspaceAccessPolicyIndex(app ? app.accessPolicy : "")
                })
                setupScroll.updateWorkspaceAccessPolicy(nextValue)
            }
        }

        Text {
            Layout.fillWidth: true
            text: app ? app.workspaceAccessPolicyDescription(app.accessPolicy) : ""
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Button {
                Layout.fillWidth: true
                text: "Copy request link"
                enabled: setupScroll.canShareWorkspaceCard()
                Accessible.name: "Copy workspace request link"
                ToolTip.visible: hovered && !enabled
                ToolTip.text: setupScroll.workspaceCardUnavailableReason()
                onClicked: {
                    if (chaftController.stageWorkspaceAccessCard()) {
                        app.copyKeyTransferArtifact("request link")
                    }
                }
            }

            Button {
                Layout.fillWidth: true
                text: "Save request card"
                enabled: setupScroll.canShareWorkspaceCard()
                Accessible.name: "Save workspace request card"
                ToolTip.visible: hovered && !enabled
                ToolTip.text: setupScroll.workspaceCardUnavailableReason()
                onClicked: {
                    if (chaftController.stageWorkspaceAccessCard()) {
                        app.openSaveKeyTransferDialog("request card")
                    }
                }
            }
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "preferences"
        title: "Notifications"
        collapsible: false
        defaultExpanded: true

        CheckBox {
            text: "Message notifications"
            checked: chaftController.notificationsEnabled
            onToggled: chaftController.notificationsEnabled = checked
            Accessible.name: "Message notifications"
            Accessible.description: app ? app.notificationScopeText() : "Show desktop notifications while Chaft is open"
        }

        CheckBox {
            text: "Sound"
            enabled: chaftController.notificationsEnabled
            checked: chaftController.notificationSoundEnabled
            onToggled: chaftController.notificationSoundEnabled = checked
            Accessible.name: "Notification sound"
        }

        CheckBox {
            text: "Show open-room names and senders"
            enabled: chaftController.notificationsEnabled
            checked: chaftController.notificationPreviewEnabled
            onToggled: chaftController.notificationPreviewEnabled = checked
            Accessible.name: text
        }

        Text {
            Layout.fillWidth: true
            text: "Private rooms and direct messages use generic alerts. Message text stays inside Chaft."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: Qt.platform.os === "osx" && chaftController.notificationsEnabled
            text: {
                switch (chaftController.notificationAuthorization) {
                case "allowed": return "macOS allows Chaft notifications."
                case "denied": return "macOS blocks Chaft notifications. Allow them in System Settings → Notifications."
                case "alerts_disabled": return "macOS has banners turned off for Chaft. Change the alert style in System Settings → Notifications."
                case "not_requested": return "Allow macOS notifications to receive alerts outside the app."
                case "checking": return "Checking macOS notification settings…"
                default: return "macOS alerts are unavailable here. You can still see unread messages in Chaft."
                }
            }
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Button {
            visible: Qt.platform.os === "osx" && chaftController.notificationsEnabled
                && chaftController.notificationAuthorization === "not_requested"
            text: "Allow macOS notifications"
            onClicked: chaftController.requestDesktopNotificationAuthorization()
        }

        Text {
            Layout.fillWidth: true
            text: app ? app.notificationScopeText() : ""
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            visible: chaftController.notificationsEnabled
            text: app ? app.notificationQuietRoomsText() : ""
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "preferences"
        title: "Startup"
        collapsible: false
        defaultExpanded: true

        Button {
            Layout.fillWidth: true
            text: Qt.platform.os === "osx" ? "Open Login Items" : "Open startup settings"
            Accessible.name: text
            ToolTip.visible: hovered
            ToolTip.text: "Choose whether Chaft launches when you sign in"
            onClicked: {
                var opened = chaftController.openStartupSettings()
                profilePrefsRoot.startupSettingsStatus = Qt.platform.os !== "osx"
                    ? (opened ? "Choose your preference in system settings." : "Could not open startup settings.")
                    : (opened ? "Choose Chaft under Open at Login in System Settings."
                        : "Open System Settings → General → Login Items & Extensions to manage Open at Login.")
            }
        }

        Text {
            Layout.fillWidth: true
            visible: profilePrefsRoot.startupSettingsStatus.length > 0
            text: profilePrefsRoot.startupSettingsStatus
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "preferences"
        title: "Links"
        collapsible: false
        defaultExpanded: true

        CheckBox {
            text: "Ask before opening links"
            checked: chaftController.externalLinkConfirmationEnabled
            onToggled: chaftController.externalLinkConfirmationEnabled = checked
            Accessible.name: "Ask before opening external links"
        }

        Text {
            Layout.fillWidth: true
            text: chaftController.externalLinkConfirmationEnabled
                ? "Chaft confirms web and email links before another app opens."
                : "Message links open immediately in your default app."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "preferences"
        title: "Accessibility"
        collapsible: false
        defaultExpanded: true

        RowLayout {
            Layout.fillWidth: true

            Text {
                Layout.fillWidth: true
                text: "Text size"
                color: Tokens.textStrong
                font.pixelSize: Tokens.fontSizeSm
                wrapMode: Text.WordWrap
            }

            ComboBox {
                id: desktopTextSize
                objectName: "desktopTextSize"
                property bool saveFailed: false
                model: [
                    { label: "Standard", size: 100 },
                    { label: "Larger", size: 112 },
                    { label: "Extra large", size: 125 }
                ]
                textRole: "label"
                valueRole: "size"
                Accessible.name: "Text size"
                currentIndex: selectedSizeIndex()

                function selectedSizeIndex() {
                    return chaftController.textSizePercent === 125 ? 2
                        : chaftController.textSizePercent === 112 ? 1 : 0
                }

                onActivated: function(index) {
                    saveFailed = !chaftController.setTextSizePercent(valueAt(index))
                    currentIndex = Qt.binding(function() {
                        return desktopTextSize.selectedSizeIndex()
                    })
                }
            }
        }

        Text {
            Layout.fillWidth: true
            visible: desktopTextSize.saveFailed
            text: "Couldn’t save the text size. Try again."
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
        }

        CheckBox {
            text: "Reduced motion"
            checked: chaftController.reducedMotionEnabled
            onToggled: chaftController.reducedMotionEnabled = checked
            Accessible.name: "Reduced motion"
            Accessible.description: "Disable interface animations"
        }

        Text {
            Layout.fillWidth: true
            text: "Minimize transitions and ambient animation across the app."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "preferences"
        title: "Software updates"
        collapsible: false

        Button {
            Layout.fillWidth: true
            text: "Check for updates"
            onClicked: app.openSoftwareUpdates(true)
        }
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "preferences"
        title: "Appearance"
        collapsible: false
        defaultExpanded: true

        CheckBox {
            text: "Follow system"
            checked: app ? app.systemThemeMode : false
            onToggled: chaftController.themeMode = checked ? "system" : "manual"
            Accessible.name: "Follow system theme"
        }

        Text {
            Layout.fillWidth: true
            text: app && app.systemThemeMode
                ? (app.systemPrefersDark ? "Dark appearance is active." : "Light appearance is active.")
                : Tokens.activeTheme.name
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Text {
            Layout.fillWidth: true
            text: "Dark themes"
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            font.weight: Font.DemiBold
        }

        Flow {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Repeater {
                model: setupScroll.darkThemes
                delegate: ThemeSwatch {
                    id: darkThemeSwatchDelegate
                    required property var modelData

                    themeData: darkThemeSwatchDelegate.modelData
                    active: darkThemeSwatchDelegate.modelData.id === (app && app.systemThemeMode
                        ? app.resolvedDarkThemeId : Tokens.activeThemeId)
                    activeDescription: app && app.systemThemeMode ? "Default dark appearance." : "Current theme."
                    onChosen: function (themeId) {
                        setupScroll.applyThemeChoice(themeId)
                    }
                }
            }
        }

        Text {
            Layout.fillWidth: true
            text: "Light themes"
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            font.weight: Font.DemiBold
        }

        Flow {
            Layout.fillWidth: true
            spacing: Tokens.space2

            Repeater {
                model: setupScroll.lightThemes
                delegate: ThemeSwatch {
                    id: lightThemeSwatchDelegate
                    required property var modelData

                    themeData: lightThemeSwatchDelegate.modelData
                    active: lightThemeSwatchDelegate.modelData.id === (app && app.systemThemeMode
                        ? app.resolvedLightThemeId : Tokens.activeThemeId)
                    activeDescription: app && app.systemThemeMode ? "Default light appearance." : "Current theme."
                    onChosen: function (themeId) {
                        setupScroll.applyThemeChoice(themeId)
                    }
                }
            }
        }
    }
}
