cmake_minimum_required(VERSION 3.28)

project(ChaftDesktop VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

include(GNUInstallDirs)

set(
    CHAFT_DISTRIBUTION_VERSION
    "${PROJECT_VERSION}"
    CACHE STRING
    "Exact SemVer used in public package filenames; native versions stay PROJECT_VERSION"
)
set(CHAFT_SEMVER_IDENTIFIER
    "(0|[1-9][0-9]*|[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*)"
)
string(CONCAT CHAFT_SEMVER_PATTERN
    "^(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\."
    "(0|[1-9][0-9]*)(-${CHAFT_SEMVER_IDENTIFIER}"
    "(\\.${CHAFT_SEMVER_IDENTIFIER})*)?"
    "(\\+[0-9A-Za-z-]+(\\.[0-9A-Za-z-]+)*)?$"
)
if(NOT CHAFT_DISTRIBUTION_VERSION MATCHES "${CHAFT_SEMVER_PATTERN}")
    message(FATAL_ERROR
        "CHAFT_DISTRIBUTION_VERSION must be an exact SemVer value: "
        "${CHAFT_DISTRIBUTION_VERSION}"
    )
endif()
string(
    REGEX MATCH
    "^([0-9]+\\.[0-9]+\\.[0-9]+)"
    CHAFT_DISTRIBUTION_VERSION_CORE
    "${CHAFT_DISTRIBUTION_VERSION}"
)
if(NOT "${CHAFT_DISTRIBUTION_VERSION_CORE}" STREQUAL "${PROJECT_VERSION}")
    message(FATAL_ERROR
        "CHAFT_DISTRIBUTION_VERSION core must match source version "
        "${PROJECT_VERSION}: ${CHAFT_DISTRIBUTION_VERSION}"
    )
endif()

set(
    CHAFT_BUNDLE_BUILD_NUMBER
    "0"
    CACHE STRING
    "Optional 0..99 build number within a stable SemVer release"
)
if(NOT CHAFT_BUNDLE_BUILD_NUMBER MATCHES "^(0|[1-9][0-9]?)$")
    message(FATAL_ERROR
        "CHAFT_BUNDLE_BUILD_NUMBER must be an integer in 0..99: "
        "${CHAFT_BUNDLE_BUILD_NUMBER}"
    )
endif()
string(
    REGEX MATCH
    "^(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)(-([0-9A-Za-z-]+(\\.[0-9A-Za-z-]+)*))?"
    _chaft_ver_match
    "${CHAFT_DISTRIBUTION_VERSION}"
)
set(_chaft_ver_major "${CMAKE_MATCH_1}")
set(_chaft_ver_minor "${CMAKE_MATCH_2}")
set(_chaft_ver_patch "${CMAKE_MATCH_3}")
set(_chaft_ver_pre "${CMAKE_MATCH_5}")
if(_chaft_ver_major GREATER 9999 OR _chaft_ver_minor GREATER 999 OR _chaft_ver_patch GREATER 99)
    message(FATAL_ERROR
        "CHAFT_DISTRIBUTION_VERSION core out of bounds for macOS CFBundleVersion: "
        "${CHAFT_DISTRIBUTION_VERSION}"
    )
endif()
if(_chaft_ver_pre STREQUAL "")
    math(EXPR _chaft_bundle_offset "900 + ${CHAFT_BUNDLE_BUILD_NUMBER}")
elseif(_chaft_ver_pre MATCHES "^canary\\.([1-9][0-9]*)$")
    if(CMAKE_MATCH_1 GREATER 499)
        message(FATAL_ERROR "Canary prerelease number exceeds 499: ${CHAFT_DISTRIBUTION_VERSION}")
    endif()
    set(_chaft_bundle_offset "${CMAKE_MATCH_1}")
elseif(_chaft_ver_pre MATCHES "^beta\\.([1-9][0-9]*)$")
    if(CMAKE_MATCH_1 GREATER 199)
        message(FATAL_ERROR "Beta prerelease number exceeds 199: ${CHAFT_DISTRIBUTION_VERSION}")
    endif()
    math(EXPR _chaft_bundle_offset "500 + ${CMAKE_MATCH_1}")
elseif(_chaft_ver_pre MATCHES "^rc\\.([1-9][0-9]*)$")
    if(CMAKE_MATCH_1 GREATER 199)
        message(FATAL_ERROR "RC prerelease number exceeds 199: ${CHAFT_DISTRIBUTION_VERSION}")
    endif()
    math(EXPR _chaft_bundle_offset "700 + ${CMAKE_MATCH_1}")
else()
    message(FATAL_ERROR
        "Unsupported prerelease format for macOS CFBundleVersion: "
        "${CHAFT_DISTRIBUTION_VERSION}"
    )
endif()
math(
    EXPR _chaft_computed_bundle_version
    "${_chaft_ver_major} * 100000000 + ${_chaft_ver_minor} * 100000 + ${_chaft_ver_patch} * 1000 + ${_chaft_bundle_offset}"
)
set(
    CHAFT_BUNDLE_VERSION
    ""
    CACHE STRING
    "Optional explicit positive-integer CFBundleVersion override (derived when empty)"
)
if(CHAFT_BUNDLE_VERSION STREQUAL "")
    set(_chaft_effective_bundle_version "${_chaft_computed_bundle_version}")
else()
    set(_chaft_effective_bundle_version "${CHAFT_BUNDLE_VERSION}")
endif()
if(NOT _chaft_effective_bundle_version MATCHES "^[1-9][0-9]*$")
    message(FATAL_ERROR
        "CHAFT_BUNDLE_VERSION must be a positive integer: ${_chaft_effective_bundle_version}"
    )
endif()

set(
    CHAFT_QT_POLICY
    "release"
    CACHE STRING
    "Qt compatibility policy: developer for native Homebrew builds, release for verified packages"
)
set_property(CACHE CHAFT_QT_POLICY PROPERTY STRINGS developer release)
set(
    CHAFT_RELEASE_CHANNEL
    "canary"
    CACHE STRING
    "Release update channel embedded in the desktop binary (canary or stable)"
)
set(
    CHAFT_RELEASE_TARGET
    ""
    CACHE STRING
    "Optional explicit release target identifier embedded in the desktop binary"
)
set(
    CHAFT_GIT_COMMIT
    "local"
    CACHE STRING
    "Source git commit identifier embedded in the desktop binary"
)
option(
    CHAFT_RELEASE_HARDENED
    "Disable development environment overrides and CWD library probing in release builds"
    OFF
)
option(
    CHAFT_ENABLE_DESKTOP_SMOKE
    "Compile in the desktop launch/screenshot smoke harness"
    ON
)
option(
    CHAFT_MACOS_SKIP_ADHOC_SIGN
    "Skip macdeployqt ad-hoc signing when downstream Developer ID signing signs the bundle"
    OFF
)

if(CHAFT_QT_POLICY STREQUAL "developer")
    if(NOT APPLE)
        message(FATAL_ERROR
            "CHAFT_QT_POLICY=developer is supported only for native macOS "
            "Homebrew builds"
        )
    endif()
    find_package(Qt6 6.11.1 REQUIRED COMPONENTS Network Qml Quick Widgets)
    find_package(Qt6 6.11.1 QUIET COMPONENTS Test)
    if(Qt6_VERSION VERSION_GREATER_EQUAL "6.13.0")
        message(FATAL_ERROR
            "Developer Qt policy accepts Qt >=6.11.1 and <6.13.0; found "
            "${Qt6_VERSION}"
        )
    endif()
    qt_standard_project_setup(REQUIRES 6.11.1)
elseif(CHAFT_QT_POLICY STREQUAL "release")
    find_package(Qt6 6.8.4 EXACT REQUIRED COMPONENTS Network Qml Quick Widgets)
    find_package(Qt6 6.8.4 EXACT QUIET COMPONENTS Test)
    qt_standard_project_setup(REQUIRES 6.8.4)
else()
    message(FATAL_ERROR
        "CHAFT_QT_POLICY must be developer or release, got "
        "${CHAFT_QT_POLICY}"
    )
endif()

option(
    CHAFT_DEBUG_USES_RELEASE_QT
    "Align a Windows debug-symbol application build with a release-only Qt SDK"
    OFF
)
if(CHAFT_DEBUG_USES_RELEASE_QT)
    if(NOT MSVC OR NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
        message(FATAL_ERROR
            "CHAFT_DEBUG_USES_RELEASE_QT is valid only for an MSVC Debug build"
        )
    endif()
    add_compile_definitions(QT_NO_DEBUG)
endif()

if(DEFINED QT_KNOWN_POLICY_QTP0004)
    qt_policy(SET QTP0004 NEW)
endif()

set_source_files_properties(
    qml/Chaft/tokens/AvatarCatalog.qml
    qml/Chaft/tokens/Themes.qml
    qml/Chaft/tokens/Tokens.qml
    PROPERTIES QT_QML_SINGLETON_TYPE TRUE
)

add_library(ChaftDesktopCore STATIC
    src/access/AccessPayloadHelpers.cpp
    src/access/AccessPayloadHelpers.h
    src/async/RuntimeExecutor.cpp
    src/async/RuntimeExecutor.h
    src/config/DesktopConfigStore.cpp
    src/config/DesktopConfigStore.h
    src/controller/ChaftController.h
    src/controller/ChaftController_access_inboxes.cpp
    src/controller/ChaftController_access_mutations.cpp
    src/controller/ChaftController_files_and_archive.cpp
    src/controller/ChaftController_lifecycle.cpp
    src/controller/ChaftController_messaging_and_search.cpp
    src/controller/ChaftController_public_access.cpp
    src/controller/ChaftController_drafts.cpp
    src/controller/ChaftController_public_security_sync.cpp
    src/controller/ChaftController_public_workspace.cpp
    src/controller/ChaftController_security_keys.cpp
    src/controller/ChaftController_snapshot_hydration.cpp
    src/controller/ChaftController_storage_and_peers.cpp
    src/controller/ChaftController_sync_direct.cpp
    src/controller/ChaftController_upgrade.cpp
    src/controller/ChaftController_watcher_and_ffi.cpp
    src/controller/ChaftController_workspace_ops.cpp
    src/ffi/FfiJsonHelpers.cpp
    src/ffi/FfiJsonHelpers.h
    src/ffi/FfiStringPtr.h
    src/ffi/FfiTypes.h
    src/models/TimelineListModel.cpp
    src/models/TimelineListModel.h
    src/platform/PlatformIntegration.cpp
    src/platform/PlatformIntegration.h
    src/smoke/DesktopSmokeHarness.cpp
    src/smoke/DesktopSmokeHarness.h
    src/updates/UpdateController.cpp
    src/updates/UpdateController.h
    src/updates/UpdateController_install.cpp
    src/updates/UpdateStateStore.cpp
    src/updates/UpdateStateStore.h
    src/validation/PeerEndpointValidation.cpp
    src/validation/PeerEndpointValidation.h
)
if(APPLE)
    enable_language(OBJCXX)
    set_target_properties(ChaftDesktopCore PROPERTIES OBJCXX_STANDARD 20)
    target_sources(ChaftDesktopCore PRIVATE
        src/platform/MacLoginItems.h
        src/platform/MacLoginItems.mm
        src/platform/MacNotifications.h
        src/platform/MacNotifications.mm
        src/platform/MacRuntimeMonitor.h
        src/platform/MacRuntimeMonitor.mm
        src/updates/MacBundleUpdater.cpp
        src/updates/MacBundleUpdater.h
        src/updates/MacUpdateImage.cpp
        src/updates/MacUpdateImage.h
    )
    set_source_files_properties(
        src/platform/MacLoginItems.mm src/platform/MacNotifications.mm
        src/platform/MacRuntimeMonitor.mm
        PROPERTIES COMPILE_OPTIONS "-fobjc-arc")
    find_library(CHAFT_USER_NOTIFICATIONS_FRAMEWORK UserNotifications REQUIRED)
    find_library(CHAFT_SERVICE_MANAGEMENT_FRAMEWORK ServiceManagement REQUIRED)
    find_library(CHAFT_SYSTEM_CONFIGURATION_FRAMEWORK SystemConfiguration REQUIRED)
    find_library(CHAFT_APP_KIT_FRAMEWORK AppKit REQUIRED)
    target_link_libraries(ChaftDesktopCore PUBLIC
        ${CHAFT_USER_NOTIFICATIONS_FRAMEWORK} ${CHAFT_SERVICE_MANAGEMENT_FRAMEWORK}
        ${CHAFT_SYSTEM_CONFIGURATION_FRAMEWORK} ${CHAFT_APP_KIT_FRAMEWORK})
endif()
target_include_directories(ChaftDesktopCore PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
    "${CMAKE_SOURCE_DIR}/bindings/ffi/include"
)
target_link_libraries(ChaftDesktopCore PUBLIC
    Qt6::Network
    Qt6::Qml
    Qt6::Quick
    Qt6::Widgets
)
target_compile_definitions(ChaftDesktopCore PUBLIC
    CHAFT_DESKTOP_VERSION="${PROJECT_VERSION}"
    CHAFT_DISTRIBUTION_VERSION="${CHAFT_DISTRIBUTION_VERSION}"
    CHAFT_BUNDLE_VERSION="${_chaft_effective_bundle_version}"
    CHAFT_RELEASE_CHANNEL="${CHAFT_RELEASE_CHANNEL}"
    CHAFT_RELEASE_TARGET="${CHAFT_RELEASE_TARGET}"
    CHAFT_GIT_COMMIT="${CHAFT_GIT_COMMIT}"
)
configure_file(
    "${CMAKE_SOURCE_DIR}/packaging/update-keys/root-trust-anchors.json"
    "${CMAKE_CURRENT_BINARY_DIR}/update-keys/root-trust-anchors.json"
    COPYONLY
)
qt_add_resources(ChaftDesktopCore "chaft_update_trust_anchors"
    PREFIX "/update-keys"
    BASE "${CMAKE_CURRENT_BINARY_DIR}/update-keys"
    FILES "${CMAKE_CURRENT_BINARY_DIR}/update-keys/root-trust-anchors.json"
)
if(CHAFT_ENABLE_DESKTOP_SMOKE)
    target_compile_definitions(ChaftDesktopCore PUBLIC CHAFT_ENABLE_DESKTOP_SMOKE=1)
endif()
if(CHAFT_RELEASE_HARDENED)
    target_compile_definitions(ChaftDesktopCore PUBLIC CHAFT_RELEASE_HARDENED=1)
endif()
if(WIN32)
    target_compile_definitions(ChaftDesktopCore PUBLIC
        NOMINMAX
        WIN32_LEAN_AND_MEAN
    )
endif()
if(UNIX AND NOT APPLE)
    target_compile_definitions(ChaftDesktopCore PUBLIC
        CHAFT_INSTALL_LIBDIR="${CMAKE_INSTALL_LIBDIR}"
    )
endif()
if(MSVC)
    target_compile_options(ChaftDesktopCore PRIVATE /W4 /bigobj)
else()
    target_compile_options(ChaftDesktopCore PRIVATE -Wall -Wextra)
endif()

qt_add_executable(ChaftDesktop
    src/main.cpp
)
target_link_libraries(ChaftDesktop PRIVATE ChaftDesktopCore)

if(APPLE)
    if(CMAKE_OSX_ARCHITECTURES)
        set(CHAFT_MACOS_ARCHITECTURE "${CMAKE_OSX_ARCHITECTURES}")
    else()
        set(CHAFT_MACOS_ARCHITECTURE "${CMAKE_HOST_SYSTEM_PROCESSOR}")
    endif()
    if(CHAFT_MACOS_ARCHITECTURE MATCHES ";")
        message(FATAL_ERROR
            "Chaft macOS artifacts must contain one deterministic native "
            "architecture, got ${CHAFT_MACOS_ARCHITECTURE}"
        )
    endif()
    string(TOLOWER
        "${CHAFT_MACOS_ARCHITECTURE}"
        CHAFT_MACOS_ARCHITECTURE
    )
    if(CHAFT_MACOS_ARCHITECTURE MATCHES "^(amd64|x64)$")
        set(CHAFT_MACOS_ARCHITECTURE "x86_64")
    elseif(CHAFT_MACOS_ARCHITECTURE STREQUAL "aarch64")
        set(CHAFT_MACOS_ARCHITECTURE "arm64")
    endif()
    if(NOT CHAFT_MACOS_ARCHITECTURE MATCHES "^(x86_64|arm64)$")
        message(FATAL_ERROR
            "Unsupported native macOS architecture: "
            "${CHAFT_MACOS_ARCHITECTURE}"
        )
    endif()

    set(CHAFT_MACOS_ICON
        "${CMAKE_CURRENT_SOURCE_DIR}/resources/macos/Chaft.icns"
    )
    set_source_files_properties(
        "${CHAFT_MACOS_ICON}"
        PROPERTIES MACOSX_PACKAGE_LOCATION "Resources"
    )
    target_sources(ChaftDesktop PRIVATE "${CHAFT_MACOS_ICON}")

    add_executable(ChaftUpdateHelper src/updates/MacUpdateHelperMain.cpp)
    set_target_properties(ChaftUpdateHelper PROPERTIES
        CXX_STANDARD 20
        CXX_STANDARD_REQUIRED ON
    )
    target_compile_options(ChaftUpdateHelper PRIVATE -Wall -Wextra)
    add_dependencies(ChaftDesktop ChaftUpdateHelper)
    add_custom_command(TARGET ChaftDesktop POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different
            "$<TARGET_FILE:ChaftUpdateHelper>"
            "$<TARGET_BUNDLE_CONTENT_DIR:ChaftDesktop>/MacOS/ChaftUpdateHelper"
    )
endif()

target_compile_definitions(ChaftDesktop PRIVATE
    CHAFT_DESKTOP_VERSION="${PROJECT_VERSION}"
)

if(MSVC)
    target_compile_options(ChaftDesktop PRIVATE /bigobj)
endif()

if(WIN32)
    enable_language(RC)
    configure_file(
        resources/windows/chaft.ico
        "${CMAKE_CURRENT_BINARY_DIR}/chaft.ico"
        COPYONLY
    )
    configure_file(
        resources/windows/ChaftDesktop.rc.in
        "${CMAKE_CURRENT_BINARY_DIR}/ChaftDesktop.rc"
        @ONLY
    )
    target_sources(ChaftDesktop PRIVATE
        "${CMAKE_CURRENT_BINARY_DIR}/ChaftDesktop.rc"
    )
    set_source_files_properties(
        "${CMAKE_CURRENT_BINARY_DIR}/ChaftDesktop.rc"
        PROPERTIES
            OBJECT_DEPENDS "${CMAKE_CURRENT_BINARY_DIR}/chaft.ico"
    )
endif()

set(CHAFT_QML_MODULE_OPTIONS)
if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    list(APPEND CHAFT_QML_MODULE_OPTIONS NO_CACHEGEN)
endif()

set_target_properties(ChaftDesktop PROPERTIES
    MACOSX_BUNDLE TRUE
    MACOSX_BUNDLE_BUNDLE_NAME "Chaft"
    MACOSX_BUNDLE_BUNDLE_VERSION "${_chaft_effective_bundle_version}"
    MACOSX_BUNDLE_GUI_IDENTIFIER "app.chaft.desktop"
    MACOSX_BUNDLE_ICON_FILE "Chaft.icns"
    MACOSX_BUNDLE_SHORT_VERSION_STRING "${PROJECT_VERSION}"
    WIN32_EXECUTABLE TRUE
)
if(APPLE)
    if(CMAKE_OSX_DEPLOYMENT_TARGET)
        set(CHAFT_MACOS_MIN_SYSTEM_VERSION "${CMAKE_OSX_DEPLOYMENT_TARGET}")
    else()
        set(CHAFT_MACOS_MIN_SYSTEM_VERSION "12.0")
    endif()
    set_target_properties(ChaftDesktop PROPERTIES
        OUTPUT_NAME "Chaft"
        MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_SOURCE_DIR}/resources/macos/Info.plist.in"
    )
endif()

qt_add_qml_module(ChaftDesktop
    URI Chaft
    VERSION 1.0
    ${CHAFT_QML_MODULE_OPTIONS}
    IMPORTS
        QtQuick
        QtQuick.Controls
        QtQuick.Dialogs
        QtQuick.Layouts
    QML_FILES
        qml/Chaft/App.qml
        qml/Chaft/tokens/AvatarCatalog.qml
        qml/Chaft/tokens/Themes.qml
        qml/Chaft/tokens/Tokens.qml
        qml/Chaft/components/AvatarMark.qml
        qml/Chaft/components/AvatarPicker.qml
        qml/Chaft/components/AttachmentRow.qml
        qml/Chaft/components/AttachmentPreviewDialog.qml
        qml/Chaft/components/BrandMark.qml
        qml/Chaft/components/MemberRow.qml
        qml/Chaft/components/OnboardingActionCard.qml
        qml/Chaft/components/PeerMeshBackdrop.qml
        qml/Chaft/components/PeerRouteChip.qml
        qml/Chaft/components/ReactionDetailsDialog.qml
        qml/Chaft/components/ReactionPicker.qml
        qml/Chaft/components/SavedBackupPeerRow.qml
        qml/Chaft/components/SetupSection.qml
        qml/Chaft/components/SidebarItem.qml
        qml/Chaft/components/StatusChip.qml
        qml/Chaft/components/controls/LabeledField.qml
        qml/Chaft/components/SyncStatusPill.qml
        qml/Chaft/components/ThemeSwatch.qml
        qml/Chaft/components/ToastHost.qml
        qml/Chaft/components/ConfirmDialog.qml
        qml/Chaft/components/TimelineActionChip.qml
        qml/Chaft/components/TimelineAttachmentChip.qml
        qml/Chaft/components/TimelineAuthorMark.qml
        qml/Chaft/components/TimelineEncryptedBadge.qml
        qml/Chaft/components/TimelineHeaderRow.qml
        qml/Chaft/components/TimelineOverflowChip.qml
        qml/Chaft/components/TimelineQuickReactionChip.qml
        qml/Chaft/components/TimelineReactionChip.qml
        qml/Chaft/components/TimelineRepairChip.qml
        qml/Chaft/components/TimelineReplyPreview.qml
        qml/Chaft/components/TimelineThreadChip.qml
        qml/Chaft/components/WorkspaceRailItem.qml
        qml/Chaft/features/onboarding/EmptyWorkspaceView.qml
        qml/Chaft/features/onboarding/EntryPrimaryButton.qml
        qml/Chaft/features/onboarding/WorkspaceEntryDialog.qml
        qml/Chaft/features/onboarding/WorkspaceEntryJoinRequestStep.qml
        qml/Chaft/features/onboarding/WorkspaceEntryLogic.qml
        qml/Chaft/features/onboarding/WorkspaceRequestList.qml
        qml/Chaft/features/palette/CommandPalette.qml
        qml/Chaft/features/palette/ShortcutOverlay.qml
        qml/Chaft/features/setup/SetupAccessLogic.qml
        qml/Chaft/features/setup/SetupBackupSafetyPage.qml
        qml/Chaft/features/setup/EncryptedAppBackupSection.qml
        qml/Chaft/features/setup/SetupDevicesKeysPage.qml
        qml/Chaft/features/setup/SetupPanel.qml
        qml/Chaft/features/setup/SetupPanelLogic.qml
        qml/Chaft/features/setup/SetupPeopleAccessPage.qml
        qml/Chaft/features/setup/SetupPeopleHistoryPart.qml
        qml/Chaft/features/setup/SetupProfilePreferencesPage.qml
        qml/Chaft/features/setup/StartupSettingsSection.qml
        qml/Chaft/features/setup/SetupWorkspaceManagement.qml
        qml/Chaft/features/shell/AppActionsLogic.qml
        qml/Chaft/features/shell/AppControllerConnections.qml
        qml/Chaft/features/shell/AppCredentialLogic.qml
        qml/Chaft/features/shell/AppDialogs.qml
        qml/Chaft/features/shell/AppIdentityLogic.qml
        qml/Chaft/features/shell/AppLifecycleLogic.qml
        qml/Chaft/features/shell/AppPeerLogic.qml
        qml/Chaft/features/shell/AppProjectionLogic.qml
        qml/Chaft/features/shell/AppShortcuts.qml
        qml/Chaft/features/shell/AppSmokeTimers.qml
        qml/Chaft/features/shell/AppStatusLogic.qml
        qml/Chaft/features/shell/AppSyncTimers.qml
        qml/Chaft/features/shell/ChannelDetailsPopup.qml
        qml/Chaft/features/shell/ChannelHeaderBar.qml
        qml/Chaft/features/shell/ChannelSidebarPane.qml
        qml/Chaft/features/shell/ConversationPane.qml
        qml/Chaft/features/shell/FirstSyncWaitingBanner.qml
        qml/Chaft/features/shell/PrivateRoomRecovery.qml
        qml/Chaft/features/shell/PrivateRoomHistoryCard.qml
        qml/Chaft/features/shell/InspectorPane.qml
        qml/Chaft/features/shell/PostCreateOnboardingBanner.qml
        qml/Chaft/features/shell/SyncStatusPopover.qml
        qml/Chaft/features/shell/UpdatePolicyBanner.qml
        qml/Chaft/features/shell/UpdateRequiredOverlay.qml
        qml/Chaft/features/shell/UpdateBackupDialog.qml
        qml/Chaft/features/shell/WorkspaceRailPane.qml
        qml/Chaft/features/setup/InvitePeopleDialog.qml
        qml/Chaft/features/setup/ReviewAccessRequestDialog.qml
        qml/Chaft/features/setup/SettingsView.qml
        qml/Chaft/features/setup/DataPortabilityPanel.qml
        qml/Chaft/features/timeline/TimelineMessageActionsMenu.qml
        qml/Chaft/features/timeline/TimelineView.qml
        qml/Chaft/features/shell/WorkspaceSearchPane.qml
        qml/Chaft/features/composer/ComposerBar.qml
        qml/Chaft/features/composer/ComposerMentions.qml
        qml/Chaft/features/composer/DraftsSharingDialog.qml
        qml/Chaft/features/inspector/ChannelMediaPanel.qml
        qml/Chaft/features/inspector/InspectorThreadPanel.qml
        qml/Chaft/features/inspector/MessageDetailsPanel.qml
        qml/Chaft/features/inspector/RoomFileCatalogDialog.qml
        qml/Chaft/features/inspector/RoomInfoPanel.qml
)

qt_add_qml_module(ChaftStyleModule
    STATIC
    URI ChaftStyle
    VERSION 1.0
    OUTPUT_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/ChaftStyle"
    QML_FILES
        qml/ChaftStyle/Button.qml
        qml/ChaftStyle/CheckBox.qml
        qml/ChaftStyle/ComboBox.qml
        qml/ChaftStyle/Dialog.qml
        qml/ChaftStyle/DialogButtonBox.qml
        qml/ChaftStyle/ItemDelegate.qml
        qml/ChaftStyle/Label.qml
        qml/ChaftStyle/Menu.qml
        qml/ChaftStyle/MenuItem.qml
        qml/ChaftStyle/MenuSeparator.qml
        qml/ChaftStyle/ScrollBar.qml
        qml/ChaftStyle/TextArea.qml
        qml/ChaftStyle/TextField.qml
        qml/ChaftStyle/ToolTip.qml
)
target_link_libraries(ChaftDesktop PRIVATE ChaftStyleModuleplugin)

qt_add_resources(ChaftDesktop "chaft_desktop_fonts"
    PREFIX "/fonts"
    BASE fonts
    FILES
        fonts/SpaceGrotesk-Regular.ttf
        fonts/SpaceGrotesk-Medium.ttf
        fonts/SpaceGrotesk-Bold.ttf
        fonts/JetBrainsMono-Regular.ttf
        fonts/JetBrainsMono-Medium.ttf
        fonts/JetBrainsMono-SemiBold.ttf
        fonts/OFL-SpaceGrotesk.txt
        fonts/OFL-JetBrainsMono.txt
)

qt_add_resources(ChaftDesktop "chaft_desktop_branding"
    PREFIX "/branding"
    BASE resources/branding
    FILES
        resources/branding/chaft-avatar-dark.png
        resources/branding/chaft-avatar-light.png
        resources/branding/chaft-mark-frame-horizontal.png
        resources/branding/chaft-mark-frame.png
        resources/branding/chaft-mark.png
        resources/branding/chaft-wordmark.png
)

if(APPLE)
    # Qt 6.8 on GitHub macOS runners can scan the source qml/ path as a
    # generated QML module under Chaft. Provide the expected empty module path.
    file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/Chaft/QML")
    file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/Chaft/QML/qmldir" "module QML\n")
endif()

target_link_libraries(ChaftDesktop PRIVATE Qt6::Network Qt6::Qml Qt6::Quick Qt6::Widgets)

if(BUILD_TESTING)
    if(TARGET Qt6::Test)
        qt_add_executable(ChaftDesktopTests
            tests/cpp/tst_DesktopCore.cpp
        )
        if(APPLE)
            target_sources(ChaftDesktopTests PRIVATE tests/cpp/MacRuntimeMonitorFixture.mm)
        endif()
        target_link_libraries(ChaftDesktopTests PRIVATE
            ChaftDesktopCore
            Qt6::Test
        )
        if(MSVC)
            target_compile_options(ChaftDesktopTests PRIVATE /W4)
        else()
            target_compile_options(ChaftDesktopTests PRIVATE -Wall -Wextra)
        endif()
        add_test(
            NAME ChaftDesktopCoreTests
            COMMAND ChaftDesktopTests
        )
        set_tests_properties(ChaftDesktopCoreTests PROPERTIES
            ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
        )

        qt_add_executable(ChaftUpdateTests
            tests/cpp/tst_UpdateLifecycle.cpp
        )
        target_link_libraries(ChaftUpdateTests PRIVATE
            ChaftDesktopCore
            Qt6::Test
        )
        target_compile_definitions(ChaftUpdateTests PRIVATE
            CHAFT_TEST_FFI_LIBRARY_PATH="${CHAFT_FFI_LIBRARY_PATH}"
            CHAFT_TEST_FIXTURES_PATH="${CMAKE_CURRENT_SOURCE_DIR}/tests/cpp/update_feed_v2_test_fixtures.json"
        )
        if(APPLE)
            target_compile_definitions(ChaftUpdateTests PRIVATE
                CHAFT_TEST_UPDATE_HELPER_PATH="$<TARGET_FILE:ChaftUpdateHelper>"
            )
            add_dependencies(ChaftUpdateTests ChaftUpdateHelper)
        endif()
        if(MSVC)
            target_compile_options(ChaftUpdateTests PRIVATE /W4)
        else()
            target_compile_options(ChaftUpdateTests PRIVATE -Wall -Wextra)
        endif()
        add_test(
            NAME ChaftUpdateLifecycleTests
            COMMAND ChaftUpdateTests
        )
        set_tests_properties(ChaftUpdateLifecycleTests PROPERTIES
            ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
        )
    endif()

    find_package(Python3 COMPONENTS Interpreter QUIET)
    if(Python3_Interpreter_FOUND)
        add_test(
            NAME ChaftDesktopReactivityContract
            COMMAND "${Python3_EXECUTABLE}"
                "${CMAKE_CURRENT_SOURCE_DIR}/tests/check_reactivity_contract.py"
        )
    endif()

    find_program(QMLTESTRUNNER_EXECUTABLE
        NAMES qmltestrunner
    )
    if(QMLTESTRUNNER_EXECUTABLE)
        add_test(
            NAME ChaftTimelineMessageUx
            COMMAND "${QMLTESTRUNNER_EXECUTABLE}"
                -input "${CMAKE_CURRENT_SOURCE_DIR}/tests"
                -import "${CMAKE_CURRENT_SOURCE_DIR}/qml"
        )
        set_tests_properties(ChaftTimelineMessageUx PROPERTIES
            WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
            ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
        )
    else()
        message(WARNING "qmltestrunner was not found; desktop QML tests are unavailable")
    endif()
endif()

install(TARGETS ChaftDesktop
    BUNDLE DESTINATION .
    RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR}
)

set(CHAFT_FFI_LIBRARY_PATH "" CACHE FILEPATH "Path to the built chaft-ffi dynamic library")
if(CHAFT_FFI_LIBRARY_PATH)
    if(APPLE)
        install(FILES "${CHAFT_FFI_LIBRARY_PATH}"
            DESTINATION "Chaft.app/Contents/Frameworks"
        )
        install(CODE "
            set(_chaft_ffi_installed \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/Chaft.app/Contents/Frameworks/libchaft_ffi.dylib\")
            if(EXISTS \"\${_chaft_ffi_installed}\")
                execute_process(
                    COMMAND /usr/bin/install_name_tool -id @rpath/libchaft_ffi.dylib \"\${_chaft_ffi_installed}\"
                    RESULT_VARIABLE _chaft_int_res
                )
                if(NOT _chaft_int_res EQUAL 0)
                    message(FATAL_ERROR \"install_name_tool failed for \${_chaft_ffi_installed}\")
                endif()
            endif()
        ")
        if(NOT CHAFT_MACOS_SKIP_ADHOC_SIGN)
            install(CODE "
                set(_chaft_ffi_installed \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/Chaft.app/Contents/Frameworks/libchaft_ffi.dylib\")
                if(EXISTS \"\${_chaft_ffi_installed}\")
                    execute_process(
                        COMMAND /usr/bin/codesign --force --sign - \"\${_chaft_ffi_installed}\"
                        RESULT_VARIABLE _chaft_cs_res
                    )
                    if(NOT _chaft_cs_res EQUAL 0)
                        message(FATAL_ERROR \"codesign failed for \${_chaft_ffi_installed}\")
                    endif()
                endif()
            ")
        endif()
    elseif(UNIX)
        install(FILES "${CHAFT_FFI_LIBRARY_PATH}"
            DESTINATION ${CMAKE_INSTALL_LIBDIR}
        )
    else()
        install(FILES "${CHAFT_FFI_LIBRARY_PATH}"
            DESTINATION ${CMAKE_INSTALL_BINDIR}
        )
    endif()
endif()

if(APPLE AND CHAFT_QT_POLICY STREQUAL "developer")
    if(NOT TARGET Qt6::QOffscreenIntegrationPlugin)
        message(FATAL_ERROR
            "Developer macOS builds require Qt's offscreen platform plugin "
            "for the headless launch smoke"
        )
    endif()
    get_target_property(
        CHAFT_QOFFSCREEN_PLUGIN
        Qt6::QOffscreenIntegrationPlugin
        IMPORTED_LOCATION_RELEASE
    )
    if(NOT CHAFT_QOFFSCREEN_PLUGIN)
        get_target_property(
            CHAFT_QOFFSCREEN_PLUGIN
            Qt6::QOffscreenIntegrationPlugin
            IMPORTED_LOCATION
        )
    endif()
    if(NOT CHAFT_QOFFSCREEN_PLUGIN)
        message(FATAL_ERROR
            "Unable to resolve Qt's offscreen platform plugin"
        )
    endif()
    file(REAL_PATH
        "${CHAFT_QOFFSCREEN_PLUGIN}"
        CHAFT_QOFFSCREEN_PLUGIN
    )
    install(
        FILES "${CHAFT_QOFFSCREEN_PLUGIN}"
        DESTINATION "Chaft.app/Contents/PlugIns/platforms"
    )
endif()

if(UNIX AND NOT APPLE)
    install(FILES
        "${CMAKE_SOURCE_DIR}/packaging/linux/io.github.jurshsmith.chaft.desktop"
        DESTINATION "${CMAKE_INSTALL_DATADIR}/applications"
    )
    install(FILES
        "${CMAKE_SOURCE_DIR}/packaging/linux/io.github.jurshsmith.chaft.metainfo.xml"
        DESTINATION "${CMAKE_INSTALL_DATADIR}/metainfo"
    )
    install(FILES
        "${CMAKE_SOURCE_DIR}/packaging/linux/io.github.jurshsmith.chaft.png"
        DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/512x512/apps"
    )
endif()

set(CHAFT_PACKAGE_DOCUMENTATION
    "${CMAKE_SOURCE_DIR}/LICENSE"
    "${CMAKE_SOURCE_DIR}/packaging/qt/LICENSE.LGPL3"
    "${CMAKE_SOURCE_DIR}/packaging/qt/LICENSE.GPL3"
)
if(CHAFT_QT_POLICY STREQUAL "release")
    list(APPEND CHAFT_PACKAGE_DOCUMENTATION
        "${CMAKE_SOURCE_DIR}/packaging/qt/THIRD_PARTY_NOTICES.txt"
        "${CMAKE_SOURCE_DIR}/packaging/qt/QT-CORRESPONDING-SOURCE.json"
    )
else()
    configure_file(
        "${CMAKE_SOURCE_DIR}/packaging/qt/QT-LOCAL-BUILD-NOTICE.txt.in"
        "${CMAKE_CURRENT_BINARY_DIR}/QT-LOCAL-BUILD-NOTICE.txt"
        @ONLY
    )
    list(APPEND CHAFT_PACKAGE_DOCUMENTATION
        "${CMAKE_CURRENT_BINARY_DIR}/QT-LOCAL-BUILD-NOTICE.txt"
    )
endif()
if(APPLE)
    set(CHAFT_PACKAGE_DOCUMENTATION_DESTINATION
        "Chaft.app/Contents/Resources/doc/Chaft"
    )
else()
    set(CHAFT_PACKAGE_DOCUMENTATION_DESTINATION
        "${CMAKE_INSTALL_DATADIR}/doc/Chaft"
    )
endif()
install(FILES ${CHAFT_PACKAGE_DOCUMENTATION}
    DESTINATION "${CHAFT_PACKAGE_DOCUMENTATION_DESTINATION}"
)

if(APPLE)
    install(TARGETS ChaftUpdateHelper
        RUNTIME DESTINATION "Chaft.app/Contents/MacOS"
    )
    if(NOT CHAFT_MACOS_SKIP_ADHOC_SIGN)
        install(CODE "
            set(_chaft_helper_installed \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/Chaft.app/Contents/MacOS/ChaftUpdateHelper\")
            if(EXISTS \"\${_chaft_helper_installed}\")
                execute_process(
                    COMMAND /usr/bin/codesign --force --sign - \"\${_chaft_helper_installed}\"
                    RESULT_VARIABLE _chaft_helper_cs_res
                )
                if(NOT _chaft_helper_cs_res EQUAL 0)
                    message(FATAL_ERROR \"codesign failed for \${_chaft_helper_installed}\")
                endif()
            endif()
        ")
    endif()
endif()

if(APPLE OR WIN32)
    set(CHAFT_DEPLOY_OPTIONS)
    if(APPLE)
        if(NOT CHAFT_MACOS_SKIP_ADHOC_SIGN)
            list(APPEND CHAFT_DEPLOY_OPTIONS
                DEPLOY_TOOL_OPTIONS -codesign=-
            )
        endif()
    elseif(WIN32)
        list(APPEND CHAFT_DEPLOY_OPTIONS
            DEPLOY_TOOL_OPTIONS --include-plugins qoffscreen
        )
    endif()
    qt_generate_deploy_qml_app_script(
        TARGET ChaftDesktop
        OUTPUT_SCRIPT chaft_desktop_deploy_script
        ${CHAFT_DEPLOY_OPTIONS}
    )
    install(SCRIPT ${chaft_desktop_deploy_script})
    if(APPLE AND NOT CHAFT_MACOS_SKIP_ADHOC_SIGN)
        # macdeployqt signs nested Mach-O files inside-out after adjusting
        # their install names. Fail before DMG creation unless that final
        # deployed app has a valid ad-hoc signature.
        install(SCRIPT
            "${CMAKE_SOURCE_DIR}/tools/desktop/macos-adhoc-verify.cmake"
        )
    endif()
endif()

set(CPACK_PACKAGE_NAME "Chaft")
set(CPACK_PACKAGE_VENDOR "Chaft")
set(CPACK_PACKAGE_VERSION "${CHAFT_DISTRIBUTION_VERSION}")
set(CPACK_PACKAGE_DESCRIPTION_SUMMARY "Native local-first peer-to-peer chat workspace")
set(CPACK_PACKAGE_HOMEPAGE_URL "https://github.com/Jurshsmith/chaft")
set(CPACK_PACKAGE_DIRECTORY "${CMAKE_BINARY_DIR}/package")

if(APPLE)
    set(CPACK_GENERATOR "DragNDrop")
    set(CPACK_PACKAGE_FILE_NAME
        "Chaft-${CHAFT_DISTRIBUTION_VERSION}-macOS-${CHAFT_MACOS_ARCHITECTURE}"
    )
elseif(WIN32)
    set(CPACK_GENERATOR "ZIP")
    set(CPACK_PACKAGE_FILE_NAME
        "Chaft-${CHAFT_DISTRIBUTION_VERSION}-Windows-x86_64"
    )
endif()

if((APPLE OR WIN32) AND CHAFT_QT_POLICY STREQUAL "release")
    include(CPack)
endif()
