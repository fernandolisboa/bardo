//! How the app's own interface looks: the interface theme and how the
//! profile picks it (CONTEXT.md, "Interface theme"), the interface style
//! that places and shapes every screen (CONTEXT.md, "Interface style") and
//! how a video's scenes are shown (CONTEXT.md, "Scenes view"). Not to be confused with
//! `Theme`, a video idea.

use std::fmt;
use std::str::FromStr;

use crate::ProjectColor;

/// One of the interface themes Bardo ships. A base theme is colors
/// alone; a terminal or high contrast theme also keeps corners, an
/// outline width and a font of its own in every interface style. A theme
/// never moves anything on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiTheme {
    Paper,
    Sand,
    Graphite,
    Slate,
    HighContrastLight,
    HighContrastDark,
    BlackGold,
    Brass,
    Phosphor,
    PhosphorLight,
}

/// Light or dark: which slot of "follow the system" a theme fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeMode {
    Light,
    Dark,
}

/// The theme's family: `Base` themes share the amber accent and take
/// their corners and font from the interface style; `Terminal` themes
/// bring their own accent, square corners, framed panels and a monospace
/// font; high contrast themes stronger pairs and thicker outlines. The
/// family, never a value such as a radius of zero, says which rules a
/// theme follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeFamily {
    Base,
    HighContrast,
    Terminal,
}

impl UiTheme {
    pub const ALL: [UiTheme; 10] = [
        UiTheme::Paper,
        UiTheme::Sand,
        UiTheme::Graphite,
        UiTheme::Slate,
        UiTheme::HighContrastLight,
        UiTheme::HighContrastDark,
        UiTheme::BlackGold,
        UiTheme::Brass,
        UiTheme::Phosphor,
        UiTheme::PhosphorLight,
    ];

    /// Stable code, used in storage and as the key of the theme's colors.
    pub fn code(self) -> &'static str {
        match self {
            UiTheme::Paper => "paper",
            UiTheme::Sand => "sand",
            UiTheme::Graphite => "graphite",
            UiTheme::Slate => "slate",
            UiTheme::HighContrastLight => "hc-light",
            UiTheme::HighContrastDark => "hc-dark",
            UiTheme::BlackGold => "black-gold",
            UiTheme::Brass => "brass",
            UiTheme::Phosphor => "phosphor",
            UiTheme::PhosphorLight => "phosphor-light",
        }
    }

    pub fn mode(self) -> ThemeMode {
        match self {
            UiTheme::Paper
            | UiTheme::Sand
            | UiTheme::HighContrastLight
            | UiTheme::Brass
            | UiTheme::PhosphorLight => ThemeMode::Light,
            UiTheme::Graphite
            | UiTheme::Slate
            | UiTheme::HighContrastDark
            | UiTheme::BlackGold
            | UiTheme::Phosphor => ThemeMode::Dark,
        }
    }

    pub fn family(self) -> ThemeFamily {
        match self {
            UiTheme::Paper | UiTheme::Sand | UiTheme::Graphite | UiTheme::Slate => {
                ThemeFamily::Base
            }
            UiTheme::HighContrastLight | UiTheme::HighContrastDark => ThemeFamily::HighContrast,
            UiTheme::BlackGold | UiTheme::Brass | UiTheme::Phosphor | UiTheme::PhosphorLight => {
                ThemeFamily::Terminal
            }
        }
    }

    /// The themes that fit one slot of "follow the system".
    pub fn of_mode(mode: ThemeMode) -> impl Iterator<Item = UiTheme> {
        UiTheme::ALL
            .into_iter()
            .filter(move |theme| theme.mode() == mode)
    }
}

impl fmt::Display for UiTheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown interface theme: {0}")]
pub struct UnknownUiTheme(pub String);

impl FromStr for UiTheme {
    type Err = UnknownUiTheme;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        UiTheme::ALL
            .into_iter()
            .find(|theme| theme.code() == s)
            .ok_or_else(|| UnknownUiTheme(s.to_owned()))
    }
}

/// Which of a profile's two themes shows (CONTEXT.md, "Mode"): the light
/// one, the dark one, or whichever the system is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ModeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ModeChoice {
    pub const ALL: [ModeChoice; 3] = [ModeChoice::Light, ModeChoice::Dark, ModeChoice::System];

    pub fn code(self) -> &'static str {
        match self {
            ModeChoice::System => "system",
            ModeChoice::Light => "light",
            ModeChoice::Dark => "dark",
        }
    }

    /// The choice that always shows `mode`.
    pub fn always(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => ModeChoice::Light,
            ThemeMode::Dark => ModeChoice::Dark,
        }
    }
}

/// How a profile picks its theme: a theme for light and one for dark,
/// both kept whatever shows, and the mode that says which shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiThemePreference {
    pub mode: ModeChoice,
    pub light: UiTheme,
    pub dark: UiTheme,
}

impl Default for UiThemePreference {
    fn default() -> Self {
        UiThemePreference {
            mode: ModeChoice::System,
            light: UiTheme::Paper,
            dark: UiTheme::Graphite,
        }
    }
}

impl UiThemePreference {
    /// Follows the system with a theme for each of its modes.
    pub fn follow_system(light: UiTheme, dark: UiTheme) -> Self {
        UiThemePreference {
            mode: ModeChoice::System,
            light,
            dark,
        }
    }

    /// Always `theme`: its mode chosen, the other slot at its default.
    /// What a stored `fixed:<theme>` of an older Bardo reads as.
    pub fn fixed(theme: UiTheme) -> Self {
        UiThemePreference::default()
            .with_theme(theme)
            .with_mode(ModeChoice::always(theme.mode()))
    }

    /// The same themes under another mode.
    pub fn with_mode(self, mode: ModeChoice) -> Self {
        UiThemePreference { mode, ..self }
    }

    /// `theme` in the slot of its own mode; the other slot and the mode
    /// stay.
    pub fn with_theme(self, theme: UiTheme) -> Self {
        match theme.mode() {
            ThemeMode::Light => UiThemePreference {
                light: theme,
                ..self
            },
            ThemeMode::Dark => UiThemePreference {
                dark: theme,
                ..self
            },
        }
    }

    /// The mode that shows while the system is in `system`.
    pub fn showing(self, system: ThemeMode) -> ThemeMode {
        match self.mode {
            ModeChoice::System => system,
            ModeChoice::Light => ThemeMode::Light,
            ModeChoice::Dark => ThemeMode::Dark,
        }
    }

    /// The theme of `mode`'s slot.
    pub fn of_mode(self, mode: ThemeMode) -> UiTheme {
        match mode {
            ThemeMode::Light => self.light,
            ThemeMode::Dark => self.dark,
        }
    }

    /// The theme to show while the system appearance is `system`.
    pub fn resolve(self, system: ThemeMode) -> UiTheme {
        self.of_mode(self.showing(system))
    }

    /// Stored form: `<mode>:<light>:<dark>`, the mode being `system`,
    /// `light` or `dark`.
    pub fn code(self) -> String {
        format!("{}:{}:{}", self.mode.code(), self.light, self.dark)
    }

    /// Reads the stored form; anything this version does not know (a theme
    /// removed later, a hand-edited value) gives the default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown interface theme preference: {0}")]
pub struct UnknownUiThemePreference(pub String);

impl FromStr for UiThemePreference {
    type Err = UnknownUiThemePreference;

    /// Reads `<mode>:<light>:<dark>`, and the `fixed:<theme>` an older
    /// Bardo stored, which is that theme's mode with the other slot at
    /// its default.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let unknown = || UnknownUiThemePreference(s.to_owned());
        let parts: Vec<&str> = s.split(':').collect();
        match parts.as_slice() {
            [mode, light, dark] => {
                let mode = ModeChoice::ALL
                    .into_iter()
                    .find(|choice| choice.code() == *mode)
                    .ok_or_else(unknown)?;
                let light: UiTheme = light.parse().map_err(|_| unknown())?;
                let dark: UiTheme = dark.parse().map_err(|_| unknown())?;
                // Each slot takes a theme of its own mode.
                if light.mode() != ThemeMode::Light || dark.mode() != ThemeMode::Dark {
                    return Err(unknown());
                }
                Ok(UiThemePreference { mode, light, dark })
            }
            ["fixed", theme] => Ok(UiThemePreference::fixed(
                theme.parse().map_err(|_| unknown())?,
            )),
            _ => Err(unknown()),
        }
    }
}

/// Where every screen places its parts and how they are shaped
/// (CONTEXT.md, "Interface style"). A style moves and shapes things on
/// screen and never changes what they do; the theme colors them. More
/// styles are meant to follow: each is a variant here, its values and an
/// arrangement in the interface, nothing else, and nothing counts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UiStyle {
    /// A dense studio tool: a sidebar, a list with an inspector beside
    /// it.
    #[default]
    Bancada,
    /// The picture in front: a floating navigation, cards on a ground
    /// tinted with the accent, which is the open project's color.
    Palco,
    /// The video as a document read from top to bottom: a column of text
    /// for navigation, rules and white space in place of panels, and a
    /// scene that opens in place.
    Caderno,
}

impl UiStyle {
    /// Every style, in the order they are offered.
    pub const ALL: &'static [UiStyle] = &[UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            UiStyle::Bancada => "bancada",
            UiStyle::Palco => "palco",
            UiStyle::Caderno => "caderno",
        }
    }

    /// Reads the stored form; a style this version does not know (a
    /// retired layout, one of a later version, a hand-edited value) gives
    /// the default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }

    /// How the style shows a video's scenes when the profile leaves the
    /// choice to it ([`ScenesView::Style`]).
    pub fn scenes(self) -> ScenesForm {
        match self {
            // Bancada is the dense one: figures in columns (#401).
            UiStyle::Bancada => ScenesForm::Table,
            // Palco puts the picture in front (#405).
            UiStyle::Palco => ScenesForm::Gallery,
            // Caderno reads the video from top to bottom (#406).
            UiStyle::Caderno => ScenesForm::Reading,
        }
    }
}

impl fmt::Display for UiStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown interface style: {0}")]
pub struct UnknownUiStyle(pub String);

impl FromStr for UiStyle {
    type Err = UnknownUiStyle;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        UiStyle::ALL
            .iter()
            .copied()
            .find(|style| style.code() == s)
            .ok_or_else(|| UnknownUiStyle(s.to_owned()))
    }
}

/// How much fits on screen (CONTEXT.md, "Density"): the heights of rows
/// and controls, paddings and gaps, which an interface style gives for
/// each. Never a type size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

impl Density {
    /// Every density, from the tightest.
    pub const ALL: [Density; 3] = [Density::Compact, Density::Comfortable, Density::Spacious];

    /// Stable code, the key of a style's values for this density.
    pub fn code(self) -> &'static str {
        match self {
            Density::Compact => "compact",
            Density::Comfortable => "comfortable",
            Density::Spacious => "spacious",
        }
    }

    /// Reads the stored form; a value this version does not know gives
    /// the default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }
}

impl fmt::Display for Density {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown density: {0}")]
pub struct UnknownDensity(pub String);

impl FromStr for Density {
    type Err = UnknownDensity;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Density::ALL
            .into_iter()
            .find(|density| density.code() == s)
            .ok_or_else(|| UnknownDensity(s.to_owned()))
    }
}

/// How large type and spacing are drawn, together (CONTEXT.md, "Interface
/// size"): the window's rem over its 16 px. The same in every interface
/// style, and not a density: a density moves heights and paddings and
/// never a text size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum InterfaceSize {
    Smaller,
    #[default]
    Standard,
    Larger,
    Largest,
}

impl InterfaceSize {
    /// Every size, from the smallest.
    pub const ALL: [InterfaceSize; 4] = [
        InterfaceSize::Smaller,
        InterfaceSize::Standard,
        InterfaceSize::Larger,
        InterfaceSize::Largest,
    ];

    /// The narrowest and the shortest room a window gives the interface,
    /// measured in px at 100% (the window's px over [`Self::factor`]):
    /// the smallest window Bardo opens in is this wide, and every place
    /// is laid out for a room this short.
    pub const SMALLEST_ROOM: (f32, f32) = (640., 560.);

    /// The size as a percentage: 90, 100, 110 or 125.
    pub fn percent(self) -> u16 {
        match self {
            InterfaceSize::Smaller => 90,
            InterfaceSize::Standard => 100,
            InterfaceSize::Larger => 110,
            InterfaceSize::Largest => 125,
        }
    }

    /// What a size written for 100% is multiplied by.
    pub fn factor(self) -> f32 {
        f32::from(self.percent()) / 100.
    }

    /// Stable code: the percentage, `"125"`.
    pub fn code(self) -> &'static str {
        match self {
            InterfaceSize::Smaller => "90",
            InterfaceSize::Standard => "100",
            InterfaceSize::Larger => "110",
            InterfaceSize::Largest => "125",
        }
    }

    /// Reads the stored form; a value this version does not know gives
    /// the default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }

    /// The size the interface is drawn at in a window of `width` by
    /// `height` px: this one, or the largest under it at which the window
    /// still measures [`Self::SMALLEST_ROOM`]. A size above 100% gives way
    /// in a window too small for it and comes back as the window grows;
    /// 100% and under are drawn in any window, since the window itself
    /// goes no smaller than that room at 100%.
    pub fn shown_in(self, width: f32, height: f32) -> InterfaceSize {
        let (least_width, least_height) = Self::SMALLEST_ROOM;
        let fits = |size: InterfaceSize| {
            size <= InterfaceSize::Standard
                || (width / size.factor() >= least_width && height / size.factor() >= least_height)
        };
        Self::ALL
            .into_iter()
            .rev()
            .find(|size| *size <= self && fits(*size))
            .unwrap_or(InterfaceSize::Smaller)
    }
}

impl fmt::Display for InterfaceSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown interface size: {0}")]
pub struct UnknownInterfaceSize(pub String);

impl FromStr for InterfaceSize {
    type Err = UnknownInterfaceSize;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        InterfaceSize::ALL
            .into_iter()
            .find(|size| size.code() == s)
            .ok_or_else(|| UnknownInterfaceSize(s.to_owned()))
    }
}

/// The color of the primary action and of what is chosen (CONTEXT.md,
/// "Accent"). It applies under base themes; a terminal or high contrast
/// theme brings its own and the choice is kept for later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Accent {
    /// What the interface style picks: the theme's own accent in
    /// Bancada.
    #[default]
    Automatic,
    /// The open project's color; the theme's own while none is open.
    Project,
    /// One of the project colors, whatever project is open.
    Color(ProjectColor),
}

impl Accent {
    /// Every accent, in the order the control offers them. A project
    /// color added later joins by itself.
    pub fn all() -> impl Iterator<Item = Accent> {
        [Accent::Automatic, Accent::Project]
            .into_iter()
            .chain(ProjectColor::ALL.into_iter().map(Accent::Color))
    }

    /// Stored form: `auto`, `project` or a project color's code.
    pub fn code(self) -> &'static str {
        match self {
            Accent::Automatic => "auto",
            Accent::Project => "project",
            Accent::Color(color) => color.code(),
        }
    }

    /// Reads the stored form; a value this version does not know gives
    /// the default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }
}

impl fmt::Display for Accent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown accent: {0}")]
pub struct UnknownAccent(pub String);

impl FromStr for Accent {
    type Err = UnknownAccent;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Accent::all()
            .find(|accent| accent.code() == s)
            .ok_or_else(|| UnknownAccent(s.to_owned()))
    }
}

/// Whether the navigation shows whole or collapsed to its rail
/// (CONTEXT.md, "Sidebar").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SidebarMode {
    /// Whole while the window has room for it, collapsed below.
    #[default]
    Automatic,
    Whole,
    Collapsed,
}

impl SidebarMode {
    pub const ALL: [SidebarMode; 3] = [
        SidebarMode::Automatic,
        SidebarMode::Whole,
        SidebarMode::Collapsed,
    ];

    pub fn code(self) -> &'static str {
        match self {
            SidebarMode::Automatic => "auto",
            SidebarMode::Whole => "whole",
            SidebarMode::Collapsed => "collapsed",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }

    /// Whether the navigation shows whole in a window that, left to
    /// itself, would show it whole (`room`) or not.
    pub fn whole(self, room: bool) -> bool {
        match self {
            SidebarMode::Automatic => room,
            SidebarMode::Whole => true,
            SidebarMode::Collapsed => false,
        }
    }
}

impl fmt::Display for SidebarMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown sidebar mode: {0}")]
pub struct UnknownSidebarMode(pub String);

impl FromStr for SidebarMode {
    type Err = UnknownSidebarMode;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        SidebarMode::ALL
            .into_iter()
            .find(|mode| mode.code() == s)
            .ok_or_else(|| UnknownSidebarMode(s.to_owned()))
    }
}

/// What Bardo opens on (CONTEXT.md, "Start screen").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StartScreen {
    #[default]
    Overview,
    /// The video opened last; the Overview while there is none.
    LastVideo,
}

impl StartScreen {
    pub const ALL: [StartScreen; 2] = [StartScreen::Overview, StartScreen::LastVideo];

    pub fn code(self) -> &'static str {
        match self {
            StartScreen::Overview => "overview",
            StartScreen::LastVideo => "last-video",
        }
    }

    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }
}

impl fmt::Display for StartScreen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown start screen: {0}")]
pub struct UnknownStartScreen(pub String);

impl FromStr for StartScreen {
    type Err = UnknownStartScreen;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        StartScreen::ALL
            .into_iter()
            .find(|start| start.code() == s)
            .ok_or_else(|| UnknownStartScreen(s.to_owned()))
    }
}

/// A way the scenes of a video are drawn on the Scenes and Clips stages
/// (CONTEXT.md, "Scenes view").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScenesForm {
    /// One row per scene, its facts as columns.
    Table,
    /// One card per scene, the picture in front.
    Gallery,
    /// One row per scene, read from top to bottom; the picked scene
    /// opens in place, in the list, and no inspector shows.
    Reading,
}

impl ScenesForm {
    /// Every form, in the order they are offered.
    pub const ALL: &'static [ScenesForm] =
        &[ScenesForm::Table, ScenesForm::Gallery, ScenesForm::Reading];

    /// The narrowest window, in px at 100% interface size, that shows the
    /// gallery: under it a row holds too few pictures to compare, and the
    /// table takes its place (docs/spec/interface-styles.md, "Narrower
    /// windows").
    pub const GALLERY_FROM: f32 = 720.;

    /// The narrowest window, in px at 100% interface size, that shows the
    /// reading view: under it an open scene has no room for what the
    /// inspector holds, and the table takes its place with the inspector
    /// over it.
    pub const READING_FROM: f32 = 720.;

    /// The form shown in a window `width` wide (px at 100% interface
    /// size): the asked one, or the table where the gallery or the
    /// reading view gives way.
    pub fn in_window(self, width: f32) -> ScenesForm {
        match self {
            ScenesForm::Gallery if width < Self::GALLERY_FROM => ScenesForm::Table,
            ScenesForm::Reading if width < Self::READING_FROM => ScenesForm::Table,
            form => form,
        }
    }

    /// Whether the picked scene opens in the list itself, so the form
    /// has no inspector beside it.
    pub fn opens_in_place(self) -> bool {
        self == ScenesForm::Reading
    }

    /// The profile's choice that asks for this form.
    pub fn view(self) -> ScenesView {
        match self {
            ScenesForm::Table => ScenesView::Table,
            ScenesForm::Gallery => ScenesView::Gallery,
            ScenesForm::Reading => ScenesView::Reading,
        }
    }
}

/// How the profile wants a video's scenes shown (CONTEXT.md, "Scenes
/// view"): the interface style's own way, or one form in every style. A
/// profile setting, for every video; it never changes what a scene does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScenesView {
    /// As the interface style shows them.
    #[default]
    Style,
    Table,
    Gallery,
    Reading,
}

impl ScenesView {
    /// Every choice, in the order they are offered.
    pub const ALL: &'static [ScenesView] = &[
        ScenesView::Style,
        ScenesView::Table,
        ScenesView::Gallery,
        ScenesView::Reading,
    ];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            ScenesView::Style => "style",
            ScenesView::Table => "table",
            ScenesView::Gallery => "gallery",
            ScenesView::Reading => "reading",
        }
    }

    /// Reads the stored form; a view this version does not know gives the
    /// default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }

    /// The form the scenes take under `style`.
    pub fn form(self, style: UiStyle) -> ScenesForm {
        match self {
            ScenesView::Style => style.scenes(),
            ScenesView::Table => ScenesForm::Table,
            ScenesView::Gallery => ScenesForm::Gallery,
            ScenesView::Reading => ScenesForm::Reading,
        }
    }
}

impl fmt::Display for ScenesView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown scenes view: {0}")]
pub struct UnknownScenesView(pub String);

impl FromStr for ScenesView {
    type Err = UnknownScenesView;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ScenesView::ALL
            .iter()
            .copied()
            .find(|view| view.code() == s)
            .ok_or_else(|| UnknownScenesView(s.to_owned()))
    }
}

/// Where the scene chat opens (CONTEXT.md, "Chat placement"): a profile
/// setting, like the interface style, that moves the chat and never changes what
/// it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ChatPlacement {
    /// In the inspector, under the scene's picture or clip.
    #[default]
    Beside,
    /// A dock under the scenes, as wide as the screen.
    Bottom,
    /// A box over the screen next to the picked scene, which follows the
    /// selection.
    Floating,
}

impl ChatPlacement {
    pub const ALL: [ChatPlacement; 3] = [
        ChatPlacement::Beside,
        ChatPlacement::Bottom,
        ChatPlacement::Floating,
    ];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            ChatPlacement::Beside => "beside",
            ChatPlacement::Bottom => "bottom",
            ChatPlacement::Floating => "floating",
        }
    }

    /// Reads the stored form; a placement this version does not know (one
    /// removed later, a hand-edited value) gives the default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }

    /// Where the chat shows in a window that is `narrow` or not: the dock
    /// and the box need room a narrow window lacks, so there the chat
    /// stays beside the scene. The choice itself is kept.
    pub fn shown(self, narrow: bool) -> Self {
        if narrow { ChatPlacement::Beside } else { self }
    }

    /// Whether the chat follows the picked scene: the dock and the box do,
    /// so they always speak of the scene in the inspector. Beside the
    /// scene, the chat is part of its scene's inspector already.
    pub fn follows_selection(self) -> bool {
        self != ChatPlacement::Beside
    }
}

impl fmt::Display for ChatPlacement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown chat placement: {0}")]
pub struct UnknownChatPlacement(pub String);

impl FromStr for ChatPlacement {
    type Err = UnknownChatPlacement;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ChatPlacement::ALL
            .into_iter()
            .find(|placement| placement.code() == s)
            .ok_or_else(|| UnknownChatPlacement(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_sizes_are_four_percentages_with_100_the_default() {
        let percents: Vec<u16> = InterfaceSize::ALL.iter().map(|s| s.percent()).collect();
        assert_eq!(percents, [90, 100, 110, 125]);
        assert_eq!(InterfaceSize::default().percent(), 100);
        for size in InterfaceSize::ALL {
            assert_eq!(size.code(), size.percent().to_string());
            assert_eq!(size.code().parse(), Ok(size));
            assert_eq!(size.to_string(), size.code());
            assert!((size.factor() - f32::from(size.percent()) / 100.).abs() < f32::EPSILON);
        }
        for code in ["", "95", "125%", "large"] {
            assert_eq!(
                InterfaceSize::from_code_or_default(code),
                InterfaceSize::Standard
            );
        }
    }

    #[test]
    fn a_size_above_100_gives_way_in_a_window_too_small_for_it() {
        use InterfaceSize::{Larger, Largest, Smaller, Standard};
        // The smallest window: 640 by 600 px of the screen.
        assert_eq!(Largest.shown_in(640., 600.), Standard);
        assert_eq!(Larger.shown_in(640., 600.), Standard);
        // 100% and under are drawn in any window.
        assert_eq!(Standard.shown_in(640., 600.), Standard);
        assert_eq!(Smaller.shown_in(640., 600.), Smaller);
        assert_eq!(Smaller.shown_in(300., 200.), Smaller);
        // 110% from 704 by 616, 125% from 800 by 700.
        assert_eq!(Larger.shown_in(704., 616.), Larger);
        assert_eq!(Larger.shown_in(703., 616.), Standard);
        assert_eq!(Larger.shown_in(704., 615.), Standard);
        assert_eq!(Largest.shown_in(800., 700.), Largest);
        assert_eq!(Largest.shown_in(799., 700.), Larger);
        assert_eq!(Largest.shown_in(800., 699.), Larger);
        assert_eq!(Largest.shown_in(1000., 700.), Largest);
        // Never a size above the chosen one.
        for chosen in InterfaceSize::ALL {
            assert!(chosen.shown_in(4000., 3000.) == chosen);
            for (w, h) in [(640., 600.), (720., 640.), (900., 650.)] {
                assert!(chosen.shown_in(w, h) <= chosen);
            }
        }
    }

    #[test]
    fn density_codes_round_trip_and_an_unknown_one_reads_as_comfortable() {
        for density in Density::ALL {
            assert_eq!(density.code().parse(), Ok(density));
        }
        assert_eq!(Density::default(), Density::Comfortable);
        for code in ["", "Compact", "dense", "comfortable "] {
            assert_eq!(Density::from_code_or_default(code), Density::Comfortable);
        }
        assert_eq!(Density::from_code_or_default("spacious"), Density::Spacious);
    }

    #[test]
    fn chat_placement_codes_round_trip_and_are_distinct() {
        for placement in ChatPlacement::ALL {
            assert_eq!(placement.code().parse(), Ok(placement));
        }
        let mut codes: Vec<_> = ChatPlacement::ALL.iter().map(|p| p.code()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), ChatPlacement::ALL.len());
    }

    #[test]
    fn the_chat_opens_beside_the_scene_unless_chosen_otherwise() {
        assert_eq!(ChatPlacement::default(), ChatPlacement::Beside);
        for code in ["", "right", "Bottom", "dock", "floating "] {
            assert_eq!(
                ChatPlacement::from_code_or_default(code),
                ChatPlacement::Beside,
                "{code}"
            );
        }
        assert_eq!(
            ChatPlacement::from_code_or_default("floating"),
            ChatPlacement::Floating
        );
    }

    #[test]
    fn a_narrow_window_keeps_the_chat_beside_the_scene() {
        for placement in ChatPlacement::ALL {
            assert_eq!(placement.shown(true), ChatPlacement::Beside);
            assert_eq!(placement.shown(false), placement);
        }
    }

    #[test]
    fn the_dock_and_the_box_follow_the_selection() {
        assert!(!ChatPlacement::Beside.follows_selection());
        assert!(ChatPlacement::Bottom.follows_selection());
        assert!(ChatPlacement::Floating.follows_selection());
    }

    #[test]
    fn theme_codes_round_trip_and_are_distinct() {
        for theme in UiTheme::ALL {
            assert_eq!(theme.code().parse::<UiTheme>(), Ok(theme));
        }
        let mut codes: Vec<_> = UiTheme::ALL.iter().map(|t| t.code()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), UiTheme::ALL.len());
    }

    #[test]
    fn five_light_and_five_dark_themes() {
        assert_eq!(UiTheme::of_mode(ThemeMode::Light).count(), 5);
        assert_eq!(UiTheme::of_mode(ThemeMode::Dark).count(), 5);
    }

    #[test]
    fn default_follows_the_system_with_paper_and_graphite() {
        let preference = UiThemePreference::default();
        assert_eq!(preference.resolve(ThemeMode::Light), UiTheme::Paper);
        assert_eq!(preference.resolve(ThemeMode::Dark), UiTheme::Graphite);
    }

    #[test]
    fn a_fixed_theme_ignores_the_system_and_keeps_the_other_slot() {
        let preference = UiThemePreference::fixed(UiTheme::BlackGold);
        assert_eq!(preference.resolve(ThemeMode::Light), UiTheme::BlackGold);
        assert_eq!(preference.resolve(ThemeMode::Dark), UiTheme::BlackGold);
        assert_eq!(preference.mode, ModeChoice::Dark);
        assert_eq!(preference.light, UiTheme::Paper);
    }

    #[test]
    fn the_mode_picks_a_slot_and_never_empties_the_other() {
        let both = UiThemePreference::follow_system(UiTheme::Brass, UiTheme::Slate);
        let light = both.with_mode(ModeChoice::Light);
        assert_eq!(light.resolve(ThemeMode::Dark), UiTheme::Brass);
        let dark = light.with_mode(ModeChoice::Dark);
        assert_eq!(dark.resolve(ThemeMode::Light), UiTheme::Slate);
        assert_eq!(dark.with_mode(ModeChoice::System), both);
        // A theme goes to the slot of its own mode, whatever shows.
        let picked = dark.with_theme(UiTheme::Sand);
        assert_eq!((picked.light, picked.dark), (UiTheme::Sand, UiTheme::Slate));
        assert_eq!(picked.mode, ModeChoice::Dark);
    }

    #[test]
    fn preferences_round_trip_through_their_code() {
        let preferences = [
            UiThemePreference::default(),
            UiThemePreference::follow_system(UiTheme::Brass, UiTheme::BlackGold),
            UiThemePreference::fixed(UiTheme::PhosphorLight),
            UiThemePreference::follow_system(UiTheme::Sand, UiTheme::Slate)
                .with_mode(ModeChoice::Dark),
        ];
        for preference in preferences {
            assert_eq!(preference.code().parse(), Ok(preference));
        }
        assert_eq!(UiThemePreference::default().code(), "system:paper:graphite");
        assert_eq!(
            UiThemePreference::fixed(UiTheme::BlackGold).code(),
            "dark:paper:black-gold"
        );
    }

    /// What an older Bardo stored: that theme's mode, the other slot at
    /// its default.
    #[test]
    fn a_stored_fixed_theme_reads_as_its_mode() {
        assert_eq!(
            "fixed:brass".parse(),
            Ok(UiThemePreference {
                mode: ModeChoice::Light,
                light: UiTheme::Brass,
                dark: UiTheme::Graphite,
            })
        );
        assert_eq!(
            "fixed:slate".parse(),
            Ok(UiThemePreference {
                mode: ModeChoice::Dark,
                light: UiTheme::Paper,
                dark: UiTheme::Slate,
            })
        );
    }

    #[test]
    fn unknown_codes_fall_back_to_the_default() {
        for code in [
            "",
            "fixed:neon",
            "system:paper",
            "system:graphite:paper",
            "light:graphite:paper",
            "dusk:paper:graphite",
            "auto",
            "fixed:paper:extra",
        ] {
            assert_eq!(
                UiThemePreference::from_code_or_default(code),
                UiThemePreference::default(),
                "{code}"
            );
        }
    }

    #[test]
    fn accents_round_trip_and_an_unknown_one_is_automatic() {
        let all: Vec<Accent> = Accent::all().collect();
        assert_eq!(all.len(), 2 + ProjectColor::ALL.len());
        for accent in &all {
            assert_eq!(accent.code().parse::<Accent>(), Ok(*accent));
        }
        let mut codes: Vec<_> = all.iter().map(|accent| accent.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
        assert_eq!(
            Accent::from_code_or_default("teal"),
            Accent::Color(ProjectColor::Teal)
        );
        assert_eq!(Accent::from_code_or_default("magenta"), Accent::Automatic);
    }

    #[test]
    fn the_sidebar_follows_the_window_only_when_automatic() {
        for room in [true, false] {
            assert_eq!(SidebarMode::Automatic.whole(room), room);
            assert!(SidebarMode::Whole.whole(room));
            assert!(!SidebarMode::Collapsed.whole(room));
        }
        for mode in SidebarMode::ALL {
            assert_eq!(mode.code().parse::<SidebarMode>(), Ok(mode));
        }
        assert_eq!(
            SidebarMode::from_code_or_default("left"),
            SidebarMode::Automatic
        );
    }

    #[test]
    fn start_screens_round_trip_and_an_unknown_one_is_the_overview() {
        for start in StartScreen::ALL {
            assert_eq!(start.code().parse::<StartScreen>(), Ok(start));
        }
        assert_eq!(
            StartScreen::from_code_or_default("costs"),
            StartScreen::Overview
        );
    }

    #[test]
    fn style_codes_round_trip_and_are_distinct() {
        for style in UiStyle::ALL {
            assert_eq!(style.code().parse::<UiStyle>(), Ok(*style));
        }
        let mut codes: Vec<_> = UiStyle::ALL.iter().map(|s| s.code()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), UiStyle::ALL.len());
        assert_eq!(UiStyle::Bancada.code(), "bancada");
        assert_eq!(UiStyle::Palco.code(), "palco");
    }

    #[test]
    fn the_default_style_is_the_first_offered() {
        assert_eq!(UiStyle::default(), UiStyle::Bancada);
        assert_eq!(UiStyle::ALL.first(), Some(&UiStyle::default()));
    }

    #[test]
    fn the_retired_layouts_and_unknown_styles_read_as_the_default() {
        for code in [
            "",
            "workspace",
            "studio",
            "Bancada",
            "dashboard",
            "bancada ",
        ] {
            assert_eq!(
                UiStyle::from_code_or_default(code),
                UiStyle::default(),
                "{code:?}"
            );
        }
    }

    #[test]
    fn scenes_view_codes_round_trip_and_are_distinct() {
        for view in ScenesView::ALL {
            assert_eq!(view.code().parse::<ScenesView>(), Ok(*view));
        }
        let mut codes: Vec<_> = ScenesView::ALL.iter().map(|v| v.code()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), ScenesView::ALL.len());
    }

    #[test]
    fn scenes_are_shown_the_styles_way_unless_chosen_otherwise() {
        assert_eq!(ScenesView::default(), ScenesView::Style);
        for code in ["", "Table", "script", "storyboard", "table "] {
            assert_eq!(
                ScenesView::from_code_or_default(code),
                ScenesView::Style,
                "{code:?}"
            );
        }
        assert_eq!(ScenesView::from_code_or_default("table"), ScenesView::Table);
    }

    #[test]
    fn a_chosen_view_holds_in_every_style_and_the_styles_own_is_the_styles() {
        for style in UiStyle::ALL {
            assert_eq!(ScenesView::Style.form(*style), style.scenes());
            for form in ScenesForm::ALL {
                assert_eq!(form.view().form(*style), *form);
            }
        }
    }

    #[test]
    fn bancada_shows_the_scenes_as_a_table() {
        assert_eq!(UiStyle::Bancada.scenes(), ScenesForm::Table);
    }

    /// Issue #405: Palco puts the picture in front.
    #[test]
    fn palco_shows_the_scenes_as_a_gallery_and_is_offered_second() {
        assert_eq!(UiStyle::Palco.scenes(), ScenesForm::Gallery);
        assert_eq!(UiStyle::ALL.get(1), Some(&UiStyle::Palco));
        assert_eq!(UiStyle::from_code_or_default("palco"), UiStyle::Palco);
    }

    #[test]
    fn the_gallery_gives_way_to_the_table_in_the_narrowest_window() {
        assert_eq!(ScenesForm::Gallery.in_window(640.), ScenesForm::Table);
        assert_eq!(ScenesForm::Gallery.in_window(719.), ScenesForm::Table);
        assert_eq!(ScenesForm::Gallery.in_window(720.), ScenesForm::Gallery);
        assert_eq!(ScenesForm::Gallery.in_window(1000.), ScenesForm::Gallery);
        for width in [0., 640., 1000., 1920.] {
            assert_eq!(ScenesForm::Table.in_window(width), ScenesForm::Table);
        }
    }

    /// Issue #406: Caderno reads the video from top to bottom.
    #[test]
    fn caderno_shows_the_scenes_as_reading_and_is_offered_third() {
        assert_eq!(UiStyle::Caderno.scenes(), ScenesForm::Reading);
        assert_eq!(UiStyle::ALL.get(2), Some(&UiStyle::Caderno));
        assert_eq!(UiStyle::from_code_or_default("caderno"), UiStyle::Caderno);
        assert_eq!(UiStyle::Caderno.code(), "caderno");
    }

    #[test]
    fn the_reading_view_gives_way_to_the_table_in_the_narrowest_window() {
        assert_eq!(ScenesForm::Reading.in_window(640.), ScenesForm::Table);
        assert_eq!(ScenesForm::Reading.in_window(719.), ScenesForm::Table);
        assert_eq!(ScenesForm::Reading.in_window(720.), ScenesForm::Reading);
        assert_eq!(ScenesForm::Reading.in_window(1260.), ScenesForm::Reading);
    }

    #[test]
    fn only_the_reading_view_opens_the_picked_scene_in_place() {
        for form in ScenesForm::ALL {
            assert_eq!(form.opens_in_place(), *form == ScenesForm::Reading);
        }
        assert_eq!(
            ScenesView::from_code_or_default("reading"),
            ScenesView::Reading
        );
        assert_eq!(
            ScenesView::Reading.form(UiStyle::Bancada),
            ScenesForm::Reading
        );
    }

    #[test]
    fn every_form_can_be_asked_for_and_only_the_styles_own_names_none() {
        let asked: Vec<_> = ScenesForm::ALL.iter().map(|form| form.view()).collect();
        for view in ScenesView::ALL {
            assert_eq!(asked.contains(view), *view != ScenesView::Style, "{view}");
        }
    }
}
