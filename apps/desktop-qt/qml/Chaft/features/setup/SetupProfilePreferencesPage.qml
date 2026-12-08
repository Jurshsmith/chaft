import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Chaft

ColumnLayout {
    id: profilePrefsRoot
    required property var setupScroll
    readonly property var app: setupScroll.app
    property bool notificationSaveFailed: false
    property bool linkSaveFailed: false
    property bool motionSaveFailed: false
    property alias identityProfileSection: identityProfileSection
    property alias displayNameField: displayNameField
    property alias profileAvatarPicker: profileAvatarPicker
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

    SetupWorkspaceManagement {
        Layout.fillWidth: true
        visible: setupScroll.category === "workspace" && chaftController.hasRuntimeWorkspace
        app: profilePrefsRoot.app
    }

    SetupSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "workspace"
            && chaftController.hasRuntimeWorkspace
        id: chaftLockSection
        readonly property bool locked: chaftController.runtimeLocked
            || chaftController.runtimeUnlockRequired
        readonly property string busyReason: chaftController.keyTransferInFlight
            || chaftController.workspaceOperationInFlight
            ? "Wait for the current access task to finish."
            : (app && app.composerContextBusy ? "Wait for your message to finish saving." : "")
        title: "Lock Chaft"
        collapsible: false
        defaultExpanded: true

        Text {
            Layout.fillWidth: true
            text: chaftLockSection.locked
                ? "Chaft is locked on this device."
                : chaftController.runtimeUnlockClearable
                    ? "Lock access to all workspaces in this local profile until you enter the passphrase again."
                    : chaftController.runtimeUnlocked
                        ? "This profile’s unlock is managed outside Chaft."
                        : "Chaft is open. This profile has no saved passphrase to lock."
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
        }

        Button {
            Layout.fillWidth: true
            visible: !chaftLockSection.locked && chaftController.runtimeUnlockClearable
            text: "Lock Chaft"
            enabled: app && chaftLockSection.busyReason.length === 0
            onClicked: app.lockWorkspace()
        }

        Button {
            Layout.fillWidth: true
            visible: chaftLockSection.locked
            text: "Unlock Chaft"
            highlighted: true
            enabled: app && chaftLockSection.busyReason.length === 0
            onClicked: {
                app.runtimeUnlockDismissed = false
                chaftController.requestRuntimeUnlock()
            }
        }

        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            text: chaftLockSection.busyReason
            color: Tokens.textMuted
            font.pixelSize: Tokens.fontSizeXs
            wrapMode: Text.WordWrap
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
            onToggled: {
                profilePrefsRoot.notificationSaveFailed = !chaftController.setNotificationsEnabled(checked)
                checked = Qt.binding(function() { return chaftController.notificationsEnabled })
            }
            Accessible.name: "Message notifications"
            Accessible.description: app ? app.notificationScopeText() : "Show desktop notifications while Chaft is open"
        }

        CheckBox {
            text: "Sound"
            enabled: chaftController.notificationsEnabled
            checked: chaftController.notificationSoundEnabled
            onToggled: {
                profilePrefsRoot.notificationSaveFailed = !chaftController.setNotificationSoundEnabled(checked)
                checked = Qt.binding(function() { return chaftController.notificationSoundEnabled })
            }
            Accessible.name: "Notification sound"
        }

        CheckBox {
            text: "Show open-room names and senders"
            enabled: chaftController.notificationsEnabled
            checked: chaftController.notificationPreviewEnabled
            onToggled: {
                profilePrefsRoot.notificationSaveFailed = !chaftController.setNotificationPreviewEnabled(checked)
                checked = Qt.binding(function() { return chaftController.notificationPreviewEnabled })
            }
            Accessible.name: text
        }

        Text {
            Layout.fillWidth: true
            visible: profilePrefsRoot.notificationSaveFailed
            text: "Couldn’t save notification preferences. Try the change again."
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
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

        Button {
            visible: Qt.platform.os === "osx" && chaftController.notificationsEnabled
                && (chaftController.notificationAuthorization === "denied"
                    || chaftController.notificationAuthorization === "alerts_disabled")
            text: "Open Notification Settings"
            onClicked: chaftController.openDesktopNotificationSettings()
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

    StartupSettingsSection {
        Layout.fillWidth: true
        visible: setupScroll.category === "preferences"
            && (Qt.platform.os === "osx" || Qt.platform.os === "windows")
        controller: chaftController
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
            onToggled: {
                profilePrefsRoot.linkSaveFailed = !chaftController.setExternalLinkConfirmationEnabled(checked)
                checked = Qt.binding(function() { return chaftController.externalLinkConfirmationEnabled })
            }
            Accessible.name: "Ask before opening external links"
        }

        Text {
            Layout.fillWidth: true
            visible: profilePrefsRoot.linkSaveFailed
            text: "Couldn’t save the link preference. Try the change again."
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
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
            onToggled: {
                profilePrefsRoot.motionSaveFailed = !chaftController.setReducedMotionEnabled(checked)
                checked = Qt.binding(function() { return chaftController.reducedMotionEnabled })
            }
            Accessible.name: "Reduced motion"
            Accessible.description: "Disable interface animations"
        }

        Text {
            Layout.fillWidth: true
            visible: profilePrefsRoot.motionSaveFailed
            text: "Couldn’t save the motion preference. Try the change again."
            color: Tokens.dangerText
            font.pixelSize: Tokens.fontSizeSm
            wrapMode: Text.WordWrap
            Accessible.role: Accessible.AlertMessage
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
