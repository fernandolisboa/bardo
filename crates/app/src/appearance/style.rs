//! An interface style's values (CONTEXT.md, "Interface style") and the
//! one function that resolves *style × theme × accent × density* into what
//! the interface paints with. Plain data, so every rule between a style and
//! a theme is tested without a window. Nothing here counts the styles: a
//! new one is an entry of `styles.json` (docs/spec/interface-styles.md,
//! "Growing").

use std::collections::HashMap;
use std::sync::OnceLock;

use bardo_domain::{Accent, Density, ProjectColor, ThemeFamily, ThemeMode, UiStyle, UiTheme};
use serde::Deserialize;

use super::accent::{AutomaticAccent, accent_shown, with_accent};
use super::{Palette, Rgb, UiFont, palette};

/// Every style's values, keyed by `UiStyle::code`.
const STYLES: &str = include_str!("../../data/styles.json");

/// The window's rem at 100% interface size, in px. The same in every
/// style: a style's sizes are px at 100%, applied in rem units (the value
/// over this), so they follow the interface size by themselves.
pub const REM: f32 = 16.;

/// No text is drawn smaller than this, in px.
pub const SMALLEST_TEXT: f32 = 11.;

/// What a terminal theme holds a style's title and display to, in px: a
/// monospace family runs wide.
const TERMINAL_TITLE: f32 = 20.;
const TERMINAL_DISPLAY: f32 = 24.;

/// A named text role of the type scale (CONTEXT.md, "Type scale").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// Column heads, labels, counters, times, secondary lines.
    Caption,
    /// Everything else.
    Body,
    /// Titles of rows, cards, sections and the inspector.
    Heading,
    /// The screen's title.
    Title,
    /// A featured title or figure.
    Display,
}

impl TextRole {
    /// Every role, from the smallest.
    pub const ALL: [TextRole; 5] = [
        TextRole::Caption,
        TextRole::Body,
        TextRole::Heading,
        TextRole::Title,
        TextRole::Display,
    ];
}

/// The size of each text role, in px at 100% interface size.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct TypeScale {
    pub caption: f32,
    pub body: f32,
    pub heading: f32,
    pub title: f32,
    pub display: f32,
}

impl TypeScale {
    /// `role`'s size, in px at 100% interface size.
    pub fn size(&self, role: TextRole) -> f32 {
        match role {
            TextRole::Caption => self.caption,
            TextRole::Body => self.body,
            TextRole::Heading => self.heading,
            TextRole::Title => self.title,
            TextRole::Display => self.display,
        }
    }

    fn map(self, each: impl Fn(TextRole, f32) -> f32) -> TypeScale {
        TypeScale {
            caption: each(TextRole::Caption, self.caption),
            body: each(TextRole::Body, self.body),
            heading: each(TextRole::Heading, self.heading),
            title: each(TextRole::Title, self.title),
            display: each(TextRole::Display, self.display),
        }
    }
}

/// What a density sets (CONTEXT.md, "Density"), in px at 100% interface
/// size. Never a text size.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Sizes {
    /// The height of a button, an input and a select.
    pub control: f32,
    /// A control's padding on each side.
    pub control_pad: f32,
    /// The height of a row of a list or a table.
    pub row: f32,
    /// The height of a row that carries a miniature.
    pub row_miniature: f32,
    /// A panel's padding, and the gap between what it holds.
    pub panel: f32,
}

/// The widths a style gives the columns around a screen (CONTEXT.md,
/// "Window class"), in px at 100% interface size: one each per style, the
/// same on every screen.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Columns {
    /// The navigation, whole.
    pub navigation: f32,
    /// The navigation collapsed to a rail of icons.
    pub rail: f32,
    /// The inspector in a wide window.
    pub inspector: f32,
    /// The inspector in a narrower window, beside the collection or over
    /// it.
    pub inspector_narrow: f32,
    /// The aside, while it stands beside the content.
    pub aside: f32,
}

/// The heights a style gives the bars over a screen (CONTEXT.md, "Screen
/// header"), in px at 100% interface size: each is one line, and nothing
/// in it wraps.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Bars {
    /// A screen's header.
    pub header: f32,
    /// The tab row of a place with tabs.
    pub tabs: f32,
    /// A video's stage strip.
    pub strip: f32,
    /// The toolbar over a collection, where an arrangement gives it a row
    /// of its own.
    pub toolbar: f32,
}

/// The slots a style gives a video's miniature in a list of videos
/// (docs/spec/interface-styles.md, *Miniatures*), in px at 100% interface
/// size. A slot is 16:9 whatever the video's shape: an upright picture
/// sits whole and centered in it.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct MiniatureSlots {
    /// The height of the featured video's slot, on the Overview.
    pub featured: f32,
    /// The room a row leaves above and under its miniature: the slot's
    /// height is the density's row with a miniature less twice this.
    pub inset: f32,
    /// The height of a scene's picture in the gallery, upright (9:16) and
    /// wide (16:9). A picture shown for review: it keeps its px at every
    /// interface size.
    pub gallery_upright: f32,
    pub gallery_wide: f32,
}

impl MiniatureSlots {
    /// The width of a slot `height` high.
    pub fn width(height: f32) -> f32 {
        (height * 16. / 9.).round()
    }

    /// The width of a slot `height` high in the video's shape, where
    /// scenes are reviewed: 9:16 when `upright`, 16:9 otherwise.
    pub fn shaped(height: f32, upright: bool) -> f32 {
        if upright {
            (height * 9. / 16.).round()
        } else {
            Self::width(height)
        }
    }

    /// The height of a scene's picture in the gallery.
    pub fn gallery(&self, upright: bool) -> f32 {
        if upright {
            self.gallery_upright
        } else {
            self.gallery_wide
        }
    }

    /// The height of the slot in a row `row` high (the density's row
    /// with a miniature).
    pub fn in_row(&self, row: f32) -> f32 {
        row - 2. * self.inset
    }
}

impl Columns {
    /// The inspector's width in a window of `class`.
    pub fn inspector_in(&self, class: WindowClass) -> f32 {
        match class {
            WindowClass::Wide => self.inspector,
            WindowClass::Medium | WindowClass::Narrow => self.inspector_narrow,
        }
    }
}

/// How much room a window gives the screens
/// (docs/spec/interface-styles.md, "Narrower windows"): what yields is the
/// same in every style, the widths are each style's ([`Columns`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WindowClass {
    /// Under 960 wide: the navigation collapses, the jobs line leaves the
    /// title bar for the navigation's Jobs entry, and the inspector lies
    /// over the collection.
    Narrow,
    /// Under 1200 wide: the aside goes under the content and the
    /// inspector narrows.
    Medium,
    /// From 1200 wide: every column at its full width.
    Wide,
}

impl WindowClass {
    /// The narrowest wide window, in px at 100% interface size.
    pub const WIDE_FROM: f32 = 1200.;
    /// The narrowest window with the whole navigation.
    pub const MEDIUM_FROM: f32 = 960.;

    /// The class of a window `width` wide, in px at 100% interface size.
    pub fn of(width: f32) -> Self {
        if width >= Self::WIDE_FROM {
            WindowClass::Wide
        } else if width >= Self::MEDIUM_FROM {
            WindowClass::Medium
        } else {
            WindowClass::Narrow
        }
    }

    /// Whether the navigation shows whole (a rail of icons otherwise),
    /// and the title bar carries the jobs line.
    pub fn navigation_whole(self) -> bool {
        self != WindowClass::Narrow
    }

    /// Whether the aside stands beside the content (under it otherwise).
    pub fn aside_beside(self) -> bool {
        self == WindowClass::Wide
    }

    /// Whether the inspector lies over the collection's right side
    /// (beside it otherwise).
    pub fn inspector_over(self) -> bool {
        self == WindowClass::Narrow
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
struct Corners {
    control: f32,
    panel: f32,
}

/// How a style tells the surface levels apart (CONTEXT.md, "Surface
/// level").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceManner {
    /// A tone per level and a hairline between two things of the same
    /// level; a shadow under overlays only.
    ToneAndHairlines,
}

/// One layer of a shadow: black at `alpha`, straight down by `y`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ShadowLayer {
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    /// 0 (none) to 1 (black).
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct OverlayShadow {
    light: Vec<ShadowLayer>,
    dark: Vec<ShadowLayer>,
}

/// One interface style's values, as `styles.json` holds them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct StyleValues {
    /// The family of every text.
    family: String,
    /// The family of figures in columns (prices, times, counts).
    figures: String,
    #[serde(rename = "type")]
    text: TypeScale,
    /// Keyed by `Density::code`.
    density: HashMap<String, Sizes>,
    corners: Corners,
    columns: Columns,
    bars: Bars,
    miniatures: MiniatureSlots,
    /// The width of hairlines and outlines.
    outline: f32,
    /// What the *Automatic* accent is in this style.
    automatic_accent: AutomaticAccent,
    levels: SurfaceManner,
    overlay_shadow: OverlayShadow,
}

fn values(style: UiStyle) -> &'static StyleValues {
    static VALUES: OnceLock<HashMap<String, StyleValues>> = OnceLock::new();
    let values = VALUES.get_or_init(|| {
        serde_json::from_str(STYLES).expect("the embedded styles are valid (tested)")
    });
    &values[style.code()]
}

/// The four surface levels (CONTEXT.md, "Surface level"), each one step
/// above the one before. A well or a field is not a level: it is the
/// theme's sunken tone, inside any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Levels {
    /// The window.
    pub ground: Rgb,
    pub panel: Rgb,
    /// A card, a chosen segment.
    pub raised: Rgb,
    /// Menus, popovers, dialogs.
    pub overlay: Rgb,
}

impl Levels {
    /// The levels, from the window up.
    pub fn all(&self) -> [Rgb; 4] {
        [self.ground, self.panel, self.raised, self.overlay]
    }
}

/// What the interface paints with: a style's shapes and sizes under one
/// theme, accent and density.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    /// The theme's colors, under the accent on screen: the theme's own, or
    /// a project color in its place.
    pub colors: Palette,
    /// The project color that took the place of the theme's accent, if
    /// one did.
    pub accent: Option<ProjectColor>,
    pub levels: Levels,
    /// The family of every text.
    pub family: UiFont,
    /// The family of figures in columns.
    pub figures: UiFont,
    /// The text roles, in px at 100% interface size.
    pub text: TypeScale,
    /// The window's rem, in px.
    pub rem: f32,
    /// Heights and paddings, in px at 100% interface size.
    pub sizes: Sizes,
    /// The widths of the columns around a screen, in px at 100% interface
    /// size. A density never moves them.
    pub columns: Columns,
    /// The heights of the bars over a screen, in px at 100% interface
    /// size. A density never moves them.
    pub bars: Bars,
    /// The slots of a video's miniature in a list of videos.
    pub miniatures: MiniatureSlots,
    /// Corner radius of controls and wells, in px.
    pub radius: f32,
    /// Corner radius of panels and cards, in px.
    pub radius_panel: f32,
    /// Width of hairlines and outlines, in px.
    pub outline: f32,
    pub manner: SurfaceManner,
    /// The shadow under an overlay, outermost layer first. Empty where an
    /// outline stands in for it: terminal and high contrast themes.
    pub overlay_shadow: Vec<ShadowLayer>,
}

impl Resolved {
    /// `px` at 100% interface size, in rem units: how every size of a
    /// style and every text role is applied.
    pub fn rems(&self, px: f32) -> f32 {
        px / REM
    }

    /// `role`'s size in rem units.
    pub fn text_rems(&self, role: TextRole) -> f32 {
        self.rems(self.text.size(role))
    }
}

/// Resolves what the interface paints with.
///
/// - A base theme is colors alone: corners, the outline's width and the
///   families are the style's.
/// - A terminal theme stays a whole theme in every style: square corners,
///   its own family for text and figures, frames in place of shadows, and
///   the style's title and display held to 20 and 24 px.
/// - A high contrast theme keeps its corners, its thicker outlines and its
///   font, and draws an outline where a style draws a shadow.
/// - A density moves heights and paddings, never a text size.
/// - An accent moves the accent's colors and the tint of what is chosen,
///   never a level, a status tone or the focus ring.
///
/// The theme's family says which of these apply, never one of its values.
pub fn resolve(style: UiStyle, theme: UiTheme, accent: Accent, density: Density) -> Resolved {
    resolve_in(style, theme, accent, None, density)
}

/// [`resolve`] with the open project's color, which the accent takes when
/// the choice (or the style's *Automatic*) is the project's.
///
/// - The accent applies under a base theme. A terminal or high contrast
///   theme brings its own and keeps it.
/// - The focus ring keeps the theme's color under every accent.
pub fn resolve_in(
    style: UiStyle,
    theme: UiTheme,
    accent: Accent,
    project: Option<ProjectColor>,
    density: Density,
) -> Resolved {
    let values = values(style);
    let family = theme.family();
    let accent = accent_shown(values.automatic_accent, theme, accent, project);
    let colors = match accent {
        Some(color) => with_accent(palette(theme), theme, color),
        None => palette(theme).clone(),
    };
    let text = values.text.map(|role, size| {
        let size = match (family, role) {
            (ThemeFamily::Terminal, TextRole::Title) => size.min(TERMINAL_TITLE),
            (ThemeFamily::Terminal, TextRole::Display) => size.min(TERMINAL_DISPLAY),
            _ => size,
        };
        size.max(SMALLEST_TEXT)
    });
    let own_font = colors.font.clone();
    let figures = match &own_font {
        // A theme's own family draws its figures too.
        Some(font) => font.clone(),
        None => UiFont::Embedded(values.figures.clone()),
    };
    let radius = colors.radius.map(f32::from);
    let overlay_shadow = match (family, theme.mode()) {
        (ThemeFamily::Terminal | ThemeFamily::HighContrast, _) => Vec::new(),
        (ThemeFamily::Base, ThemeMode::Light) => values.overlay_shadow.light.clone(),
        (ThemeFamily::Base, ThemeMode::Dark) => values.overlay_shadow.dark.clone(),
    };
    Resolved {
        levels: Levels {
            ground: colors.app,
            panel: colors.surface,
            raised: colors.raised,
            overlay: colors.overlay,
        },
        accent,
        family: own_font.unwrap_or_else(|| UiFont::Embedded(values.family.clone())),
        figures,
        text,
        rem: REM,
        sizes: values.density[density.code()],
        columns: values.columns,
        bars: values.bars,
        miniatures: values.miniatures,
        radius: radius.unwrap_or(values.corners.control),
        // A theme's own corners round its panels as it always did: a
        // little more than its controls, and square stays square.
        radius_panel: match radius {
            Some(radius) if radius > 0. => radius + 2.,
            Some(_) => 0.,
            None => values.corners.panel,
        },
        outline: colors.border_width.map_or(values.outline, f32::from),
        manner: values.levels,
        overlay_shadow,
        colors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_look() -> impl Iterator<Item = (UiStyle, UiTheme, Density)> {
        UiStyle::ALL.iter().flat_map(|&style| {
            UiTheme::ALL.into_iter().flat_map(move |theme| {
                Density::ALL
                    .into_iter()
                    .map(move |density| (style, theme, density))
            })
        })
    }

    fn of_family(family: ThemeFamily) -> impl Iterator<Item = UiTheme> {
        UiTheme::ALL
            .into_iter()
            .filter(move |theme| theme.family() == family)
    }

    #[test]
    fn every_style_has_its_values_for_every_density() {
        let embedded: HashMap<String, StyleValues> = serde_json::from_str(STYLES).unwrap();
        assert_eq!(embedded.len(), UiStyle::ALL.len());
        for &style in UiStyle::ALL {
            let values = values(style);
            assert_eq!(values.density.len(), Density::ALL.len(), "{style}");
            for density in Density::ALL {
                assert!(
                    values.density.contains_key(density.code()),
                    "{style} {density}"
                );
            }
            for layer in values
                .overlay_shadow
                .light
                .iter()
                .chain(&values.overlay_shadow.dark)
            {
                assert!((0.0..=1.0).contains(&layer.alpha), "{style}");
                assert!(layer.blur >= 0., "{style}");
            }
            assert!(!values.overlay_shadow.light.is_empty(), "{style}");
            assert!(!values.overlay_shadow.dark.is_empty(), "{style}");
        }
    }

    #[test]
    fn bancada_is_the_spec_table() {
        let at = |density| resolve(UiStyle::Bancada, UiTheme::Paper, Accent::Automatic, density);
        let heights = Density::ALL.map(|density| at(density).sizes.control);
        assert_eq!(heights, [24., 28., 32.]);
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.row),
            [26., 30., 34.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.row_miniature),
            [56., 64., 72.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.panel),
            [12., 16., 20.]
        );
        // The miniature's slots (docs/design/styles.md): 256 × 144 for
        // the featured video, 96 × 54 in a comfortable row.
        let slots = at(Density::Comfortable).miniatures;
        assert_eq!(
            (MiniatureSlots::width(slots.featured), slots.featured),
            (256., 144.)
        );
        assert_eq!(
            Density::ALL.map(|density| {
                let height = slots.in_row(at(density).sizes.row_miniature);
                (MiniatureSlots::width(height), height)
            }),
            [(82., 46.), (96., 54.), (110., 62.)]
        );
        // Where scenes are reviewed the slot takes the video's shape:
        // 30 × 54 upright in a comfortable row, and the gallery's
        // pictures are 222 high upright (125 wide) and 124 high wide
        // (220 wide).
        assert_eq!(MiniatureSlots::shaped(54., true), 30.);
        assert_eq!(MiniatureSlots::shaped(54., false), 96.);
        assert_eq!(
            [true, false].map(|upright| {
                let height = slots.gallery(upright);
                (MiniatureSlots::shaped(height, upright), height)
            }),
            [(125., 222.), (220., 124.)]
        );
        let look = at(Density::Comfortable);
        assert_eq!(
            TextRole::ALL.map(|role| look.text.size(role)),
            [11., 13., 15., 18., 24.]
        );
        assert_eq!((look.radius, look.radius_panel), (5., 8.));
        assert_eq!(look.family, UiFont::Embedded("Geist".into()));
        assert_eq!(look.figures, UiFont::Embedded("Geist Mono".into()));
        assert_eq!(look.rem, 16.);
        assert_eq!(look.text_rems(TextRole::Body), 13. / 16.);
        assert_eq!(
            look.columns,
            Columns {
                navigation: 204.,
                rail: 48.,
                inspector: 372.,
                inspector_narrow: 320.,
                aside: 288.,
            }
        );
        assert_eq!(
            look.bars,
            Bars {
                header: 48.,
                tabs: 36.,
                strip: 44.,
                toolbar: 44.,
            }
        );
    }

    #[test]
    fn a_window_is_classed_by_its_width() {
        for (width, class) in [
            (640., WindowClass::Narrow),
            (959., WindowClass::Narrow),
            (960., WindowClass::Medium),
            (1199., WindowClass::Medium),
            (1200., WindowClass::Wide),
            (1920., WindowClass::Wide),
        ] {
            assert_eq!(WindowClass::of(width), class, "{width}");
        }
        assert!(
            WindowClass::Narrow < WindowClass::Medium && WindowClass::Medium < WindowClass::Wide
        );
    }

    #[test]
    fn a_narrower_window_yields_the_aside_then_the_navigation() {
        let wide = WindowClass::Wide;
        assert!(wide.navigation_whole() && wide.aside_beside() && !wide.inspector_over());
        let medium = WindowClass::Medium;
        assert!(medium.navigation_whole() && !medium.aside_beside() && !medium.inspector_over());
        let narrow = WindowClass::Narrow;
        assert!(!narrow.navigation_whole() && !narrow.aside_beside() && narrow.inspector_over());
    }

    #[test]
    fn the_columns_fit_every_class_and_no_density_moves_them() {
        for (style, theme, density) in every_look() {
            let columns = resolve(style, theme, Accent::Automatic, density).columns;
            assert_eq!(
                columns,
                resolve(style, theme, Accent::Automatic, Density::Comfortable).columns,
                "{style} {density}"
            );
            assert_eq!(columns.inspector_in(WindowClass::Wide), columns.inspector);
            assert_eq!(
                columns.inspector_in(WindowClass::Medium),
                columns.inspector_narrow
            );
            assert_eq!(
                columns.inspector_in(WindowClass::Narrow),
                columns.inspector_narrow
            );
            assert!(
                columns.rail < columns.navigation && columns.inspector_narrow <= columns.inspector
            );
            // Beside the whole navigation and the inspector, the narrowest
            // window of each class leaves the collection a readable width;
            // over the collection, the inspector leaves part of it in sight.
            let wide = WindowClass::WIDE_FROM - columns.navigation - columns.inspector;
            let medium = WindowClass::MEDIUM_FROM - columns.navigation - columns.inspector_narrow;
            assert!(wide >= 400. && medium >= 400., "{style}: {wide} {medium}");
            assert!(
                640. - columns.rail - columns.inspector_narrow >= 200.,
                "{style}"
            );
        }
    }

    #[test]
    fn a_base_theme_is_colors_only_and_takes_its_shape_from_the_style() {
        for theme in of_family(ThemeFamily::Base) {
            let p = palette(theme);
            assert_eq!(
                (p.radius, p.border_width, &p.font),
                (None, None, &None),
                "{theme}"
            );
        }
        for &style in UiStyle::ALL {
            let values = values(style);
            for theme in of_family(ThemeFamily::Base) {
                let look = resolve(style, theme, Accent::Automatic, Density::default());
                assert_eq!(look.radius, values.corners.control, "{style} {theme}");
                assert_eq!(look.radius_panel, values.corners.panel, "{style} {theme}");
                assert_eq!(look.outline, values.outline, "{style} {theme}");
                assert_eq!(look.family, UiFont::Embedded(values.family.clone()));
                assert_eq!(look.figures, UiFont::Embedded(values.figures.clone()));
                assert!(!look.overlay_shadow.is_empty(), "{style} {theme}");
            }
        }
    }

    #[test]
    fn a_terminal_theme_keeps_square_corners_and_its_family_in_every_style() {
        for (style, theme, density) in every_look() {
            if theme.family() != ThemeFamily::Terminal {
                continue;
            }
            let look = resolve(style, theme, Accent::Automatic, density);
            assert_eq!(
                (look.radius, look.radius_panel),
                (0., 0.),
                "{style} {theme}"
            );
            let own = palette(theme)
                .font
                .clone()
                .expect("a terminal theme has a font");
            assert!(matches!(own, UiFont::Embedded(_)), "{theme}");
            assert_eq!(look.family, own, "{style} {theme}");
            assert_eq!(look.figures, own, "{style} {theme}");
            // Frames stand in for shadows.
            assert!(look.overlay_shadow.is_empty(), "{style} {theme}");
            assert!(
                look.text.title <= 20. && look.text.display <= 24.,
                "{style} {theme}"
            );
        }
    }

    #[test]
    fn high_contrast_draws_no_shadow_and_keeps_its_outlines() {
        for (style, theme, density) in every_look() {
            if theme.family() != ThemeFamily::HighContrast {
                continue;
            }
            let look = resolve(style, theme, Accent::Automatic, density);
            assert!(look.overlay_shadow.is_empty(), "{style} {theme}");
            assert_eq!(look.outline, 2., "{style} {theme}");
            assert_eq!(look.family, UiFont::System, "{style} {theme}");
            assert_eq!(look.figures, UiFont::System, "{style} {theme}");
            assert!(look.radius > 0., "{style} {theme}");
        }
    }

    #[test]
    fn a_density_never_changes_a_text_size_or_a_color() {
        for &style in UiStyle::ALL {
            for theme in UiTheme::ALL {
                let at = |density| resolve(style, theme, Accent::Automatic, density);
                let comfortable = at(Density::Comfortable);
                for density in Density::ALL {
                    let look = at(density);
                    assert_eq!(look.text, comfortable.text, "{style} {theme} {density}");
                    assert_eq!(look.family, comfortable.family);
                    assert_eq!(look.levels, comfortable.levels);
                    assert_eq!(look.radius, comfortable.radius);
                    assert_eq!(look.rem, comfortable.rem);
                }
            }
        }
    }

    #[test]
    fn a_looser_density_is_never_tighter() {
        for &style in UiStyle::ALL {
            let sizes = Density::ALL
                .map(|density| resolve(style, UiTheme::Paper, Accent::Automatic, density).sizes);
            for pair in sizes.windows(2) {
                let (tight, loose) = (pair[0], pair[1]);
                assert!(tight.control < loose.control, "{style}");
                assert!(tight.control_pad <= loose.control_pad, "{style}");
                assert!(tight.row < loose.row, "{style}");
                assert!(tight.row_miniature < loose.row_miniature, "{style}");
                assert!(tight.panel < loose.panel, "{style}");
            }
            for size in sizes {
                // A row holds a line of body text; a control its label.
                assert!(size.row > values(style).text.body, "{style}");
                assert!(size.control > values(style).text.body, "{style}");
            }
        }
    }

    #[test]
    fn no_text_role_is_under_eleven_px_and_roles_grow_in_order() {
        for (style, theme, density) in every_look() {
            let look = resolve(style, theme, Accent::Automatic, density);
            let sizes = TextRole::ALL.map(|role| look.text.size(role));
            assert!(sizes[0] >= SMALLEST_TEXT, "{style} {theme}");
            assert!(
                sizes.windows(2).all(|pair| pair[0] < pair[1]),
                "{style} {theme}"
            );
        }
    }

    #[test]
    fn the_four_levels_differ_in_every_base_theme() {
        for theme in of_family(ThemeFamily::Base) {
            let look = resolve(
                UiStyle::default(),
                theme,
                Accent::Automatic,
                Density::default(),
            );
            let levels = look.levels.all();
            // Each level is one step lighter than the one under it, in
            // light and in dark themes alike.
            for pair in levels.windows(2) {
                assert!(
                    pair[0].luminance() < pair[1].luminance(),
                    "{theme}: {:06X} is not under {:06X}",
                    pair[0].0,
                    pair[1].0
                );
            }
            // A hovered row is told from whichever level it lies on.
            for level in levels {
                assert_ne!(level, look.colors.hover, "{theme}");
                assert_ne!(level, look.colors.sunken, "{theme}");
            }
        }
    }

    #[test]
    fn the_levels_are_the_same_in_every_style() {
        for (style, theme, density) in every_look() {
            let look = resolve(style, theme, Accent::Automatic, density);
            let p = palette(theme);
            assert_eq!(
                look.levels.all(),
                [p.app, p.surface, p.raised, p.overlay],
                "{style} {theme}"
            );
        }
    }

    /// Issue #404: an accent moves the accent's own colors and the tint of
    /// what is chosen, and nothing else a theme holds.
    #[test]
    fn an_accent_changes_the_accent_and_the_tint_alone() {
        for theme in of_family(ThemeFamily::Base) {
            let own = resolve(
                UiStyle::Bancada,
                theme,
                Accent::Automatic,
                Density::default(),
            );
            assert_eq!(&own.colors, palette(theme), "{theme}");
            assert_eq!(own.accent, None);
            for color in ProjectColor::ALL {
                let look = resolve(
                    UiStyle::Bancada,
                    theme,
                    Accent::Color(color),
                    Density::default(),
                );
                assert_eq!(look.accent, Some(color));
                let values = crate::project_color(color, theme);
                assert_eq!(look.colors.accent, values.fill, "{theme}");
                assert_eq!(look.colors.accent_text, values.text, "{theme}");
                let reset = Palette {
                    accent: own.colors.accent,
                    on_accent: own.colors.on_accent,
                    accent_text: own.colors.accent_text,
                    accent_edge: own.colors.accent_edge,
                    selected: own.colors.selected,
                    ..look.colors.clone()
                };
                assert_eq!(reset, own.colors, "{theme} {}", color.code());
                assert_eq!(look.levels, own.levels);
                assert_eq!(look.sizes, own.sizes);
            }
        }
    }

    /// A terminal or high contrast theme brings its own accent: the choice
    /// changes nothing there.
    #[test]
    fn a_terminal_or_high_contrast_theme_keeps_its_own_accent() {
        for theme in UiTheme::ALL {
            if theme.family() == ThemeFamily::Base {
                continue;
            }
            for accent in Accent::all() {
                let look = resolve_in(
                    UiStyle::Bancada,
                    theme,
                    accent,
                    Some(ProjectColor::Violet),
                    Density::default(),
                );
                assert_eq!(&look.colors, palette(theme), "{theme} {accent}");
                assert_eq!(look.accent, None);
            }
        }
    }

    /// *The open project's* is that project's color, and the theme's own
    /// accent while none is open. Bancada's *Automatic* never follows the
    /// project.
    #[test]
    fn the_project_s_accent_follows_the_open_project() {
        let at = |accent, project| {
            resolve_in(
                UiStyle::Bancada,
                UiTheme::Graphite,
                accent,
                project,
                Density::default(),
            )
            .accent
        };
        assert_eq!(
            at(Accent::Project, Some(ProjectColor::Sky)),
            Some(ProjectColor::Sky)
        );
        assert_eq!(at(Accent::Project, None), None);
        assert_eq!(at(Accent::Automatic, Some(ProjectColor::Sky)), None);
    }
}
