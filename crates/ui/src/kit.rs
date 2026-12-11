//! Shared pieces that carry the presentation rules (issue #59): tonal
//! surfaces, state as icon + label + color, explanations and provenance
//! behind a click. Colors come from the current [`look`], so every piece
//! repaints with the theme.

use std::rc::Rc;

use bardo_app::bardo_domain::{Channel, ProjectColor, ThemeFamily};
use bardo_app::{Bardo, ProjectFilter, Side, Text, TourAnchor};
use gpui_kit::component::IndexPath;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::SelectState;
use gpui_kit::component::{Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, ElementId, Entity, Hsla, ScrollHandle, SharedString, Stateful, Window,
    div, px,
};

use crate::appearance::look;
use crate::tour::Anchored as _;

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
pub fn project_swatch(color: ProjectColor, size: gpui_kit::Pixels) -> Div {
    div()
        .flex_none()
        .size(size)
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
            .text_sm()
            .font_weight(gpui_kit::FontWeight::MEDIUM)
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
    h_flex()
        .flex_none()
        .gap_1()
        .h(px(22.))
        .pl(px(6.))
        .pr(px(8.))
        .rounded(if look.tokens.radius == px(0.) {
            px(2.)
        } else {
            px(999.)
        })
        .bg(tint)
        .text_color(ink)
        .text_xs()
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .when(outlined, |chip| {
            chip.border(look.tokens.border_width).border_color(ink)
        })
        // In a column narrower than the chip, its label ends in "…"
        // rather than run past the column's edge.
        .max_w_full()
        .child(icon.into().size(px(13.)).text_color(ink).flex_none())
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
        .gap_1p5()
        .items_start()
        .text_sm()
        .text_color(ink)
        .child(
            div()
                .flex_none()
                .pt(px(2.))
                .child(Icon::new(tone.icon()).size(px(14.)).text_color(ink)),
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

/// A well: read-only text or a prompt, a step below its card.
pub fn well(cx: &App) -> Div {
    let t = &look(cx).tokens;
    div()
        .bg(t.sunken)
        .border(t.border_width)
        .border_color(t.border)
        .rounded(t.radius)
        .px_2p5()
        .py_1p5()
        .text_sm()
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
    let mut trigger = Button::new(id.clone())
        .ghost()
        .xsmall()
        .icon(IconName::Info);
    if let Some(label) = label {
        trigger = trigger.label(label);
    }
    let on_more = Rc::new(on_more);
    Popover::new(id).trigger(trigger).content(move |_, _, cx| {
        let popover = cx.entity();
        let on_more = Rc::clone(&on_more);
        v_flex()
            .max_w(px(360.))
            .gap_2()
            .text_sm()
            .text_color(look(cx).tokens.text)
            .child(text.clone())
            .child(
                h_flex().child(
                    Button::new("info-more")
                        .link()
                        .xsmall()
                        .label(more.clone())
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
                .label(label),
        )
        .content(move |_, _, cx| {
            let t = &look(cx).tokens;
            v_flex()
                .gap_1()
                .max_w(px(420.))
                .text_xs()
                .text_color(t.text2)
                .children(lines.iter().cloned().map(|line| div().child(line)))
        })
}

/// A screen's title line.
pub fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_xl()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A section heading, with optional things beside it (a count, an ⓘ).
pub fn section_heading(text: impl Into<SharedString>) -> Div {
    h_flex().gap_2().items_center().child(
        div()
            .text_lg()
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .child(text.into()),
    )
}

/// A row of a list of records; the selected one is tinted and edged.
pub fn list_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let t = look(cx).tokens;
    v_flex()
        .id(id)
        .px_3()
        .py_2()
        .gap_0p5()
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
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child(label),
                )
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
            .text_sm()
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
                                .h_0p5()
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
