//! The accents a profile can choose (CONTEXT.md, "Accent"): the project
//! colors as data, each with what a theme's own accent has (a fill, the
//! text on it, a text color for links, an edge) for light and for dark.
//! The tint of what is chosen is not data: it is the fill laid over each
//! theme's own panel. A color that does not stand apart under one theme
//! holds that theme's own variant of it, and none is ever hidden.

use std::collections::HashMap;
use std::sync::OnceLock;

use bardo_domain::{Accent, ProjectColor, ThemeFamily, ThemeMode, UiTheme};
use serde::Deserialize;

use super::{Palette, Rgb};

/// Every project color's values, keyed by `ProjectColor::code`.
const ACCENTS: &str = include_str!("../../data/accents.json");

/// One project color under one mode or theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct AccentColors {
    /// The primary action's fill, and a project's swatch.
    pub fill: Rgb,
    /// Text and icons on the fill.
    pub on: Rgb,
    /// Accent-colored text and links.
    pub text: Rgb,
    /// The edge of what is chosen and of an accent-filled button.
    pub edge: Rgb,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct ColorValues {
    light: AccentColors,
    dark: AccentColors,
    /// A theme's own variant, keyed by `UiTheme::code`, where the mode's
    /// values do not stand apart from that theme's warning or danger.
    #[serde(default)]
    themes: HashMap<String, AccentColors>,
}

/// How much of the fill shows in the tint of what is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
struct Tint {
    light: f64,
    dark: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Accents {
    tint: Tint,
    colors: HashMap<String, ColorValues>,
}

fn accents() -> &'static Accents {
    static VALUES: OnceLock<Accents> = OnceLock::new();
    VALUES.get_or_init(|| {
        serde_json::from_str(ACCENTS).expect("the embedded accents are valid (tested)")
    })
}

/// `color` as `theme` shows it: the theme's own variant where it has one,
/// its mode's values otherwise.
pub fn project_color(color: ProjectColor, theme: UiTheme) -> AccentColors {
    let values = &accents().colors[color.code()];
    values
        .themes
        .get(theme.code())
        .copied()
        .unwrap_or(match theme.mode() {
            ThemeMode::Light => values.light,
            ThemeMode::Dark => values.dark,
        })
}

/// What a style's *Automatic* accent is (docs/spec/interface-styles.md,
/// "Accent").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AutomaticAccent {
    /// The theme's own accent, untouched.
    Theme,
    /// The open project's color; the theme's own while none is open.
    Project,
}

/// The project color that takes the place of `theme`'s own accent, if
/// any. A terminal or high contrast theme brings its own accent, so none
/// does; the stored choice is kept for when a base theme shows again.
pub fn accent_shown(
    automatic: AutomaticAccent,
    theme: UiTheme,
    accent: Accent,
    project: Option<ProjectColor>,
) -> Option<ProjectColor> {
    if theme.family() != ThemeFamily::Base {
        return None;
    }
    match (accent, automatic) {
        (Accent::Color(color), _) => Some(color),
        (Accent::Project, _) | (Accent::Automatic, AutomaticAccent::Project) => project,
        (Accent::Automatic, AutomaticAccent::Theme) => None,
    }
}

/// `palette` with `color` as its accent: the fill, the text on it, the
/// link text and the edge are the color's, and the tint of what is chosen
/// is its fill over the theme's own panel. The focus ring stays the
/// theme's, whatever the accent.
pub fn with_accent(palette: &Palette, theme: UiTheme, color: ProjectColor) -> Palette {
    let colors = project_color(color, theme);
    let tint = match theme.mode() {
        ThemeMode::Light => accents().tint.light,
        ThemeMode::Dark => accents().tint.dark,
    };
    Palette {
        accent: colors.fill,
        on_accent: colors.on,
        accent_text: colors.text,
        accent_edge: colors.edge,
        selected: colors.fill.over(palette.surface, tint),
        ..palette.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::palette;
    use super::*;

    fn base_themes() -> impl Iterator<Item = UiTheme> {
        UiTheme::ALL
            .into_iter()
            .filter(|theme| theme.family() == ThemeFamily::Base)
    }

    /// CIE L*a*b* of an sRGB color (D65).
    fn lab(color: Rgb) -> [f64; 3] {
        let channel = |shift: u32| {
            let value = f64::from((color.0 >> shift) & 0xFF) / 255.;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (channel(16), channel(8), channel(0));
        let f = |t: f64| {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16. / 116.
            }
        };
        let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047);
        let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
        let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883);
        [116. * y - 16., 500. * (x - y), 200. * (y - z)]
    }

    /// How far apart two colors look (CIE76).
    fn apart(a: Rgb, b: Rgb) -> f64 {
        let (a, b) = (lab(a), lab(b));
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
    }

    /// The least distance between an accent and a warning or danger tone:
    /// what the base themes' own accents keep from their own warning.
    const APART: f64 = 11.5;

    #[test]
    fn every_project_color_has_its_values_and_no_other_is_embedded() {
        let values = accents();
        assert_eq!(values.colors.len(), ProjectColor::ALL.len());
        for color in ProjectColor::ALL {
            let entry = &values.colors[color.code()];
            for theme in entry.themes.keys() {
                let theme: UiTheme = theme.parse().expect("a variant names a theme");
                assert_eq!(theme.family(), ThemeFamily::Base, "{theme}");
            }
        }
        for tint in [values.tint.light, values.tint.dark] {
            assert!((0.08..=0.3).contains(&tint));
        }
    }

    /// The measure the test below holds every color to is one the themes'
    /// own accents meet.
    #[test]
    fn a_base_themes_own_accent_stands_apart_from_its_warning_and_danger() {
        for theme in base_themes() {
            let p = palette(theme);
            assert!(apart(p.accent, p.warning_fill) >= APART, "{theme}");
            assert!(apart(p.accent_text, p.warning) >= APART, "{theme}");
            assert!(apart(p.accent, p.danger) >= APART, "{theme}");
            assert!(apart(p.accent_text, p.danger) >= APART, "{theme}");
        }
    }

    /// Issue #404: every base theme with every accent, light and dark,
    /// meets the pairs a theme's own accent is tested for, and the accent
    /// stands apart from that theme's warning and danger tones.
    #[test]
    fn every_base_theme_meets_contrast_with_every_accent() {
        for theme in base_themes() {
            for color in ProjectColor::ALL {
                let p = with_accent(palette(theme), theme, color);
                let name = format!("{theme} with {}", color.code());
                let check = |what: &str, fg: Rgb, bg: Rgb, minimum: f64| {
                    let ratio = fg.contrast(bg);
                    assert!(
                        ratio >= minimum,
                        "{name}: {what} is {ratio:.2}:1, needs {minimum}:1"
                    );
                };
                check("ink on the fill", p.on_accent, p.accent, 4.5);
                for (ground_name, ground) in [
                    ("surface", p.surface),
                    ("app", p.app),
                    ("sunken", p.sunken),
                    ("raised", p.raised),
                    ("overlay", p.overlay),
                    ("selected", p.selected),
                ] {
                    check(
                        &format!("accent text on {ground_name}"),
                        p.accent_text,
                        ground,
                        4.5,
                    );
                }
                check("text on selected", p.text, p.selected, 4.5);
                check("text2 on selected", p.text2, p.selected, 4.5);
                // The focus ring keeps the theme's color and is still told
                // from a chosen row.
                assert_eq!(p.focus, palette(theme).focus, "{name}");
                check("focus ring on selected", p.focus, p.selected, 3.0);
                // The edge of what is chosen shows on every level.
                for (ground_name, ground) in
                    [("surface", p.surface), ("app", p.app), ("raised", p.raised)]
                {
                    check(
                        &format!("edge on {ground_name}"),
                        p.accent_edge,
                        ground,
                        3.0,
                    );
                }
                // A chosen row is told from the panel it lies on.
                assert_ne!(p.selected, p.surface, "{name}");
                assert_ne!(p.selected, p.hover, "{name}");
                for (what, a, b) in [
                    ("fill and warning bar", p.accent, p.warning_fill),
                    ("fill and danger", p.accent, p.danger),
                    ("accent text and warning", p.accent_text, p.warning),
                    ("accent text and danger", p.accent_text, p.danger),
                ] {
                    let distance = apart(a, b);
                    assert!(
                        distance >= APART,
                        "{name}: {what} are {distance:.1} apart, need {APART}"
                    );
                }
                for tint in [p.warning_bg, p.danger_bg, p.info_bg, p.success_bg] {
                    assert_ne!(p.selected, tint, "{name}");
                }
            }
        }
    }

    #[test]
    fn the_colors_stay_told_apart_under_every_base_theme() {
        for theme in base_themes() {
            for (i, a) in ProjectColor::ALL.into_iter().enumerate() {
                for b in ProjectColor::ALL.into_iter().skip(i + 1) {
                    let distance =
                        apart(project_color(a, theme).fill, project_color(b, theme).fill);
                    assert!(
                        distance >= APART,
                        "{theme}: {} and {} are {distance:.1} apart",
                        a.code(),
                        b.code()
                    );
                }
            }
        }
    }

    #[test]
    fn a_theme_that_brings_its_accent_shows_no_other() {
        let project = Some(ProjectColor::Teal);
        for theme in UiTheme::ALL {
            for accent in Accent::all() {
                for automatic in [AutomaticAccent::Theme, AutomaticAccent::Project] {
                    let shown = accent_shown(automatic, theme, accent, project);
                    if theme.family() != ThemeFamily::Base {
                        assert_eq!(shown, None, "{theme} {accent}");
                    }
                }
            }
        }
    }

    #[test]
    fn automatic_is_the_style_s_and_the_project_s_needs_one_open() {
        let theme = UiTheme::Paper;
        let teal = Some(ProjectColor::Teal);
        let shown = |automatic, accent, project| accent_shown(automatic, theme, accent, project);
        assert_eq!(shown(AutomaticAccent::Theme, Accent::Automatic, teal), None);
        assert_eq!(
            shown(AutomaticAccent::Project, Accent::Automatic, teal),
            teal
        );
        assert_eq!(
            shown(AutomaticAccent::Project, Accent::Automatic, None),
            None
        );
        assert_eq!(shown(AutomaticAccent::Theme, Accent::Project, teal), teal);
        assert_eq!(shown(AutomaticAccent::Theme, Accent::Project, None), None);
        let rose = Accent::Color(ProjectColor::Rose);
        assert_eq!(
            shown(AutomaticAccent::Theme, rose, teal),
            Some(ProjectColor::Rose)
        );
    }
}
