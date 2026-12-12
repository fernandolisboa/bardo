//! How the app's own interface looks: the interface theme and how the
//! profile picks it (CONTEXT.md, "Interface theme"), the interface style
//! that places and shapes every screen (CONTEXT.md, "Interface style") and
//! how a video's scenes are shown (CONTEXT.md, "Scenes view"). Not to be confused with
//! `Theme`, a video idea.

use std::fmt;
use std::str::FromStr;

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

/// How a profile picks its theme: follow the system's light/dark setting
/// with a theme for each, or always the same theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiThemePreference {
    FollowSystem { light: UiTheme, dark: UiTheme },
    Fixed(UiTheme),
}

impl Default for UiThemePreference {
    fn default() -> Self {
        UiThemePreference::FollowSystem {
            light: UiTheme::Paper,
            dark: UiTheme::Graphite,
        }
    }
}

impl UiThemePreference {
    /// The theme to show while the system appearance is `system`.
    pub fn resolve(self, system: ThemeMode) -> UiTheme {
        match self {
            UiThemePreference::FollowSystem { light, dark } => match system {
                ThemeMode::Light => light,
                ThemeMode::Dark => dark,
            },
            UiThemePreference::Fixed(theme) => theme,
        }
    }

    /// Stored form: `system:<light>:<dark>` or `fixed:<theme>`.
    pub fn code(self) -> String {
        match self {
            UiThemePreference::FollowSystem { light, dark } => format!("system:{light}:{dark}"),
            UiThemePreference::Fixed(theme) => format!("fixed:{theme}"),
        }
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

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let unknown = || UnknownUiThemePreference(s.to_owned());
        let parts: Vec<&str> = s.split(':').collect();
        match parts.as_slice() {
            ["system", light, dark] => {
                let light: UiTheme = light.parse().map_err(|_| unknown())?;
                let dark: UiTheme = dark.parse().map_err(|_| unknown())?;
                // Each slot takes a theme of its own mode.
                if light.mode() != ThemeMode::Light || dark.mode() != ThemeMode::Dark {
                    return Err(unknown());
                }
                Ok(UiThemePreference::FollowSystem { light, dark })
            }
            ["fixed", theme] => Ok(UiThemePreference::Fixed(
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
}

impl UiStyle {
    /// Every style, in the order they are offered.
    pub const ALL: &'static [UiStyle] = &[UiStyle::Bancada];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            UiStyle::Bancada => "bancada",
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

/// The color of the primary action and of what is chosen (CONTEXT.md,
/// "Accent"). Only the style's own choice exists for now; the project
/// colors and the open project's color join it with the Appearance
/// choices, as more variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Accent {
    /// What the interface style picks: the theme's own accent in
    /// Bancada.
    #[default]
    Automatic,
}

/// A way the scenes of a video are drawn on the Scenes and Clips stages
/// (CONTEXT.md, "Scenes view").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScenesForm {
    /// One row per scene, its facts as columns.
    Table,
    /// One card per scene, the picture in front.
    Gallery,
}

impl ScenesForm {
    /// Every form, in the order they are offered.
    pub const ALL: &'static [ScenesForm] = &[ScenesForm::Table, ScenesForm::Gallery];

    /// The narrowest window, in px at 100% interface size, that shows the
    /// gallery: under it a row holds too few pictures to compare, and the
    /// table takes its place (docs/spec/interface-styles.md, "Narrower
    /// windows").
    pub const GALLERY_FROM: f32 = 720.;

    /// The form shown in a window `width` wide (px at 100% interface
    /// size): the asked one, or the table where the gallery gives way.
    pub fn in_window(self, width: f32) -> ScenesForm {
        match self {
            ScenesForm::Gallery if width < Self::GALLERY_FROM => ScenesForm::Table,
            form => form,
        }
    }

    /// The profile's choice that asks for this form.
    pub fn view(self) -> ScenesView {
        match self {
            ScenesForm::Table => ScenesView::Table,
            ScenesForm::Gallery => ScenesView::Gallery,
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
}

impl ScenesView {
    /// Every choice, in the order they are offered.
    pub const ALL: &'static [ScenesView] =
        &[ScenesView::Style, ScenesView::Table, ScenesView::Gallery];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            ScenesView::Style => "style",
            ScenesView::Table => "table",
            ScenesView::Gallery => "gallery",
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
    fn a_fixed_theme_ignores_the_system() {
        let preference = UiThemePreference::Fixed(UiTheme::BlackGold);
        assert_eq!(preference.resolve(ThemeMode::Light), UiTheme::BlackGold);
        assert_eq!(preference.resolve(ThemeMode::Dark), UiTheme::BlackGold);
    }

    #[test]
    fn preferences_round_trip_through_their_code() {
        let preferences = [
            UiThemePreference::default(),
            UiThemePreference::FollowSystem {
                light: UiTheme::Brass,
                dark: UiTheme::BlackGold,
            },
            UiThemePreference::Fixed(UiTheme::PhosphorLight),
        ];
        for preference in preferences {
            assert_eq!(preference.code().parse(), Ok(preference));
        }
        assert_eq!(UiThemePreference::default().code(), "system:paper:graphite");
        assert_eq!(
            UiThemePreference::Fixed(UiTheme::BlackGold).code(),
            "fixed:black-gold"
        );
    }

    #[test]
    fn unknown_codes_fall_back_to_the_default() {
        for code in [
            "",
            "fixed:neon",
            "system:paper",
            "system:graphite:paper",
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
    fn style_codes_round_trip_and_are_distinct() {
        for style in UiStyle::ALL {
            assert_eq!(style.code().parse::<UiStyle>(), Ok(*style));
        }
        let mut codes: Vec<_> = UiStyle::ALL.iter().map(|s| s.code()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), UiStyle::ALL.len());
        assert_eq!(UiStyle::Bancada.code(), "bancada");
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
        for code in ["", "Table", "reading", "storyboard", "table "] {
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

    #[test]
    fn every_form_can_be_asked_for_and_only_the_styles_own_names_none() {
        let asked: Vec<_> = ScenesForm::ALL.iter().map(|form| form.view()).collect();
        for view in ScenesView::ALL {
            assert_eq!(asked.contains(view), *view != ScenesView::Style, "{view}");
        }
    }
}
