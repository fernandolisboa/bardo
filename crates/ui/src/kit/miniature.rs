//! A video's miniature in its slot, and the line of segments that says
//! where a video stands (#400, docs/spec/interface-styles.md
//! *Miniatures*).

use bardo_app::{MiniatureSlots, StageState};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ObjectFit, SharedString, div, img, relative};

use super::{TextRoles as _, project_swatch, scaled};
use crate::appearance::look;
use crate::parts::{Miniature, StageLine};

/// The side of the project's swatch on a placeholder.
const SWATCH: f32 = 8.;
/// How thick a stage's segment is.
const SEGMENT: f32 = 4.;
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
/// text color and semibold; without, the names stay in the tooltip the
/// caller gives the line. The state never rests on color alone: the
/// caller says the stage and its state in words beside or under it.
pub fn stage_segments(line: &StageLine, named: bool, cx: &App) -> Div {
    let t = &look(cx).tokens;
    h_flex()
        .w_full()
        .gap_1()
        .items_start()
        .children(line.stages.iter().enumerate().map(|(ix, (state, name))| {
            let current = line.current == Some(ix);
            let fill = if current {
                t.text
            } else if *state == StageState::Done {
                t.success
            } else {
                t.border_strong
            };
            let segment = div()
                .w_full()
                .h(scaled(SEGMENT))
                .rounded_full()
                .bg(fill)
                .when(!current && *state != StageState::Done, |segment| {
                    segment.opacity(0.6)
                });
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(segment)
                .when(named, |stage| {
                    stage.child(
                        div()
                            .text_caption()
                            .line_height(relative(1.3))
                            .truncate()
                            .text_color(if current { t.text } else { t.text2 })
                            .when(current, |name| name.font_semibold())
                            .child(SharedString::clone(name)),
                    )
                })
        }))
}
