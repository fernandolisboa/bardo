//! Applies an interface theme (issue #59) under the interface style on
//! screen (issue #396): resolves style, theme, accent and density into what
//! the interface paints with (`bardo_app::resolve`), maps it onto
//! gpui-kit's theme, which every stock component reads, and keeps the
//! tokens gpui-kit lacks (status tints, frames, the accent edge, the text
//! roles, the density's heights and paddings, the overlay's shadow, the
//! editor's palette) in the `Look` global that Bardo's own elements read
//! through [`look`].

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use bardo_app::bardo_domain::{
    Accent, Density, InterfaceSize, ProjectColor, ThemeMode, UiStyle, UiTheme, UiThemePreference,
};
use bardo_app::{
    Bars, Columns, EditorPalette, MiniatureSlots, Palette, Resolved, Rgb, TextRole, UiFont,
};
use gpui_kit::component::{Theme, ThemeConfig, ThemeConfigColors};
use gpui_kit::{
    App, BoxShadow, Global, Hsla, Pixels, Rems, SharedString, Window, WindowAppearance, hsla, px,
    rems, rgb,
};

/// The families Bardo embeds so they render the same on every machine,
/// each as static files, one per weight: a variable file's weight is not
/// applied by the text system GPUI uses on Linux (#394). All under the SIL
/// Open Font License, whose text sits beside the files in `fonts/` (and in
/// `bardo-media`'s, for those that also set custom scenes).
///
/// - JetBrains Mono: what terminal themes draw their interface in.
/// - Geist: Bancada's text, regular and semibold, the type scale's two
///   weights. Geist Tabular: its figures, which is the same face with the
///   figures of one width in place of the proportional ones, under a
///   family name of its own (`fonts/README.md`), as Caderno's are.
/// - Barlow: Palco's text and figures. Barlow Titling: Palco's headings
///   and titles, which is Barlow Condensed under a family name of its
///   own (`fonts/README.md`): the text system of Windows files a
///   family's widths under one name, and finds no "Barlow Condensed".
/// - Instrument Sans: Caderno's text. Instrument Sans Tabular: its
///   figures, which is the same face with the figures of one width in
///   place of the proportional ones, under a family name of its own
///   (`fonts/README.md`): a family is all a screen names for a figure.
const EMBEDDED_FONTS: [&[u8]; 16] = [
    include_bytes!("../../media/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../fonts/JetBrainsMono-SemiBold.ttf"),
    include_bytes!("../../media/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/GeistTabular-Regular.ttf"),
    include_bytes!("../fonts/GeistTabular-SemiBold.ttf"),
    include_bytes!("../../media/fonts/Barlow-Regular.ttf"),
    include_bytes!("../../media/fonts/Barlow-SemiBold.ttf"),
    include_bytes!("../fonts/BarlowTitling-Regular.ttf"),
    include_bytes!("../fonts/BarlowTitling-SemiBold.ttf"),
    include_bytes!("../fonts/InstrumentSans-Regular.ttf"),
    include_bytes!("../fonts/InstrumentSans-SemiBold.ttf"),
    include_bytes!("../fonts/InstrumentSansTabular-Regular.ttf"),
    include_bytes!("../fonts/InstrumentSansTabular-SemiBold.ttf"),
];

fn color(value: Rgb) -> Hsla {
    rgb(value.0).into()
}

/// What the interface paints with, ready for GPUI: the theme's colors and
/// the style's shapes and sizes. Sizes are in rem units, so they follow the
/// window's rem (the interface size).
#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    /// The four surface levels, each a step above the one before: the
    /// window's ground, a panel, what is raised on it (a card, a chosen
    /// segment) and an overlay (menus, popovers, dialogs).
    pub app: Hsla,
    pub surface: Hsla,
    pub raised: Hsla,
    pub overlay: Hsla,
    /// A card's ground: a panel's tone where an outline frames it, the
    /// raised tone where a style floats its cards with no outline, so a
    /// card on a panel still shows.
    pub card: Hsla,
    /// Whether a card has an outline and a bar a hairline under it; a
    /// style of floating cards draws neither under a base theme.
    pub lines: bool,
    /// Whether buttons, segments and a stage of the strip have fully
    /// round ends.
    pub round: bool,
    /// Whether the style draws no panels and no cards: `surface` is the
    /// ground, a column has a rule at its side, and a card is what it
    /// holds under a rule ([`crate::kit::card`]).
    pub flat: bool,
    /// The tone under what is open in place in a flat style; `None`
    /// where an outline stands in for it, and in the other styles, where
    /// a card holds what is open ([`crate::kit::opened`]).
    pub wash: Option<Hsla>,
    /// Whether what is open and the navigation take an outline in a flat
    /// style: under a terminal or a high contrast theme.
    pub open_outline: bool,
    /// Wells and fields, inside any level.
    pub sunken: Hsla,
    /// The ground the library draws its inputs and selects on, for what
    /// else holds a value ([`crate::kit::choice_button`]).
    pub field: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub border: Hsla,
    pub frame: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text2: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub accent_text: Hsla,
    pub accent_edge: Hsla,
    pub success: Hsla,
    pub success_bg: Hsla,
    pub warning: Hsla,
    pub warning_bg: Hsla,
    /// The fill of a bar that warns (a budget nearly spent).
    pub warning_fill: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
    pub info: Hsla,
    pub info_bg: Hsla,
    /// Focus rings, and the ring around what a guided tour lights.
    pub focus: Hsla,
    /// What dims the window around what a guided tour lights.
    pub scrim: Hsla,
    /// Corner radius of controls and wells.
    pub radius: Pixels,
    /// Corner radius of cards and panels.
    pub radius_lg: Pixels,
    /// Outline width of cards, wells and chips.
    pub border_width: Pixels,
    /// The window's rem (16 px at 100% interface size): what a size in
    /// rem units is drawn at, for the few places that take px.
    pub rem: Pixels,
    /// The size of each text role.
    pub caption: Rems,
    pub body: Rems,
    pub heading: Rems,
    pub title: Rems,
    pub display: Rems,
    pub reading: Rems,
    /// The height of a button, an input and a select, by the density.
    pub control: Rems,
    /// A control's padding on each side.
    pub control_pad: Rems,
    /// The height of a row of a list.
    pub row: Rems,
    /// The height of a row that carries a miniature.
    pub row_miniature: Rems,
    /// A panel's padding and the gap between what it holds.
    pub panel: Rems,
    /// The widths of the columns around a screen (the navigation, the
    /// inspector, the aside), in px at 100% interface size: an
    /// arrangement fits them to the window before it applies them.
    pub columns: Columns,
    /// The heights of the bars over a screen (the header, the tab row, the
    /// stage strip, the toolbar), in px at 100% interface size.
    pub bars: Bars,
    /// The slots of a video's miniature in a list of videos.
    pub miniatures: MiniatureSlots,
    /// The density's row with a miniature, in px at 100% interface size.
    pub row_miniature_px: f32,
}

impl Tokens {
    fn new(look: &Resolved) -> Self {
        let p: &Palette = &look.colors;
        let size = |px: f32| rems(look.rems(px));
        let role = |role: TextRole| rems(look.text_rems(role));
        Self {
            app: color(look.levels.ground),
            // A style with no panels stands its columns on the ground.
            surface: color(if look.flat {
                look.levels.ground
            } else {
                look.levels.panel
            }),
            raised: color(look.levels.raised),
            overlay: color(look.levels.overlay),
            card: color(if look.hairlines {
                look.levels.panel
            } else {
                look.levels.raised
            }),
            lines: look.hairlines,
            round: look.round_buttons,
            flat: look.flat,
            wash: look.wash.map(color),
            open_outline: look.open_outline,
            sunken: color(p.sunken),
            // The library's own once a theme is shown ([`show`]).
            field: color(p.sunken),
            hover: color(p.hover),
            selected: color(p.selected),
            border: color(p.border),
            frame: color(p.frame),
            border_strong: color(p.border_strong),
            text: color(p.text),
            text2: color(p.text2),
            accent: color(p.accent),
            on_accent: color(p.on_accent),
            accent_text: color(p.accent_text),
            accent_edge: color(p.accent_edge),
            success: color(p.success),
            success_bg: color(p.success_bg),
            warning: color(p.warning),
            warning_bg: color(p.warning_bg),
            warning_fill: color(p.warning_fill),
            danger: color(p.danger),
            danger_bg: color(p.danger_bg),
            info: color(p.info),
            info_bg: color(p.info_bg),
            focus: color(p.focus),
            scrim: color(p.scrim.rgb).opacity(f32::from(p.scrim.alpha) / 255.),
            // Corners and outlines stay in px at every interface size.
            radius: crate::kit::fixed(look.radius),
            radius_lg: crate::kit::fixed(look.radius_panel),
            border_width: crate::kit::fixed(look.outline),
            rem: Pixels::from(look.rem),
            caption: role(TextRole::Caption),
            body: role(TextRole::Body),
            heading: role(TextRole::Heading),
            title: role(TextRole::Title),
            display: role(TextRole::Display),
            reading: role(TextRole::Reading),
            control: size(look.sizes.control),
            control_pad: size(look.sizes.control_pad),
            row: size(look.sizes.row),
            row_miniature: size(look.sizes.row_miniature),
            panel: size(look.sizes.panel),
            columns: look.columns,
            bars: look.bars,
            miniatures: look.miniatures,
            row_miniature_px: look.sizes.row_miniature,
        }
    }

    /// `role`'s size.
    pub fn text(&self, role: TextRole) -> Rems {
        match role {
            TextRole::Caption => self.caption,
            TextRole::Body => self.body,
            TextRole::Heading => self.heading,
            TextRole::Title => self.title,
            TextRole::Display => self.display,
            TextRole::Reading => self.reading,
        }
    }
}

/// The shadow under an overlay, as GPUI draws it. Its sizes stay in px at
/// every interface size, like corners.
fn shadow(layers: &[bardo_app::ShadowLayer]) -> Vec<BoxShadow> {
    layers
        .iter()
        .map(|layer| {
            let fixed = crate::kit::fixed;
            BoxShadow::new(px(0.), fixed(layer.y), hsla(0., 0., 0., layer.alpha))
                .blur_radius(fixed(layer.blur))
                .spread_radius(fixed(layer.spread))
        })
        .collect()
}

/// The editor's palette (`docs/design/editor.md`), ready to paint with.
#[derive(Debug, Clone, Copy)]
pub struct EditorTokens {
    pub app: Hsla,
    pub panel: Hsla,
    pub raised: Hsla,
    pub raised_hover: Hsla,
    pub hairline: Hsla,
    pub outline: Hsla,
    pub text: Hsla,
    pub text2: Hsla,
    pub text3: Hsla,
    pub accent: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
    pub error_fill: Hsla,
    pub video_fill: Hsla,
    pub video_edge: Hsla,
    pub narration: Hsla,
    pub narration_fill: Hsla,
    pub music: Hsla,
    pub music_fill: Hsla,
    pub sfx_fill: Hsla,
    pub sfx_edge: Hsla,
    pub captions: Hsla,
    pub captions_ink: Hsla,
}

impl EditorTokens {
    fn new(p: &EditorPalette) -> Self {
        let t = &p.tracks;
        Self {
            app: color(p.app),
            panel: color(p.panel),
            raised: color(p.raised),
            raised_hover: color(p.raised_hover),
            hairline: color(p.hairline),
            outline: color(p.outline),
            text: color(p.text),
            text2: color(p.text2),
            text3: color(p.text3),
            accent: color(p.accent),
            warning: color(p.warning),
            error: color(p.error),
            error_fill: color(p.error_fill),
            video_fill: color(t.video_fill),
            video_edge: color(t.video_edge),
            narration: color(t.narration),
            narration_fill: color(t.narration_fill),
            music: color(t.music),
            music_fill: color(t.music_fill),
            sfx_fill: color(t.sfx_fill),
            sfx_edge: color(t.sfx_edge),
            captions: color(t.captions),
            captions_ink: color(t.captions_ink),
        }
    }
}

/// A role in the editor's palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorColor {
    App,
    Panel,
    Raised,
    RaisedHover,
    Hairline,
    Outline,
    Text,
    Text2,
    Text3,
    Accent,
    Warning,
    Error,
    ErrorFill,
    VideoFill,
    VideoEdge,
    Narration,
    NarrationFill,
    Music,
    MusicFill,
    SfxFill,
    SfxEdge,
    Captions,
    CaptionsInk,
}

impl EditorTokens {
    pub fn get(&self, ink: EditorColor) -> Hsla {
        match ink {
            EditorColor::App => self.app,
            EditorColor::Panel => self.panel,
            EditorColor::Raised => self.raised,
            EditorColor::RaisedHover => self.raised_hover,
            EditorColor::Hairline => self.hairline,
            EditorColor::Outline => self.outline,
            EditorColor::Text => self.text,
            EditorColor::Text2 => self.text2,
            EditorColor::Text3 => self.text3,
            EditorColor::Accent => self.accent,
            EditorColor::Warning => self.warning,
            EditorColor::Error => self.error,
            EditorColor::ErrorFill => self.error_fill,
            EditorColor::VideoFill => self.video_fill,
            EditorColor::VideoEdge => self.video_edge,
            EditorColor::Narration => self.narration,
            EditorColor::NarrationFill => self.narration_fill,
            EditorColor::Music => self.music,
            EditorColor::MusicFill => self.music_fill,
            EditorColor::SfxFill => self.sfx_fill,
            EditorColor::SfxEdge => self.sfx_edge,
            EditorColor::Captions => self.captions,
            EditorColor::CaptionsInk => self.captions_ink,
        }
    }
}

thread_local! {
    /// The editor's palette under the current theme, mirrored from [`Look`]
    /// so the editor's small element helpers can color without an `App`.
    /// Only [`show`] writes it, on the UI thread, before windows refresh.
    static EDITOR: Cell<Option<EditorTokens>> = const { Cell::new(None) };
}

thread_local! {
    /// The tokens on screen, mirrored from [`Look`] so the kit's text
    /// roles and sizes apply without an `App` in hand (a `Styled` helper
    /// has none). Only [`show`] writes it, on the UI thread, before
    /// windows refresh.
    static TOKENS: Cell<Option<Tokens>> = const { Cell::new(None) };
    /// Whether the library's Medium size class suits the style's
    /// controls; Small otherwise. See [`medium_controls`].
    static MEDIUM_CONTROLS: Cell<bool> = const { Cell::new(false) };
    /// The theme on screen, for what is colored by a theme without an
    /// `App` in hand (a project's swatch).
    static THEME: Cell<Option<UiTheme>> = const { Cell::new(None) };
    /// The shadow under an overlay; see [`overlay_shadow`].
    static OVERLAY_SHADOW: RefCell<Vec<BoxShadow>> = const { RefCell::new(Vec::new()) };
    static CARD_SHADOW: RefCell<Vec<BoxShadow>> = const { RefCell::new(Vec::new()) };
    static TITLES: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

/// The shadow under a card: a style that floats its cards, in a light
/// base theme. Empty everywhere else.
pub fn card_shadow() -> Vec<BoxShadow> {
    CARD_SHADOW.with_borrow(Clone::clone)
}

/// The family of the heading, title and display roles, where the style
/// on screen sets them apart from its other text.
pub fn titles_family() -> Option<SharedString> {
    TITLES.with_borrow(Clone::clone)
}

/// The shadow under an overlay (a menu, a popover, a dialog, a panel that
/// lies over the screen): the interface style's, one token every overlay
/// Bardo draws reads. Empty under terminal and high contrast themes, where
/// the overlay's outline stands in for it.
pub fn overlay_shadow() -> Vec<BoxShadow> {
    OVERLAY_SHADOW.with_borrow(Clone::clone)
}

/// The theme on screen. Before any theme is shown, the default look's.
pub fn theme_on_screen() -> UiTheme {
    THEME.get().unwrap_or(UiTheme::Graphite)
}

/// The tokens on screen. Before any theme is shown (a test that draws no
/// window), the default look's.
pub fn tokens() -> Tokens {
    TOKENS.get().unwrap_or_else(|| {
        Tokens::new(&bardo_app::resolve(
            UiStyle::default(),
            UiTheme::Graphite,
            Accent::default(),
            Density::default(),
        ))
    })
}

/// The library's size class the kit builds a stock control from, which
/// still sets its icon and inner gaps: Medium when the style's comfortable
/// control is taller than 32 px, Small otherwise, the same at every
/// density (#394).
pub fn medium_controls() -> bool {
    MEDIUM_CONTROLS.get()
}

/// An editor palette role in the current theme.
pub fn editor_color(role: EditorColor) -> Hsla {
    let tokens = EDITOR
        .get()
        .unwrap_or_else(|| EditorTokens::new(&EditorPalette::for_theme(UiTheme::Graphite)));
    tokens.get(role)
}

/// The look on screen (interface style, theme, accent and density) and
/// everything Bardo paints with besides gpui-kit.
pub struct Look {
    pub style: UiStyle,
    pub theme: UiTheme,
    /// The accent as chosen; what shows also depends on the theme and
    /// on the open project.
    pub accent: Accent,
    /// The open project's color, which the accent takes when it is the
    /// project's.
    pub project: Option<ProjectColor>,
    pub density: Density,
    /// The interface size as chosen, and the one on screen: a smaller
    /// one while the window is too small for the choice (#408).
    pub size: InterfaceSize,
    pub size_shown: InterfaceSize,
    pub tokens: Tokens,
    /// The platform's interface family, for a theme that asks for the
    /// system's font (high contrast): its text and its figures alike.
    system_font: SharedString,
}

impl Look {
    fn resolved(&self) -> Resolved {
        bardo_app::resolve_at(
            self.style,
            self.theme,
            self.accent,
            self.project,
            self.density,
            self.size_shown,
        )
    }
}

/// The window Bardo opens in, in px of the screen (a window's own size
/// is never the interface size's to move): the room the interface size
/// is fitted to before a window says its own.
pub const OPENING_WINDOW: (f32, f32) = (1260., 780.);

/// `px` of the window as the interface measures them: in px at 100%
/// interface size, the unit of a window's class, of a style's columns and
/// of every width a screen is fitted to (docs/spec/interface-styles.md,
/// "Interface size").
pub fn measure(px: Pixels) -> f32 {
    f32::from(px) / (f32::from(tokens().rem) / bardo_app::REM)
}

/// What a profile chose about colors and room, with the open project's
/// color: everything [`apply`] needs besides the interface style, which
/// comes with the arrangement (`layout::show`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choices {
    pub theme: UiThemePreference,
    pub accent: Accent,
    pub density: Density,
    /// The interface size as chosen; [`apply_in`] fits it to the window.
    pub size: InterfaceSize,
    pub project: Option<ProjectColor>,
}

impl Choices {
    /// `theme` with every other choice at its default.
    #[cfg(test)]
    pub fn themed(theme: UiThemePreference) -> Self {
        Self {
            theme,
            accent: Accent::default(),
            density: Density::default(),
            size: InterfaceSize::default(),
            project: None,
        }
    }

    /// `bardo`'s profile's, and its open project's color.
    pub fn of(bardo: &bardo_app::Bardo) -> Self {
        Self {
            theme: bardo.ui_theme(),
            accent: bardo.ui_accent(),
            density: bardo.ui_density(),
            size: bardo.ui_size(),
            project: bardo.open_project_color(),
        }
    }
}

impl Global for Look {}

/// The current look. Every Bardo element that is not a stock component
/// reads its colors here, so a theme change repaints it too.
pub fn look(cx: &App) -> &Look {
    cx.global::<Look>()
}

/// The system's light/dark setting as the window sees it.
pub fn system_mode(window: &Window) -> ThemeMode {
    mode_of(window.appearance())
}

fn mode_of(appearance: WindowAppearance) -> ThemeMode {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
        WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
    }
}

/// Embeds Bardo's fonts and shows `style` under `choices`, in the theme
/// they pick for the system's current appearance. Call once, after
/// `gpui_kit::init`.
pub fn init(style: UiStyle, choices: Choices, cx: &mut App) {
    let fonts = EMBEDDED_FONTS
        .iter()
        .map(|&font| Cow::Borrowed(font))
        .collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        // Text then falls back to the platform's fonts.
        tracing::warn!("could not load the embedded fonts: {error}");
    }
    let theme = Theme::global(cx);
    let system_font = theme.font_family.clone();
    // A first guess before any window exists; the shell confirms it with
    // its window's appearance once it opens.
    let chosen = choices.theme.resolve(mode_of(cx.window_appearance()));
    let Choices {
        accent,
        density,
        size,
        project,
        ..
    } = choices;
    let size_shown = size.shown_in(OPENING_WINDOW.0, OPENING_WINDOW.1);
    let resolved = bardo_app::resolve_at(style, chosen, accent, project, density, size_shown);
    cx.set_global(Look {
        style,
        theme: chosen,
        accent,
        project,
        density,
        size,
        size_shown,
        tokens: Tokens::new(&resolved),
        system_font,
    });
    show(chosen, cx);
}

/// Repaints every window in `style`'s shapes and sizes, keeping the
/// theme.
pub fn restyle(style: UiStyle, cx: &mut App) {
    if cx
        .try_global::<Look>()
        .is_some_and(|look| look.style != style)
    {
        cx.global_mut::<Look>().style = style;
        show(look(cx).theme, cx);
    }
}

/// Repaints every window at `density`, keeping the style and the theme.
#[cfg(test)]
pub fn set_density(density: Density, cx: &mut App) {
    if density != look(cx).density {
        cx.global_mut::<Look>().density = density;
        show(look(cx).theme, cx);
    }
}

/// Shows `choices` while the system is in `mode`: the theme they pick,
/// the accent, the density. Windows repaint only when one of them moved,
/// so this is cheap to call whenever the profile or the open project may
/// have changed. Screens keep their state: only what they are painted
/// with changes.
#[cfg(test)]
pub fn apply(choices: Choices, mode: ThemeMode, cx: &mut App) {
    apply_in(choices, mode, OPENING_WINDOW, cx);
}

/// [`apply`] in a window of `window` px (its width and height): the
/// interface size shows as chosen, or the largest one under it the window
/// has room for (`InterfaceSize::shown_in`), so the window's own changes
/// of size come through here too.
pub fn apply_in(choices: Choices, mode: ThemeMode, window: (f32, f32), cx: &mut App) {
    let theme = choices.theme.resolve(mode);
    let size_shown = choices.size.shown_in(window.0, window.1);
    let now = look(cx);
    if (
        theme,
        choices.accent,
        choices.density,
        choices.project,
        size_shown,
    ) == (
        now.theme,
        now.accent,
        now.density,
        now.project,
        now.size_shown,
    ) {
        // The choice itself may have moved under the same size on screen.
        if now.size != choices.size {
            cx.global_mut::<Look>().size = choices.size;
        }
        return;
    }
    let look = cx.global_mut::<Look>();
    look.accent = choices.accent;
    look.density = choices.density;
    look.project = choices.project;
    look.size = choices.size;
    look.size_shown = size_shown;
    show(theme, cx);
}

/// Repaints every window in `theme`, under the style and density on
/// screen.
pub fn show(theme: UiTheme, cx: &mut App) {
    let look = cx.global_mut::<Look>();
    look.theme = theme;
    let resolved = look.resolved();
    #[cfg(feature = "qa-plant")]
    let resolved = crate::kit::plant::colors(resolved);
    look.tokens = Tokens::new(&resolved);
    OVERLAY_SHADOW.set(shadow(&resolved.overlay_shadow));
    CARD_SHADOW.set(shadow(&resolved.card_shadow));
    TITLES.set(match &resolved.titles {
        Some(UiFont::Embedded(family)) => Some(SharedString::from(family.clone())),
        Some(UiFont::System) | None => None,
    });
    let comfortable =
        bardo_app::resolve(look.style, theme, look.accent, Density::Comfortable).sizes;
    THEME.set(Some(theme));
    MEDIUM_CONTROLS.set(comfortable.control > 32.);
    EDITOR.set(Some(EditorTokens::new(&EditorPalette::for_theme(theme))));
    let config = Rc::new(config(theme, &resolved, look.system_font.clone()));
    // `update` re-syncs gpui-kit's token copies and refreshes every window.
    Theme::update(cx, |gpui_theme| {
        gpui_theme.apply_config(&config);
        // The kit draws the ring of every stock control, so that one an
        // edge would cut closes inside it (`kit/reach.rs`, #931).
        gpui_theme.focus_ring = false;
    });
    let field = Theme::global(cx).input_background();
    let look = cx.global_mut::<Look>();
    look.tokens.field = field;
    TOKENS.set(Some(look.tokens));
}

fn hex(value: Rgb) -> Option<SharedString> {
    Some(format!("#{:06X}", value.0).into())
}

/// The gpui-kit theme for `theme` as `look` resolved it: Bardo's tokens on
/// gpui-kit's keys.
///
/// Figures take the library's monospace key, which only a terminal theme
/// fills with a monospace family: a theme on the system's font draws its
/// figures in that font too, never the platform's monospace one, which
/// would leave a gap each side of an amount's mark and change face
/// mid-line (#644).
fn config(theme: UiTheme, look: &Resolved, system_font: SharedString) -> ThemeConfig {
    let family = |font: &UiFont| match font {
        UiFont::Embedded(family) => SharedString::from(family.clone()),
        UiFont::System => system_font.clone(),
    };
    let font = family(&look.family);
    let mono = family(&look.figures);
    ThemeConfig {
        is_default: false,
        name: SharedString::new_static(theme.code()),
        mode: match theme.mode() {
            ThemeMode::Light => gpui_kit::component::ThemeMode::Light,
            ThemeMode::Dark => gpui_kit::component::ThemeMode::Dark,
        },
        // The library sets the window's rem from this on every frame: the
        // rem is the interface size and never a style's (#394).
        font_size: Some(look.rem),
        font_family: Some(font),
        mono_font_family: Some(mono),
        mono_font_size: None,
        radius: Some(look.radius.round() as usize),
        radius_lg: Some(look.radius_panel.round() as usize),
        // The library's own soft shadows go where the style's overlay
        // shadow does; terminal and high contrast themes separate
        // surfaces by tone, frame and outline alone.
        shadow: Some(!look.overlay_shadow.is_empty()),
        colors: colors(&look.colors),
        highlight: None,
    }
}

fn colors(p: &Palette) -> ThemeConfigColors {
    // Some of its fields are private, so no struct literal.
    let mut c = ThemeConfigColors::default();
    c.background = hex(p.app);
    c.foreground = hex(p.text);
    c.border = hex(p.border);
    c.input = hex(p.border_strong);
    c.ring = hex(p.focus);
    c.caret = hex(p.text);
    c.selection = hex(p.selected);
    c.muted = hex(p.sunken);
    c.muted_foreground = hex(p.text2);
    c.accent = hex(p.hover);
    c.accent_foreground = hex(p.text);
    c.group_box = hex(p.surface);
    c.group_box_foreground = hex(p.text);
    c.group_box_title_foreground = hex(p.text2);
    c.popover = hex(p.overlay);
    c.popover_foreground = hex(p.text);
    c.primary = hex(p.accent);
    c.primary_foreground = hex(p.on_accent);
    c.button_primary = hex(p.accent);
    c.button_primary_foreground = hex(p.on_accent);
    c.secondary = hex(p.raised);
    c.secondary_foreground = hex(p.text);
    c.secondary_hover = hex(p.hover);
    c.button = hex(p.raised);
    c.button_foreground = hex(p.text);
    c.button_hover = hex(p.hover);
    // Pressed, switched on, or with its menu open: the library's default
    // is most of the outline's color, too close to the text's under high
    // contrast (#779).
    c.button_active = hex(p.selected);
    // Status colors are inks first (Bardo writes state with them), so
    // a fill takes the surface's color for its text.
    c.success = hex(p.success);
    c.success_foreground = hex(p.surface);
    c.warning = hex(p.warning);
    c.warning_foreground = hex(p.surface);
    c.danger = hex(p.danger);
    c.danger_foreground = hex(p.surface);
    c.info = hex(p.info);
    c.info_foreground = hex(p.surface);
    c.link = hex(p.accent_text);
    c.link_hover = hex(p.accent_text);
    c.link_active = hex(p.accent_text);
    c.list = hex(p.surface);
    c.list_hover = hex(p.hover);
    c.list_active = hex(p.selected);
    c.list_active_border = hex(p.accent_edge);
    c.list_even = hex(p.surface);
    c.list_head = hex(p.sunken);
    c.table = hex(p.surface);
    c.table_hover = hex(p.hover);
    c.table_active = hex(p.selected);
    c.table_active_border = hex(p.accent_edge);
    c.table_even = hex(p.surface);
    c.table_head = hex(p.sunken);
    c.table_head_foreground = hex(p.text2);
    c.table_row_border = hex(p.border);
    c.tab_bar = hex(p.app);
    c.tab = hex(p.app);
    c.tab_active = hex(p.surface);
    c.tab_foreground = hex(p.text2);
    c.tab_active_foreground = hex(p.text);
    c.sidebar = hex(p.surface);
    c.sidebar_foreground = hex(p.text);
    c.sidebar_border = hex(p.border);
    c.sidebar_accent = hex(p.selected);
    c.sidebar_accent_foreground = hex(p.text);
    c.sidebar_primary = hex(p.accent);
    c.sidebar_primary_foreground = hex(p.on_accent);
    c.title_bar = hex(p.surface);
    c.title_bar_border = hex(p.border);
    c.description_list_label = hex(p.sunken);
    c.description_list_label_foreground = hex(p.text2);
    c.progress_bar = hex(p.accent);
    c.slider_bar = hex(p.accent);
    c.slider_thumb = hex(p.raised);
    c.switch = hex(p.accent);
    c.switch_thumb = hex(p.raised);
    c.skeleton = hex(p.hover);
    c.drag_border = hex(p.accent);
    c.drop_target = hex(p.selected);
    c.scrollbar_thumb = hex(p.border_strong);
    c.scrollbar_thumb_hover = hex(p.text3);
    c.window_border = hex(p.frame);
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use bardo_app::bardo_domain::ThemeFamily;

    #[test]
    fn figures_on_the_system_font_are_drawn_in_it() {
        // High contrast keeps the platform's font: its amounts too (#644).
        let system = SharedString::new_static("Segoe UI");
        for &style in UiStyle::ALL {
            for theme in UiTheme::ALL {
                let look = bardo_app::resolve(style, theme, Accent::Automatic, Density::default());
                let config = config(theme, &look, system.clone());
                if look.family == UiFont::System {
                    assert_eq!(
                        config.mono_font_family,
                        Some(system.clone()),
                        "{style} {theme}"
                    );
                }
                if theme.family() != ThemeFamily::Terminal {
                    let figures = config.mono_font_family.clone().unwrap_or_default();
                    assert!(!figures.contains("Mono"), "{style} {theme}: {figures}");
                }
            }
        }
    }
}
