//! An interface style's values (CONTEXT.md, "Interface style") and the
//! one function that resolves *style × theme × accent × density* into what
//! the interface paints with. Plain data, so every rule between a style and
//! a theme is tested without a window. Nothing here counts the styles: a
//! new one is an entry of `styles.json` (docs/spec/interface-styles.md,
//! "Growing").

use std::collections::HashMap;
use std::sync::OnceLock;

use bardo_domain::{
    Accent, Density, InterfaceSize, ProjectColor, ThemeFamily, ThemeMode, UiStyle, UiTheme,
};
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

/// What a terminal theme holds a style's heading, title and display to,
/// in px: a monospace family runs wide.
const TERMINAL_HEADING: f32 = 16.;
const TERMINAL_TITLE: f32 = 20.;
const TERMINAL_DISPLAY: f32 = 24.;
const TERMINAL_READING: f32 = 15.;

/// A named text role of the type scale (CONTEXT.md, "Type scale").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// Column heads, labels, counters, times, secondary lines.
    Caption,
    /// Everything else, the title of a list's row included.
    Body,
    /// Titles of cards, sections and the inspector.
    Heading,
    /// The screen's title.
    Title,
    /// A featured title or figure.
    Display,
    /// A long text that is read and written on the page itself: a script
    /// (#903). Not a step of the scale: a style sets it by its text face,
    /// between its body and its title.
    Reading,
}

impl TextRole {
    /// The steps of the scale, from the smallest; [`TextRole::Reading`]
    /// stands beside them.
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
    pub reading: f32,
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
            TextRole::Reading => self.reading,
        }
    }

    fn map(self, each: impl Fn(TextRole, f32) -> f32) -> TypeScale {
        TypeScale {
            caption: each(TextRole::Caption, self.caption),
            body: each(TextRole::Body, self.body),
            heading: each(TextRole::Heading, self.heading),
            title: each(TextRole::Title, self.title),
            display: each(TextRole::Display, self.display),
            reading: each(TextRole::Reading, self.reading),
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
    /// The longest a page's text runs: the width of the content's
    /// column. A table takes the room there is.
    #[serde(default = "page_width")]
    pub page: f32,
}

/// The content's column where a style names none.
fn page_width() -> f32 {
    Columns::PAGE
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
    /// How short the header's title may be cut in a narrow window (under
    /// 960 px), where the way here and the screen's controls, which never
    /// yield, take most of the line: [`crate::TITLE_AT_LEAST`] unless
    /// the style's larger controls leave it less.
    #[serde(default = "title_at_least")]
    pub title_narrow: f32,
}

fn title_at_least() -> f32 {
    crate::TITLE_AT_LEAST
}

impl Bars {
    /// How short the header's title, in text `title_size` px high, may be
    /// cut in a window `width` wide ([`crate::title_floor`]).
    pub fn title_at_least(&self, width: f32, title_size: f32) -> f32 {
        if crate::WindowClass::of(width) == crate::WindowClass::Narrow {
            self.title_narrow
        } else {
            crate::title_floor(title_size)
        }
    }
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
    /// The narrowest a video's card is where a list of videos fills a
    /// window of the largest class (#901): the cards of a row share its
    /// width.
    pub card: f32,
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
    /// The longest a page's text runs unless a style says otherwise.
    pub const PAGE: f32 = 920.;

    /// The inspector's width in a window of `class`.
    pub fn inspector_in(&self, class: WindowClass) -> f32 {
        match class {
            WindowClass::Large | WindowClass::Wide => self.inspector,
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
    /// From 1600 wide (#901): a collection fills the width with cards, a
    /// record puts its groups in two columns, and what is read keeps its
    /// measure, centered.
    Large,
}

impl WindowClass {
    /// The narrowest window whose pages use more than one page's width, in
    /// px at 100% interface size.
    pub const LARGE_FROM: f32 = 1600.;
    /// The narrowest wide window.
    pub const WIDE_FROM: f32 = 1200.;
    /// The narrowest window with the whole navigation.
    pub const MEDIUM_FROM: f32 = 960.;

    /// The class of a window `width` wide, in px at 100% interface size.
    pub fn of(width: f32) -> Self {
        if width >= Self::LARGE_FROM {
            WindowClass::Large
        } else if width >= Self::WIDE_FROM {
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
        self >= WindowClass::Wide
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
    /// The shape of a button, which a style may round apart from its
    /// other controls.
    #[serde(default)]
    buttons: ButtonShape,
}

/// The shape a style gives its buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ButtonShape {
    /// The corners of every other control.
    #[default]
    Cornered,
    /// Fully round ends.
    Round,
}

/// How much of the accent a style lays over the window's ground, by the
/// theme's mode: 0 (none) to 1.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
struct GroundTint {
    light: f64,
    dark: f64,
}

/// How a style tells the surface levels apart (CONTEXT.md, "Surface
/// level").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceManner {
    /// A tone per level and a hairline between two things of the same
    /// level; a shadow under overlays only.
    ToneAndHairlines,
    /// Cards one tone above a ground tinted with the accent, with a
    /// shadow in light themes; no hairline around a card or under a bar.
    TintedCards,
    /// No panels and no cards: the ground everywhere, a rule between two
    /// things, white space around them, and one wash under what is open.
    RulesAndWash,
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
    /// The family of the heading, title and display roles, where a style
    /// sets them apart: one the text system of Windows finds by its name
    /// (docs/spikes/control-sizes.md).
    #[serde(default)]
    titles: Option<String>,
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
    /// The accent over the window's ground, where the manner tints it.
    #[serde(default)]
    ground_tint: GroundTint,
    /// The shadow under a card in a light base theme, outermost layer
    /// first; a dark theme tells a card by its tone alone.
    #[serde(default)]
    card_shadow: Vec<ShadowLayer>,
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
    /// The family of the heading, title and display roles, where it is
    /// not `family`: a style's own titling face, under a base theme.
    pub titles: Option<UiFont>,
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
    /// Whether a card has an outline and a bar a hairline under it: the
    /// manner of tone and hairlines, and every style under a terminal or
    /// a high contrast theme, whose frames and outlines stand in for a
    /// style's tones and shadows.
    pub hairlines: bool,
    /// Whether buttons have fully round ends: the style's shape, under a
    /// theme that brings no corners of its own.
    pub round_buttons: bool,
    /// Whether the style draws no panels and no cards: a column stands on
    /// the ground with a rule at its side, and a card is what it holds
    /// under a rule. In every theme: a terminal or a high contrast theme
    /// has nothing to frame there but the navigation and what is open.
    pub flat: bool,
    /// The tone under what is open in a style with no panels (a scene
    /// read in place): the theme's panel tone, the one every text is
    /// already legible on. `None` in the other manners, where a card
    /// holds what is open, and under a high contrast theme, where an
    /// outline stands in for the wash.
    pub wash: Option<Rgb>,
    /// Whether what is open and the navigation take an outline in a
    /// style with no panels: under a terminal or a high contrast theme.
    pub open_outline: bool,
    /// The shadow under a card, outermost layer first. Empty but in a
    /// style that floats its cards, under a light base theme.
    pub card_shadow: Vec<ShadowLayer>,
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
///   the style's heading, title and display held to 16, 20 and 24 px.
/// - A high contrast theme keeps its corners, its thicker outlines and its
///   font, and draws an outline where a style draws a shadow.
/// - A density moves heights and paddings, never a text size.
/// - An accent moves the accent's colors and the tint of what is chosen,
///   never a status tone or the focus ring, and no level but the ground
///   of a style that tints it.
/// - A style of tinted cards lays the accent over the ground of a base
///   theme, never brighter than the theme's own ground, so a card stays
///   a tone above it; it draws no outline around a card and no hairline
///   under a bar, and a shadow under a card in a light theme. Under a
///   terminal or a high contrast theme the ground is the theme's and
///   frames and outlines stay.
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
    resolve_at(
        style,
        theme,
        accent,
        project,
        density,
        InterfaceSize::default(),
    )
}

/// [`resolve_in`] at an interface size (#408), which is the window's rem
/// and nothing else: 14.4, 16, 17.6 or 20 px.
///
/// - Every size of a style stays as written, in px at 100%: applied in
///   rem units, type and spacing follow the rem together.
/// - No text role is drawn under [`SMALLEST_TEXT`]: a role that would be
///   is held at that many px over the size, so a size under 100% stops
///   shrinking the smallest text and keeps shrinking the rest.
/// - Corners, the outline's width and shadows are px at every size.
pub fn resolve_at(
    style: UiStyle,
    theme: UiTheme,
    accent: Accent,
    project: Option<ProjectColor>,
    density: Density,
    size: InterfaceSize,
) -> Resolved {
    let values = values(style);
    let factor = size.factor();
    let family = theme.family();
    let accent = accent_shown(values.automatic_accent, theme, accent, project);
    let colors = match accent {
        Some(color) => with_accent(palette(theme), theme, color),
        None => palette(theme).clone(),
    };
    let text = values.text.map(|role, size| {
        let size = match (family, role) {
            (ThemeFamily::Terminal, TextRole::Heading) => size.min(TERMINAL_HEADING),
            (ThemeFamily::Terminal, TextRole::Title) => size.min(TERMINAL_TITLE),
            (ThemeFamily::Terminal, TextRole::Display) => size.min(TERMINAL_DISPLAY),
            (ThemeFamily::Terminal, TextRole::Reading) => size.min(TERMINAL_READING),
            _ => size,
        };
        size.max(SMALLEST_TEXT / factor)
    });
    let own_font = colors.font.clone();
    let figures = match &own_font {
        // A theme's own family draws its figures too.
        Some(font) => font.clone(),
        None => UiFont::Embedded(values.figures.clone()),
    };
    let radius = colors.radius.map(f32::from);
    let base = family == ThemeFamily::Base;
    let floats = base && values.levels == SurfaceManner::TintedCards;
    let flat = values.levels == SurfaceManner::RulesAndWash;
    let ground = if floats {
        let tint = match theme.mode() {
            ThemeMode::Light => values.ground_tint.light,
            ThemeMode::Dark => values.ground_tint.dark,
        };
        tinted_ground(colors.app, colors.accent, tint)
    } else {
        colors.app
    };
    let card_shadow = if floats && theme.mode() == ThemeMode::Light {
        values.card_shadow.clone()
    } else {
        Vec::new()
    };
    let overlay_shadow = match (family, theme.mode()) {
        (ThemeFamily::Terminal | ThemeFamily::HighContrast, _) => Vec::new(),
        (ThemeFamily::Base, ThemeMode::Light) => values.overlay_shadow.light.clone(),
        (ThemeFamily::Base, ThemeMode::Dark) => values.overlay_shadow.dark.clone(),
    };
    Resolved {
        levels: Levels {
            ground,
            panel: colors.surface,
            raised: colors.raised,
            overlay: colors.overlay,
        },
        accent,
        // A theme's own family draws its titles too.
        titles: match &own_font {
            Some(_) => None,
            None => values.titles.clone().map(UiFont::Embedded),
        },
        family: own_font.unwrap_or_else(|| UiFont::Embedded(values.family.clone())),
        figures,
        text,
        rem: REM * factor,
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
        hairlines: !floats,
        flat,
        wash: (flat && family != ThemeFamily::HighContrast).then_some(colors.surface),
        open_outline: flat && family != ThemeFamily::Base,
        round_buttons: values.corners.buttons == ButtonShape::Round && radius.is_none(),
        card_shadow,
        overlay_shadow,
        colors,
    }
}

/// `ground` under `accent` at `tint`, held to the ground's own
/// luminance: the hue moves and nothing else. Contrast is a matter of
/// luminance alone, so every text that is legible on the theme's ground
/// is as legible on the tinted one, and a card stays as far above it.
/// The mix is brought back with black or with white, to the nearest
/// color that is no brighter than the ground was.
fn tinted_ground(ground: Rgb, accent: Rgb, tint: f64) -> Rgb {
    let mixed = accent.over(ground, tint);
    let limit = ground.luminance();
    let brighter = mixed.luminance() > limit;
    // With black, the least that is dark enough; with white, the most
    // that still is. Either way the mix moves in 256 steps.
    let toward = if brighter { Rgb(0) } else { Rgb(0xFF_FFFF) };
    let moved = |share: u32| toward.over(mixed, f64::from(share) / 256.);
    let fits = |share: u32| moved(share).luminance() <= limit;
    let (mut low, mut high) = (0, 256);
    while high - low > 1 {
        let middle = (low + high) / 2;
        // Toward black a larger share fits; toward white a smaller one.
        if fits(middle) == brighter {
            high = middle;
        } else {
            low = middle;
        }
    }
    if brighter { moved(high) } else { moved(low) }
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
        // Its figures are Geist's own, cut with the figures of one width
        // (#644): the text face, not a monospace one.
        assert_eq!(look.figures, UiFont::Embedded("Geist Tabular".into()));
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
                page: 920.,
            }
        );
        assert_eq!(
            look.bars,
            Bars {
                header: 48.,
                tabs: 36.,
                strip: 44.,
                toolbar: 44.,
                title_narrow: 160.,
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
            (1599., WindowClass::Wide),
            (1600., WindowClass::Large),
            (1920., WindowClass::Large),
        ] {
            assert_eq!(WindowClass::of(width), class, "{width}");
        }
        assert!(
            WindowClass::Narrow < WindowClass::Medium
                && WindowClass::Medium < WindowClass::Wide
                && WindowClass::Wide < WindowClass::Large
        );
    }

    #[test]
    fn a_narrower_window_yields_the_aside_then_the_navigation() {
        for wide in [WindowClass::Large, WindowClass::Wide] {
            assert!(wide.navigation_whole() && wide.aside_beside() && !wide.inspector_over());
        }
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
            for class in [WindowClass::Wide, WindowClass::Large] {
                assert_eq!(columns.inspector_in(class), columns.inspector);
            }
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
    fn figures_are_the_text_face_outside_the_terminal_themes() {
        // A figure set in a monospace family inside proportional text
        // leaves a gap each side of its mark and changes face mid-line
        // (#644): outside a terminal theme, which is monospace throughout,
        // figures take the text's family or its cut with tabular figures.
        for (style, theme, density) in every_look() {
            if theme.family() == ThemeFamily::Terminal {
                continue;
            }
            let look = resolve(style, theme, Accent::Automatic, density);
            let tabular = match &look.family {
                UiFont::Embedded(family) => UiFont::Embedded(format!("{family} Tabular")),
                UiFont::System => UiFont::System,
            };
            assert!(
                look.figures == look.family || look.figures == tabular,
                "{style} {theme}: {:?} beside {:?}",
                look.figures,
                look.family
            );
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

    /// Issue #408: the interface size is the window's rem, the same in
    /// every style, and moves nothing else of what a style resolves to.
    #[test]
    fn the_interface_size_is_the_windows_rem_and_nothing_else() {
        let rems: Vec<f32> = InterfaceSize::ALL
            .into_iter()
            .map(|size| {
                resolve_at(
                    UiStyle::default(),
                    UiTheme::Paper,
                    Accent::Automatic,
                    None,
                    Density::default(),
                    size,
                )
                .rem
            })
            .collect();
        for (rem, wanted) in rems.iter().zip([14.4, 16., 17.6, 20.]) {
            assert!((rem - wanted).abs() < 1e-4, "{rem} for {wanted}");
        }
        for (style, theme, density) in every_look() {
            {
                let at = |size| resolve_at(style, theme, Accent::Automatic, None, density, size);
                let standard = at(InterfaceSize::Standard);
                assert_eq!(
                    standard,
                    resolve_in(style, theme, Accent::Automatic, None, density),
                    "100% is what the style resolved to before there was a size"
                );
                for size in InterfaceSize::ALL {
                    let sized = at(size);
                    assert!((sized.rem - REM * size.factor()).abs() < 1e-4);
                    // Heights, paddings, columns, bars and miniatures are
                    // px at 100% whatever the size: the rem moves them.
                    assert_eq!(sized.sizes, standard.sizes, "{style} {theme} {size}");
                    assert_eq!(sized.columns, standard.columns);
                    assert_eq!(sized.bars, standard.bars);
                    assert_eq!(sized.miniatures, standard.miniatures);
                    // Corners, outlines and shadows stay px.
                    assert_eq!(sized.radius, standard.radius);
                    assert_eq!(sized.radius_panel, standard.radius_panel);
                    assert_eq!(sized.outline, standard.outline);
                    assert_eq!(sized.overlay_shadow, standard.overlay_shadow);
                    assert_eq!(sized.card_shadow, standard.card_shadow);
                    assert_eq!(sized.colors, standard.colors);
                }
            }
        }
    }

    /// Issue #408: no text role is drawn under 11 px at any interface
    /// size, and a role above the floor follows the size exactly.
    #[test]
    fn the_floor_of_eleven_px_holds_at_every_interface_size() {
        for (style, theme, density) in every_look() {
            let standard = resolve(style, theme, Accent::Automatic, density);
            for size in InterfaceSize::ALL {
                let sized = resolve_at(style, theme, Accent::Automatic, None, density, size);
                let mut before = 0.;
                for role in TextRole::ALL {
                    let drawn = sized.text_rems(role) * sized.rem;
                    assert!(
                        drawn >= SMALLEST_TEXT - 1e-3,
                        "{style} {theme} {size} {role:?}: {drawn} px"
                    );
                    let follows = standard.text.size(role) * size.factor();
                    let wanted = follows.max(SMALLEST_TEXT);
                    assert!(
                        (drawn - wanted).abs() < 1e-3,
                        "{style} {theme} {size} {role:?}: {drawn} px, not {wanted}"
                    );
                    assert!(drawn >= before, "roles stay in order at {size}");
                    before = drawn;
                }
            }
        }
        // The spec's example: at 90% Bancada's caption stays at 11 px
        // while its body goes to 11.7.
        let bancada = resolve_at(
            UiStyle::Bancada,
            UiTheme::Paper,
            Accent::Automatic,
            None,
            Density::default(),
            InterfaceSize::Smaller,
        );
        let drawn = |role| bancada.text_rems(role) * bancada.rem;
        assert!((drawn(TextRole::Caption) - 11.).abs() < 1e-3);
        assert!((drawn(TextRole::Body) - 11.7).abs() < 1e-3);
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
            // Larger than what is glanced at, and no title.
            let reading = look.text.size(TextRole::Reading);
            assert!(
                reading >= look.text.body && reading < look.text.title,
                "{style} {theme}: {reading}"
            );
        }
    }

    /// Every accent a base theme can show in `style`: its own, and each
    /// project color.
    fn every_accent(style: UiStyle, theme: UiTheme) -> Vec<Resolved> {
        std::iter::once(Accent::Automatic)
            .chain(ProjectColor::ALL.into_iter().map(Accent::Color))
            .map(|accent| resolve(style, theme, accent, Density::default()))
            .collect()
    }

    #[test]
    fn the_four_levels_differ_in_every_base_theme_style_and_accent() {
        for &style in UiStyle::ALL {
            for theme in of_family(ThemeFamily::Base) {
                for look in every_accent(style, theme) {
                    let levels = look.levels.all();
                    // Each level is one step lighter than the one under
                    // it, in light and in dark themes alike.
                    for pair in levels.windows(2) {
                        assert!(
                            pair[0].luminance() < pair[1].luminance(),
                            "{style} {theme} {:?}: {:06X} is not under {:06X}",
                            look.accent,
                            pair[0].0,
                            pair[1].0
                        );
                    }
                    // A hovered row is told from whichever level it lies
                    // on.
                    for level in levels {
                        assert_ne!(level, look.colors.hover, "{style} {theme}");
                        assert_ne!(level, look.colors.sunken, "{style} {theme}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_levels_over_the_ground_are_the_theme_s_in_every_style() {
        for (style, theme, density) in every_look() {
            let look = resolve(style, theme, Accent::Automatic, density);
            let p = palette(theme);
            assert_eq!(
                look.levels.all()[1..],
                [p.surface, p.raised, p.overlay],
                "{style} {theme}"
            );
            // The ground is the theme's too, but under a base theme in a
            // style that tints it.
            let tinted =
                look.manner == SurfaceManner::TintedCards && theme.family() == ThemeFamily::Base;
            assert_eq!(look.levels.ground != p.app, tinted, "{style} {theme}");
        }
    }

    /// Issue #406, the spec's table for Caderno.
    #[test]
    fn caderno_is_the_spec_table() {
        let at = |density| resolve(UiStyle::Caderno, UiTheme::Paper, Accent::Automatic, density);
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.control),
            [32., 36., 40.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.row),
            [28., 32., 36.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.row_miniature),
            [56., 64., 72.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.panel),
            [16., 20., 24.]
        );
        let look = at(Density::Comfortable);
        assert_eq!(
            TextRole::ALL.map(|role| look.text.size(role)),
            [13., 15., 18., 28., 34.]
        );
        assert_eq!((look.radius, look.radius_panel), (8., 12.));
        assert_eq!(look.family, UiFont::Embedded("Instrument Sans".into()));
        // Its figures stand in columns: the same face with the figures
        // of one width.
        assert_eq!(
            look.figures,
            UiFont::Embedded("Instrument Sans Tabular".into())
        );
        assert_eq!(look.titles, None);
        assert_eq!(
            look.columns,
            Columns {
                navigation: 236.,
                rail: 48.,
                inspector: 372.,
                inspector_narrow: 320.,
                aside: 240.,
                page: 680.,
            }
        );
        assert_eq!(
            (look.bars.header, look.bars.strip, look.bars.toolbar),
            // The header is 52, not the table's 56: with it the scenes
            // start within 180 px of the window's top at 1000 × 700.
            (52., 44., 40.)
        );
        // The featured video's miniature: 208 × 117; a row's: 96 × 54.
        let slots = look.miniatures;
        assert_eq!(
            (MiniatureSlots::width(slots.featured), slots.featured),
            (208., 117.)
        );
        let row = slots.in_row(look.sizes.row_miniature);
        assert_eq!((MiniatureSlots::width(row), row), (96., 54.));
        assert_eq!(look.manner, SurfaceManner::RulesAndWash);
        assert!(look.flat && look.hairlines && !look.round_buttons);
        assert!(look.card_shadow.is_empty());
        // The accent is the theme's, and the ground too.
        assert_eq!(look.accent, None);
        assert_eq!(look.levels.ground, palette(UiTheme::Paper).app);
    }

    /// Only a style with no panels is flat; the others hold what is open
    /// in a card.
    #[test]
    fn only_the_manner_of_rules_is_flat_and_has_a_wash() {
        for (style, theme, density) in every_look() {
            let look = resolve(style, theme, Accent::Automatic, density);
            let rules = look.manner == SurfaceManner::RulesAndWash;
            assert_eq!(look.flat, rules, "{style} {theme}");
            if !rules {
                assert_eq!(look.wash, None, "{style} {theme}");
                assert!(!look.open_outline, "{style} {theme}");
            }
        }
        assert!(
            resolve(
                UiStyle::Caderno,
                UiTheme::Paper,
                Accent::Automatic,
                Density::Comfortable
            )
            .flat
        );
    }

    /// The wash under what is open is the theme's panel tone: told from
    /// the ground, and every text keeps its contrast on it, for every
    /// base theme and accent.
    #[test]
    fn caderno_s_wash_keeps_every_text_legible() {
        for theme in of_family(ThemeFamily::Base) {
            for look in every_accent(UiStyle::Caderno, theme) {
                let name = format!("{theme} {:?}", look.accent);
                let wash = look.wash.unwrap_or_else(|| panic!("{name}: no wash"));
                assert!(!look.open_outline, "{name}");
                assert_ne!(wash, look.levels.ground, "{name}");
                assert!(
                    wash.luminance() > look.levels.ground.luminance(),
                    "{name}: the wash is not over the ground"
                );
                // What an open scene holds stands on the wash, and a
                // card or a chosen segment inside it a tone above.
                assert!(look.levels.raised.luminance() > wash.luminance(), "{name}");
                assert_ne!(wash, look.colors.hover, "{name}");
                assert_ne!(wash, look.colors.sunken, "{name}");
                let p = &look.colors;
                for (ink_name, ink) in [
                    ("text", p.text),
                    ("text2", p.text2),
                    ("text3", p.text3),
                    ("accent text", p.accent_text),
                    ("success", p.success),
                    ("warning", p.warning),
                    ("danger", p.danger),
                    ("info", p.info),
                ] {
                    for (surface_name, surface) in
                        [("the wash", wash), ("the ground", look.levels.ground)]
                    {
                        let ratio = ink.contrast(surface);
                        assert!(
                            ratio >= 4.5,
                            "{name}: {ink_name} on {surface_name} is {ratio:.2}:1"
                        );
                    }
                }
                for (what, ink) in [
                    ("control outline", p.border_strong),
                    ("focus ring", p.focus),
                ] {
                    let ratio = ink.contrast(wash);
                    assert!(ratio >= 3., "{name}: {what} on the wash is {ratio:.2}:1");
                }
            }
        }
    }

    /// Under a terminal theme the navigation and what is open take an
    /// outline, over the wash; under a high contrast theme the outline
    /// stands in place of the wash.
    #[test]
    fn caderno_outlines_what_is_open_under_terminal_and_high_contrast_themes() {
        for theme in UiTheme::ALL {
            let look = resolve(
                UiStyle::Caderno,
                theme,
                Accent::Automatic,
                Density::Comfortable,
            );
            match theme.family() {
                ThemeFamily::Base => {
                    assert!(!look.open_outline && look.wash.is_some(), "{theme}");
                }
                ThemeFamily::Terminal => {
                    assert!(look.open_outline, "{theme}");
                    assert_eq!(look.wash, Some(palette(theme).surface), "{theme}");
                    for (ink_name, ink) in
                        [("text", look.colors.text), ("text2", look.colors.text2)]
                    {
                        let ratio = ink.contrast(palette(theme).surface);
                        assert!(
                            ratio >= 4.5,
                            "{theme}: {ink_name} on the wash is {ratio:.2}:1"
                        );
                    }
                    // Its own family and its square corners, as in every style.
                    assert_eq!(look.radius, 0., "{theme}");
                    assert_eq!(look.text.size(TextRole::Title), 20., "{theme}");
                    assert_eq!(look.text.size(TextRole::Display), 24., "{theme}");
                    assert_eq!(look.text.size(TextRole::Heading), 16., "{theme}");
                }
                ThemeFamily::HighContrast => {
                    assert!(look.open_outline, "{theme}");
                    assert_eq!(look.wash, None, "{theme}");
                    assert_eq!(look.outline, 2., "{theme}");
                }
            }
        }
    }

    /// Issue #405, the spec's table for Palco.
    #[test]
    fn palco_is_the_spec_table() {
        let at = |density| resolve(UiStyle::Palco, UiTheme::Paper, Accent::Automatic, density);
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.control),
            [36., 40., 44.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.row),
            [32., 36., 40.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.row_miniature),
            [64., 72., 80.]
        );
        assert_eq!(
            Density::ALL.map(|density| at(density).sizes.panel),
            [16., 20., 24.]
        );
        let look = at(Density::Comfortable);
        assert_eq!(
            TextRole::ALL.map(|role| look.text.size(role)),
            [12., 14., 22., 30., 40.]
        );
        assert_eq!((look.radius, look.radius_panel), (10., 18.));
        assert!(look.round_buttons);
        assert_eq!(look.family, UiFont::Embedded("Barlow".into()));
        // The condensed face under a family name of its own, which the
        // text system of Windows finds (docs/spikes/control-sizes.md).
        assert_eq!(look.titles, Some(UiFont::Embedded("Barlow Titling".into())));
        assert_eq!(look.figures, UiFont::Embedded("Barlow".into()));
        assert_eq!(
            (look.columns.navigation, look.columns.inspector),
            (212., 330.)
        );
        assert_eq!(look.columns.inspector_narrow, 300.);
        // With a toolbar of its own under the stages (#900), taller bars
        // would start the scenes under 180 px at 1000 × 700.
        assert_eq!(
            (look.bars.header, look.bars.strip, look.bars.toolbar),
            (48., 44., 44.)
        );
        assert_eq!(look.manner, SurfaceManner::TintedCards);
        // The gallery's pictures are the same in every style.
        assert_eq!(
            [true, false].map(|upright| look.miniatures.gallery(upright)),
            [222., 124.]
        );
    }

    /// Issue #405: Palco's *Automatic* accent is the open project's
    /// color, and the theme's own while none is open.
    #[test]
    fn palco_s_automatic_accent_is_the_open_project_s_color() {
        for theme in of_family(ThemeFamily::Base) {
            let at = |project| {
                resolve_in(
                    UiStyle::Palco,
                    theme,
                    Accent::Automatic,
                    project,
                    Density::default(),
                )
            };
            assert_eq!(at(None).accent, None, "{theme}");
            assert_eq!(at(None).colors.accent, palette(theme).accent, "{theme}");
            for color in ProjectColor::ALL {
                let look = at(Some(color));
                assert_eq!(look.accent, Some(color), "{theme}");
                assert_eq!(
                    look.colors.accent,
                    crate::project_color(color, theme).fill,
                    "{theme}"
                );
            }
            // A color the user chose holds whatever project is open.
            let chosen = resolve_in(
                UiStyle::Palco,
                theme,
                Accent::Color(ProjectColor::Teal),
                Some(ProjectColor::Rose),
                Density::default(),
            );
            assert_eq!(chosen.accent, Some(ProjectColor::Teal), "{theme}");
        }
    }

    /// Issue #405: the ground of a base theme takes the accent's hue and
    /// never gets brighter than the theme's own, so the cards on it stay
    /// a tone above; text keeps its contrast on it and on the cards, for
    /// every base theme and accent.
    #[test]
    fn palco_s_tinted_ground_and_cards_keep_every_text_legible() {
        for theme in of_family(ThemeFamily::Base) {
            let own = palette(theme);
            let mut grounds = std::collections::HashSet::new();
            for look in every_accent(UiStyle::Palco, theme) {
                let ground = look.levels.ground;
                let name = format!("{theme} {:?}", look.accent);
                grounds.insert(ground);
                assert!(ground.luminance() <= own.app.luminance(), "{name}");
                // A card is told from the ground at least as well as
                // the theme's panel is from its own ground.
                assert!(
                    look.levels.panel.contrast(ground) >= own.surface.contrast(own.app)
                        && ground.contrast(own.app) < 1.02,
                    "{name}: a card is {:.3}:1 over the ground",
                    look.levels.panel.contrast(ground)
                );
                let p = &look.colors;
                let inks = [
                    ("text", p.text),
                    ("text2", p.text2),
                    ("text3", p.text3),
                    ("accent text", p.accent_text),
                    ("success", p.success),
                    ("warning", p.warning),
                    ("danger", p.danger),
                    ("info", p.info),
                ];
                let surfaces = [
                    ("the tinted ground", ground),
                    ("a card", look.levels.panel),
                    ("a raised card", look.levels.raised),
                ];
                for (ink_name, ink) in inks {
                    for (surface_name, surface) in surfaces {
                        let ratio = ink.contrast(surface);
                        assert!(
                            ratio >= 4.5,
                            "{name}: {ink_name} on {surface_name} is {ratio:.2}:1"
                        );
                    }
                }
                // A control's outline and the focus ring show on the
                // ground too: the header's controls stand on it.
                for (what, ink) in [
                    ("control outline", p.border_strong),
                    ("focus ring", p.focus),
                ] {
                    let ratio = ink.contrast(ground);
                    assert!(ratio >= 3., "{name}: {what} on the ground is {ratio:.2}:1");
                }
            }
            // The ground follows the accent. Two near hues may round to
            // one ground at a tint this light, and a gray accent leaves a
            // gray ground as it was; never most of them.
            assert!(grounds.len() > ProjectColor::ALL.len() / 2, "{theme}");
        }
    }

    /// Issue #405: under a terminal or a high contrast theme Palco keeps
    /// the theme's ground, frames and outlines, its family for titles
    /// too, and no round button; a card's shadow is a light base theme's.
    #[test]
    fn palco_under_a_theme_that_shapes_itself() {
        for theme in UiTheme::ALL {
            let look = resolve_in(
                UiStyle::Palco,
                theme,
                Accent::Automatic,
                Some(ProjectColor::Violet),
                Density::default(),
            );
            let base = theme.family() == ThemeFamily::Base;
            assert_eq!(look.hairlines, !base, "{theme}");
            assert_eq!(look.round_buttons, base, "{theme}");
            assert_eq!(look.titles.is_some(), base, "{theme}");
            assert_eq!(
                !look.card_shadow.is_empty(),
                base && theme.mode() == ThemeMode::Light,
                "{theme}"
            );
            if !base {
                assert_eq!(look.levels.ground, palette(theme).app, "{theme}");
            }
            if theme.family() == ThemeFamily::Terminal {
                assert_eq!((look.radius, look.radius_panel), (0., 0.), "{theme}");
                assert_eq!(
                    [TextRole::Heading, TextRole::Title, TextRole::Display]
                        .map(|role| look.text.size(role)),
                    [TERMINAL_HEADING, TERMINAL_TITLE, TERMINAL_DISPLAY],
                    "{theme}"
                );
            }
        }
        // Bancada draws its lines, square-cornered buttons and no card
        // shadow in every theme.
        for theme in UiTheme::ALL {
            let look = resolve(
                UiStyle::Bancada,
                theme,
                Accent::Automatic,
                Density::default(),
            );
            assert!(look.hairlines && !look.round_buttons, "{theme}");
            assert!(look.card_shadow.is_empty() && look.titles.is_none());
        }
    }

    #[test]
    fn a_tint_never_brightens_a_ground() {
        // A dark ground under a bright accent is held to its luminance.
        let ground = Rgb(0x0F1113);
        let tinted = tinted_ground(ground, Rgb(0xEDA01D), 0.1);
        assert_ne!(tinted, ground);
        assert!(tinted.luminance() <= ground.luminance());
        // A light ground under a darker accent is lifted back, and never
        // past where it was.
        let light = Rgb(0xEDEDE9);
        let lifted = tinted_ground(light, Rgb(0x865AD3), 0.05);
        assert_ne!(lifted, light);
        assert!(lifted.luminance() <= light.luminance());
        assert!(lifted.luminance() > Rgb(0x865AD3).over(light, 0.05).luminance());
        // Either way the ground keeps its luminance within a step.
        for (ground, tinted) in [(ground, tinted), (light, lifted)] {
            assert!(tinted.contrast(ground) < 1.02, "{:06X}", tinted.0);
        }
        // No tint, no change.
        assert_eq!(tinted_ground(ground, Rgb(0xEDA01D), 0.), ground);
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
