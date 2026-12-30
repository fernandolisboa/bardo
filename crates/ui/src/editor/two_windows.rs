//! A highlight's shot in two windows, one above the other (#717): the
//! inspector's layouts and what each window shows, and both windows over
//! the whole picture in the preview, beside the frame they make.

use std::sync::Arc;

use bardo_app::bardo_domain::{Pane, Region, ShotWindow, Split, TwoKind, TwoWindows};
use bardo_app::{Bardo, EditAction, ShotInHand, Text, TwoInHand};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, ImageSource, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, RenderImage, SharedString, canvas, div, img, px, relative,
};

use super::excerpts::bordered;
use super::framing::{CROP_STEP, CropDrag, FramedWindow, Upper, chip, hint, outlined, person};
use super::tokens::*;
use super::{EditorScreen, color, label};
use crate::kit::{Ways, grouped};
use crate::shell::tr;

/// The room between the whole picture and the frame beside it.
const BESIDE: f32 = 12.;
/// The most of the stage's width that frame takes.
const FRAME_SHARE: f32 = 0.4;
/// A window narrower than this on screen says no name, and a picture less
/// than two of them wide no numbers: they would hide what is in it.
const NAMED_FROM: f32 = 80.;

/// Where the whole picture, `ratio` wide, and the 9:16 frame beside it go in
/// a stage: the size of each.
fn side_by_side(stage: (f32, f32), ratio: f32) -> [(f32, f32); 2] {
    let (width, height) = stage;
    let frame = (height * 9. / 16.).min(width * FRAME_SHARE);
    let whole = (width - frame - BESIDE).max(0.).min(height * ratio);
    [(whole, whole / ratio), (frame, frame * 16. / 9.)]
}

/// The name of a shot's layout.
fn layout_name(kind: Option<TwoKind>) -> Text {
    match kind {
        None => Text::EditorLayoutOne,
        Some(TwoKind::People) => Text::EditorLayoutPeople,
        Some(TwoKind::Camera) => Text::EditorLayoutCamera,
    }
}

impl EditorScreen {
    /// Whether shots are shown in two windows by themselves in this cut.
    fn two_by_itself(&self) -> bool {
        (self.editor.as_ref())
            .and_then(|editor| editor.view().timeline.as_ref())
            .is_some_and(|timeline| timeline.touches().two_windows)
    }

    /// What picks one window for `shot`, on who speaks: nothing, where that
    /// is what Bardo does by itself.
    pub(super) fn one_window(&self, shot: &ShotInHand) -> Option<ShotWindow> {
        (self.two_by_itself() && shot.proposal.is_some()).then_some(ShotWindow::Speaker)
    }

    /// One window or two for the shot in hand, and what Bardo would take.
    pub(super) fn render_layouts(&self, shot: &ShotInHand, cx: &Context<Self>) -> Div {
        let bardo = self.bardo.read(cx);
        let starts = shot.starts;
        let kind = shot.two.as_ref().map(|two| two.windows.kind);
        let by_itself = self.two_by_itself().then_some(shot.proposal).flatten();
        let [people, camera] = shot.asked;
        let two = |two: TwoWindows| (by_itself != Some(two)).then_some(ShotWindow::Two(two));
        let choices = [
            (None, self.one_window(shot)),
            (Some(TwoKind::People), two(people)),
            (Some(TwoKind::Camera), two(camera)),
        ];
        let chips = choices.into_iter().enumerate().map(|(n, (of, window))| {
            let active = of == kind;
            chip(("shot-layout", n), true, active, tr(bardo, layout_name(of))).when(
                !active,
                |button| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let shot = starts;
                        this.edit(EditAction::SetShotWindow { shot, window }, cx);
                    }))
                },
            )
        });
        let suggested = shot
            .proposal
            .map(|two| two.kind)
            .filter(|suggested| Some(*suggested) != kind)
            .map(|suggested| {
                let layout = bardo.text(layout_name(Some(suggested))).to_lowercase();
                hint(
                    bardo
                        .text_with(Text::EditorLayoutSuggested, &[("layout", &layout)])
                        .into(),
                )
            });
        v_flex()
            .gap_1p5()
            .child(label(tr(bardo, Text::EditorLayout), TEXT_3))
            .child(grouped(
                Ways::Both,
                h_flex().flex_wrap().gap_1().children(chips),
            ))
            .children(suggested)
    }

    /// How the two windows of the shot in hand share the frame, and what
    /// each of them shows.
    pub(super) fn render_two_controls(
        &self,
        shot: &ShotInHand,
        two: &TwoInHand,
        cx: &Context<Self>,
    ) -> Div {
        let bardo = self.bardo.read(cx);
        let (starts, windows) = (shot.starts, two.windows);
        let set = move |two: TwoWindows| EditAction::SetShotWindow {
            shot: starts,
            window: Some(ShotWindow::Two(two)),
        };
        let at = windows.split.percent();
        let split = |percent: u8| {
            let split = Split::new(percent);
            (split != windows.split).then(|| set(TwoWindows { split, ..windows }))
        };
        let swap = set(windows.swapped());
        let is_camera = windows.kind == TwoKind::Camera;
        let guessed =
            is_camera && !shot.camera && [windows.top, windows.bottom].contains(&Pane::Camera);
        v_flex()
            .gap_2()
            .child(self.stepper(
                "two-split",
                tr(bardo, Text::EditorPaneSplit),
                format!("{at}%"),
                split(at.saturating_sub(Split::STEP)),
                split(at + Split::STEP),
                cx,
            ))
            .child(h_flex().child(
                bordered("two-swap", tr(bardo, Text::EditorPaneSwap)).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.edit(swap, cx);
                    },
                )),
            ))
            .child(self.render_pane(shot, two, true, cx))
            .child(self.render_pane(shot, two, false, cx))
            .child(hint(tr(
                bardo,
                if guessed {
                    Text::EditorPaneNoCamera
                } else {
                    Text::EditorPaneHint
                },
            )))
    }

    /// What one of the two shows, and how much of the picture.
    fn render_pane(
        &self,
        shot: &ShotInHand,
        two: &TwoInHand,
        upper: Upper,
        cx: &Context<Self>,
    ) -> Div {
        let bardo = self.bardo.read(cx);
        let (starts, windows) = (shot.starts, two.windows);
        let now = windows.pane(upper);
        let set = move |pane: Pane| EditAction::SetShotWindow {
            shot: starts,
            window: Some(ShotWindow::Two(windows.with_pane(upper, pane))),
        };
        let people = (0..shot.faces.len()).map(|n| (person(bardo, n), Pane::Face(n)));
        let of_stream = [
            (Text::EditorPaneCamera, Pane::Camera),
            (Text::EditorPaneScreen, Pane::Screen),
        ]
        .into_iter()
        .filter(|_| windows.kind == TwoKind::Camera)
        .map(|(text, pane)| (tr(bardo, text), pane));
        let chips = people
            // The camera of a stream is where its person is.
            .filter(|_| windows.kind == TwoKind::People)
            .chain(of_stream)
            .chain([(tr(bardo, Text::EditorPaneWhole), Pane::Whole)])
            // Reached by moving the window, not picked.
            .chain(
                matches!(now, Pane::At { .. }).then(|| (tr(bardo, Text::EditorFramingCustom), now)),
            )
            .enumerate()
            .map(|(n, (name, pane))| {
                let active = pane == now;
                let id = match upper {
                    true => ("pane-top", n),
                    false => ("pane-bottom", n),
                };
                chip(id, true, active, name).when(!active, |button| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit(set(pane), cx);
                    }))
                })
            });
        let (name, [zoom, across, down]) = match upper {
            true => (
                Text::EditorPaneTop,
                ["pane-top-zoom", "pane-top-x", "pane-top-y"],
            ),
            false => (
                Text::EditorPaneBottom,
                ["pane-bottom-zoom", "pane-bottom-x", "pane-bottom-y"],
            ),
        };
        let steps = two.seen[usize::from(!upper)].map(|window| {
            let position = window.position;
            [
                (
                    zoom,
                    Text::EditorPaneZoom,
                    window.zoom(),
                    [window.sized(true), window.sized(false)],
                ),
                (
                    across,
                    Text::EditorFramingPosition,
                    u32::from(position.x() / 10),
                    [-CROP_STEP, CROP_STEP].map(|by| window.nudged(by, 0)),
                ),
                (
                    down,
                    Text::EditorPaneDown,
                    u32::from(position.y() / 10),
                    [-CROP_STEP, CROP_STEP].map(|by| window.nudged(0, by)),
                ),
            ]
            .map(|(id, name, value, [less, more])| {
                let value = format!("{value}%");
                self.stepper(id, tr(bardo, name), value, less.map(set), more.map(set), cx)
            })
        });
        v_flex()
            .gap_1p5()
            .child(label(tr(bardo, name), TEXT_2))
            .child(grouped(
                Ways::Both,
                h_flex().flex_wrap().gap_1().children(chips),
            ))
            .children(steps.into_iter().flatten())
    }

    /// The whole picture with both windows over it, to be dragged, and
    /// beside it the frame they make.
    pub(super) fn render_two(
        &self,
        framed: FramedWindow,
        shot: &ShotInHand,
        two: &TwoInHand,
        picture: Option<Arc<RenderImage>>,
        bardo: &Bardo,
        cx: &Context<Self>,
    ) -> Div {
        let stage = self.framing_stage.clone();
        let size = stage.get().size;
        let size: (f32, f32) = (size.width.into(), size.height.into());
        let measure = canvas(
            move |measured, window, _| {
                if stage.replace(measured).size != measured.size {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let place = div().relative().size_full().child(measure);
        if size.0 <= 0. || size.1 <= 0. {
            return place;
        }
        let [whole, frame] = side_by_side(size, framed.ratio());
        let boxed = |(width, height): (f32, f32)| {
            div()
                .relative()
                .flex_none()
                .w(px(width))
                .h(px(height))
                .overflow_hidden()
                .bg(gpui_kit::black())
                .border_1()
                .border_color(color(HAIRLINE))
        };
        let bounds = self.framing_box.clone();
        let backdrop = || {
            framed
                .behind
                .clone()
                .map(|behind| img(behind).absolute().object_fit(ObjectFit::Cover))
        };
        let drag = self.crop_drag.filter(|drag| drag.shot == Some(shot.starts));
        let mut panes: Vec<(Upper, Region, AnyElement)> = [true, false]
            .into_iter()
            .filter_map(|upper| {
                let mut window = two.seen[usize::from(!upper)]?;
                let taken = drag.and_then(|drag| drag.pane.map(|pane| (pane.0, drag.position)));
                if let Some((_, position)) = taken.filter(|taken| taken.0 == upper) {
                    window.position = position;
                }
                let at = window.region();
                let mut drag = CropDrag::of(shot, window.position);
                drag.pane = Some((upper, two.windows, window));
                let named = whole.0 * at.width >= NAMED_FROM;
                let pane = self.render_pane_window((upper, named), at, drag, backdrop(), bardo, cx);
                Some((upper, at, pane))
            })
            .collect();
        // The smaller one lies on the larger.
        panes.sort_by(|a, b| (b.1.width * b.1.height).total_cmp(&(a.1.width * a.1.height)));
        let numbers = shot
            .faces
            .iter()
            .enumerate()
            .filter(|_| two.windows.kind == TwoKind::People && whole.0 >= 2. * NAMED_FROM)
            .map(|(n, face)| {
                tag((n + 1).to_string())
                    .left(relative(face.x - face.width / 2.))
                    .top(relative((face.y - face.height / 2.).max(0.)))
            });
        let over = boxed(whole)
            .child(
                canvas(move |measured, _, _| bounds.set(measured), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .children(backdrop().map(|behind| behind.inset_0().size_full().opacity(0.32)))
            .children(panes.into_iter().map(|(.., pane)| pane))
            .children(numbers)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let size = this.framing_box.get().size;
                let (width, height): (f32, f32) = (size.width.into(), size.height.into());
                if event.pressed_button != Some(MouseButton::Left) {
                    // The button came up where this view did not see it.
                    this.crop_drag = None;
                    return;
                }
                let Some(drag) = this.crop_drag.as_mut() else {
                    return;
                };
                if width > 0. && height > 0. && drag.drag_pane(event.position, (width, height)) {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.drop_crop(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.drop_crop(cx)),
            );
        let made = boxed(frame).children(picture.map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Contain)
        }));
        place
            .flex()
            .items_center()
            .justify_center()
            .gap(px(BESIDE))
            .child(over)
            .child(made)
    }

    /// One of the two over the whole picture: as bright as it is, outlined
    /// and draggable.
    fn render_pane_window(
        &self,
        (upper, named): (Upper, bool),
        at: Region,
        drag: CropDrag,
        behind: Option<gpui_kit::Img>,
        bardo: &Bardo,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (left, top) = (at.x - at.width / 2., at.y - at.height / 2.);
        let name = tr(
            bardo,
            match upper {
                true => Text::EditorPaneTop,
                false => Text::EditorPaneBottom,
            },
        );
        div()
            .absolute()
            .left(relative(left))
            .top(relative(top))
            .w(relative(at.width))
            .h(relative(at.height))
            .cursor_move()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .children(behind.map(|behind| {
                        behind
                            .left(relative(-left / at.width))
                            .top(relative(-top / at.height))
                            .w(relative(1. / at.width))
                            .h(relative(1. / at.height))
                    })),
            )
            .child(outlined(div(), gpui_kit::white()).absolute().inset_0())
            .children(named.then(|| {
                tag(name).bottom_1().map(|tag| match at.x > 0.5 {
                    true => tag.right_1(),
                    false => tag.left_1(),
                })
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.crop_drag = Some(drag.taken_at(event.position));
                    cx.notify();
                }),
            )
            .into_any_element()
    }
}

/// A word over a picture.
fn tag(text: impl Into<SharedString>) -> Div {
    label(text, TEXT)
        .absolute()
        .px_1()
        .rounded(px(3.))
        .bg(color(APP).opacity(0.8))
        .text_size(px(10.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_and_its_frame_share_the_stage_without_leaving_it() {
        for (width, height) in [(900., 400.), (420., 300.), (260., 500.), (1_600., 300.)] {
            let [whole, frame] = side_by_side((width, height), 16. / 9.);
            assert!(whole.0 + BESIDE + frame.0 <= width + 0.01);
            assert!(whole.1 <= height + 0.01 && frame.1 <= height + 0.01);
            assert!(whole.0 > 100. && frame.0 > 90.);
            assert!((whole.0 / whole.1 - 16. / 9.).abs() < 0.01);
        }
    }
}
