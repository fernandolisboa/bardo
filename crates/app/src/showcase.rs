//! The look job's walk through Bardo's screens (issue #166): every place in
//! every interface style and both languages, the ten themes on a few busy
//! places, the scenes in each of their views, and every place again in
//! the narrowest window. A build of `bardo-ui`
//! with its `showcase` feature shows the shots one after another; the
//! job's script takes each screenshot and checks it against what the shot
//! expects. Nothing here runs in a build a user gets.

use bardo_domain::{
    Density, ScenesForm, ScenesView, ThemeMode, UiLanguage, UiStyle, UiTheme, UiThemePreference,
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
}

impl ShowcasePlace {
    /// Every place: the screens, the stages and the Settings tabs in the
    /// guide's order, then the Guide screen, the Ask panel and the
    /// Appearance panel. The Videos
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
/// cards, charts, inputs and the timeline, and the Ask panel and the
/// Appearance panel, overlays over a screen.
pub const THEMED_PLACES: [ShowcasePlace; 6] = [
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Render)),
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Edit)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Costs)),
    ShowcasePlace::Place(GuidePlace::Settings(SettingsTab::Appearance)),
    ShowcasePlace::AskPanel,
    ShowcasePlace::AppearancePanel,
];

impl Shot {
    /// The shots in the order they are shown, each once, style by style
    /// (the look job may run one style at a time): every place in both
    /// languages; the scenes in every view the style does not show by
    /// itself; every theme on [`THEMED_PLACES`]; [`DENSITY_PLACES`] in
    /// every other density; every place at the narrowest size, in
    /// Portuguese, whose words run longest. Nothing counts the styles, the
    /// views or the densities: a new one adds its shots.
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
        let mut seen = std::collections::HashSet::new();
        shots.retain(|shot| seen.insert(*shot));
        shots
    }

    /// The place as files and checks name it: the place's code, the
    /// scenes view when the shot picks one (`projects-scenes-table`) and
    /// the density when it is not the comfortable one (`costs-compact`).
    pub fn place_code(&self) -> String {
        let place = match self.scenes {
            ScenesView::Style => self.place.code(),
            view => format!("{}-{}", self.place.code(), view.code()),
        };
        if self.density == Density::default() {
            place
        } else {
            format!("{place}-{}", self.density.code())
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
    ) -> ShotReady {
        // What the style gives the navigation in a window this wide, and
        // its bars.
        let resolved = crate::resolve(
            self.style,
            self.theme,
            bardo_domain::Accent::Automatic,
            self.density,
        );
        let (columns, bars) = (resolved.columns, resolved.bars);
        let navigation_style = if crate::WindowClass::of(self.size.width as f32).navigation_whole()
        {
            columns.navigation
        } else {
            columns.rail
        };
        // The editor keeps its own darker grounds in every theme.
        let grounds = if self.place == ShowcasePlace::Place(GuidePlace::Stage(Stage::Edit)) {
            let colors = EditorPalette::for_theme(self.theme);
            [colors.app, colors.panel, colors.raised, colors.hairline]
        } else {
            let colors = palette(self.theme);
            [colors.app, colors.surface, colors.raised, colors.sunken]
        };
        ShotReady {
            name: self.name(),
            style: self.style.code(),
            theme: self.theme.code(),
            language: self.language.tag(),
            place: self.place_code(),
            density: self.density.code(),
            width: self.size.width,
            height: self.size.height,
            title: title.to_owned(),
            grounds: grounds.map(|color| format!("#{:06X}", color.0)).to_vec(),
            primary: primary.map(Lead::code),
            also_asked,
            navigation: seen.navigation.round() as u32,
            navigation_style: navigation_style.round() as u32,
            header: seen.header.map(|span| Bar::seen(span, bars.header)),
            strip: seen.strip.map(|span| Bar::seen(span, bars.strip)),
            collection: seen.collection.map(|top| top.round() as u32),
            notices: seen.notices.round() as u32,
            start: seen.start.map(|start| start.round() as u32),
            header_title: seen.title.map(|(shown, needs)| HeaderTitle {
                shown: shown.round() as u32,
                needs: needs.round() as u32,
            }),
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
    /// ...and where it starts once no notice is over it: under the last
    /// of the bars. `None` on a screen whose toolbar is not a bar.
    pub start: Option<u32>,
    /// The header's title: the width it was given and the width it
    /// needs whole. It may be shortened, never under 160 px.
    pub header_title: Option<HeaderTitle>,
}

/// A header's title on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct HeaderTitle {
    pub shown: u32,
    pub needs: u32,
}

/// What the window reports of its bars once a shot is on screen, in px
/// at 100% interface size: the navigation's width, the header's and the
/// stage strip's top and height, where the collection starts, how tall
/// the notices over it show and where it starts with no notice.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BarsSeen {
    pub navigation: f32,
    pub header: Option<(f32, f32)>,
    pub strip: Option<(f32, f32)>,
    pub collection: Option<f32>,
    pub notices: f32,
    pub start: Option<f32>,
    /// The width the header's title was given, and the one it needs.
    pub title: Option<(f32, f32)>,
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

    /// The form a shot draws the scenes in.
    fn form(shot: &Shot) -> ScenesForm {
        shot.scenes.form(shot.style)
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
                    form(shot),
                    shot.density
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
        };
        let seen = BarsSeen {
            navigation: 48.,
            header: Some((36., 48.4)),
            strip: Some((84., 44.)),
            collection: Some(172.6),
            notices: 0.,
            start: Some(168.4),
            title: Some((160.2, 312.)),
        };
        let ready = shot.ready("Bardo", Some(Lead::NextStep), 1, seen);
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
        assert_eq!(
            ready.header_title,
            Some(HeaderTitle {
                shown: 160,
                needs: 312
            })
        );
        assert_eq!(ready.name, "bancada-black-gold-pt-BR-640x600-guide");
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
        );
        assert_eq!((wide.header, wide.collection), (None, None));
        assert_eq!((wide.navigation, wide.navigation_style), (231, 204));
        assert_eq!((ready.primary, ready.also_asked), (Some("next-step"), 1));
        assert_eq!(ready.style, "bancada");
        assert_eq!(ready.place, "guide");
        assert_eq!(ready.title, "Bardo");
        let app = palette(UiTheme::BlackGold).app;
        assert_eq!(ready.grounds[0], format!("#{:06X}", app.0));
        assert_eq!(ready.grounds.len(), 4);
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
        };
        assert_eq!(
            shot.name(),
            "bancada-paper-en-US-1000x700-videos-scenes-table"
        );
        assert_eq!(
            shot.ready("Bardo", None, 0, BarsSeen::default()).place,
            "videos-scenes-table"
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
                    let ready = shown[0].ready("Bardo", None, 0, BarsSeen::default());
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
}
