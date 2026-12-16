//! A video's miniature in its slot, and the line of segments that says
//! where a video stands (#400, docs/spec/interface-styles.md
//! *Miniatures*).

use bardo_app::{MiniatureSlots, StageState, stage_names_fit};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ObjectFit, Pixels, SharedString, div, img, px};

use super::line::{Line, Piece, line, needs, yielding};

use super::{TextRoles as _, project_swatch, scaled};
use crate::appearance::{look, tokens};
use crate::parts::{Miniature, StageLine};

/// The side of the project's swatch on a placeholder.
const SWATCH: f32 = 8.;
/// How thick a stage's segment is.
const SEGMENT: f32 = 4.;
/// The gap between two segments, in px at 100% interface size: `gap_1`.
const SEGMENT_GAP: f32 = 4.;
/// A stage name's line, as a multiple of its text's size.
const NAME_LINE: f32 = 1.3;
/// How wide the slot of a picture in the video's shape is, of the slot's
/// height: 9:16 upright, the whole slot (16:9) wide.
const UPRIGHT: f32 = 9. / 16.;

/// A video's miniature in a slot `height` high (px at 100% interface
/// size): 16:9 whatever the video's shape, the picture whole and centered
/// in it, never cropped. Without a picture, the placeholder: a neutral
/// ground in the video's shape with the project's color as a small
/// swatch (none for a video outside any project).
pub fn miniature(miniature: &Miniature, height: f32, cx: &App) -> Div {
    let t = &look(cx).tokens;
    let slot = div()
        .flex_none()
        .w(scaled(MiniatureSlots::width(height)))
        .h(scaled(height))
        .rounded(t.radius)
        .overflow_hidden()
        .bg(t.sunken)
        .flex()
        .items_center()
        .justify_center();
    match &miniature.picture {
        Some(picture) => slot.child(
            img(picture.clone())
                .size_full()
                .object_fit(ObjectFit::Contain),
        ),
        None => slot.child(
            div()
                .relative()
                .h_full()
                .w(if miniature.upright {
                    scaled((height * UPRIGHT).round())
                } else {
                    scaled(MiniatureSlots::width(height))
                })
                .bg(t.hover)
                .border(t.border_width)
                .border_color(t.border)
                .rounded(t.radius)
                .children(miniature.swatch.map(|color| {
                    div()
                        .absolute()
                        .left_1()
                        .bottom_1()
                        .child(project_swatch(color, SWATCH))
                })),
        ),
    }
}

/// Where a video stands, as a line of segments, one per stage: a stage
/// done is filled in the success tone, the one the video is at in the
/// text color, the rest only outlined by the hairline's tone. With
/// `named`, each stage's name under its segment, the current one in the
/// text color and semibold, when every name fits its share whole; in
/// less room only the current one's, under its segment, never a stump of
/// each (#639). Without, the names stay in the tooltip the caller gives
/// the line. The state never rests on color alone: the caller says the
/// stage and its state in words beside or under it.
pub fn stage_segments(line: &StageLine, named: bool, cx: &App) -> Div {
    let t = &look(cx).tokens;
    let segments =
        h_flex()
            .w_full()
            .gap_1()
            .items_start()
            .children(line.stages.iter().enumerate().map(|(ix, (state, _))| {
                let current = line.current == Some(ix);
                let fill = if current {
                    t.text
                } else if *state == StageState::Done {
                    t.success
                } else {
                    t.border_strong
                };
                div()
                    .flex_1()
                    .min_w_0()
                    .h(scaled(SEGMENT))
                    .rounded_full()
                    .bg(fill)
                    .when(!current && *state != StageState::Done, |segment| {
                        segment.opacity(0.6)
                    })
            }));
    let names: Vec<SharedString> = line.stages.iter().map(|(_, name)| name.clone()).collect();
    let current = line.current;
    v_flex()
        .w_full()
        .gap_1()
        .child(segments)
        .when(named && !names.is_empty(), |stages| {
            stages.child(stage_names(names, current))
        })
}

/// The names under [`stage_segments`]: all of them, each under its
/// segment, or the one on screen alone ([`bardo_app::stage_names_fit`]).
fn stage_names(names: Vec<SharedString>, current: Option<usize>) -> Line {
    let tk = tokens();
    let height = tk.caption.to_pixels(tk.rem) * NAME_LINE;
    let gap = super::scaled_px(SEGMENT_GAP);
    line(height, px(0.), move |room, window, cx| {
        let t = tokens();
        let name = |ix: usize, text: &SharedString| {
            let picked = current == Some(ix);
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_caption()
                .text_color(if picked { t.text } else { t.text2 })
                .when(picked, |name| name.font_semibold())
                .child(text.clone())
                .into_any_element()
        };
        // Measured apart: an element laid out once is not laid again
        // inside another.
        let widths: Vec<f32> = names
            .iter()
            .enumerate()
            .map(|(ix, text)| needs(&mut name(ix, text), window, cx).into())
            .collect();
        let count = names.len() as f32;
        let share = ((room - gap * (count - 1.)) / count).max(px(0.));
        if stage_names_fit(room.into(), &widths, gap.into()) {
            // Each name in a box as wide as its segment, a gap apart.
            let mut pieces = Vec::new();
            for (ix, text) in names.iter().enumerate() {
                if ix > 0 {
                    pieces.push(Piece::whole(div().flex_none().w(gap)));
                }
                pieces.push(Piece::whole(
                    div().flex_none().w(share).child(name(ix, text)),
                ));
            }
            return pieces;
        }
        // The stage on screen alone, under its segment as far as the line
        // lets it.
        let Some(ix) = current.filter(|ix| *ix < names.len()) else {
            return Vec::new();
        };
        let width = Pixels::from(widths[ix]);
        let start = ((share + gap) * ix as f32).min(room - width).max(px(0.));
        let mut pieces = Vec::new();
        if start > px(0.) {
            pieces.push(Piece::whole(div().flex_none().w(start)));
        }
        pieces.push(Piece::held(yielding(name(ix, &names[ix])), width.min(room)));
        pieces
    })
}
