//! The look job's walk through Bardo's screens (issue #166): every place in
//! every interface style and both languages, the ten themes on a few busy
//! places, the scenes in each of their views, and every place again in
//! the narrowest window, and at the smallest and the largest interface
//! size (#408). A build of `bardo-ui`
//! with its `showcase` feature shows the shots one after another; the
//! job's script takes each screenshot and checks it against what the shot
//! expects. Nothing here runs in a build a user gets.

use bardo_domain::{
    Accent, Density, InterfaceSize, ProjectColor, ScenesForm, ScenesView, ThemeMode, UiLanguage,
    UiStyle, UiTheme, UiThemePreference,
};
use serde::Serialize;

use crate::{Destination, EditorPalette, GuidePlace, Lead, SettingsTab, Stage, palette};

/// A place a shot shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShowcasePlace {
    /// A screen, a project stage or a Settings tab, as guide links name
    /// them. The Edit stage is the editor, over the whole window.
    Place(GuidePlace),
    /// The user guide's own screen.
    Guide,
    /// The Ask panel (#423) open over the Overview, on the newest saved
    /// conversation in the shot's language.
    AskPanel,
    /// The title bar's Appearance panel (#404) open over the Overview.
    AppearancePanel,
    /// The command palette (#407) open over the Overview, nothing typed.
    CommandPalette,
}

impl ShowcasePlace {
    /// Every place: the screens, the stages and the Settings tabs in the
    /// guide's order, then the Guide screen, the Ask panel, the
    /// Appearance panel and the command palette. The Videos
    /// screen is its list of videos (#400); the Settings and Global
    /// library screens always show one of their tabs, which stand for
    /// them.
    pub fn all() -> Vec<ShowcasePlace> {
        GuidePlace::all()
            .into_iter()
            .filter(|place| {
                !matches!(
                    place,
                    GuidePlace::Screen(Destination::Settings | Destination::Library)
                )
            })
            .map(ShowcasePlace::Place)
            .chain([
                ShowcasePlace::Guide,
                ShowcasePlace::AskPanel,
                ShowcasePlace::AppearancePanel,
                ShowcasePlace::CommandPalette,
            ])
            .collect()
    }

    /// Its name in file names: `research`, `projects-script`,
    /// `settings-keys`, `guide`.
    pub fn code(self) -> String {
        match self {
            ShowcasePlace::Place(place) => place.code().replace('/', "-"),
            ShowcasePlace::Guide => Destination::Guide.code().to_owned(),
            ShowcasePlace::AskPanel => "ask-panel".to_owned(),
            ShowcasePlace::AppearancePanel => "appearance-panel".to_owned(),
            ShowcasePlace::CommandPalette => "command-palette".to_owned(),
        }
    }
}

/// The window's inner size in a shot, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct ShotSize {
    pub width: u32,
    pub height: u32,
}

impl ShotSize {
    /// As large as a 1024 × 768 screen holds beside the taskbar: the
    /// Windows runner's screen.
    pub const WIDE: ShotSize = ShotSize {
        width: 1000,
        height: 700,
    };
    /// The smallest Bardo's window goes (issue #151).
    pub const NARROW: ShotSize = ShotSize {
        width: 640,
        height: 600,
    };
    /// The smallest window that shows the largest interface size (#408):
    /// it measures `InterfaceSize::SMALLEST_ROOM` at it.
    pub const SMALLEST_AT_LARGEST: ShotSize = ShotSize {
        width: 800,
        height: 700,
    };
    /// A window of the largest class (#901), as large as a 1920 × 1080
    /// screen holds beside the taskbar.
    pub const LARGE: ShotSize = ShotSize {
        width: 1880,
        height: 1000,
    };
}

/// One screenshot: a place in an interface style, theme, language and
/// window size, with the scenes shown the style's way or in a chosen view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shot {
    pub style: UiStyle,
    pub theme: UiTheme,
    pub language: UiLanguage,
    pub size: ShotSize,
    pub place: ShowcasePlace,
    /// How scenes are shown: the style's own way but on the shots of
    /// [`SCENES_PLACES`] taken once per other view.
    pub scenes: ScenesView,
    /// The density: comfortable but on the shots of [`DENSITY_PLACES`]
    /// taken once per other density (#404).
    pub density: Density,
    /// The accent: the style's own choice but on the shots of
    /// [`ACCENT_PLACES`] taken once per color in a style that tints its
    /// ground with it (#405).
    pub accent: Accent,
    /// The interface size: 100% but on the shots taken at each of
    /// [`WALKED_SIZES`] (#408).
    pub interface: InterfaceSize,
}

/// The interface sizes the walk photographs besides 100%: the smallest
/// and the largest, where text is cut or a bar wraps first.
pub const WALKED_SIZES: [InterfaceSize; 2] = [InterfaceSize::Smaller, InterfaceSize::Largest];

/// The places every style is photographed on at each of [`WALKED_SIZES`];
/// the style a new profile has is photographed on every place.
pub const SIZE_PLACES: [ShowcasePlace; 2] = [
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Overview)),
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes)),
];

/// The places the walk photographs in every accent, in a style whose
/// ground takes the accent: cards on the ground, and a video's scenes.
pub const ACCENT_PLACES: [ShowcasePlace; 2] = [
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Overview)),
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes)),
];

/// The themes those shots are taken in: the light and the dark one a new
/// profile has.
pub fn accent_themes() -> [UiTheme; 2] {
    let themes = UiThemePreference::default();
    [
        themes.resolve(ThemeMode::Light),
        themes.resolve(ThemeMode::Dark),
    ]
}

/// The places the walk photographs in every density: lists, a table, a
/// page of cards and a form.
pub const DENSITY_PLACES: [ShowcasePlace; 5] = [
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Overview)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Videos)),
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Costs)),
    ShowcasePlace::Place(GuidePlace::Settings(SettingsTab::Appearance)),
];

/// The places every style is photographed on in a window from 1600 px: a
/// page of cards of each kind, a record of each number of groups, and
/// what is read.
pub const LARGE_PLACES: [ShowcasePlace; 11] = [
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Overview)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Videos)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::World)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Highlights)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Products)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Channels)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Narrators)),
    ShowcasePlace::Place(GuidePlace::Settings(SettingsTab::Work)),
    ShowcasePlace::Place(GuidePlace::Settings(SettingsTab::Appearance)),
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Script)),
    ShowcasePlace::Guide,
];

/// The places that show a video's scenes, which the walk photographs in
/// every scenes view.
pub const SCENES_PLACES: [ShowcasePlace; 2] = [
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes)),
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Clips)),
];

/// The theme the places and narrow shots are taken in: the one a light
/// system shows a new profile.
pub fn base_theme() -> UiTheme {
    UiThemePreference::default().resolve(ThemeMode::Light)
}

/// The places every theme is shown on: the busiest ones, with lists,
/// cards, charts, inputs and the timeline, and the Ask panel, the
/// Appearance panel and the command palette, overlays over a screen.
pub const THEMED_PLACES: [ShowcasePlace; 7] = [
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Render)),
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Edit)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Costs)),
    ShowcasePlace::Place(GuidePlace::Settings(SettingsTab::Appearance)),
    ShowcasePlace::AskPanel,
    ShowcasePlace::AppearancePanel,
    ShowcasePlace::CommandPalette,
];

impl Shot {
    /// The shots in the order they are shown, each once, style by style
    /// (the look job may run one style at a time): every place in both
    /// languages; the scenes in every view the style does not show by
    /// itself; every theme on [`THEMED_PLACES`]; [`DENSITY_PLACES`] in
    /// every other density; every place at the narrowest size, in
    /// Portuguese, whose words run longest; at each of [`WALKED_SIZES`],
    /// every place in the style a new profile has and [`SIZE_PLACES`] in
    /// the others, and [`SIZE_PLACES`] in the smallest window that shows
    /// the largest size; [`LARGE_PLACES`] in a window from 1600 px. Nothing counts the styles, the views, the
    /// densities or the sizes: a new one adds its shots.
    pub fn plan() -> Vec<Shot> {
        UiStyle::ALL
            .iter()
            .flat_map(|style| Shot::plan_of(*style))
            .collect()
    }

    /// The shots of one style.
    pub fn plan_of(style: UiStyle) -> Vec<Shot> {
        let base = base_theme();
        let shot = |theme, language, size, place, scenes| Shot {
            style,
            theme,
            language,
            size,
            place,
            scenes,
            density: Density::default(),
            accent: Accent::Automatic,
            interface: InterfaceSize::default(),
        };
        // The views that draw the scenes another way than the style's own.
        let other_views = || {
            ScenesForm::ALL
                .iter()
                .filter(move |form| **form != style.scenes())
                .map(|form| form.view())
        };
        let mut shots = Vec::new();
        for language in UiLanguage::ALL {
            for place in ShowcasePlace::all() {
                shots.push(shot(
                    base,
                    language,
                    ShotSize::WIDE,
                    place,
                    ScenesView::Style,
                ));
            }
            for view in other_views() {
                for place in SCENES_PLACES {
                    shots.push(shot(base, language, ShotSize::WIDE, place, view));
                }
            }
        }
        for theme in UiTheme::ALL {
            for place in THEMED_PLACES {
                shots.push(shot(
                    theme,
                    UiLanguage::EnUs,
                    ShotSize::WIDE,
                    place,
                    ScenesView::Style,
                ));
            }
            // Every scenes view in every theme, on the Scenes stage.
            for view in other_views() {
                shots.push(shot(
                    theme,
                    UiLanguage::EnUs,
                    ShotSize::WIDE,
                    SCENES_PLACES[0],
                    view,
                ));
            }
            if !THEMED_PLACES.contains(&SCENES_PLACES[0]) {
                shots.push(shot(
                    theme,
                    UiLanguage::EnUs,
                    ShotSize::WIDE,
                    SCENES_PLACES[0],
                    ScenesView::Style,
                ));
            }
        }
        for density in Density::ALL {
            for place in DENSITY_PLACES {
                shots.push(Shot {
                    density,
                    ..shot(
                        base,
                        UiLanguage::EnUs,
                        ShotSize::WIDE,
                        place,
                        ScenesView::Style,
                    )
                });
            }
        }
        // A style that tints its ground with the accent shows it under
        // every color.
        let tints = crate::resolve(style, base, Accent::Automatic, Density::default()).manner
            == crate::SurfaceManner::TintedCards;
        if tints {
            for theme in accent_themes() {
                for color in ProjectColor::ALL {
                    for place in ACCENT_PLACES {
                        shots.push(Shot {
                            accent: Accent::Color(color),
                            ..shot(
                                theme,
                                UiLanguage::EnUs,
                                ShotSize::WIDE,
                                place,
                                ScenesView::Style,
                            )
                        });
                    }
                }
            }
        }
        for place in ShowcasePlace::all() {
            shots.push(shot(
                base,
                UiLanguage::PtBr,
                ShotSize::NARROW,
                place,
                ScenesView::Style,
            ));
        }
        // A view that gives way at the narrowest size would be the same
        // shot twice.
        let narrow = ShotSize::NARROW.width as f32;
        let own = style.scenes().in_window(narrow);
        for form in ScenesForm::ALL {
            if form.in_window(narrow) != *form || *form == own {
                continue;
            }
            for place in SCENES_PLACES {
                shots.push(shot(
                    base,
                    UiLanguage::PtBr,
                    ShotSize::NARROW,
                    place,
                    form.view(),
                ));
            }
        }
        // The interface sizes besides 100% (#408).
        let every_place = style == UiStyle::default();
        for interface in WALKED_SIZES {
            let places = if every_place {
                ShowcasePlace::all()
            } else {
                SIZE_PLACES.to_vec()
            };
            for place in places {
                shots.push(Shot {
                    interface,
                    ..shot(
                        base,
                        UiLanguage::EnUs,
                        ShotSize::WIDE,
                        place,
                        ScenesView::Style,
                    )
                });
            }
        }
        // The largest size in the smallest window that shows it, in
        // Portuguese: the least room any size is drawn in.
        if let Some(largest) = WALKED_SIZES.into_iter().max() {
            for place in SIZE_PLACES {
                shots.push(Shot {
                    interface: largest,
                    ..shot(
                        base,
                        UiLanguage::PtBr,
                        ShotSize::SMALLEST_AT_LARGEST,
                        place,
                        ScenesView::Style,
                    )
                });
            }
        }
        for place in LARGE_PLACES {
            shots.push(shot(
                base,
                UiLanguage::EnUs,
                ShotSize::LARGE,
                place,
                ScenesView::Style,
            ));
        }
        let mut seen = std::collections::HashSet::new();
        shots.retain(|shot| seen.insert(*shot));
        shots
    }

    /// The interface size the shot's window shows: the shot's, unless the
    /// window is too small for it.
    pub fn size_shown(&self) -> InterfaceSize {
        self.interface
            .shown_in(self.size.width as f32, self.size.height as f32)
    }

    /// The window's width as the interface measures it: in px at 100%.
    fn measure(&self) -> f32 {
        self.size.width as f32 / self.size_shown().factor()
    }

    /// The place as files and checks name it: the place's code, the
    /// scenes view when the shot picks one (`projects-scenes-table`), the
    /// density when it is not the comfortable one (`costs-compact`) and
    /// the accent when the shot picks one (`overview-accent-teal`), and
    /// the interface size when it is not 100% (`costs-size-125`).
    pub fn place_code(&self) -> String {
        let place = match self.scenes {
            ScenesView::Style => self.place.code(),
            view => format!("{}-{}", self.place.code(), view.code()),
        };
        let place = if self.density == Density::default() {
            place
        } else {
            format!("{place}-{}", self.density.code())
        };
        let place = if self.accent == Accent::Automatic {
            place
        } else {
            format!("{place}-accent-{}", self.accent.code())
        };
        if self.interface == InterfaceSize::default() {
            place
        } else {
            format!("{place}-size-{}", self.interface.code())
        }
    }

    /// Its file name, without the extension:
    /// `bancada-paper-en-US-1000x700-settings-keys`.
    pub fn name(&self) -> String {
        format!(
            "{}-{}-{}-{}x{}-{}",
            self.style.code(),
            self.theme.code(),
            self.language.tag(),
            self.size.width,
            self.size.height,
            self.place_code()
        )
    }

    /// What the window shows once the shot is on screen, for the script to
    /// check the screenshot against.
    pub fn ready(
        &self,
        title: &str,
        primary: Option<Lead>,
        also_asked: usize,
        seen: BarsSeen,
        project: Option<ProjectColor>,
    ) -> ShotReady {
        // What the style gives the navigation in a window this wide, its
        // bars, and its ground under the accent on screen: `project` is
        // the open project's color, which a style's accent may follow.
        let resolved =
            crate::resolve_in(self.style, self.theme, self.accent, project, self.density);
        let (columns, bars) = (resolved.columns, resolved.bars);
        let navigation_style = if crate::WindowClass::of(self.measure()).navigation_whole() {
            columns.navigation
        } else {
            columns.rail
        };
        // The editor keeps its own darker grounds in every theme.
        let grounds = if self.place == ShowcasePlace::Place(GuidePlace::Stage(Stage::Edit)) {
            let colors = EditorPalette::for_theme(self.theme);
            vec![colors.app, colors.panel, colors.raised, colors.hairline]
        } else {
            let colors = palette(self.theme);
            // The ground as the style resolved it: tinted, or the
            // theme's own. The overlay level is one too: over a tinted
            // ground and floating panels no single tone covers most of
            // the window, and a panel that lies over the screen (the Ask
            // panel) may cover the most.
            vec![
                resolved.levels.ground,
                colors.surface,
                colors.raised,
                colors.sunken,
                resolved.levels.overlay,
            ]
        };
        ShotReady {
            name: self.name(),
            style: self.style.code(),
            theme: self.theme.code(),
            language: self.language.tag(),
            place: self.place_code(),
            density: self.density.code(),
            accent: self.accent.code(),
            interface: self.interface.code(),
            interface_shown: self.size_shown().code(),
            interface_seen: seen.interface.map(InterfaceSize::code),
            measure: self.measure().round() as u32,
            width: self.size.width,
            height: self.size.height,
            title: title.to_owned(),
            grounds: grounds
                .iter()
                .map(|color| format!("#{:06X}", color.0))
                .collect(),
            primary: primary.map(Lead::code),
            also_asked,
            navigation: seen.navigation.round() as u32,
            navigation_style: navigation_style.round() as u32,
            header: seen.header.map(|span| Bar::seen(span, bars.header)),
            strip: seen.strip.map(|span| Bar::seen(span, bars.strip)),
            collection: seen.collection.map(|top| top.round() as u32),
            notices: seen.notices.round() as u32,
            attention: seen.attention.round() as u32,
            start: seen.start.map(|start| start.round() as u32),
            header_title: seen.title.map(|(shown, needs)| HeaderTitle {
                shown: shown.round() as u32,
                needs: needs.round() as u32,
                at_least: bars
                    .title_at_least(self.measure(), resolved.text.title)
                    .round() as u32,
            }),
            toolbar_cut: seen.toolbar_cut,
            figure_held: seen.figure_held,
        }
    }
}

/// A shot on screen, as the window reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShotReady {
    pub name: String,
    pub style: &'static str,
    pub theme: &'static str,
    pub language: &'static str,
    /// The place, with the scenes view when the shot picks one.
    pub place: String,
    /// The density the shot is drawn in (#404).
    pub density: &'static str,
    /// The accent the shot asks for (#405): `auto`, or a color's code.
    pub accent: &'static str,
    /// The interface size the shot asks for (#408), as its percentage,
    /// and the one its window shows.
    pub interface: &'static str,
    pub interface_shown: &'static str,
    /// The interface size the window was drawn at, as the screen says:
    /// the same as `interface_shown`, or the choice did not reach it.
    pub interface_seen: Option<&'static str>,
    /// The window's width as the interface measures it, in px at 100%.
    pub measure: u32,
    pub width: u32,
    pub height: u32,
    /// The window's title.
    pub title: String,
    /// The theme's grounds (window, cards, controls, wells; the editor's
    /// own in the editor): most of a screenshot is one of them.
    pub grounds: Vec<String>,
    /// What the shot's one primary button is (the lead that holds it), or
    /// `None` when the screen shows none (issue #397).
    pub primary: Option<&'static str>,
    /// How many more buttons asked for that lead and were drawn as
    /// ordinary actions instead.
    pub also_asked: usize,
    /// The width the navigation takes, whole or as a rail, in px at 100%
    /// interface size (issue #398)...
    pub navigation: u32,
    /// ...and the width the interface style gives it in a window this
    /// wide. The first is wider only where an entry's name needs more: in
    /// a terminal theme, whose monospace family runs wide, never in a
    /// base theme.
    pub navigation_style: u32,
    /// The screen's header and a video's stage strip (issue #399): each
    /// one line, as tall as its interface style says.
    pub header: Option<Bar>,
    pub strip: Option<Bar>,
    /// Where the screen's collection starts, from the window's top...
    pub collection: Option<u32>,
    /// ...how tall the notices over it show: they push it down, and
    /// are not the bars' doing...
    pub notices: u32,
    /// The height of the line that says them short (#899), one of the bars
    /// over the collection; zero with none.
    pub attention: u32,
    /// ...and where it starts once no notice is over it: under the last
    /// of the bars. `None` on a screen whose toolbar is not a bar.
    pub start: Option<u32>,
    /// The header's title: the width it was given and the width it
    /// needs whole. It may be shortened, never under its style's least
    /// (`bardo_app::title_floor` of its size).
    pub header_title: Option<HeaderTitle>,
    /// A toolbar cut its end, so its leading action did not show whole
    /// (#637): never in a window Bardo allows.
    pub toolbar_cut: bool,
    /// A figure's value did not show whole in its card, even a size down
    /// (#641): never in a window Bardo allows.
    pub figure_held: bool,
}

/// A header's title on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct HeaderTitle {
    pub shown: u32,
    pub needs: u32,
    /// How short the interface style lets it be cut in this window.
    pub at_least: u32,
}

/// What the window reports of its bars once a shot is on screen, in px
/// at 100% interface size: the navigation's width, the header's and the
/// stage strip's top and height, where the collection starts, how tall
/// the notices over it show and where it starts with no notice.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BarsSeen {
    /// The interface size on screen.
    pub interface: Option<InterfaceSize>,
    pub navigation: f32,
    pub header: Option<(f32, f32)>,
    pub strip: Option<(f32, f32)>,
    pub collection: Option<f32>,
    pub notices: f32,
    /// The attention line's height; zero with none.
    pub attention: f32,
    pub start: Option<f32>,
    /// The width the header's title was given, and the one it needs.
    pub title: Option<(f32, f32)>,
    /// A toolbar cut its end: its leading action did not show whole
    /// (#637).
    pub toolbar_cut: bool,
    /// A figure's value did not show whole in its card at any size
    /// (#641).
    pub figure_held: bool,
}

/// A bar on screen: where it starts, how tall it is, and the height of
/// one line of it in its interface style. Taller than a line, it wrapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Bar {
    pub top: u32,
    pub height: u32,
    pub line: u32,
}

impl Bar {
    fn seen((top, height): (f32, f32), line: f32) -> Bar {
        Bar {
            top: top.round() as u32,
            height: height.round() as u32,
            line: line.round() as u32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_is_shown_in_every_style_and_both_languages() {
        let plan = Shot::plan();
        for language in UiLanguage::ALL {
            for style in UiStyle::ALL {
                for place in ShowcasePlace::all() {
                    assert!(
                        plan.iter().any(|shot| shot.language == language
                            && shot.style == *style
                            && shot.place == place
                            && shot.scenes == ScenesView::Style
                            && shot.size == ShotSize::WIDE),
                        "{language:?} {style:?} {place:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_theme_is_shown_in_every_style() {
        let plan = Shot::plan();
        for theme in UiTheme::ALL {
            for style in UiStyle::ALL {
                for place in THEMED_PLACES {
                    assert!(
                        plan.iter().any(|shot| shot.theme == theme
                            && shot.style == *style
                            && shot.place == place),
                        "{theme:?} {style:?} {place:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_place_is_shown_at_the_narrowest_size() {
        let plan = Shot::plan();
        for style in UiStyle::ALL {
            for place in ShowcasePlace::all() {
                assert!(plan.iter().any(|shot| shot.style == *style
                    && shot.place == place
                    && shot.size == ShotSize::NARROW));
            }
        }
    }

    #[test]
    fn every_style_is_shown_in_a_window_of_the_largest_class() {
        let size = ShotSize::LARGE;
        assert_eq!(
            crate::WindowClass::of(size.width as f32),
            crate::WindowClass::Large
        );
        let plan = Shot::plan();
        for style in UiStyle::ALL {
            for place in LARGE_PLACES {
                assert!(
                    plan.iter().any(|shot| shot.style == *style
                        && shot.place == place
                        && shot.size == size),
                    "{style:?} {place:?}"
                );
            }
        }
    }

    /// The form a shot draws the scenes in: the view's, or the one it
    /// gives way to in a window as narrow as the shot's.
    fn form(shot: &Shot) -> ScenesForm {
        shot.scenes
            .form(shot.style)
            .in_window(shot.size.width as f32)
    }

    #[test]
    fn the_scenes_are_shown_in_every_form_in_every_style_language_size_and_theme() {
        let plan = Shot::plan();
        for style in UiStyle::ALL {
            for wanted in ScenesForm::ALL {
                for place in SCENES_PLACES {
                    for language in UiLanguage::ALL {
                        assert!(
                            plan.iter().any(|shot| shot.style == *style
                                && shot.place == place
                                && shot.language == language
                                && shot.size == ShotSize::WIDE
                                && form(shot) == *wanted),
                            "{style:?} {wanted:?} {place:?} {language:?}"
                        );
                    }
                    // At the narrowest size, the form that fits there.
                    let narrow = wanted.in_window(ShotSize::NARROW.width as f32);
                    assert!(
                        plan.iter().any(|shot| shot.style == *style
                            && shot.place == place
                            && shot.size == ShotSize::NARROW
                            && form(shot) == narrow),
                        "{style:?} {wanted:?} {place:?} narrow"
                    );
                }
                for theme in UiTheme::ALL {
                    assert!(
                        plan.iter().any(|shot| shot.style == *style
                            && shot.theme == theme
                            && shot.place == SCENES_PLACES[0]
                            && form(shot) == *wanted),
                        "{style:?} {wanted:?} {theme:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_form_of_the_scenes_is_photographed_twice_under_two_views() {
        let plan = Shot::plan();
        let mut seen = std::collections::HashSet::new();
        for shot in &plan {
            assert!(
                seen.insert((
                    shot.style,
                    shot.theme,
                    shot.language,
                    shot.size,
                    shot.place,
                    shot.accent,
                    form(shot),
                    shot.density,
                    shot.interface
                )),
                "{}",
                shot.name()
            );
        }
    }

    #[test]
    fn a_styles_shots_are_the_plans_and_stay_together() {
        let plan = Shot::plan();
        let mut at = 0;
        for style in UiStyle::ALL {
            let own = Shot::plan_of(*style);
            assert!(own.iter().all(|shot| shot.style == *style));
            assert_eq!(&plan[at..at + own.len()], own.as_slice());
            at += own.len();
        }
        assert_eq!(at, plan.len());
    }

    #[test]
    fn names_are_unique_and_safe_in_file_names() {
        let plan = Shot::plan();
        let names: std::collections::HashSet<_> = plan.iter().map(Shot::name).collect();
        assert_eq!(names.len(), plan.len());
        for name in names {
            assert!(
                name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
                "{name}"
            );
        }
    }

    #[test]
    fn the_editor_and_the_guide_are_places() {
        let places = ShowcasePlace::all();
        assert!(places.contains(&ShowcasePlace::Place(GuidePlace::Stage(Stage::Edit))));
        assert!(places.contains(&ShowcasePlace::Guide));
        assert!(places.contains(&ShowcasePlace::AskPanel));
        assert_eq!(ShowcasePlace::AskPanel.code(), "ask-panel");
        assert!(places.contains(&ShowcasePlace::AppearancePanel));
        assert_eq!(ShowcasePlace::AppearancePanel.code(), "appearance-panel");
        assert!(places.contains(&ShowcasePlace::CommandPalette));
        assert_eq!(ShowcasePlace::CommandPalette.code(), "command-palette");
        assert!(!places.contains(&ShowcasePlace::Place(GuidePlace::Screen(
            Destination::Settings
        ))));
        assert_eq!(
            ShowcasePlace::Place(GuidePlace::Settings(SettingsTab::Keys)).code(),
            "settings-keys"
        );
    }

    #[test]
    fn a_ready_shot_carries_its_themes_grounds() {
        let shot = Shot {
            style: UiStyle::Bancada,
            theme: UiTheme::BlackGold,
            language: UiLanguage::PtBr,
            size: ShotSize::NARROW,
            place: ShowcasePlace::Guide,
            scenes: ScenesView::Style,
            density: Density::default(),
            accent: Accent::Automatic,
            interface: InterfaceSize::default(),
        };
        let seen = BarsSeen {
            interface: Some(InterfaceSize::Standard),
            navigation: 48.,
            header: Some((36., 48.4)),
            strip: Some((84., 44.)),
            collection: Some(172.6),
            notices: 0.,
            attention: 0.,
            start: Some(168.4),
            title: Some((160.2, 312.)),
            toolbar_cut: true,
            figure_held: true,
        };
        let ready = shot.ready("Bardo", Some(Lead::NextStep), 1, seen, None);
        // The bars as the window saw them, beside the line their style
        // gives each.
        assert_eq!(
            ready.header,
            Some(Bar {
                top: 36,
                height: 48,
                line: 48
            })
        );
        assert_eq!(ready.strip.map(|strip| strip.line), Some(44));
        assert_eq!((ready.collection, ready.notices), (Some(173), 0));
        assert_eq!(ready.start, Some(168));
        assert_eq!((ready.interface_seen, ready.measure), (Some("100"), 640));
        assert_eq!(
            ready.header_title,
            Some(HeaderTitle {
                shown: 160,
                needs: 312,
                at_least: 160
            })
        );
        assert_eq!(ready.name, "bancada-black-gold-pt-BR-640x600-guide");
        assert!(ready.toolbar_cut);
        assert!(ready.figure_held);
        // A window this narrow has the rail; a wide one the whole
        // navigation, at the width the shot saw it take.
        assert_eq!((ready.navigation, ready.navigation_style), (48, 48));
        let wide = Shot {
            size: ShotSize::WIDE,
            ..shot
        }
        .ready(
            "Bardo",
            None,
            0,
            BarsSeen {
                navigation: 231.4,
                ..BarsSeen::default()
            },
            None,
        );
        assert_eq!((wide.header, wide.collection), (None, None));
        assert_eq!((wide.navigation, wide.navigation_style), (231, 204));
        assert_eq!((ready.primary, ready.also_asked), (Some("next-step"), 1));
        assert_eq!(ready.style, "bancada");
        assert_eq!(ready.place, "guide");
        assert_eq!(ready.title, "Bardo");
        let app = palette(UiTheme::BlackGold).app;
        assert_eq!(ready.grounds[0], format!("#{:06X}", app.0));
        // The ground, the three levels over it and the sunken tone.
        assert_eq!(ready.grounds.len(), 5);
    }

    #[test]
    fn a_shot_of_a_chosen_scenes_view_says_so_in_its_name_and_place() {
        let shot = Shot {
            style: UiStyle::Bancada,
            theme: UiTheme::Paper,
            language: UiLanguage::EnUs,
            size: ShotSize::WIDE,
            place: SCENES_PLACES[0],
            scenes: ScenesView::Table,
            density: Density::default(),
            accent: Accent::Automatic,
            interface: InterfaceSize::default(),
        };
        assert_eq!(
            shot.name(),
            "bancada-paper-en-US-1000x700-videos-scenes-table"
        );
        assert_eq!(
            shot.ready("Bardo", None, 0, BarsSeen::default(), None)
                .place,
            "videos-scenes-table"
        );
    }

    /// Issue #408: every place at 90 and at 125% in the style a new
    /// profile has, the Overview and the scenes in every other, and both
    /// in the smallest window that shows the largest size.
    #[test]
    fn the_walk_shows_the_smallest_and_the_largest_interface_size() {
        assert_eq!(
            WALKED_SIZES.map(InterfaceSize::percent),
            [90, 125],
            "the sizes the issue asks the walk for"
        );
        for style in UiStyle::ALL {
            let plan = Shot::plan_of(*style);
            let places = if *style == UiStyle::default() {
                ShowcasePlace::all()
            } else {
                SIZE_PLACES.to_vec()
            };
            for interface in WALKED_SIZES {
                for place in &places {
                    let shown: Vec<&Shot> = plan
                        .iter()
                        .filter(|shot| {
                            shot.place == *place
                                && shot.interface == interface
                                && shot.size == ShotSize::WIDE
                        })
                        .collect();
                    assert_eq!(shown.len(), 1, "{style} {place:?} at {interface}");
                    let shot = shown[0];
                    // The wide window shows the size it is asked for.
                    assert_eq!(shot.size_shown(), interface);
                    let ready = shot.ready("Bardo", None, 0, BarsSeen::default(), None);
                    assert_eq!(ready.interface, interface.code());
                    assert_eq!(ready.interface_shown, interface.code());
                    assert!(
                        ready
                            .place
                            .ends_with(&format!("-size-{}", interface.code()))
                    );
                }
            }
            // The least room any size is drawn in.
            let smallest: Vec<&Shot> = plan
                .iter()
                .filter(|shot| shot.size == ShotSize::SMALLEST_AT_LARGEST)
                .collect();
            assert_eq!(smallest.len(), SIZE_PLACES.len());
            for shot in smallest {
                assert_eq!(shot.interface, InterfaceSize::Largest);
                assert_eq!(shot.size_shown(), InterfaceSize::Largest);
                let (width, height) = InterfaceSize::SMALLEST_ROOM;
                let factor = InterfaceSize::Largest.factor();
                assert!((shot.size.width as f32 / factor - width).abs() < 0.01);
                assert!((shot.size.height as f32 / factor - height).abs() < 0.01);
            }
        }
        // Everywhere else the walk keeps 100%, and names no size.
        assert!(
            Shot::plan()
                .iter()
                .filter(|shot| shot.interface == InterfaceSize::default())
                .all(|shot| !shot.place_code().contains("-size-"))
        );
    }

    /// Issue #408: a window is classed by its width over the interface
    /// size, so at 125% the wide shot's navigation is the one of a window
    /// 800 px wide.
    #[test]
    fn a_shot_expects_the_navigation_of_its_window_over_the_size() {
        let shot = |interface| Shot {
            interface,
            ..Shot::plan_of(UiStyle::default())[0]
        };
        let columns = crate::resolve(
            UiStyle::default(),
            base_theme(),
            Accent::Automatic,
            Density::default(),
        )
        .columns;
        let navigation = |interface| {
            shot(interface)
                .ready("Bardo", None, 0, BarsSeen::default(), None)
                .navigation_style
        };
        assert_eq!(
            navigation(InterfaceSize::Standard),
            columns.navigation.round() as u32
        );
        assert_eq!(
            navigation(InterfaceSize::Largest),
            columns.rail.round() as u32,
            "1000 px at 125% measure 800: under 960, the rail"
        );
        assert_eq!(
            navigation(InterfaceSize::Smaller),
            columns.navigation.round() as u32
        );
    }

    /// Issue #404: lists, a table, cards and a form in every density.
    #[test]
    fn the_density_places_are_shown_in_every_density_in_every_style() {
        for style in UiStyle::ALL {
            for density in Density::ALL {
                for place in DENSITY_PLACES {
                    let shown: Vec<Shot> = Shot::plan_of(*style)
                        .into_iter()
                        .filter(|shot| {
                            shot.place == place
                                && shot.density == density
                                && shot.size == ShotSize::WIDE
                        })
                        .collect();
                    assert!(!shown.is_empty(), "{place:?} in {density:?}");
                    let ready = shown[0].ready("Bardo", None, 0, BarsSeen::default(), None);
                    assert_eq!(ready.density, density.code());
                    assert_eq!(
                        ready.place.ends_with(density.code()),
                        density != Density::default(),
                        "only another density is in the name"
                    );
                }
            }
        }
        // Everywhere else the walk keeps the comfortable density.
        assert!(
            Shot::plan()
                .iter()
                .filter(|shot| !DENSITY_PLACES.contains(&shot.place))
                .all(|shot| shot.density == Density::default())
        );
    }

    /// The screenshot check tells themes apart by their window ground.
    #[test]
    fn every_theme_has_its_own_window_ground() {
        let grounds: std::collections::HashSet<_> = UiTheme::ALL
            .into_iter()
            .map(|theme| palette(theme).app)
            .collect();
        assert_eq!(grounds.len(), UiTheme::ALL.len());
    }

    /// Issue #405: a style that tints its ground with the accent shows
    /// the Overview and the Scenes stage under every color, on the light
    /// and the dark theme a new profile has; no other style does.
    #[test]
    fn a_style_of_tinted_cards_is_shown_in_every_accent() {
        assert_eq!(accent_themes(), [UiTheme::Paper, UiTheme::Graphite]);
        let chosen = |style: UiStyle| -> Vec<Shot> {
            Shot::plan_of(style)
                .into_iter()
                .filter(|shot| shot.accent != Accent::Automatic)
                .collect()
        };
        assert!(chosen(UiStyle::Bancada).is_empty());
        let shots = chosen(UiStyle::Palco);
        assert_eq!(
            shots.len(),
            accent_themes().len() * ProjectColor::ALL.len() * ACCENT_PLACES.len()
        );
        for theme in accent_themes() {
            for color in ProjectColor::ALL {
                for place in ACCENT_PLACES {
                    let shot = shots
                        .iter()
                        .find(|shot| {
                            shot.theme == theme
                                && shot.accent == Accent::Color(color)
                                && shot.place == place
                        })
                        .unwrap_or_else(|| panic!("{theme} {} {place:?}", color.code()));
                    assert!(shot.name().ends_with(&format!("-accent-{}", color.code())));
                    // The shot's ground is the one that color tints,
                    // whatever project is open.
                    let ready = shot.ready(
                        "Bardo",
                        None,
                        0,
                        BarsSeen::default(),
                        Some(ProjectColor::Rose),
                    );
                    assert_eq!(ready.accent, color.code());
                    let ground = crate::resolve(
                        UiStyle::Palco,
                        theme,
                        Accent::Color(color),
                        Density::default(),
                    )
                    .levels
                    .ground;
                    assert_eq!(ready.grounds[0], format!("#{:06X}", ground.0));
                }
            }
        }
    }

    /// The style's own accent may follow the open project: the ground a
    /// shot reports is the one under that project's color.
    #[test]
    fn a_ready_shot_s_ground_follows_the_open_project_where_the_style_does() {
        let shot = |style| Shot {
            style,
            theme: UiTheme::Paper,
            language: UiLanguage::EnUs,
            size: ShotSize::WIDE,
            place: ShowcasePlace::Guide,
            scenes: ScenesView::Style,
            density: Density::default(),
            accent: Accent::Automatic,
            interface: InterfaceSize::default(),
        };
        let ground = |style, project| {
            shot(style)
                .ready("Bardo", None, 0, BarsSeen::default(), project)
                .grounds[0]
                .clone()
        };
        let paper = format!("#{:06X}", palette(UiTheme::Paper).app.0);
        assert_eq!(ground(UiStyle::Bancada, Some(ProjectColor::Teal)), paper);
        assert_ne!(ground(UiStyle::Palco, Some(ProjectColor::Teal)), paper);
        assert_ne!(
            ground(UiStyle::Palco, Some(ProjectColor::Teal)),
            ground(UiStyle::Palco, Some(ProjectColor::Rose))
        );
    }
}
