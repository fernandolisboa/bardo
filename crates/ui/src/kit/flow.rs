//! Items on lines that wrap between items, a separator between two items
//! that share a line (issue #638): a run of facts, or a text whose parts
//! are joined by " · ". A line never starts or ends with the separator,
//! and an item breaks inside only when it is wider than the whole line:
//! it then takes lines of its own, a text part wrapping between its words
//! and any other item ending in "…".
//!
//! Flex wrap cannot do this: it would keep the separator with one of its
//! items, so a wrapped line starts or ends with it. A [`Flow`] measures its
//! items as it is laid out, then lays the separators only between items
//! that end up on the same line. Where the lines break is
//! [`bardo_app::flow_lines`], tested without a window.

use std::cell::RefCell;
use std::rc::Rc;

use bardo_app::flow_lines;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ElementId, GlobalElementId, InspectorElementId,
    LayoutId, Pixels, SharedString, Size, Style, TextStyle, Window, WrappedLine, div, point, px,
    size,
};

use super::scaled_px;

/// What joins the parts of a text that a [`Flow`] lays out item by item.
pub const SEPARATOR: &str = " · ";

/// The gap on each side of a separator, and between lines, in px at 100%
/// interface size: the spacing scale's `gap_2` and `gap_1`.
const GAP_X: f32 = 8.;
const GAP_Y: f32 = 4.;

/// See the module's words.
pub struct Flow {
    items: Vec<AnyElement>,
    /// The text of each item that is a text's part: one wider than the
    /// line wraps, and the flow measures how high it gets.
    texts: Vec<Option<SharedString>>,
    /// One fewer than the items: the one at `ix` goes between items `ix`
    /// and `ix + 1`, when they share a line.
    separators: Vec<AnyElement>,
    /// The width each item and separator needs, measured as the flow
    /// asks for its layout.
    item_sizes: Vec<Size<Pixels>>,
    separator_sizes: Vec<Size<Pixels>>,
    /// The widths the layout measured it in, in px: the one it settled on
    /// is where its lines were counted.
    rooms: Rc<RefCell<Vec<f32>>>,
    /// What prepaint placed, painted in that order.
    placed: Vec<usize>,
    placed_separators: Vec<usize>,
}

/// `items` on lines that wrap between items, `separator()` between two
/// items on the same line.
pub fn flow(items: Vec<AnyElement>, separator: impl Fn() -> AnyElement) -> Flow {
    let separators = (1..items.len()).map(|_| separator()).collect();
    let texts = vec![None; items.len()];
    Flow {
        items,
        texts,
        separators,
        item_sizes: Vec::new(),
        separator_sizes: Vec::new(),
        rooms: Rc::default(),
        placed: Vec::new(),
        placed_separators: Vec::new(),
    }
}

/// A text's parts as a [`Flow`], in the text's own style: `text` is split
/// at each [`SEPARATOR`], and each part stays whole on its line.
pub fn dotted(text: impl Into<SharedString>) -> Flow {
    let text = text.into();
    dotted_parts(text.split(SEPARATOR).map(str::to_owned))
}

/// A text somebody wrote or said, as it is, on lines that never start with
/// the "?" of the word before. For words that may ask something: the
/// interface's own text needs it only where it is joined by [`SEPARATOR`].
pub fn prose(text: impl Into<SharedString>) -> Flow {
    dotted_parts([text])
}

/// Parts of a text as a [`Flow`], in the text's own style, a middle dot
/// between two parts on the same line.
fn dotted_parts(parts: impl IntoIterator<Item = impl Into<SharedString>>) -> Flow {
    let parts: Vec<SharedString> = parts
        .into_iter()
        .map(Into::into)
        .filter(|part: &SharedString| !part.is_empty())
        .collect();
    let items = parts
        .iter()
        .map(|part| div().child(part.clone()).into_any_element())
        .collect();
    let mut flow = flow(items, || div().flex_none().child("·").into_any_element());
    flow.texts = parts.into_iter().map(Some).collect();
    flow
}

/// `text` as it wraps in `room`: its lines, each with its own breaks.
fn shaped(
    text: &SharedString,
    style: &TextStyle,
    room: Pixels,
    window: &Window,
) -> Vec<WrappedLine> {
    let font_size = style.font_size.to_pixels(window.rem_size());
    let run = style.to_run(text.len());
    window
        .text_system()
        .shape_text(
            text.clone(),
            font_size,
            &[run],
            Some(room),
            style.line_clamp,
        )
        .map(|lines| lines.into_iter().collect())
        .unwrap_or_default()
}

/// `text`, which wraps in `room`, with no "?" alone at the start of a line.
/// GPUI breaks before one, as an address may break there: the word before
/// it goes with it to the next line.
fn marks_kept(
    text: &SharedString,
    style: &TextStyle,
    room: Pixels,
    window: &Window,
) -> SharedString {
    if !text.contains('?') {
        return text.clone();
    }
    let mut kept = text.clone();
    // Each word moved may move the breaks after it.
    for _ in 0..text.matches('?').count() {
        let mut start = 0;
        let mut breaks = Vec::new();
        for line in shaped(&kept, style, room, window) {
            breaks.extend(
                line.wrap_boundaries().iter().map(|at| {
                    start + line.unwrapped_layout.runs[at.run_ix].glyphs[at.glyph_ix].index
                }),
            );
            start += line.text.len() + 1;
        }
        let Some(space) = lone_mark(&kept, &breaks) else {
            break;
        };
        let mut text = kept.to_string();
        text.replace_range(space..=space, "\n");
        kept = text.into();
    }
    match style.line_clamp {
        Some(most) if kept != *text => held_to(most, &kept, style, room, window),
        _ => kept,
    }
}

/// `text` cut to `most` lines in `room`, with "…" where it was cut. GPUI's
/// clamp counts the lines it wraps and not the breaks [`marks_kept`] made.
fn held_to(
    most: usize,
    text: &SharedString,
    style: &TextStyle,
    room: Pixels,
    window: &Window,
) -> SharedString {
    let free = TextStyle {
        line_clamp: None,
        ..style.clone()
    };
    let lines = |text: &SharedString| -> usize {
        shaped(text, &free, room, window)
            .iter()
            .map(|line| line.wrap_boundaries().len() + 1)
            .sum()
    };
    if lines(text) <= most {
        return text.clone();
    }
    // The most words that fit, by halves: each try is laid out.
    let ends: Vec<usize> = text.match_indices([' ', '\n']).map(|(at, _)| at).collect();
    let cut = |words: usize| SharedString::from(format!("{}…", text[..ends[words]].trim_end()));
    let (mut fits, mut over) = (0, ends.len());
    while fits + 1 < over {
        let middle = (fits + over) / 2;
        if lines(&cut(middle)) <= most {
            fits = middle;
        } else {
            over = middle;
        }
    }
    if ends.is_empty() {
        text.clone()
    } else {
        cut(fits)
    }
}

/// The space before the word that a line's end parts from its "?": one of
/// `breaks`, where the lines after the first start. `None` where the word
/// has its line to itself, so moving it gains nothing.
fn lone_mark(text: &str, breaks: &[usize]) -> Option<usize> {
    breaks.iter().enumerate().find_map(|(ix, &at)| {
        let line = text.get(at..)?;
        let parted = line.starts_with('?') && !text[..at].ends_with(char::is_whitespace);
        let space = text[..at].rfind([' ', '\n']).filter(|_| parted)?;
        let from = ix.checked_sub(1).map_or(0, |before| breaks[before]);
        (space > from && text[space..].starts_with(' ')).then_some(space)
    })
}

fn widths(sizes: &[Size<Pixels>]) -> Vec<f32> {
    sizes.iter().map(|size| f32::from(size.width)).collect()
}

/// The height of `lines`, each as high as its highest item.
fn lines_height(
    lines: &[std::ops::Range<usize>],
    item_sizes: &[Size<Pixels>],
    gap_y: Pixels,
) -> Pixels {
    let mut height = px(0.);
    for (ix, line) in lines.iter().enumerate() {
        if ix > 0 {
            height += gap_y;
        }
        height += line_height(line, item_sizes);
    }
    height
}

fn line_height(line: &std::ops::Range<usize>, item_sizes: &[Size<Pixels>]) -> Pixels {
    item_sizes[line.clone()]
        .iter()
        .map(|size| size.height)
        .fold(px(0.), Pixels::max)
}

impl IntoElement for Flow {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Flow {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let whole = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        self.item_sizes = self
            .items
            .iter_mut()
            .map(|item| item.layout_as_root(whole, window, cx))
            .collect();
        self.separator_sizes = self
            .separators
            .iter_mut()
            .map(|separator| separator.layout_as_root(whole, window, cx))
            .collect();
        let item_sizes = self.item_sizes.clone();
        // A part wider than the line wraps in the text's style, which the
        // flow's parent set: measured here as the text measures itself.
        let text_style = window.text_style();
        let rem = window.rem_size();
        let font_size = text_style.font_size.to_pixels(rem);
        // As the text snaps its own lines, so the height matches.
        let text_line_height =
            window.pixel_snap(text_style.line_height.to_pixels(font_size.into(), rem));
        let wraps = text_style.white_space == gpui_kit::WhiteSpace::Normal;
        let texts = self.texts.clone();
        let rooms = self.rooms.clone();
        rooms.borrow_mut().clear();
        let item_widths = widths(&item_sizes);
        let separator_widths = widths(&self.separator_sizes);
        let gap_x = f32::from(scaled_px(GAP_X));
        let gap_y = scaled_px(GAP_Y);
        // It may shrink to nothing in a row: it then wraps more.
        let mut style = Style {
            flex_shrink: 1.,
            ..Style::default()
        };
        style.min_size.width = px(0.).into();
        let layout = window.request_measured_layout(style, move |known, available, window, _| {
            let room = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                AvailableSpace::MinContent => Some(px(0.)),
                AvailableSpace::MaxContent => None,
            });
            let room = room.map_or(f32::INFINITY, f32::from);
            rooms.borrow_mut().push(room);
            let lines = flow_lines(&item_widths, &separator_widths, gap_x, room);
            let mut heights = item_sizes.clone();
            for (ix, height) in heights.iter_mut().enumerate() {
                if item_widths[ix] <= room || !wraps {
                    continue;
                }
                if let Some(text) = &texts[ix] {
                    let text = marks_kept(text, &text_style, Pixels::from(room), window);
                    height.height = shaped(&text, &text_style, Pixels::from(room), window)
                        .iter()
                        .map(|line| line.size(text_line_height).height)
                        .fold(px(0.), |sum, line| sum + line);
                }
            }
            let width = lines
                .iter()
                .map(|line| {
                    let items: f32 = item_widths[line.clone()].iter().sum();
                    let joins: f32 = separator_widths[line.start..line.end.saturating_sub(1)]
                        .iter()
                        .map(|separator| separator + 2. * gap_x)
                        .sum();
                    items + joins
                })
                .fold(0., f32::max)
                .min(room);
            size(Pixels::from(width), lines_height(&lines, &heights, gap_y))
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let gap_x = scaled_px(GAP_X);
        let gap_y = scaled_px(GAP_Y);
        // The bounds are snapped to the screen's pixels, a fraction off the
        // room the layout counted the lines in. The same room again gives
        // the same lines, so the height it said holds.
        let snapped = f32::from(bounds.size.width);
        let off = |room: f32| (room - snapped).abs();
        let room = (self.rooms.borrow().iter().copied())
            .filter(|room| off(*room) < 1.)
            .min_by(|one, other| off(*one).total_cmp(&off(*other)))
            .map_or(bounds.size.width, Pixels::from);
        let lines = flow_lines(
            &widths(&self.item_sizes),
            &widths(&self.separator_sizes),
            f32::from(gap_x),
            f32::from(room),
        );
        self.placed.clear();
        self.placed_separators.clear();
        let mut top = bounds.top();
        for line in &lines {
            // What each item takes on screen: an item wider than the line
            // is held to it, and a text part then wraps.
            let mut sizes = Vec::with_capacity(line.len());
            for ix in line.clone() {
                let mut needed = self.item_sizes[ix];
                if needed.width > room {
                    let held = size(AvailableSpace::Definite(room), AvailableSpace::MaxContent);
                    if let Some(text) = &self.texts[ix] {
                        let kept = marks_kept(text, &window.text_style(), room, window);
                        if kept != *text {
                            self.items[ix] = div().child(kept).into_any_element();
                        }
                    }
                    needed = self.items[ix].layout_as_root(held, window, cx);
                }
                sizes.push(needed);
            }
            let height = sizes
                .iter()
                .map(|size| size.height)
                .fold(px(0.), Pixels::max);
            let mut left = bounds.left();
            for (ix, needed) in line.clone().zip(sizes) {
                if ix > line.start {
                    let separator = &mut self.separators[ix - 1];
                    let mark = self.separator_sizes[ix - 1];
                    left += gap_x;
                    let y = top + (height - mark.height) / 2.;
                    separator.prepaint_at(point(left.round(), y.round()), window, cx);
                    self.placed_separators.push(ix - 1);
                    left += mark.width + gap_x;
                }
                let y = top + (height - needed.height) / 2.;
                self.items[ix].prepaint_at(point(left.round(), y.round()), window, cx);
                self.placed.push(ix);
                left += needed.width;
            }
            top += height + gap_y;
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for &ix in &self.placed_separators {
            self.separators[ix].paint(window, cx);
        }
        for &ix in &self.placed {
            self.items[ix].paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, point, size};

    use super::*;
    use crate::kit::fixed;

    #[test]
    fn a_word_goes_with_the_mark_a_line_would_part_it_from() {
        let text = "home, and why so late?";
        assert_eq!(lone_mark(text, &[21]), Some(16), "late?");
        assert_eq!(lone_mark(text, &[17]), None, "whole already");
        assert_eq!(lone_mark(text, &[6, 21]), Some(16));
        // Alone on its line, the word has nowhere better to be.
        assert_eq!(lone_mark(text, &[17, 21]), None);
        assert_eq!(lone_mark("late?", &[4]), None);
        assert_eq!(lone_mark("why ? now", &[4]), None, "apart as written");
    }

    /// The words of a highlight, at every width they may be given.
    #[gpui_kit::test]
    fn no_line_of_what_is_said_starts_with_its_question_mark(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let text = SharedString::from("How long does it take? Are these all the pieces? Yes.");
        cx.update(|window, _| {
            let style = window.text_style();
            let mut parted = 0;
            for width in 100..500 {
                let room = fixed(width as f32);
                let starts = |text: &SharedString| -> usize {
                    shaped(text, &style, room, window)
                        .iter()
                        .flat_map(|line| {
                            let text = line.text.to_string();
                            line.wrap_boundaries()
                                .iter()
                                .map(move |at| (text.clone(), *at))
                                .map(|(text, at)| {
                                    let glyphs = &line.unwrapped_layout.runs[at.run_ix].glyphs;
                                    text[glyphs[at.glyph_ix].index..].starts_with('?')
                                })
                                .collect::<Vec<_>>()
                        })
                        .filter(|starts| *starts)
                        .count()
                };
                parted += starts(&text);
                let kept = marks_kept(&text, &style, room, window);
                assert_eq!(starts(&kept), 0, "{width}: {kept}");
            }
            assert!(parted > 0, "GPUI parts one at some width");
            // Under a clamp, the breaks it makes add no line.
            let text = SharedString::from("What of the pieces? ".repeat(12));
            let clamped = TextStyle {
                line_clamp: Some(3),
                ..style.clone()
            };
            let mut cut = 0;
            for width in 100..500 {
                let room = fixed(width as f32);
                let kept = marks_kept(&text, &clamped, room, window);
                if kept == text {
                    continue;
                }
                let lines: usize = shaped(&kept, &style, room, window)
                    .iter()
                    .map(|line| line.wrap_boundaries().len() + 1)
                    .sum();
                assert!(lines <= 3, "{width}: {lines} lines");
                cut += usize::from(kept.ends_with('…'));
            }
            assert!(cut > 0);
        });
    }

    /// A line counted where none was drawn left a blank one under the
    /// parts, in the themes whose letters are all as wide.
    #[gpui_kit::test]
    fn the_height_is_that_of_the_lines_it_draws_at_any_width(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        for step in 0..80 {
            let width = 180. + step as f32 * 0.25;
            let part = |ix: usize| {
                div()
                    .w(fixed(50.))
                    .h(fixed(10.))
                    .debug_selector(move || format!("part-{ix}"))
                    .into_any_element()
            };
            cx.draw(
                point(fixed(0.3), fixed(0.)),
                size(fixed(400.), fixed(400.)),
                |_, _| {
                    div()
                        .w(fixed(width))
                        .debug_selector(|| "flow".into())
                        .child(flow((0..5).map(part).collect(), || {
                            div().w(fixed(4.)).h(fixed(10.)).into_any_element()
                        }))
                },
            );
            let whole = cx.debug_bounds("flow").unwrap();
            let last = cx.debug_bounds("part-4").unwrap();
            let blank = f32::from(whole.bottom() - last.bottom());
            assert!(blank.abs() < 1., "{blank} px under it at {width}");
        }
    }
}
