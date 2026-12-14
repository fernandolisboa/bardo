//! The design sheets of the interface styles (#409): contact sheets of the
//! screens, put together from a showcase walk's screenshots and kept under
//! `docs/design/styles/`.
//!
//! Each interface style has a sheet of every place in the light and in the
//! dark theme a new profile has, in each language, and a sheet of a few
//! places across every theme. [`Sheet::all`] says which screenshot goes
//! where; `bardo --showcase <folder> --sheets` walks just those
//! ([`Sheet::shots_of`]) and `bardo-e2e sheets <folder> <out>` lays them
//! out. Nothing counts the styles, places or themes: a new one adds its
//! sheets or cells.

use bardo_domain::{
    Accent, Density, InterfaceSize, ScenesView, ThemeMode, UiLanguage, UiStyle, UiTheme,
};

use crate::showcase::{Shot, ShotSize, ShowcasePlace, accent_themes};
use crate::{Destination, GuidePlace, Stage};

/// The places the sheet of every theme shows, one pair of rows each (the
/// light themes, then the dark ones): a table of scenes with pictures,
/// a page of figures and the panel of every appearance choice.
pub const SHEET_THEMED_PLACES: [ShowcasePlace; 3] = [
    ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes)),
    ShowcasePlace::Place(GuidePlace::Screen(Destination::Costs)),
    ShowcasePlace::AppearancePanel,
];

/// The columns of a sheet of places.
const PLACE_COLUMNS: usize = 6;

/// One contact sheet: screenshots in rows of `columns`, read left to
/// right; an empty cell is left blank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub style: UiStyle,
    /// Its path under `docs/design/styles/`, with its extension:
    /// `bancada/screens-pt-paper.jpg`.
    pub file: String,
    pub columns: usize,
    pub cells: Vec<Option<Shot>>,
}

impl Sheet {
    /// Every sheet, style by style.
    pub fn all() -> Vec<Sheet> {
        UiStyle::ALL
            .iter()
            .flat_map(|style| Sheet::of(*style))
            .collect()
    }

    /// The sheets of one style: every place in the light and the dark
    /// theme a new profile has, in each language; then
    /// [`SHEET_THEMED_PLACES`] in every theme.
    pub fn of(style: UiStyle) -> Vec<Sheet> {
        let mut sheets = Vec::new();
        for theme in accent_themes() {
            for language in UiLanguage::ALL {
                let cells = ShowcasePlace::all()
                    .into_iter()
                    .map(|place| Some(shot(style, theme, language, place)))
                    .collect();
                sheets.push(Sheet {
                    style,
                    file: format!(
                        "{}/screens-{}-{}.jpg",
                        style.code(),
                        language_code(language),
                        theme.code()
                    ),
                    columns: PLACE_COLUMNS,
                    cells,
                });
            }
        }
        let by_mode = |mode| {
            UiTheme::ALL
                .iter()
                .copied()
                .filter(move |theme| theme.mode() == mode)
                .collect::<Vec<_>>()
        };
        let rows = [by_mode(ThemeMode::Light), by_mode(ThemeMode::Dark)];
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut cells = Vec::new();
        for place in SHEET_THEMED_PLACES {
            for themes in &rows {
                for column in 0..columns {
                    cells.push(
                        themes
                            .get(column)
                            .map(|theme| shot(style, *theme, UiLanguage::EnUs, place)),
                    );
                }
            }
        }
        sheets.push(Sheet {
            style,
            file: format!("{}/every-theme.jpg", style.code()),
            columns,
            cells,
        });
        sheets
    }

    /// The shots the sheets of `style` need, each once, in sheet order:
    /// what the walk shows when it is asked for the sheets.
    pub fn shots_of(style: UiStyle) -> Vec<Shot> {
        let mut seen = std::collections::HashSet::new();
        Sheet::of(style)
            .into_iter()
            .flat_map(|sheet| sheet.cells)
            .flatten()
            .filter(|shot| seen.insert(*shot))
            .collect()
    }

    /// The rows the sheet takes.
    pub fn rows(&self) -> usize {
        self.cells.len().div_ceil(self.columns.max(1))
    }
}

/// A place as a style shows it by itself, at 100% in the wide window.
fn shot(style: UiStyle, theme: UiTheme, language: UiLanguage, place: ShowcasePlace) -> Shot {
    Shot {
        style,
        theme,
        language,
        size: ShotSize::WIDE,
        place,
        scenes: ScenesView::Style,
        density: Density::default(),
        accent: Accent::Automatic,
        interface: InterfaceSize::default(),
    }
}

/// The language as a sheet's file names it: `pt`, `en`.
fn language_code(language: UiLanguage) -> &'static str {
    language.tag().split('-').next().unwrap_or("xx")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_has_its_place_sheets_in_both_themes_and_languages_and_one_of_every_theme() {
        let sheets = Sheet::all();
        for style in UiStyle::ALL {
            let own: Vec<_> = sheets.iter().filter(|s| s.style == *style).collect();
            assert_eq!(
                own.len(),
                accent_themes().len() * UiLanguage::ALL.len() + 1,
                "{style:?}"
            );
            for theme in accent_themes() {
                for language in UiLanguage::ALL {
                    let sheet = own
                        .iter()
                        .find(|s| {
                            s.cells
                                .iter()
                                .flatten()
                                .all(|c| c.theme == theme && c.language == language)
                        })
                        .unwrap_or_else(|| panic!("{style:?} {theme:?} {language:?}"));
                    let places: Vec<_> = sheet.cells.iter().flatten().map(|c| c.place).collect();
                    assert_eq!(places, ShowcasePlace::all(), "every place, in order");
                }
            }
            let themed = own
                .iter()
                .find(|s| s.file.ends_with("every-theme.jpg"))
                .expect("a sheet of every theme");
            for theme in UiTheme::ALL {
                for place in SHEET_THEMED_PLACES {
                    assert!(
                        themed
                            .cells
                            .iter()
                            .flatten()
                            .any(|c| c.theme == theme && c.place == place),
                        "{style:?} {theme:?} {place:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_sheet_of_every_theme_puts_light_themes_over_dark_ones() {
        let sheet = Sheet::of(UiStyle::Bancada).pop().expect("a sheet");
        for (row, cells) in sheet.cells.chunks(sheet.columns).enumerate() {
            let mode = if row % 2 == 0 {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            for cell in cells.iter().flatten() {
                assert_eq!(cell.theme.mode(), mode, "row {row}");
            }
            let place = SHEET_THEMED_PLACES[row / 2];
            assert!(
                cells.iter().flatten().all(|c| c.place == place),
                "row {row}"
            );
        }
        assert_eq!(sheet.rows(), SHEET_THEMED_PLACES.len() * 2);
    }

    #[test]
    fn file_names_are_unique_and_under_the_style_s_folder() {
        let sheets = Sheet::all();
        let mut files = std::collections::HashSet::new();
        for sheet in &sheets {
            assert!(files.insert(sheet.file.clone()), "{}", sheet.file);
            assert!(
                sheet.file.starts_with(&format!("{}/", sheet.style.code())),
                "{}",
                sheet.file
            );
            assert!(
                sheet
                    .file
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-/.".contains(c)),
                "{}",
                sheet.file
            );
        }
    }

    #[test]
    fn the_walk_for_the_sheets_shows_each_cell_once_and_nothing_else() {
        for style in UiStyle::ALL {
            let shots = Sheet::shots_of(*style);
            let unique: std::collections::HashSet<_> = shots.iter().collect();
            assert_eq!(unique.len(), shots.len(), "{style:?}");
            for sheet in Sheet::of(*style) {
                for cell in sheet.cells.iter().flatten() {
                    assert!(shots.contains(cell), "{}", cell.name());
                }
            }
            assert!(shots.iter().all(|s| s.style == *style));
        }
    }

    #[test]
    fn every_cell_is_a_shot_the_look_job_takes_too_but_the_dark_theme_s_own() {
        // The look job checks each style in its light theme on every
        // place and every theme on the themed places: the sheets show
        // nothing it does not walk but the dark theme's other places and
        // its Portuguese.
        let plan = Shot::plan();
        let dark = accent_themes()[1];
        for sheet in Sheet::all() {
            for cell in sheet.cells.iter().flatten() {
                let themed =
                    SHEET_THEMED_PLACES.contains(&cell.place) && cell.language == UiLanguage::EnUs;
                if cell.theme == dark && !themed {
                    continue;
                }
                assert!(plan.contains(cell), "{}", cell.name());
            }
        }
    }
}
