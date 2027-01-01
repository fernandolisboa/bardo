//! The Appearance choices (issue #404) as Settings › Appearance and the
//! title bar's Appearance panel both show them: saving a choice and
//! showing it at once, an interface style's card, and the accent control.
//! One place, so the two never differ in what a choice does or says.
//! Nothing here counts the interface styles or the project colors: a new
//! one is one more card or swatch, and the cards wrap into rows.

use std::rc::Rc;

use bardo_app::bardo_domain::{
    Accent, Density, InterfaceSize, ModeChoice, ProjectColor, ThemeFamily, ThemeMode, UiStyle,
    UiTheme, UiThemePreference,
};
use bardo_app::{Bardo, Text};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::SelectState;
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Entity, Hsla, Pixels, SharedString, Window, div, rgb};

use crate::appearance::{self, look};
use crate::kit::{self, TextRoles as _};
use crate::layout;
use crate::shell::tr;

/// One theme in a picker of the themes of one mode.
#[derive(Clone)]
pub(crate) struct ThemeChoice {
    value: UiTheme,
    title: SharedString,
}

impl SearchableListItem for ThemeChoice {
    type Value = UiTheme;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &UiTheme {
        &self.value
    }
}

pub(crate) type ThemeSelect = Entity<SelectState<SearchableVec<ThemeChoice>>>;

/// The themes that fit `mode`'s slot, by name.
pub(crate) fn theme_choices(bardo: &Bardo, mode: ThemeMode) -> SearchableVec<ThemeChoice> {
    SearchableVec::new(
        UiTheme::of_mode(mode)
            .map(|value| ThemeChoice {
                value,
                title: tr(bardo, Text::UiThemeName(value)),
            })
            .collect::<Vec<_>>(),
    )
}

/// Shows what `bardo`'s profile chose, with the open project's color:
/// the theme of the mode showing, the accent, the density and the
/// interface size, fitted to the window. Cheap when nothing moved, so
/// whoever changes a choice, switches the project, hears Windows change
/// its mode or sees the window change its size calls it.
pub(crate) fn show(bardo: &Entity<Bardo>, window: &Window, cx: &mut App) {
    let choices = appearance::Choices::of(bardo.read(cx));
    let room = window.viewport_size();
    appearance::apply_in(
        choices,
        appearance::system_mode(window),
        (room.width.into(), room.height.into()),
        cx,
    );
}

/// Saves one choice through `save` and shows the look it gives at once.
/// On failure the look on screen stays and `failed` is what to say.
fn change(
    bardo: &Entity<Bardo>,
    save: impl FnOnce(&mut Bardo) -> Result<(), bardo_app::AppError>,
    failed: Text,
    window: &Window,
    cx: &mut App,
) -> Result<(), Text> {
    let saved = bardo.update(cx, |bardo, cx| {
        let saved = save(bardo);
        cx.notify();
        saved
    });
    saved.map_err(|_| failed)?;
    show(bardo, window, cx);
    Ok(())
}

/// Saves how the theme is picked and shows the theme it picks now.
pub(crate) fn set_theme(
    bardo: &Entity<Bardo>,
    preference: UiThemePreference,
    window: &Window,
    cx: &mut App,
) -> Result<(), Text> {
    change(
        bardo,
        |bardo| bardo.set_ui_theme(preference),
        Text::UiThemeNotSaved,
        window,
        cx,
    )
}

/// Saves which of the two themes shows.
pub(crate) fn set_mode(
    bardo: &Entity<Bardo>,
    mode: ModeChoice,
    window: &Window,
    cx: &mut App,
) -> Result<(), Text> {
    let preference = bardo.read(cx).ui_theme().with_mode(mode);
    set_theme(bardo, preference, window, cx)
}

/// Saves `theme` as the theme of its own mode; the mode stays.
pub(crate) fn set_theme_of_mode(
    bardo: &Entity<Bardo>,
    theme: UiTheme,
    window: &Window,
    cx: &mut App,
) -> Result<(), Text> {
    let preference = bardo.read(cx).ui_theme().with_theme(theme);
    set_theme(bardo, preference, window, cx)
}

/// Saves the accent and paints with it at once.
pub(crate) fn set_accent(
    bardo: &Entity<Bardo>,
    accent: Accent,
    window: &Window,
    cx: &mut App,
) -> Result<(), Text> {
    change(
        bardo,
        |bardo| bardo.set_ui_accent(accent),
        Text::AccentNotSaved,
        window,
        cx,
    )
}

/// Saves the density and fits every screen to it at once.
pub(crate) fn set_density(
    bardo: &Entity<Bardo>,
    density: Density,
    window: &Window,
    cx: &mut App,
) -> Result<(), Text> {
    change(
        bardo,
        |bardo| bardo.set_ui_density(density),
        Text::DensityNotSaved,
        window,
        cx,
    )
}

/// Saves the interface size and draws every screen at it at once, or at
/// the largest size under it the window has room for.
pub(crate) fn set_size(
    bardo: &Entity<Bardo>,
    size: InterfaceSize,
    window: &Window,
    cx: &mut App,
) -> Result<(), Text> {
    change(
        bardo,
        |bardo| bardo.set_ui_size(size),
        Text::InterfaceSizeNotSaved,
        window,
        cx,
    )
}

/// Saves the interface style and arranges every screen in it at once.
pub(crate) fn set_style(bardo: &Entity<Bardo>, style: UiStyle, cx: &mut App) -> Result<(), Text> {
    let saved = bardo.update(cx, |bardo, cx| {
        let saved = bardo.set_ui_style(style);
        cx.notify();
        saved
    });
    saved.map_err(|_| Text::UiStyleNotSaved)?;
    let scenes = bardo.read(cx).scenes_form();
    layout::show(style, scenes, cx);
    Ok(())
}

/// What a choice of the group runs.
pub(crate) type OnPick<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// Where an interface style's card is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardFor {
    /// Settings › Appearance: the sketch, the name and one line about it.
    Settings,
    /// The Appearance panel: the sketch over the name.
    Panel,
}

/// A small drawing of where `style` puts things.
fn style_sketch(style: UiStyle, cx: &App) -> AnyElement {
    let t = look(cx).tokens;
    let block = |color: Hsla| div().rounded(t.radius).bg(color);
    // A panel's tone, also while the style on screen draws no panels.
    let panel = t.wash.unwrap_or(if t.flat { t.card } else { t.surface });
    match style {
        UiStyle::Bancada => h_flex()
            .size_full()
            .gap(kit::scaled(6.))
            .child(
                v_flex()
                    .w(kit::scaled(34.))
                    .h_full()
                    .gap_1()
                    .p_1()
                    .bg(panel)
                    .child(block(t.accent).w_full().h(kit::scaled(5.)))
                    .child(block(t.border_strong).w_full().h(kit::scaled(5.)))
                    .child(block(t.border_strong).w_full().h(kit::scaled(5.))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap_1()
                    .py_1()
                    .child(
                        block(t.border_strong)
                            .w(kit::scaled(60.))
                            .max_w_full()
                            .h(kit::scaled(6.)),
                    )
                    .child(div().grid().grid_cols(3).gap_1().children((0..6).map(|ix| {
                        block(if ix == 2 { t.accent } else { t.sunken })
                            .h(kit::scaled(18.))
                            .border(t.border_width)
                            .border_color(t.border)
                    }))),
            )
            .child(block(panel).w(kit::scaled(40.)).h_full())
            .into_any_element(),
        // A floating navigation, a strip of round stages, pictures in
        // front and the inspector as a card.
        UiStyle::Palco => {
            // Outlined: in high contrast a card has the ground's color.
            let card = |color: Hsla| {
                div()
                    .rounded(t.radius_lg)
                    .bg(color)
                    .border(t.border_width)
                    .border_color(t.border)
            };
            h_flex()
                .size_full()
                .gap(kit::scaled(6.))
                .p_1()
                .child(
                    card(panel)
                        .flex()
                        .flex_col()
                        .w(kit::scaled(30.))
                        .h_full()
                        .gap_1()
                        .p_1()
                        .child(block(t.accent).w_full().h(kit::scaled(5.)))
                        .child(block(t.border_strong).w_full().h(kit::scaled(5.)))
                        .child(block(t.border_strong).w_full().h(kit::scaled(5.))),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .gap_1()
                        .child(h_flex().gap_1().children((0..3).map(|ix| {
                            div()
                                .rounded_full()
                                .bg(if ix == 0 { t.accent } else { t.border_strong })
                                .w(kit::scaled(18.))
                                .h(kit::scaled(6.))
                        })))
                        .child(
                            div()
                                .grid()
                                .grid_cols(2)
                                .grid_rows(2)
                                .gap_1()
                                .flex_1()
                                .min_h_0()
                                // As high as the sketch leaves them: the
                                // panel's is lower than Settings' (#880).
                                .children((0..4).map(|ix| {
                                    card(if ix == 0 { t.accent } else { t.card }).min_h_0()
                                })),
                        ),
                )
                .child(card(panel).w(kit::scaled(34.)).h_full())
                .into_any_element()
        }
        // A column of text for navigation, then rows between rules, one
        // of them open on the wash.
        UiStyle::Caderno => {
            let line = |color: Hsla, width: f32| {
                div()
                    .rounded_full()
                    .bg(color)
                    .w(kit::scaled(width))
                    .max_w_full()
                    .h(kit::scaled(3.))
            };
            let row = || {
                h_flex()
                    .h(kit::scaled(10.))
                    .items_center()
                    .border_b(t.border_width)
                    .border_color(t.border_strong)
                    .child(line(t.border_strong, 54.))
            };
            h_flex()
                .size_full()
                .gap(kit::scaled(10.))
                .p_1()
                .child(
                    v_flex()
                        .w(kit::scaled(30.))
                        .h_full()
                        .gap(kit::scaled(5.))
                        .py_1()
                        .child(line(t.accent, 24.))
                        .child(line(t.border_strong, 18.))
                        .child(line(t.border_strong, 22.))
                        .child(line(t.border_strong, 14.)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .py_1()
                        .child(
                            block(t.text2)
                                .w(kit::scaled(44.))
                                .max_w_full()
                                .h(kit::scaled(6.))
                                .mb_1(),
                        )
                        .child(row())
                        .child(
                            div()
                                .flex_none()
                                .my(kit::scaled(2.))
                                .rounded(t.radius)
                                .bg(panel)
                                .border(t.border_width)
                                .border_color(if t.wash.is_some() {
                                    gpui_kit::transparent_black()
                                } else {
                                    t.frame
                                })
                                .p(kit::scaled(3.))
                                .flex()
                                .flex_col()
                                .gap(kit::scaled(3.))
                                .child(line(t.accent, 30.))
                                .child(line(t.border_strong, 70.)),
                        )
                        .child(row()),
                )
                .into_any_element()
        }
    }
}

/// The dot of a choice among cards: filled when chosen.
pub(crate) fn radio(on: bool, cx: &App) -> impl IntoElement + use<> {
    let t = look(cx).tokens;
    div()
        .flex_none()
        .size(kit::scaled(16.))
        .rounded_full()
        .bg(t.raised)
        .border_color(if on { t.accent } else { t.border_strong })
        .map(|dot| {
            if on {
                dot.border(kit::fixed(5.))
            } else {
                dot.border_1()
            }
        })
}

/// The least a style card in Settings is wide before the row of cards
/// wraps, in px at 100%: three fit beside each other at a 1000 px
/// window in every interface style (#643).
const SETTINGS_CARD_AT_LEAST: f32 = 200.;
/// The most a style card in Settings is wide: a card alone on its line
/// does not run the page's width.
const SETTINGS_CARD_AT_MOST: f32 = 320.;
/// A style card's width in the Appearance panel, in px at 100%.
const PANEL_CARD: f32 = 124.;

/// The round corners of a sample at the top of a choice's card: the
/// card's own, inside its outline. A card clips what it holds to a
/// rectangle, so the sample rounds itself (#880).
pub(crate) fn sample_corner(chosen: bool, cx: &App) -> Pixels {
    let t = look(cx).tokens;
    let outline = if chosen {
        kit::fixed(CHOSEN_OUTLINE)
    } else {
        t.border_width
    };
    (t.radius_lg - outline).max(Pixels::ZERO)
}

/// The outline of the chosen card (`border_2`).
const CHOSEN_OUTLINE: f32 = 2.;

/// One card per interface style, however many there are, each a sketch of
/// its arrangement and its name; the chosen one has the selection's edge
/// and its name in the strong weight. The cards wrap into rows, and the
/// arrow keys move among them.
pub(crate) fn style_cards(
    bardo: &Entity<Bardo>,
    card: CardFor,
    on_pick: OnPick<UiStyle>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let t = look(cx).tokens;
    let (chosen_style, texts) = {
        let bardo = bardo.read(cx);
        let texts: Vec<(SharedString, SharedString)> = UiStyle::ALL
            .iter()
            .map(|style| {
                (
                    tr(bardo, Text::UiStyleName(*style)),
                    tr(bardo, Text::UiStyleDescription(*style)),
                )
            })
            .collect();
        (bardo.ui_style(), texts)
    };
    let count = UiStyle::ALL.len();
    let sketch_height = match card {
        CardFor::Settings => 84.,
        CardFor::Panel => 64.,
    };
    let mut cards = Vec::with_capacity(count);
    for (ix, (style, (name, description))) in UiStyle::ALL.iter().zip(texts).enumerate() {
        let style = *style;
        let chosen = style == chosen_style;
        let label = h_flex()
            .gap_2()
            .items_center()
            .when(card == CardFor::Settings, |row| {
                row.child(radio(chosen, cx))
            })
            .child(
                div()
                    .text_body()
                    .when(chosen || card == CardFor::Settings, |name| {
                        name.font_semibold()
                    })
                    .child(name.clone()),
            );
        // In Settings the cards share the row's width, each as tall as the
        // tallest (#643); in the panel each keeps its own width.
        let content = v_flex()
            .map(|content| match card {
                CardFor::Settings => content.size_full().min_w_0(),
                CardFor::Panel => content.w(kit::scaled(PANEL_CARD)),
            })
            .overflow_hidden()
            .rounded(t.radius_lg)
            .border(t.border_width)
            .border_color(if chosen { t.accent_edge } else { t.frame })
            .when(chosen, |card| card.border_2())
            .bg(t.surface)
            .hover(|card| card.border_color(t.accent_edge))
            .child(
                div()
                    .h(kit::scaled(sketch_height))
                    .p_2()
                    .rounded_t(sample_corner(chosen, cx))
                    .bg(t.app)
                    .child(style_sketch(style, cx)),
            )
            .child(
                v_flex()
                    .w_full()
                    .flex_1()
                    .px(kit::scaled(10.))
                    .py_2()
                    .gap(kit::scaled(2.))
                    .border_t_1()
                    .border_color(t.border)
                    .child(label)
                    .when(card == CardFor::Settings, |text| {
                        text.child(div().text_caption().text_color(t.text2).child(description))
                    }),
            );
        let on_pick = Rc::clone(&on_pick);
        let id = match card {
            CardFor::Settings => ("interface-style-card", style as usize),
            CardFor::Panel => ("interface-style-choice", style as usize),
        };
        let choice = kit::choice(
            id,
            name,
            chosen,
            content,
            move |window, cx| on_pick(style, window, cx),
            window,
            cx,
        )
        .rounded(t.radius_lg);
        cards.push(match card {
            // Three across where the page has the room (at a 1000 px
            // window); two and one, then one a row, where it has not.
            CardFor::Settings => kit::in_group(choice.flex_1().min_w_0(), ix, count)
                .flex_grow(1.)
                .flex_shrink(1.)
                .flex_basis(kit::scaled(SETTINGS_CARD_AT_LEAST))
                .min_w_0()
                .max_w(kit::scaled(SETTINGS_CARD_AT_MOST)),
            CardFor::Panel => kit::in_group(choice, ix, count),
        });
    }
    h_flex()
        .w_full()
        .flex_wrap()
        .items_stretch()
        .gap_3()
        .children(cards)
        .into_any_element()
}

/// The side of a swatch of the accent control, in px at 100%.
const SWATCH: f32 = 20.;

/// The accent control: *Automatic* and *The open project's* as two small
/// buttons, then a round swatch per project color, each named to screen
/// readers, on hover and on focus, the chosen one ringed. A color is
/// named as a project color, never as a theme. Under a theme that brings
/// its own accent the control shows that accent alone and says why; the
/// stored choice is kept and nothing here changes it.
pub(crate) fn accent_control(
    bardo: &Entity<Bardo>,
    id: &'static str,
    on_pick: OnPick<Accent>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (theme, t) = (look(cx).theme, look(cx).tokens);
    let note = |text: SharedString| div().text_caption().text_color(t.text2).child(text);
    if theme.family() != ThemeFamily::Base {
        let own = bardo_app::palette(theme).accent;
        let why = tr(bardo.read(cx), Text::AppearanceAccentOfTheme);
        // The line wraps beside the swatch: in a terminal theme's font it
        // is wider than the Appearance panel (#409).
        return h_flex()
            .gap_2()
            .items_start()
            .child(
                div()
                    .flex_none()
                    .size(kit::scaled(SWATCH))
                    .rounded_full()
                    .bg(Hsla::from(rgb(own.0))),
            )
            .child(div().flex_1().min_w_0().child(note(why)))
            .into_any_element();
    }
    let kinds = [Accent::Automatic, Accent::Project];
    let (chosen, kind_names, color_names, said) = {
        let bardo = bardo.read(cx);
        let chosen = bardo.ui_accent();
        // What the choice gives when it is not a color in sight: the
        // chosen color's name, or that no project is open.
        let said = match chosen {
            Accent::Project if bardo.open_project_color().is_none() => {
                Some(tr(bardo, Text::AppearanceAccentNoProject))
            }
            Accent::Color(color) => Some(tr(bardo, Text::ProjectColorName(color))),
            _ => None,
        };
        (
            chosen,
            kinds.map(|accent| tr(bardo, Text::AccentName(accent))),
            ProjectColor::ALL.map(|color| tr(bardo, Text::AccentName(Accent::Color(color)))),
            said,
        )
    };
    let pick_kind = Rc::clone(&on_pick);
    let kind_buttons = kit::segmented(
        id,
        kind_names,
        kinds.into_iter().position(|accent| accent == chosen),
        move |picked: &usize, window, cx| {
            if let Some(accent) = kinds.get(*picked) {
                pick_kind(*accent, window, cx);
            }
        },
        cx,
    );
    let count = ProjectColor::ALL.len();
    // Apart from the two buttons' ids, which are `id` and their place.
    let colors_id = SharedString::from(format!("{id}-color"));
    let mut swatches = Vec::with_capacity(count);
    for (ix, (color, name)) in ProjectColor::ALL.into_iter().zip(color_names).enumerate() {
        let accent = Accent::Color(color);
        let picked = chosen == accent;
        let on_pick = Rc::clone(&on_pick);
        let swatch = div()
            .p(kit::scaled(1.))
            .rounded_full()
            .border_2()
            .border_color(if picked {
                t.text
            } else {
                gpui_kit::transparent_black()
            })
            .child(kit::project_swatch(color, SWATCH - 6.));
        swatches.push(kit::in_group(
            kit::choice(
                gpui_kit::ElementId::NamedInteger(colors_id.clone(), ix as u64),
                name,
                picked,
                swatch,
                move |window, cx| on_pick(accent, window, cx),
                window,
                cx,
            )
            .rounded_full(),
            ix,
            count,
        ));
    }
    v_flex()
        .min_w_0()
        .gap_1()
        .child(
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(kind_buttons)
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(kit::scaled(2.))
                        .items_center()
                        .children(swatches),
                ),
        )
        .children(said.map(note))
        .into_any_element()
}
