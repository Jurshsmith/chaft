pragma Singleton
import QtQuick
import Chaft

QtObject {
    // App.qml binds this to the persisted controller theme selection.
    // Unknown or blank IDs resolve to the catalog default.
    property string activeThemeId: Themes.defaultThemeId
    property real textScale: 1
    readonly property var activeTheme: Themes.themeById(activeThemeId)

    // Stable Chaft identity colors anchored in the Sapphire Aperture brand system.
    // Themes derive semantic roles from these anchors without recoloring the
    // logo itself.
    readonly property color brandInk: "#0e131d"
    readonly property color brandNight: "#0b0e14"
    readonly property color brandBlue: "#1d4696"
    readonly property color brandSky: "#78b7ec"
    readonly property color brandCoral: "#2452b2"
    readonly property color brandViolet: "#364682"
    readonly property color brandCanvas: "#ffffff"

    readonly property color rail: activeTheme.rail
    readonly property color railElevated: activeTheme.railElevated
    readonly property color railText: activeTheme.railText
    readonly property color sidebar: activeTheme.sidebar
    readonly property color sidebarInput: activeTheme.sidebarInput
    readonly property color sidebarActive: activeTheme.sidebarActive
    readonly property color sidebarText: activeTheme.sidebarText
    readonly property color sidebarTextStrong: activeTheme.sidebarTextStrong
    readonly property color sidebarTextSoft: activeTheme.sidebarTextSoft
    readonly property color sidebarTextMuted: activeTheme.sidebarTextMuted
    readonly property color surfaceBase: activeTheme.surfaceBase
    readonly property color surfaceRaised: activeTheme.surfaceRaised
    readonly property color borderSubtle: activeTheme.borderSubtle
    readonly property color textStrong: activeTheme.textStrong
    readonly property color textMuted: activeTheme.textMuted
    readonly property color accent: activeTheme.accent
    // Named textOnAccent rather than onAccent because QML treats `on[A-Z]*:`
    // property bindings as signal handlers, silently leaving the property #000000.
    readonly property color textOnAccent: activeTheme.onAccent
    readonly property color success: activeTheme.success
    readonly property color secure: activeTheme.secure
    readonly property color secureSurface: activeTheme.secureSurface
    readonly property color warning: activeTheme.warning
    readonly property color warningSurface: activeTheme.warningSurface
    readonly property color warningText: activeTheme.warningText
    readonly property bool isDark: activeTheme.dark === true
    readonly property color danger: isDark ? "#f07178" : "#c62828"
    readonly property color dangerHover: isDark ? "#f4898f" : "#b02020"
    readonly property color dangerSurface: isDark ? Qt.rgba(0.94, 0.44, 0.47, 0.16) : Qt.rgba(0.78, 0.16, 0.16, 0.10)
    readonly property color dangerText: isDark ? "#ffb4b8" : "#961c1c"
    readonly property int controlHeightMd: Math.round(34 * textScale)
    readonly property int controlHeightSm: Math.round(28 * textScale)
    readonly property color modalScrim: isDark ? Qt.rgba(0, 0, 0, 0.72) : Qt.rgba(0, 0, 0, 0.48)
    readonly property color hairlineBorder: Qt.rgba(borderSubtle.r, borderSubtle.g, borderSubtle.b, isDark ? 0.52 : 0.72)
    readonly property color cardBorder: Qt.rgba(borderSubtle.r, borderSubtle.g, borderSubtle.b, isDark ? 0.68 : 0.86)
    readonly property color controlFill: Qt.rgba(textStrong.r, textStrong.g, textStrong.b, isDark ? 0.06 : 0.04)
    readonly property color controlFillHover: Qt.rgba(textStrong.r, textStrong.g, textStrong.b, isDark ? 0.12 : 0.08)
    readonly property color controlFillPressed: pressedWash
    readonly property color hoverWash: Qt.rgba(textStrong.r, textStrong.g, textStrong.b, isDark ? 0.06 : 0.05)
    readonly property color pressedWash: Qt.rgba(textStrong.r, textStrong.g, textStrong.b, isDark ? 0.12 : 0.09)
    readonly property color accentHover: Qt.lighter(accent, 1.07)
    readonly property color accentPressed: Qt.darker(accent, 1.12)
    readonly property color accentSoft: Qt.rgba(accent.r, accent.g, accent.b, isDark ? 0.15 : 0.11)
    readonly property color accentBorder: Qt.rgba(accent.r, accent.g, accent.b, isDark ? 0.48 : 0.56)
    readonly property color sidebarDivider: Qt.rgba(sidebarTextMuted.r, sidebarTextMuted.g, sidebarTextMuted.b, 0.24)
    readonly property string fontUi: "Space Grotesk"
    readonly property string fontMono: "JetBrains Mono"
    readonly property int fontSizeXs: Math.round(11 * textScale)
    readonly property int fontSizeSm: Math.round(12 * textScale)
    readonly property int fontSizeMd: Math.round(14 * textScale)
    readonly property int fontSizeLg: Math.round(15 * textScale)
    readonly property int fontSizeXl: Math.round(18 * textScale)
    readonly property int fontSizeDisplay: Math.round(42 * textScale)
    readonly property int radiusXs: 4
    readonly property int radiusSm: 6
    readonly property int radiusMd: 8
    readonly property int radiusLg: 12
    readonly property int radiusXl: 16
    readonly property int radiusPill: 999
    readonly property int space1: 4
    readonly property int space2: 8
    readonly property int space3: 12
    readonly property int space4: 16
    readonly property int space5: 20
    readonly property int space6: 24
    property bool motionEnabled: true
    readonly property int motionQuickMs: 140
    readonly property int motionSlowMs: 220
}
