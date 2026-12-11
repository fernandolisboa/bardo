//! Shared pieces that carry the presentation rules (issue #59): tonal
//! surfaces, state as icon + label + color, explanations and provenance
//! behind a click. Colors come from the current [`look`], so every piece
//! repaints with the theme.
//!
//! The kit is also where sizes are written (issue #396, ADR-0053):
//!
//! - **Text** takes a role of the type scale, never a number: the
//!   [`TextRoles`] helpers (`text_caption`, `text_body`, `text_heading`,
//!   `text_title`, `text_display`), in regular or in GPUI's
//!   `font_semibold`, the scale's two weights.
//! - **Stock controls** are built here: [`button`], [`icon_button`],
//!   [`input`] and [`select`] give each the interface style's height, side
//!   padding, corners and text role at the density on screen. No screen
//!   builds one or names a size class.
//! - **Other sizes** go through [`scaled`] (px at 100% interface size,
//!   applied in rem units, so it follows the interface size) or [`fixed`]
//!   (what stays in px by rule: a hairline, the focus ring, a picture).
//! - **Spacing** is GPUI's rem helpers on the scale's seven steps (`_1` to
//!   `_6` and `_8`); what a density moves is on the kit's [`panel`] and
//!   [`list_row`].
//!
//! `cargo xtask lint-sizes` holds the rest of the interface to it.

use std::rc::Rc;

use bardo_app::bardo_domain::{Channel, ProjectColor, ThemeFamily};
use bardo_app::{Bardo, ProjectFilter, Side, Text, TextRole, TourAnchor};
use gpui_kit::component::IndexPath;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::searchable_list::{
    SearchableListDelegate, SearchableListItem, SearchableVec,
};
use gpui_kit::component::select::{Select, SelectState};
use gpui_kit::component::{Icon, IconName, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, BoxShadow, Div, ElementId, Entity, Hsla, Pixels, Rems, ScrollHandle,
    SharedString, Stateful, Window, div, rems,
};

use crate::appearance::{look, medium_controls, tokens};
use crate::tour::Anchored as _;

/// A size written as px at 100% interface size and applied in rem units,
/// so it follows the interface size: a width, a height, an icon, a
/// padding off the spacing scale.
pub fn scaled(px_at_100: f32) -> Rems {
    rems(px_at_100 / bardo_app::REM)
}

/// A size that stays in px at every interface size, by rule: a hairline,
/// an outline, the focus ring, a corner, a picture shown for review.
pub fn fixed(px: f32) -> Pixels {
    Pixels::from(px)
}

/// Text by its role in the type scale (CONTEXT.md, "Type scale"). The
/// interface style gives each role its size; nothing outside the kit
/// writes a text size.
pub trait TextRoles: Styled + Sized {
    /// `role`'s size.
    fn text_role(self, role: TextRole) -> Self {
        self.text_size(tokens().text(role))
    }

    /// Column heads, labels, counters, times, secondary lines.
    fn text_caption(self) -> Self {
        self.text_role(TextRole::Caption)
    }

    /// Everything else.
    fn text_body(self) -> Self {
        self.text_role(TextRole::Body)
    }

    /// Titles of rows, cards, sections and the inspector.
    fn text_heading(self) -> Self {
        self.text_role(TextRole::Heading)
    }

    /// The screen's title.
    fn text_title(self) -> Self {
        self.text_role(TextRole::Title)
    }

    /// A featured title or figure.
    fn text_display(self) -> Self {
        self.text_role(TextRole::Display)
    }
}

impl<T: Styled> TextRoles for T {}

/// What a button is for (the screen says it; a style only draws it):
/// the screen's one primary action, an ordinary action, a quiet one (text
/// only) or one that destroys something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Primary,
    Secondary,
    Quiet,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "no button of the shell destroys anything; screens name it as they move to the kit"
        )
    )]
    Danger,
}

/// The stock button's frame at the style's sizes: the height and side
/// padding of the density on screen and the style's corners, set through
/// `Styled`, which the button applies after its size class (#394). The
/// class still sets the icon's size and the inner gaps.
fn stock_button(id: impl Into<ElementId>, rank: Rank) -> Button {
    let t = tokens();
    let button = Button::new(id).with_size(control_class());
    let button = match rank {
        Rank::Primary => button.primary(),
        Rank::Secondary => button,
        Rank::Quiet => button.ghost(),
        Rank::Danger => button.danger(),
    };
    button
        .h(t.control)
        .px(t.control_pad)
        .rounded(ButtonRounded::Size(t.radius))
}

fn control_class() -> Size {
    if medium_controls() {
        Size::Medium
    } else {
        Size::Small
    }
}

/// A stock button with `label`, at the style's sizes. The label goes in
/// as a child that carries the body role's size, with the same text as the
/// button's accessible name: a button gives its size class's text to an
/// inner element that `Styled` does not reach (#394).
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, rank: Rank) -> Button {
    let label = label.into();
    stock_button(id, rank)
        .accessibility_label(label.clone())
        .child(button_label(label))
}

/// [`button`] with an icon before its label.
pub fn button_with_icon(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    rank: Rank,
) -> Button {
    let label = label.into();
    stock_button(id, rank)
        .icon(icon.into())
        .accessibility_label(label.clone())
        .child(button_label(label))
}

/// A stock button whose content the caller draws (a swatch beside a
/// name, a caret), at the style's sizes. `name` says what it does, to
/// screen readers; text inside takes a role like any other.
pub fn button_holding(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    rank: Rank,
) -> Button {
    stock_button(id, rank).accessibility_label(name)
}

fn button_label(label: SharedString) -> Div {
    let label = div()
        .min_w_0()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_body()
        .child(label);
    // The kit's test reads the text size the label resolved to from
    // inside it: nothing outside a button reaches its label.
    #[cfg(test)]
    let label = label.child(tests::text_probe("button.label"));
    label
}

/// A stock button that shows an icon alone: square, as high as a control.
/// `name` says what it does, to screen readers and on hover.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: impl Into<SharedString>,
    rank: Rank,
) -> Button {
    let name = name.into();
    stock_button(id, rank)
        .px_0()
        .w(tokens().control)
        .icon(icon.into())
        .accessibility_label(name.clone())
        .tooltip(name)
}

/// A stock one-line input over `state`, at the style's sizes.
pub fn input(state: &Entity<InputState>) -> Input {
    let t = tokens();
    // `Input::h` is the library's own method for a text area's height and
    // does nothing on a one-line input: the height goes through `Styled`,
    // named in full (#394).
    Styled::h(Input::new(state).with_size(control_class()), t.control)
        .px(t.control_pad)
        .text_size(t.body)
        .rounded(t.radius)
}

/// A stock select over `state`, at the style's sizes. Its trigger takes
/// the body role; a choice that draws its own row gives it the role too.
pub fn select<D: SearchableListDelegate + 'static>(state: &Entity<SelectState<D>>) -> Select<D> {
    let t = tokens();
    Select::new(state)
        .with_size(control_class())
        .h(t.control)
        .px(t.control_pad)
        .text_size(t.body)
        .rounded(t.radius)
}

/// A project's color (#333): mid tones that read on light and dark
/// grounds alike, the same in every theme so a project keeps its color.
pub fn project_color(color: ProjectColor) -> Hsla {
    let (hue, saturation, lightness) = match color {
        ProjectColor::Amber => (38., 0.85, 0.52),
        ProjectColor::Teal => (174., 0.62, 0.42),
        ProjectColor::Violet => (262., 0.58, 0.6),
        ProjectColor::Rose => (346., 0.7, 0.58),
        ProjectColor::Sky => (199., 0.78, 0.5),
        ProjectColor::Lime => (84., 0.6, 0.45),
        ProjectColor::Orange => (24., 0.85, 0.55),
        ProjectColor::Slate => (215., 0.18, 0.52),
    };
    gpui_kit::hsla(hue / 360., saturation, lightness, 1.)
}

/// A project's color as a small round swatch.
pub fn project_swatch(color: ProjectColor, size: f32) -> Div {
    div()
        .flex_none()
        .size(scaled(size))
        .rounded_full()
        .bg(project_color(color))
}

/// A screen's channel picker (#333): the picker while the open project
/// has several channels; with one, the channel's name alone, as there is
/// nothing to pick.
pub fn channel_pick(picker: impl IntoElement, channels: &[Channel], cx: &App) -> AnyElement {
    match channels {
        [only] => div()
            .py_1()
            .text_body()
            .font_semibold()
            .text_color(look(cx).tokens.text)
            .truncate()
            .child(SharedString::from(only.details.name().to_owned()))
            .into_any_element(),
        _ => picker.into_any_element(),
    }
}

/// One choice of a project filter (Jobs, Costs).
#[derive(Clone)]
pub struct FilterChoice {
    pub value: ProjectFilter,
    title: SharedString,
}

impl SearchableListItem for FilterChoice {
    type Value = ProjectFilter;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &ProjectFilter {
        &self.value
    }
}

pub type FilterSelect = Entity<SelectState<SearchableVec<FilterChoice>>>;

/// All projects, each active project by name, then work for no project.
pub fn filter_choices(bardo: &Bardo) -> Vec<FilterChoice> {
    let text = |text: Text| SharedString::from(bardo.text(text).into_owned());
    let mut projects = bardo.projects().unwrap_or_default();
    projects.retain(|project| project.is_active());
    projects.sort_by_key(|project| project.name().to_lowercase());
    std::iter::once(FilterChoice {
        value: ProjectFilter::All,
        title: text(Text::FilterAllProjects),
    })
    .chain(projects.into_iter().map(|project| FilterChoice {
        value: ProjectFilter::Project(project.id),
        title: SharedString::from(project.name().to_owned()),
    }))
    .chain(std::iter::once(FilterChoice {
        value: ProjectFilter::NoProject,
        title: text(Text::FilterNoProject),
    }))
    .collect()
}

/// A project filter's picker, on `current`.
pub fn filter_select<V: 'static>(
    choices: Vec<FilterChoice>,
    current: ProjectFilter,
    window: &mut Window,
    cx: &mut gpui_kit::Context<V>,
) -> FilterSelect {
    let selected = choices
        .iter()
        .position(|choice| choice.value == current)
        .map(IndexPath::new);
    cx.new(|cx| {
        SelectState::new(SearchableVec::new(choices), selected, window, cx).searchable(true)
    })
}

/// Lists the projects as they are now, on `current`.
pub fn refill_filter(
    select: &FilterSelect,
    choices: Vec<FilterChoice>,
    current: ProjectFilter,
    window: &mut Window,
    cx: &mut App,
) {
    select.update(cx, |select, cx| {
        select.set_items(SearchableVec::new(choices), window, cx);
        select.set_selected_value(&current, window, cx);
    });
}

/// A state's kind; picks the chip's colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Success,
    Warning,
    Danger,
    Info,
    /// Selected, chosen, in review.
    Accent,
    /// Present but nothing to act on.
    Neutral,
}

impl Tone {
    /// (ink, tint) of the tone.
    fn colors(self, cx: &App) -> (Hsla, Hsla) {
        let t = &look(cx).tokens;
        match self {
            Tone::Success => (t.success, t.success_bg),
            Tone::Warning => (t.warning, t.warning_bg),
            Tone::Danger => (t.danger, t.danger_bg),
            Tone::Info => (t.info, t.info_bg),
            Tone::Accent => (t.accent_text, t.selected),
            Tone::Neutral => (t.text2, t.sunken),
        }
    }

    /// The icon a state of this tone shows by default.
    pub fn icon(self) -> IconName {
        match self {
            Tone::Success => IconName::CircleCheck,
            Tone::Warning => IconName::TriangleAlert,
            Tone::Danger => IconName::CircleX,
            Tone::Info | Tone::Neutral => IconName::Info,
            Tone::Accent => IconName::Star,
        }
    }

    /// Ink only, for text that states something without a chip.
    pub fn ink(self, cx: &App) -> Hsla {
        self.colors(cx).0
    }
}

/// A state: icon, short label and color on its tint, never color alone.
pub fn status(tone: Tone, label: impl Into<SharedString>, cx: &App) -> Div {
    status_with(tone, tone.icon(), label, cx)
}

/// [`status`] with an icon of its own.
pub fn status_with(
    tone: Tone,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let (ink, tint) = tone.colors(cx);
    let look = look(cx);
    // High contrast outlines chips so they hold without their tint.
    let outlined = look.theme.family() == ThemeFamily::HighContrast;
    // A terminal theme squares its chips; its family says so.
    let square = look.theme.family() == ThemeFamily::Terminal;
    h_flex()
        .flex_none()
        .gap_1()
        .h(scaled(22.))
        .pl(scaled(6.))
        .pr(scaled(8.))
        .map(|chip| {
            if square {
                chip.rounded(fixed(2.))
            } else {
                chip.rounded_full()
            }
        })
        .bg(tint)
        .text_color(ink)
        .text_caption()
        .font_semibold()
        .when(outlined, |chip| {
            chip.border(look.tokens.border_width).border_color(ink)
        })
        // In a column narrower than the chip, its label ends in "…"
        // rather than run past the column's edge.
        .max_w_full()
        .child(icon.into().size(scaled(13.)).text_color(ink).flex_none())
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.into()),
        )
}

/// A message after an action (saved, failed, exported to …): icon and
/// text in the tone's ink; wraps, unlike a [`status`] chip.
pub fn notice(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Div {
    let ink = tone.ink(cx);
    h_flex()
        .min_w_0()
        .gap(scaled(6.))
        .items_start()
        .text_body()
        .text_color(ink)
        .child(
            div()
                .flex_none()
                .pt(scaled(2.))
                .child(Icon::new(tone.icon()).size(scaled(14.)).text_color(ink)),
        )
        .child(div().min_w_0().child(text.into()))
}

/// A card: a surface a step off the app ground, framed.
pub fn card(cx: &App) -> Div {
    let t = &look(cx).tokens;
    v_flex()
        .bg(t.surface)
        .border(t.border_width)
        .border_color(t.frame)
        .rounded(t.radius_lg)
}

/// A [`card`] that pads itself and spaces what it holds by the density on
/// screen. A screen never pads a panel or spaces its rows with a helper
/// of its own: what a density moves is here and on [`list_row`].
pub fn panel(cx: &App) -> Div {
    let t = &look(cx).tokens;
    card(cx).p(t.panel).gap(t.panel)
}

/// The shadow under an overlay (a menu, a popover, a dialog, a panel that
/// lies over the screen): the interface style's, from one token. Empty
/// under terminal and high contrast themes, where the overlay's outline
/// stands in for it.
pub fn overlay_shadow() -> Vec<BoxShadow> {
    crate::appearance::overlay_shadow()
}

/// An overlay: the top surface level, over everything else on screen,
/// with the style's shadow and an outline. Every overlay Bardo draws
/// itself is one, so none sets a shadow of its own.
pub fn overlay(cx: &App) -> Div {
    let t = &look(cx).tokens;
    v_flex()
        .bg(t.overlay)
        .text_color(t.text)
        .border(t.border_width)
        .border_color(t.border_strong)
        .rounded(t.radius_lg)
        .shadow(overlay_shadow())
}

/// A well: read-only text or a prompt, a step below its card.
pub fn well(cx: &App) -> Div {
    let t = &look(cx).tokens;
    div()
        .bg(t.sunken)
        .border(t.border_width)
        .border_color(t.border)
        .rounded(t.radius)
        .px(scaled(10.))
        .py(scaled(6.))
        .text_body()
        .text_color(t.text)
}

/// An ⓘ button whose popover holds the how-it-works or billing text, so
/// the screen keeps at most one sentence of explanation, and ends with a
/// link (the guide's "More in the guide"); a click closes the popover and
/// runs `on_more`. Every ⓘ has that link (issue #111): screens draw one
/// with `guide::info`, which names the guide section.
pub fn info_more(
    id: impl Into<ElementId>,
    label: Option<SharedString>,
    text: SharedString,
    more: SharedString,
    on_more: impl Fn(&mut Window, &mut App) + 'static,
) -> Popover {
    let id = id.into();
    // The kit's own small buttons (an ⓘ, a disclosure, a link in a
    // sentence) sit inside a line of text and stay at the library's
    // smallest class; their words take the caption role.
    let mut trigger = Button::new(id.clone())
        .ghost()
        .xsmall()
        .icon(IconName::Info);
    if let Some(label) = label {
        trigger = trigger
            .accessibility_label(label.clone())
            .child(div().text_caption().child(label));
    }
    let on_more = Rc::new(on_more);
    Popover::new(id).trigger(trigger).content(move |_, _, cx| {
        let popover = cx.entity();
        let on_more = Rc::clone(&on_more);
        v_flex()
            .max_w(scaled(360.))
            .gap_2()
            .text_body()
            .text_color(look(cx).tokens.text)
            .child(text.clone())
            .child(
                h_flex().child(
                    Button::new("info-more")
                        .link()
                        .xsmall()
                        .accessibility_label(more.clone())
                        .child(div().text_caption().child(more.clone()))
                        .on_click(move |_, window, cx| {
                            popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                            on_more(window, cx);
                        }),
                ),
            )
    })
}

/// A "Details" button whose popover lists provenance: model, tokens,
/// template version.
pub fn details(id: impl Into<ElementId>, label: SharedString, lines: Vec<SharedString>) -> Popover {
    let id = id.into();
    Popover::new(id.clone())
        .trigger(
            Button::new(id)
                .ghost()
                .xsmall()
                .dropdown_caret(true)
                .accessibility_label(label.clone())
                .child(div().text_caption().child(label)),
        )
        .content(move |_, _, cx| {
            let t = &look(cx).tokens;
            v_flex()
                .gap_1()
                .max_w(scaled(420.))
                .text_caption()
                .text_color(t.text2)
                .children(lines.iter().cloned().map(|line| div().child(line)))
        })
}

/// A screen's title line.
pub fn title(text: impl Into<SharedString>) -> Div {
    div().text_title().font_semibold().child(text.into())
}

/// A section heading, with optional things beside it (a count, an ⓘ).
pub fn section_heading(text: impl Into<SharedString>) -> Div {
    h_flex()
        .gap_2()
        .items_center()
        .child(div().text_heading().font_semibold().child(text.into()))
}

/// A row of a list of records; the selected one is tinted and edged. It
/// is at least a row high and padded by the density on screen (at
/// comfortable: 12 px on each side, 8 above and below).
pub fn list_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let t = look(cx).tokens;
    v_flex()
        .id(id)
        .justify_center()
        .min_h(t.row)
        .px(t.panel * 0.75)
        .py(t.panel * 0.5)
        .gap(scaled(2.))
        .rounded(t.radius)
        .cursor_pointer()
        .border(t.border_width)
        .map(|row| {
            if selected {
                row.bg(t.selected).border_color(t.accent_edge)
            } else {
                row.border_color(gpui_kit::transparent_black())
                    .hover(|row| row.bg(t.hover))
            }
        })
}

/// A form field: its label (with an ⓘ when it needs explaining), the
/// control, and an error or a one-line hint below.
pub fn field(
    label: SharedString,
    info: Option<Popover>,
    control: AnyElement,
    below: Option<AnyElement>,
) -> Div {
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .gap_1()
                .child(div().text_body().font_semibold().child(label))
                .children(info),
        )
        .child(control)
        .children(below)
}

/// `element` tagged with the component a tour step points at (issue
/// #105): a screen's own control, where the arrangements tag its parts.
pub fn anchor(anchor: TourAnchor, element: impl IntoElement) -> Div {
    anchor_in(anchor, element, None)
}

/// [`anchor`] for a control inside the scroll the screen hands its arrangement
/// (`ScreenParts::scroll`): the tour scrolls it into view rather than
/// taking it for missing.
pub fn anchor_in(
    anchor: TourAnchor,
    element: impl IntoElement,
    scroll: Option<&ScrollHandle>,
) -> Div {
    div()
        .relative()
        .child(element)
        .tour_anchor(anchor, Side::Below, scroll)
}

/// A row of underline tabs that wraps onto another line where the stock
/// tab bar would cut its last tabs (#464): every tab stays in sight and
/// in reach, down to the narrow shell. It draws as the stock underline
/// bar does: a hairline under each line, the picked tab in the active
/// text color over a bar in the primary color.
pub fn wrapping_tabs(
    id: &'static str,
    labels: Vec<SharedString>,
    selected: usize,
    on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    use gpui_kit::component::ActiveTheme as _;
    let theme = cx.theme();
    let on_pick = Rc::new(on_pick);
    let tabs = labels.into_iter().enumerate().map(|(ix, label)| {
        let picked = ix == selected;
        let on_pick = Rc::clone(&on_pick);
        div()
            .id((id, ix))
            .flex_none()
            .h_9()
            .pr_4()
            .border_b_1()
            .border_color(theme.border)
            .cursor_pointer()
            .text_body()
            .text_color(if picked {
                theme.tab_active_foreground
            } else {
                theme.tab_foreground
            })
            .when(!picked, |tab| {
                tab.hover(|tab| tab.text_color(theme.tab_active_foreground))
            })
            .child(
                div()
                    .relative()
                    .h_full()
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .child(label)
                    .when(picked, |inner| {
                        inner.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(fixed(2.))
                                .bg(theme.primary),
                        )
                    }),
            )
            .on_click(move |_, window, cx| on_pick(ix, window, cx))
    });
    // The hairline runs on to the row's edge after the last tab.
    let rest = div().flex_1().h_9().border_b_1().border_color(theme.border);
    h_flex()
        .id(id)
        .w_full()
        .flex_wrap()
        .children(tabs)
        .child(rest)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    //! Draws each stock control the kit builds and reads the height and
    //! the text size it came out with (issue #396): a new pin of the
    //! component library that changes how a control takes its size fails
    //! here, not on a screenshot.

    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use bardo_app::bardo_domain::{Density, UiStyle, UiTheme, UiThemePreference};
    use gpui_kit::{Bounds, Context, Render, TestAppContext, canvas};

    use super::*;
    use crate::appearance;

    thread_local! {
        /// What each probe measured in the last frame, by name.
        static SHEET: RefCell<BTreeMap<String, f32>> = const { RefCell::new(BTreeMap::new()) };
    }

    fn note(key: &str, value: f32) {
        SHEET.with_borrow_mut(|sheet| {
            sheet.insert(key.to_owned(), value);
        });
    }

    fn read(key: &str) -> f32 {
        SHEET.with_borrow(|sheet| {
            *sheet
                .get(key)
                .unwrap_or_else(|| panic!("nothing measured {key}: {sheet:?}"))
        })
    }

    /// An element that takes no room and notes the text size it inherits:
    /// placed where a control draws its text, it tells that text's size.
    pub(super) fn text_probe(key: &'static str) -> impl IntoElement {
        canvas(
            move |_, window: &mut Window, _| {
                let size = window.text_style().font_size.to_pixels(window.rem_size());
                note(key, f32::from(size));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }

    /// `element`, with the height it was drawn at noted under `key`.
    fn measured(key: &'static str, element: impl IntoElement) -> Div {
        div().flex_none().relative().child(element).child(
            canvas(
                move |bounds: Bounds<Pixels>, _, _| note(key, f32::from(bounds.size.height)),
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }

    /// A select's choice that notes the text size of the trigger.
    #[derive(Clone)]
    struct Choice(SharedString);

    impl SearchableListItem for Choice {
        type Value = SharedString;

        fn title(&self) -> SharedString {
            self.0.clone()
        }

        fn display_title(&self) -> Option<AnyElement> {
            Some(
                div()
                    .child(self.0.clone())
                    .child(text_probe("select.text"))
                    .into_any_element(),
            )
        }

        fn value(&self) -> &SharedString {
            &self.0
        }
    }

    struct Controls {
        input: Entity<InputState>,
        select: Entity<SelectState<SearchableVec<Choice>>>,
    }

    impl Render for Controls {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let ranks = [
                ("button.primary", Rank::Primary),
                ("button.secondary", Rank::Secondary),
                ("button.quiet", Rank::Quiet),
                ("button.danger", Rank::Danger),
            ];
            h_flex()
                .items_start()
                .flex_wrap()
                .gap_2()
                .children(
                    ranks
                        .into_iter()
                        .map(|(key, rank)| measured(key, button(key, "Draw the scenes", rank))),
                )
                .child(measured(
                    "button.with-icon",
                    button_with_icon("with-icon", IconName::Plus, "New video", Rank::Secondary),
                ))
                .child(measured(
                    "button.icon",
                    icon_button("icon", IconName::Close, "Close", Rank::Quiet),
                ))
                .child(measured(
                    "button.holding",
                    button_holding("holding", "Projects", Rank::Quiet)
                        .child(div().text_body().child("Bardo")),
                ))
                .child(measured(
                    "input",
                    div()
                        .w(scaled(240.))
                        .child(input(&self.input).prefix(text_probe("input.text"))),
                ))
                .child(measured(
                    "select",
                    div().w(scaled(200.)).child(select(&self.select)),
                ))
        }
    }

    #[gpui_kit::test]
    fn stock_controls_take_the_styles_height_and_text_role(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            appearance::init(
                UiStyle::Bancada,
                UiThemePreference::Fixed(UiTheme::Paper),
                cx,
            );
        });
        let (_, cx) = cx.add_window_view(|window, cx| Controls {
            input: cx.new(|cx| InputState::new(window, cx).default_value("A rainy night")),
            select: cx.new(|cx| {
                let choices = ["Portuguese (Brazil)", "English (United States)"]
                    .map(|title| Choice(title.into()))
                    .to_vec();
                SelectState::new(
                    SearchableVec::new(choices),
                    Some(IndexPath::new(0)),
                    window,
                    cx,
                )
            }),
        });
        let controls = [
            "button.primary",
            "button.secondary",
            "button.quiet",
            "button.danger",
            "button.with-icon",
            "button.icon",
            "button.holding",
            "input",
            "select",
        ];
        for (density, height) in Density::ALL.into_iter().zip([24., 28., 32.]) {
            SHEET.with_borrow_mut(BTreeMap::clear);
            cx.update(|window, cx| {
                appearance::set_density(density, cx);
                window.draw(cx).clear(cx);
            });
            for control in controls {
                assert_eq!(read(control), height, "{control} at {density}");
            }
            // A density never moves a text size: Bancada's body, 13 px.
            for text in ["button.label", "input.text", "select.text"] {
                assert_eq!(read(text), 13., "{text} at {density}");
            }
        }
    }

    #[test]
    fn a_scaled_size_is_px_at_100_over_the_rem() {
        assert_eq!(scaled(16.), rems(1.));
        assert_eq!(scaled(28.), rems(1.75));
        assert_eq!(fixed(2.), gpui_kit::px(2.));
    }
}
