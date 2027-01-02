//! How a clip fills a 9:16 frame: the inspector's choices, and the window
//! over the whole picture in the preview, which a drag moves. For a
//! highlight's piece the window follows who speaks (#710), and what it
//! holds is picked shot by shot: the shot under the playhead.

use std::sync::Arc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    AspectRatio, CROP_STEPS, CropPosition, Framing, PictureSize, ShotWindow, TwoWindows,
    crop_window,
};
use bardo_app::{
    Bardo, ClipMedia, Control, EditAction, Editor, PREVIEW_LANDSCAPE, ShotInHand, Side, Text,
    TourAnchor, TwoInHand, WindowInHand,
};
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, DispatchPhase, Hsla, ImageSource, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, RenderImage, SharedString, canvas, div,
    img, px, relative,
};

use super::tokens::*;
use super::{EditorScreen, color, icon, label, tool_button};
use crate::kit::{As, Press, Spoken as _, Ways, grouped};
use crate::shell::tr;
use crate::tour::Anchored as _;

/// How far − and + move the window, in [`CROP_STEPS`].
pub(super) const CROP_STEP: i32 = 50;

/// The least room beside the window for the words that say what the preview
/// shows: with less they would hide the window's edge and its captions.
const LABELED_FROM: f32 = 230.;

/// How far the pointer goes with a face before it drags the window it is in.
const DRAG_FROM: f32 = 4.;

/// How tall a face's number is.
const NUMBER: f32 = 16.;

/// A scene picture as the preview draws it (16:9), for placing a crop
/// window over it.
const SOURCE: PictureSize = PictureSize::new(PREVIEW_LANDSCAPE.0, PREVIEW_LANDSCAPE.1);

/// Whether it is the upper one of two windows.
pub(super) type Upper = bool;

/// A crop window being dragged across its picture in the preview.
#[derive(Debug, Clone, Copy)]
pub(super) struct CropDrag {
    /// The clip, by index on the video track.
    index: usize,
    /// When the highlight's shot it is dragged in starts (#710).
    pub(super) shot: Option<Duration>,
    /// The face it was taken by, which gets the window if it is let go
    /// where it was pressed.
    face: Option<usize>,
    /// Whether the pointer went far enough to be a drag.
    moved: bool,
    /// Which of two windows it is, and as it was (#717).
    pub(super) pane: Option<(Upper, TwoWindows, WindowInHand)>,
    from: (f32, f32),
    start: CropPosition,
    /// Where the window is now.
    pub(super) position: CropPosition,
}

impl CropDrag {
    /// A window of `shot` that is at `position`, not dragged yet.
    pub(super) fn of(shot: &ShotInHand, position: CropPosition) -> CropDrag {
        CropDrag {
            index: shot.clip,
            shot: Some(shot.starts),
            face: None,
            moved: false,
            pane: None,
            from: (0., 0.),
            start: position,
            position,
        }
    }

    pub(super) fn taken_at(self, at: Point<Pixels>) -> CropDrag {
        CropDrag {
            from: (at.x.into(), at.y.into()),
            ..self
        }
    }

    /// Goes along with the pointer, now `at`, over a picture of `size`;
    /// `false` when it is not one of two windows.
    pub(super) fn drag_pane(&mut self, at: Point<Pixels>, size: (f32, f32)) -> bool {
        let Some((_, _, window)) = self.pane else {
            return false;
        };
        let (x, y): (f32, f32) = (at.x.into(), at.y.into());
        self.moved = true;
        self.position = window.dragged((x - self.from.0) / size.0, (y - self.from.1) / size.1);
        true
    }

    /// Whether it moves the window, or may still be a click on a face.
    fn is_under_way(&self) -> bool {
        self.moved || self.face.is_none()
    }
}

/// Hands `moves` every move of the pointer, wherever it goes: a quick hand
/// leaves the picture between two moves, and the window goes with it to the
/// edge.
pub(super) fn follows(
    cx: &Context<EditorScreen>,
    moves: impl Fn(&mut EditorScreen, &MouseMoveEvent, &mut Context<EditorScreen>) + 'static,
) -> impl IntoElement {
    let screen = cx.entity().downgrade();
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    // Gone with its screen: nothing to drag.
                    let _ = screen.update(cx, |this, cx| moves(this, event, cx));
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// A clip's crop window as the preview shows it over its picture.
pub(super) struct FramedWindow {
    index: usize,
    /// The whole picture; none while it is read.
    pub(super) behind: Option<ImageSource>,
    /// Its size.
    source: PictureSize,
    position: CropPosition,
    dragging: bool,
    /// The shot of a highlight it is the window of (#710).
    shot: Option<ShotInHand>,
}

impl FramedWindow {
    /// The shot it is of, where that shows in two windows (#717).
    pub(super) fn in_two(&self) -> Option<(ShotInHand, TwoInHand)> {
        let shot = self.shot.as_ref()?;
        Some((shot.clone(), shot.two.clone()?))
    }

    /// The shape of the whole picture.
    pub(super) fn ratio(&self) -> f32 {
        self.source.width as f32 / self.source.height.max(1) as f32
    }
}

impl EditorScreen {
    /// Whether what `drag` moves is still under the playhead.
    pub(super) fn is_in_hand(&self, drag: &CropDrag) -> bool {
        self.editor.as_ref().is_some_and(|editor| match drag.shot {
            Some(shot) => {
                !editor.is_playing()
                    && (editor.shot_in_hand()).is_some_and(|hand| hand.starts == shot)
            }
            None => editor.framed_clip() == Some(drag.index),
        })
    }

    /// The clip whose crop window the preview shows over its picture, the
    /// picture, and where the window is (where a drag has it, while one
    /// goes on). A highlight's shows while it is paused: playing, the
    /// preview is what the video will be.
    pub(super) fn framed_window(&self, editor: &Editor) -> Option<FramedWindow> {
        if let Some(shot) = editor.shot_in_hand().filter(|_| !editor.is_playing()) {
            let drag = self.crop_drag.filter(|drag| drag.shot == Some(shot.starts));
            return Some(FramedWindow {
                index: shot.clip,
                behind: self.whole.clone().map(ImageSource::Render),
                source: shot.picture,
                position: drag.map_or(shot.position, |drag| drag.position),
                dragging: drag.is_some_and(|drag| drag.is_under_way()),
                shot: Some(shot),
            });
        }
        let index = editor.framed_clip()?;
        let item = editor.view().timeline.as_ref()?.video().get(index)?;
        let (thumbnail, None) = editor.view().clips.get(index)?.thumbnail.clone()? else {
            return None;
        };
        let Framing::Crop(position) = item.framing else {
            return None;
        };
        let drag = self.crop_drag.filter(|drag| drag.index == index);
        Some(FramedWindow {
            index,
            behind: Some(thumbnail.into()),
            source: SOURCE,
            position: drag.map_or(position, |drag| drag.position),
            dragging: drag.is_some_and(|drag| drag.is_under_way()),
            shot: None,
        })
    }

    /// A 9:16 crop window over its whole picture: the picture dimmed, the
    /// window showing the preview (or, while dragged, the picture under
    /// it), outlined, and draggable. Over a highlight's shot, its faces are
    /// outlined too, and a click gives one the window.
    pub(super) fn render_framing(
        &self,
        frame: gpui_kit::Div,
        framed: FramedWindow,
        picture: Option<Arc<RenderImage>>,
        bardo: &Bardo,
        cx: &Context<Self>,
    ) -> gpui_kit::Div {
        let source = framed.source;
        let window = crop_window(source, AspectRatio::Vertical, framed.position);
        let across = |pixels: u32| pixels as f32 / source.width.max(1) as f32;
        let down = |pixels: u32| pixels as f32 / source.height.max(1) as f32;
        let (left, width) = (across(window.x), across(window.width));
        let (top, height) = (down(window.y), down(window.height));
        let backdrop = || {
            framed
                .behind
                .clone()
                .map(|behind| img(behind).absolute().object_fit(ObjectFit::Cover))
        };
        let content = match picture.filter(|_| !framed.dragging) {
            Some(image) => Some(
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            ),
            // The window's share of the picture behind it.
            None => backdrop().map(|behind| {
                behind
                    .left(relative(-left / width))
                    .top(relative(-top / height))
                    .w(relative(1. / width))
                    .h(relative(1. / height))
            }),
        };
        let bounds = self.framing_box.clone();
        let free = left.max(1. - left - width);
        let roomy =
            move |bounds: Bounds<Pixels>| f32::from(bounds.size.width) * free >= LABELED_FROM;
        let labeled = roomy(bounds.get());
        let measure = canvas(
            move |measured, window, _| {
                bounds.set(measured);
                if roomy(measured) != labeled {
                    window.on_next_frame(|window, _| window.refresh());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let index = framed.index;
        let start = framed.position;
        let shot = framed.shot.as_ref().map(|shot| shot.starts);
        let says = match framed.shot {
            Some(_) => Text::EditorFramingWhole,
            None => Text::EditorFramingSource,
        };
        frame
            .child(measure)
            .children(backdrop().map(|behind| behind.inset_0().size_full().opacity(0.32)))
            .child(
                div()
                    .absolute()
                    .top(relative(top))
                    .h(relative(height))
                    .left(relative(left))
                    .w(relative(width))
                    .overflow_hidden()
                    .cursor_ew_resize()
                    .children(content)
                    .child(outlined(div(), gpui_kit::white()).absolute().inset_0())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.crop_drag = Some(CropDrag {
                                index,
                                shot,
                                face: None,
                                moved: false,
                                pane: None,
                                from: (event.position.x.into(), event.position.y.into()),
                                start,
                                position: start,
                            });
                            cx.notify();
                        }),
                    ),
            )
            .children(
                framed
                    .shot
                    .as_ref()
                    .filter(|_| !framed.dragging)
                    .map(|shot| self.render_faces(shot, start, bardo, cx)),
            )
            // On the side the window leaves free.
            .when(labeled, |frame| {
                frame.child(
                    label(tr(bardo, says), TEXT_2)
                        .absolute()
                        .bottom_2()
                        .map(|label| match left + width / 2. < 0.5 {
                            true => label.right_2(),
                            false => label.left_2(),
                        })
                        .px_1p5()
                        .py_0p5()
                        .rounded(px(3.))
                        .bg(color(APP).opacity(0.8))
                        .text_size(px(10.)),
                )
            })
            .child(follows(cx, move |this, event, cx| {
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
                if width <= 0. || height <= 0. {
                    return;
                }
                let (x, y): (f32, f32) = (event.position.x.into(), event.position.y.into());
                let (x, y) = (x - drag.from.0, y - drag.from.1);
                drag.moved |= x.hypot(y) >= DRAG_FROM;
                if !drag.is_under_way() {
                    return;
                }
                let dx = f64::from(x / width) * f64::from(source.width);
                let dy = f64::from(y / height) * f64::from(source.height);
                drag.position = drag.start.dragged(source, AspectRatio::Vertical, dx, dy);
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.drop_crop(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| this.drop_crop(cx)),
            )
    }

    /// The faces of the shot in hand over the whole picture, numbered as the
    /// inspector names them; the one the window holds stands out, and a
    /// click gives the window, now at `position`, to another. One in the
    /// window is also what a hand takes to drag it by.
    fn render_faces(
        &self,
        shot: &ShotInHand,
        position: CropPosition,
        bardo: &Bardo,
        cx: &Context<Self>,
    ) -> AnyElement {
        let window = crop_window(shot.picture, AspectRatio::Vertical, position);
        let across = |pixels: u32| pixels as f32 / shot.picture.width.max(1) as f32;
        let (left, right) = (across(window.x), across(window.x + window.width));
        let (index, starts) = (shot.clip, shot.starts);
        let tall: f32 = self.framing_box.get().size.height.into();
        let faces = shot.faces.iter().enumerate().map(|(n, face)| {
            // Over the face, as far as the picture goes.
            let room = ((face.y - face.height / 2.) * tall).clamp(0., NUMBER);
            let in_window = face.x + face.width / 2. > left && face.x - face.width / 2. < right;
            let held = shot.held == Some(n);
            let ink = if held {
                color(ACCENT)
            } else {
                gpui_kit::white()
            };
            let pick = EditAction::SetShotWindow {
                shot: shot.starts,
                window: Some(ShotWindow::Face(n)),
            };
            outlined(div(), ink)
                .id(("shot-face", n))
                .absolute()
                .left(relative(face.x - face.width / 2.))
                .top(relative(face.y - face.height / 2.))
                .w(relative(face.width))
                .h(relative(face.height))
                .child(
                    label((n + 1).to_string(), TEXT)
                        .absolute()
                        .top(px(-room))
                        .left_0()
                        .h(px(NUMBER))
                        .px_1()
                        .rounded(px(3.))
                        .bg(color(APP).opacity(0.8))
                        .text_size(px(10.)),
                )
                // The one held lets the drag of the window through.
                .when(!held, |outline| {
                    outline
                        .cursor_pointer()
                        .hover(|style| style.border_color(color(ACCENT)))
                        .spoken(As::Button, person(bardo, n))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                if in_window {
                                    this.crop_drag = Some(CropDrag {
                                        index,
                                        shot: Some(starts),
                                        face: Some(n),
                                        moved: false,
                                        pane: None,
                                        from: (event.position.x.into(), event.position.y.into()),
                                        start: position,
                                        position,
                                    });
                                }
                            }),
                        )
                        // One in the window gets it as the button comes up
                        // (`drop_crop`).
                        .when(!in_window, |outline| {
                            outline.on_press(
                                As::Button,
                                person(bardo, n),
                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.edit(pick, cx);
                                }),
                            )
                        })
                })
        });
        div()
            .absolute()
            .inset_0()
            .children(faces)
            .into_any_element()
    }

    /// Ends a crop drag with the edit it shows.
    pub(super) fn drop_crop(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.crop_drag.take() else {
            return;
        };
        cx.notify();
        if let (Some(face), Some(shot), false) = (drag.face, drag.shot, drag.moved) {
            let window = Some(ShotWindow::Face(face));
            self.edit(EditAction::SetShotWindow { shot, window }, cx);
        } else if drag.position != drag.start {
            let action = match drag.shot {
                Some(shot) if let Some((upper, two, window)) = drag.pane => {
                    let two = two.with_pane(upper, window.at(drag.position));
                    let window = Some(ShotWindow::Two(two));
                    EditAction::SetShotWindow { shot, window }
                }
                Some(shot) => EditAction::SetShotWindow {
                    shot,
                    window: Some(ShotWindow::At(drag.position)),
                },
                None => EditAction::SetFraming {
                    index: drag.index,
                    framing: Framing::Crop(drag.position),
                },
            };
            self.edit(action, cx);
        }
    }

    /// A selected clip's framing in a 9:16 cut: fit, whole over a blur, fill
    /// (a centered window) or a window placed elsewhere, and where across it
    /// sits; for a highlight's piece, following who speaks in place of the
    /// last two. Hidden while the clip's media is missing.
    pub(super) fn render_framing_controls(
        &self,
        index: usize,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let editor = self.editor.as_ref()?;
        let item = editor.view().timeline.as_ref()?.video().get(index)?;
        let clip = editor.view().clips.get(index)?;
        // A composed picture is always shown whole (#278).
        if clip.media == ClipMedia::Missing || clip.composed {
            return None;
        }
        let vertical = editor.aspect() == AspectRatio::Vertical;
        let framing = item.framing;
        let set = move |framing: Framing| EditAction::SetFraming { index, framing };
        let custom = matches!(framing, Framing::Crop(position) if position != CropPosition::CENTER);
        let whole = [
            (Text::EditorFramingFit, Some(Framing::Fit)),
            (Text::EditorFramingBlur, Some(Framing::Blur)),
        ];
        let choices: Vec<(Text, Option<Framing>)> = if item.shows_piece() {
            [(Text::EditorFramingFollow, Some(Framing::Follow))]
                .into_iter()
                .chain(whole)
                .collect()
        } else {
            whole
                .into_iter()
                .chain([
                    (Text::EditorFramingFill, Some(Framing::FILL)),
                    // Reached by moving the window, not picked.
                    (Text::EditorFramingCustom, None),
                ])
                .collect()
        };
        let choices = choices
            .into_iter()
            .enumerate()
            .map(|(position, (text, target))| {
                let active = target.map_or(custom, |target| target == framing);
                let target = target.filter(|_| vertical && !active);
                chip(
                    ("framing", position),
                    vertical && (target.is_some() || active),
                    active,
                    tr(bardo, text),
                )
                .when_some(target, |button, target| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit(set(target), cx);
                    }))
                })
            });
        let placed = match framing {
            _ if !vertical => None,
            Framing::Crop(position) => Some((
                format!("{}%", position.x() / 10),
                (position.x() > 0).then(|| set(Framing::Crop(position.nudged(-CROP_STEP)))),
                (position.x() < CROP_STEPS).then(|| set(Framing::Crop(position.nudged(CROP_STEP)))),
            )),
            Framing::Fit | Framing::Blur | Framing::Follow => None,
        };
        let says = match framing {
            _ if !vertical => Text::EditorFramingLandscapeHint,
            Framing::Fit => Text::EditorFramingFitHint,
            Framing::Blur => Text::EditorFramingBlurHint,
            Framing::Follow => Text::EditorFramingFollowHint,
            Framing::Crop(_) => Text::EditorFramingDragHint,
        };
        let follows = vertical && framing == Framing::Follow && item.is_piece();
        Some(
            v_flex()
                .gap_1p5()
                .child(label(tr(bardo, Text::EditorFraming), TEXT_3))
                .child(grouped(
                    Ways::Both,
                    h_flex().flex_wrap().gap_1().children(choices),
                ))
                .children(placed.map(|(value, less, more)| {
                    self.stepper(
                        "crop-x",
                        tr(bardo, Text::EditorFramingPosition),
                        value,
                        less,
                        more,
                        cx,
                    )
                }))
                .child(hint(tr(bardo, says)))
                .when(follows, |section| {
                    section.child(match editor.shot_in_hand() {
                        Some(shot) => self.render_shot_controls(&shot, cx),
                        None => hint(tr(bardo, Text::EditorFramingNoShot)).into_any_element(),
                    })
                })
                .tour_anchor(
                    TourAnchor::Control(Control::EditorFraming),
                    Side::Left,
                    Some(&self.inspector_scroll),
                )
                .into_any_element(),
        )
    }

    /// Whether the window is closer at the playhead: a strong line is said.
    fn closer_here(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| {
            editor.view().timeline.as_ref().is_some_and(|timeline| {
                timeline.touches().closer
                    && (timeline.line_at(editor.playhead()))
                        .is_some_and(|line| timeline.is_closer_in(line))
            })
        })
    }

    /// The shot of a highlight under the playhead: going from one to the
    /// next, and what its window holds.
    fn render_shot_controls(&self, shot: &ShotInHand, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let looked = (self.editor.as_ref())
            .and_then(|editor| editor.view().faces.as_ref())
            .is_some_and(|faces| faces.looked);
        let starts = shot.starts;
        let set = move |window: Option<ShotWindow>| EditAction::SetShotWindow {
            shot: starts,
            window,
        };
        let step = |id: &'static str, glyph: IconName, enabled: bool, forward: bool| {
            let says = match forward {
                true => Text::EditorFramingShotNext,
                false => Text::EditorFramingShotPrevious,
            };
            tool_button(id, tr(bardo, says), enabled, false)
                .tipped()
                .h(px(24.))
                .min_w(px(24.))
                .px_1()
                .border_1()
                .border_color(color(OUTLINE))
                .child(icon(glyph, TEXT_2).size_3())
                .when(enabled, |button| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.with_editor(cx, |editor| editor.step_shot(forward));
                    }))
                })
        };
        let which = bardo.text_with(
            Text::EditorFramingShot,
            &[
                ("n", &(shot.place + 1).to_string()),
                ("total", &shot.shots.to_string()),
            ],
        );
        let nav = h_flex()
            .justify_between()
            .items_center()
            .gap_2()
            .child(label(which, TEXT_2))
            .when(shot.shots > 1, |row| {
                row.child(grouped(
                    Ways::Row,
                    h_flex()
                        .gap_1()
                        .child(step(
                            "shot-before",
                            IconName::ChevronLeft,
                            shot.place > 0,
                            false,
                        ))
                        .child(step(
                            "shot-after",
                            IconName::ChevronRight,
                            shot.place + 1 < shot.shots,
                            true,
                        )),
                ))
            });
        let one = self.one_window(shot);
        let follows = matches!(shot.pick, None | Some(ShotWindow::Speaker));
        let picks = [(tr(bardo, Text::EditorFramingAuto), one)]
            .into_iter()
            .chain((0..shot.faces.len()).map(|n| (person(bardo, n), Some(ShotWindow::Face(n)))))
            .chain([(
                tr(bardo, Text::EditorFramingCentered),
                Some(ShotWindow::CENTERED),
            )])
            // Reached by moving the window, not picked.
            .chain(
                shot.pick
                    .filter(|pick| {
                        matches!(pick, ShotWindow::At(_)) && *pick != ShotWindow::CENTERED
                    })
                    .map(|pick| (tr(bardo, Text::EditorFramingCustom), Some(pick))),
            )
            .enumerate()
            .map(|(n, (name, window))| {
                let active = window == shot.pick || (n == 0 && follows);
                chip(("shot-window", n), true, active, name).when(!active, |button| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit(set(window), cx);
                    }))
                })
            });
        // Whatever its layout, whom the window holds is Bardo's to say.
        let head = v_flex()
            .gap_1p5()
            .pt_1p5()
            .border_t_1()
            .border_color(color(HAIRLINE))
            .child(nav)
            .children(
                self.closer_here()
                    .then(|| hint(tr(bardo, Text::EditorFramingCloser))),
            )
            .child(self.render_layouts(shot, cx));
        if let Some(two) = &shot.two {
            return head
                .child(self.render_two_controls(shot, two, cx))
                .into_any_element();
        }
        let at = shot.position;
        let moved = |by: i32| set(Some(ShotWindow::At(at.nudged(by))));
        let position = self.stepper(
            "shot-x",
            tr(bardo, Text::EditorFramingPosition),
            format!("{}%", at.x() / 10),
            (at.x() > 0).then(|| moved(-CROP_STEP)),
            (at.x() < CROP_STEPS).then(|| moved(CROP_STEP)),
            cx,
        );
        let says = if !looked {
            Text::EditorFramingNotLooked
        } else if shot.faces.is_empty() {
            Text::EditorFramingNobody
        } else if shot.speaking.is_none() && follows {
            Text::EditorFramingNobodySpeaks
        } else {
            Text::EditorFramingShotHint
        };
        head.child(grouped(
            Ways::Both,
            h_flex().flex_wrap().gap_1().children(picks),
        ))
        .child(position)
        .child(hint(tr(bardo, says)))
        .into_any_element()
    }
}

/// The name of a shot's face: its number from the left.
pub(super) fn person(bardo: &Bardo, n: usize) -> SharedString {
    bardo
        .text_with(Text::EditorFramingPerson, &[("n", &(n + 1).to_string())])
        .into()
}

/// `shape` with a line that shows over any picture in any theme: a dark one
/// runs inside it, for where the picture is as bright.
pub(super) fn outlined(shape: gpui_kit::Div, line: Hsla) -> gpui_kit::Div {
    shape.border_1().border_color(line).child(
        div()
            .absolute()
            .inset_0()
            .border_1()
            .border_color(gpui_kit::black().opacity(0.6)),
    )
}

/// One of a row of choices, which goes in [`grouped`].
pub(super) fn chip(
    id: impl Into<gpui_kit::ElementId>,
    enabled: bool,
    active: bool,
    name: SharedString,
) -> Press {
    tool_button(id, name.clone(), enabled, active)
        .chosen(active)
        .h(px(24.))
        .border_1()
        .border_color(color(OUTLINE))
        .child(name)
}

pub(super) fn hint(text: SharedString) -> gpui_kit::Div {
    div()
        .text_size(px(11.))
        .text_color(color(TEXT_3))
        .child(text)
}
