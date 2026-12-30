//! Views over time, drawn (#872): a line over its area, from zero, as wide
//! as what holds it. The highest reading is written at the top of its
//! scale, the last one over it, and the pointer or the keyboard reads any
//! other. Which readings show and where each goes is `bardo_app`'s
//! `ViewsChart`.

use std::cell::Cell;
use std::rc::Rc;

use bardo_app::{Bardo, ChartPoint, ChartStep, ViewsChart};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Div, ElementId, FocusHandle, Hsla, KeyDownEvent, MouseMoveEvent, PathBuilder,
    Pixels, Role, SharedString, Window, canvas, div, point, relative,
};

use crate::appearance::look;
use crate::kit;
use crate::kit::TextRoles as _;
use crate::metrics;

/// How thick the line is, in px at 100% interface size.
const LINE: f32 = 2.;
/// A reading's dot, across.
const DOT: f32 = 8.;
/// How far the focus ring stands from the chart's sides, past its own gap.
const RING_ROOM: f32 = 5.;
/// How much of the line's color its area takes.
const AREA: f32 = 0.18;

/// The line alone, `height` high: a figure's trend.
pub fn trend(chart: &ViewsChart, height: f32, cx: &App) -> Div {
    div()
        .w_full()
        .h(kit::scaled(height))
        .child(line(chart, look(cx).tokens.accent_edge))
}

/// The line and its area over the whole of what holds it.
fn line(chart: &ViewsChart, ink: Hsla) -> impl IntoElement {
    let places: Vec<(f32, f32)> = chart.points().iter().map(|at| (at.x, at.y)).collect();
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let width = kit::scaled_px(LINE);
            // Half the line is kept clear at the top and the bottom.
            let ground = bounds.bottom() - width / 2.;
            let room = bounds.size.height - width;
            let at = |(x, y): (f32, f32)| {
                point(bounds.left() + bounds.size.width * x, ground - room * y)
            };
            let mut area = PathBuilder::fill();
            area.move_to(point(bounds.left(), ground));
            for place in &places {
                area.line_to(at(*place));
            }
            area.line_to(point(bounds.right(), ground));
            area.close();
            if let Ok(area) = area.build() {
                window.paint_path(area, ink.opacity(AREA));
            }
            let mut stroke = PathBuilder::stroke(width);
            stroke.move_to(at(places[0]));
            for place in &places[1..] {
                stroke.line_to(at(*place));
            }
            if let Ok(stroke) = stroke.build() {
                window.paint_path(stroke, ink);
            }
        },
    )
    .size_full()
}

/// What a chart keeps between draws.
struct Pointing {
    focus: FocusHandle,
    /// The reading pointed at, and whether by the keyboard.
    at: Option<(usize, bool)>,
    /// Where the line was drawn, to tell what the pointer is over.
    plot: Rc<Cell<Bounds<Pixels>>>,
}

/// The chart with its scale, its dates and the reading pointed at.
#[derive(IntoElement)]
pub struct ViewsPlot {
    id: ElementId,
    chart: Rc<ViewsChart>,
    height: f32,
    /// Each reading's views and moment, in words.
    said: Vec<(SharedString, SharedString)>,
    /// Nothing where no reading has a view: the scale is its zero alone.
    highest: SharedString,
    zero: SharedString,
    dates: [SharedString; 2],
    leading: bool,
}

impl ViewsPlot {
    /// `id` names the chart and what it shows: with another one, nothing
    /// is pointed at.
    pub fn new(bardo: &Bardo, id: impl Into<ElementId>, chart: ViewsChart, height: f32) -> Self {
        let ago = |at: &ChartPoint| SharedString::from(bardo.time_ago(at.reading.at));
        Self {
            id: id.into(),
            height,
            said: chart
                .points()
                .iter()
                .map(|at| {
                    let (views, when) = bardo.reading_text(at.reading);
                    (views.into(), when.into())
                })
                .collect(),
            highest: match chart.highest().reading.views {
                0 => SharedString::default(),
                views => metrics::count(bardo, views),
            },
            zero: metrics::count(bardo, 0),
            dates: [ago(&chart.points()[0]), ago(&chart.points()[chart.last()])],
            chart: Rc::new(chart),
            leading: false,
        }
    }

    /// The reading's views at a heading's size, where no figure over the
    /// chart says them already.
    pub fn leading(mut self) -> Self {
        self.leading = true;
        self
    }
}

/// A reading's dot, its center on the reading.
fn dot(at: &ChartPoint, ink: Hsla, ground: Hsla) -> Div {
    let half = kit::scaled(-DOT / 2.);
    div()
        .absolute()
        .left(relative(at.x))
        .bottom(relative(at.y))
        .child(
            div()
                .absolute()
                .left(half)
                .bottom(half)
                .size(kit::scaled(DOT))
                .rounded_full()
                .bg(ink)
                .border(kit::fixed(1.))
                .border_color(ground),
        )
}

impl RenderOnce for ViewsPlot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = look(cx).tokens;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| Pointing {
            // A handle of its own is a tab stop only if the handle says so.
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            at: None,
            plot: Rc::default(),
        });
        let (focus, plot) = {
            let state = state.read(cx);
            (state.focus.clone(), Rc::clone(&state.plot))
        };
        let last = self.chart.last();
        // What the keyboard was on goes once it is elsewhere.
        let pointed = state
            .read(cx)
            .at
            .filter(|(_, by_key)| !by_key || focus.is_focused(window))
            .map(|(ix, _)| ix.min(last));
        let shown = pointed.unwrap_or(last);
        let at = self.chart.points()[shown];
        let (views, when) = self.said[shown].clone();
        let highest = self.chart.highest();
        let height = kit::scaled(self.height);
        let caption = |text: SharedString| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_caption()
                .text_color(t.text2)
                .child(text)
        };
        // Two dates in a narrow card take a second line each.
        let date = |text: SharedString| {
            div()
                .min_w_0()
                .text_caption()
                .text_color(t.text2)
                .child(text)
        };
        let ink = t.accent_edge;
        let dots = [highest, self.chart.points()[last], at].map(|at| dot(&at, ink, t.card));
        let drawing = div()
            .relative()
            .w_full()
            .h(height)
            .border_b(kit::fixed(1.))
            .border_color(t.border_strong)
            .child(
                // The line the highest reading reaches.
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(kit::fixed(1.))
                    .bg(t.border),
            )
            .children(pointed.map(|_| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(at.x))
                    .w(kit::fixed(1.))
                    .bg(t.text2)
            }))
            .child(line(&self.chart, ink))
            .child(
                canvas(move |bounds, _, _| plot.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .children(dots)
            .debug_selector(|| "views-plot".into());
        let [first_date, last_date] = self.dates;
        let (move_state, leave_state, key_state) = (state.clone(), state.clone(), state);
        let (move_chart, key_chart) = (Rc::clone(&self.chart), Rc::clone(&self.chart));
        v_flex()
            .id(self.id)
            .relative()
            .w_full()
            .min_w_0()
            .gap_2()
            .track_focus(&focus)
            .tab_index(0)
            .role(Role::Image)
            .aria_label(SharedString::from(format!("{views} · {when}")))
            .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                move_state.update(cx, |state, cx| {
                    let plot = state.plot.get();
                    if plot.size.width <= kit::fixed(0.) {
                        return;
                    }
                    let x = (event.position.x - plot.left()) / plot.size.width;
                    let at = Some((move_chart.nearest(x), false));
                    if state.at != at {
                        state.at = at;
                        cx.notify();
                    }
                });
            })
            .on_hover(move |over, _, cx| {
                leave_state.update(cx, |state, cx| {
                    if !over && matches!(state.at, Some((_, false))) {
                        state.at = None;
                        cx.notify();
                    }
                });
            })
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let step = match event.keystroke.key.as_str() {
                    "left" => ChartStep::Previous,
                    "right" => ChartStep::Next,
                    "home" => ChartStep::First,
                    "end" => ChartStep::Last,
                    _ => return,
                };
                key_state.update(cx, |state, cx| {
                    state.at = Some((key_chart.step(shown, step), true));
                    cx.notify();
                });
                cx.stop_propagation();
            })
            .child(
                v_flex()
                    .debug_selector(|| format!("views-at-{shown}"))
                    .child(
                        div()
                            .map(|said| match self.leading {
                                true => said.text_heading(),
                                false => said.text_body(),
                            })
                            .font_semibold()
                            .child(views),
                    )
                    .child(div().text_caption().text_color(t.text2).child(when)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_none()
                            .h(height)
                            .justify_between()
                            .items_end()
                            .child(caption(self.highest))
                            .child(caption(self.zero)),
                    )
                    .child(
                        v_flex().flex_1().min_w_0().gap_1().child(drawing).child(
                            h_flex()
                                .justify_between()
                                .gap_2()
                                .items_start()
                                .child(date(first_date).debug_selector(|| "views-first".into()))
                                .child(
                                    date(last_date)
                                        .text_right()
                                        .debug_selector(|| "views-last".into()),
                                ),
                        ),
                    ),
            )
            .child(
                // Room for the last reading's dot, which reaches past the
                // line's end, and as much before the words.
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(kit::scaled(-RING_ROOM))
                    .right(kit::scaled(-RING_ROOM))
                    .child(kit::focus_ring_while(focus, t.focus, true)),
            )
    }
}
