//! What plays a sound (issue #904): play and pause, the wave with what was
//! played filled in, and the time. The wave is a way through the sound: a
//! click or a drag on it goes there and, with the keyboard on it, Space
//! plays and the arrows move five seconds. It may carry marks, each a
//! moment with something said of it. What is put in the player goes over
//! its wave: a picture, for what is seen as it is heard.
//!
//! It draws where the sound is and says what was asked; the screen has the
//! sound and does it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::{Bardo, Text, Wave};
use gpui_kit::component::{ActiveTheme as _, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AccessibleAction, AnyElement, App, Bounds, DispatchPhase, Div, ElementId, FocusHandle, Hsla,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Orientation, Pixels,
    Role, SharedString, Window, canvas, div, fill, point, relative, size,
};

use super::{
    Rank, TextRoles as _, Tone, fixed, focus_ring_while, icon_button, scaled, scaled_px, tip,
};
use crate::appearance::look;
use crate::shell::tr;

/// How high the wave is, in px at 100%.
const WAVE: f32 = 44.;
/// A bar of it, and the room to the next.
const BAR: f32 = 2.;
const GAP: f32 = 2.;
/// The line in the wave's place while there is none.
const LINE: f32 = 4.;
/// The strip over the wave its marks stand in, as high as each is wide.
const MARK: f32 = 16.;
/// A mark's dot, across.
const DOT: f32 = 10.;
/// How strong what was not played is. The two are told apart by this and
/// not by their hue: in some themes the accent's edge is black, or gold
/// beside brown.
const AHEAD: f32 = 0.6;
/// This close to the end is the end.
const NEAR_END: Duration = Duration::from_millis(100);
/// How far an arrow moves.
const STEP: Duration = Duration::from_secs(5);

/// What the user asked of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAct {
    /// To play, or to pause.
    Toggle,
    /// To go to a moment, playing or not as it was.
    Go(Duration),
    /// What stands at a mark, by the mark's number.
    Mark(usize),
}

/// Where the sound is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    pub playing: bool,
    pub at: Duration,
    pub length: Duration,
}

/// A moment of the sound with something said of it.
#[derive(Debug, Clone)]
pub struct Mark {
    /// What [`PlayerAct::Mark`] calls it by.
    pub number: usize,
    pub at: Duration,
    /// What is there, in its tooltip and to a screen reader.
    pub says: SharedString,
    /// It matters: a full dot in the warning tone, not an open one.
    pub serious: bool,
    /// It is the one the user picked.
    pub picked: bool,
}

type OnAct = Rc<dyn Fn(PlayerAct, &mut Window, &mut App)>;

/// See the module.
#[derive(IntoElement)]
pub struct Player {
    id: ElementId,
    /// What is heard: the wave's name to a screen reader.
    name: SharedString,
    heard: Heard,
    /// The button's name.
    act: SharedString,
    /// The time, given where the sound is, on screen and in words.
    time: Rc<dyn Fn(Duration) -> (SharedString, SharedString)>,
    wave: Option<Rc<Wave>>,
    marks: Vec<Mark>,
    over: Vec<AnyElement>,
    on_act: OnAct,
}

/// A player of the sound called `name`. `wave` is `None` while it is being
/// made: a plain line works in its place.
pub fn player(
    bardo: &Bardo,
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    heard: Heard,
    wave: Option<Rc<Wave>>,
    on_act: impl Fn(PlayerAct, &mut Window, &mut App) + 'static,
) -> Player {
    let length = bardo.clock(heard.length.as_secs());
    // Said for every moment the pointer may be dragged to, with no app at
    // hand by then.
    let said = bardo.text(Text::PlayerPosition).into_owned();
    Player {
        id: id.into(),
        name: name.into(),
        heard,
        act: tr(
            bardo,
            if heard.playing {
                Text::NarrationPause
            } else {
                Text::NarrationPlay
            },
        ),
        time: Rc::new(move |at| {
            let at = bardo_app::clock(at.as_secs());
            (
                format!("{at} / {length}").into(),
                said.replace("{at}", &at)
                    .replace("{length}", &length)
                    .into(),
            )
        }),
        wave,
        marks: Vec::new(),
        over: Vec::new(),
        on_act: Rc::new(on_act),
    }
}

impl Player {
    pub fn marks(mut self, marks: Vec<Mark>) -> Self {
        self.marks = marks;
        self
    }
}

impl ParentElement for Player {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.over.extend(elements);
    }
}

/// What a player keeps between draws.
struct Going {
    focus: FocusHandle,
    /// Where on the wave the pointer holds it, from 0 to 1.
    held: Option<f32>,
    /// The pointer's last first press was on a mark.
    on_mark: bool,
    /// Where the wave was drawn.
    place: Rc<Cell<Bounds<Pixels>>>,
}

impl Going {
    /// Where along the wave `x` is.
    fn along(&self, x: Pixels) -> f32 {
        let place = self.place.get();
        if place.size.width <= fixed(0.) {
            return 0.;
        }
        ((x - place.left()) / place.size.width).clamp(0., 1.)
    }
}

/// Where `at` is along `length`, from 0 to 1.
fn share(at: Duration, length: Duration) -> f32 {
    if length.is_zero() {
        return 0.;
    }
    (at.as_secs_f32() / length.as_secs_f32()).clamp(0., 1.)
}

/// The wave, or a line, over the whole of what holds it: `played` of it in
/// one ink and the rest in the other.
fn drawn(
    wave: Option<Rc<Wave>>,
    length: Duration,
    played: f32,
    ink: Hsla,
    rest: Hsla,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let edge = bounds.left() + bounds.size.width * played;
            let middle = bounds.top() + bounds.size.height / 2.;
            // From `left`, `wide`, and `high` around the middle.
            let mut bar = |left: Pixels, wide: Pixels, high: Pixels, ink: Hsla| {
                let at = Bounds::new(point(left, middle - high / 2.), size(wide, high));
                window.paint_quad(fill(at, ink).corner_radii(wide.min(high) / 2.));
            };
            let Some(wave) = &wave else {
                let high = scaled_px(LINE);
                bar(bounds.left(), bounds.size.width, high, rest);
                if played > 0. {
                    bar(bounds.left(), bounds.size.width * played, high, ink);
                }
                return;
            };
            let (wide, step) = (scaled_px(BAR), scaled_px(BAR + GAP));
            let count = (bounds.size.width / step) as usize;
            let step = bounds.size.width / count.max(1) as f32;
            #[cfg(test)]
            tests::note_bars(count);
            for (nth, high) in wave.bars(length, count).into_iter().enumerate() {
                let left = bounds.left() + step * nth as f32;
                let high = (bounds.size.height * high).max(wide);
                let ink = if left + wide / 2. <= edge { ink } else { rest };
                bar(left, wide, high, ink);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// A line down the wave at `along`, `wide` px.
fn upright(along: f32, wide: f32, ink: Hsla) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(along))
        .ml(fixed(-wide / 2.))
        .w(fixed(wide))
        .bg(ink)
}

/// How high a player with no picture is, in px at 100%: `marked`, with the
/// strip of its marks.
pub fn player_height(marked: bool) -> f32 {
    WAVE + if marked { MARK } else { 0. }
}

impl RenderOnce for Player {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = look(cx).tokens;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| Going {
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            held: None,
            on_mark: false,
            place: Rc::default(),
        });
        let (focus, held, place) = {
            let state = state.read(cx);
            (state.focus.clone(), state.held, Rc::clone(&state.place))
        };
        let Heard {
            playing,
            at,
            length,
        } = self.heard;
        let at = held.map_or(at, |held| length.mul_f32(held));
        // Playing stops a few moments short of a length that was rounded.
        let at = if at + NEAR_END >= length { length } else { at };
        let along = share(at, length);
        let (time, said) = (self.time)(at);
        let (longest, _) = (self.time)(length);
        let on_act = self.on_act;
        let act = |what: PlayerAct| {
            let on_act = Rc::clone(&on_act);
            move |window: &mut Window, cx: &mut App| on_act(what, window, cx)
        };
        let back = PlayerAct::Go(at.saturating_sub(STEP));
        let on = PlayerAct::Go((at + STEP).min(length));

        let button = {
            let toggle = act(PlayerAct::Toggle);
            let mut button = icon_button(
                (self.id.clone(), "toggle"),
                if playing {
                    IconName::Pause
                } else {
                    IconName::Play
                },
                self.act,
                Rank::Secondary,
            )
            .on_click(move |_, window, cx| toggle(window, cx));
            // The tooltip asked for before a click would show after it, with
            // what the button no longer does: each state has its own.
            button.id = (button.id, if playing { "playing" } else { "resting" }).into();
            button
        };

        let (pressed, dragged, marked) = (state.clone(), state.clone(), state);
        let go = Rc::clone(&on_act);
        // The pointer is followed wherever it goes until it lets go.
        let following = canvas(
            move |bounds, _, _| place.set(bounds),
            move |_, (), window, _| {
                // Listened to in every frame: a tap may press and let go
                // before the next one is drawn.
                let let_go = {
                    let dragged = dragged.clone();
                    move |window: &mut Window, cx: &mut App| {
                        let held = dragged.update(cx, |going, cx| {
                            let held = going.held.take();
                            if held.is_some() {
                                cx.notify();
                            }
                            held
                        });
                        if let Some(held) = held {
                            go(PlayerAct::Go(length.mul_f32(held)), window, cx);
                        }
                    }
                };
                let missed = let_go.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    // Let go of outside the window.
                    if event.pressed_button != Some(MouseButton::Left) {
                        return missed(window, cx);
                    }
                    dragged.update(cx, |going, cx| {
                        if going.held.is_some() {
                            going.held = Some(going.along(event.position.x));
                            cx.notify();
                        }
                    });
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let_go(window, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0();

        // Where two are close, the serious one is over the other.
        let mut marks = self.marks;
        marks.sort_by_key(|mark| (mark.picked, mark.serious));
        let stems = marks.iter().map(|mark| {
            let (wide, ink) = match (mark.picked, mark.serious) {
                (true, _) => (2., t.text),
                (false, true) => (1., Tone::Warning.ink(cx)),
                (false, false) => (1., t.text2),
            };
            upright(share(mark.at, length), wide, ink)
        });
        let wave = div()
            .id((self.id.clone(), "wave"))
            .relative()
            .w_full()
            .h(scaled(WAVE))
            .cursor_pointer()
            .track_focus(&focus)
            .role(Role::Slider)
            .aria_label(self.name)
            .aria_orientation(Orientation::Horizontal)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(length.as_secs_f64().round())
            .aria_numeric_value(at.as_secs_f64().round())
            .aria_numeric_value_step(STEP.as_secs_f64())
            .aria_value(said)
            .on_a11y_action(AccessibleAction::Decrement, {
                let back = act(back);
                move |_, window, cx| back(window, cx)
            })
            .on_a11y_action(AccessibleAction::Increment, {
                let on = act(on);
                move |_, window, cx| on(window, cx)
            })
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                if length.is_zero() {
                    return;
                }
                pressed.update(cx, |going, cx| {
                    // The second of a double click on a mark, whose page
                    // moved the wave under the pointer.
                    if event.click_count > 1 && going.on_mark {
                        return;
                    }
                    going.on_mark = false;
                    going.held = Some(going.along(event.position.x));
                    cx.notify();
                });
            })
            .on_key_down({
                let on_act = Rc::clone(&on_act);
                move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    let asked = match event.keystroke.key.as_str() {
                        // Held down, it would play and pause in turns.
                        "space" if event.is_held => return cx.stop_propagation(),
                        "space" => PlayerAct::Toggle,
                        "left" | "down" => back,
                        "right" | "up" => on,
                        "home" => PlayerAct::Go(Duration::ZERO),
                        "end" => PlayerAct::Go(length),
                        _ => return,
                    };
                    on_act(asked, window, cx);
                    cx.stop_propagation();
                }
            })
            .child(drawn(
                self.wave,
                length,
                along,
                t.accent_edge,
                t.text2.opacity(AHEAD),
            ))
            .children(stems)
            .child(upright(along, 2., t.text))
            .child(following)
            .child(focus_ring_while(focus, t.focus, true))
            .debug_selector(|| "player-wave".into());

        let marks = (!marks.is_empty()).then(|| {
            let half = scaled(-MARK / 2.);
            div()
                .relative()
                .w_full()
                .h(scaled(MARK))
                .children(marks.into_iter().map(|mark| {
                    let pick = act(PlayerAct::Mark(mark.number));
                    let ink = match mark.serious {
                        true => Tone::Warning.ink(cx),
                        false => t.text2,
                    };
                    let number = mark.number;
                    let marked = marked.clone();
                    // Its note has a button that does the same, so Tab
                    // does not stop at every mark.
                    div()
                        .id((
                            self.id.clone(),
                            SharedString::from(format!("mark-{number}")),
                        ))
                        .absolute()
                        .top_0()
                        .left(relative(share(mark.at, length)))
                        .ml(half)
                        .size(scaled(MARK))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .role(Role::Button)
                        .aria_label(mark.says.clone())
                        // Picked, its note says it, wherever the page went
                        // under the pointer.
                        .when(!mark.picked, |it| it.tooltip(tip(mark.says)))
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            marked.update(cx, |going, _| going.on_mark = true);
                        })
                        .on_click(move |_, window, cx| pick(window, cx))
                        .child(
                            div()
                                .size(scaled(if mark.picked { MARK } else { DOT }))
                                .rounded_full()
                                .border(fixed(2.))
                                .border_color(if mark.picked { t.text } else { ink })
                                .bg(if mark.serious { ink } else { t.card }),
                        )
                        .debug_selector(move || format!("player-mark-{number}"))
                }))
        });

        // As high as the wave, beside it and not beside the marks.
        let beside = || h_flex().flex_none().h(scaled(WAVE)).items_center();
        v_flex().w_full().gap_3().children(self.over).child(
            h_flex()
                .w_full()
                .gap_3()
                .items_end()
                .child(beside().child(button))
                .child(v_flex().flex_1().min_w_0().children(marks).child(wave))
                .child(
                    beside().child(
                        div()
                            .relative()
                            .whitespace_nowrap()
                            .text_body()
                            .font_semibold()
                            .font_family(cx.theme().mono_font_family.clone())
                            // Room for the longest time, or the wave would
                            // change its width under the pointer.
                            .child(div().invisible().child(longest))
                            .child(div().absolute().top_0().right_0().child(time))
                            .debug_selector(|| "player-time".into()),
                    ),
                ),
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use gpui_kit::{Context, Modifiers, Point, Render, TestAppContext, VisualTestContext};

    use super::*;

    thread_local! {
        static BARS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn note_bars(count: usize) {
        BARS.set(count);
    }

    /// How many bars the last wave was drawn with.
    pub(crate) fn bars() -> usize {
        BARS.get()
    }

    const LENGTH: Duration = Duration::from_secs(100);

    struct Sheet {
        bardo: Bardo,
        heard: Heard,
        asked: Rc<RefCell<Vec<PlayerAct>>>,
    }

    impl Render for Sheet {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let asked = Rc::clone(&self.asked);
            let mark = |number, at, serious| Mark {
                number,
                at: Duration::from_secs(at),
                says: "Skipped".into(),
                serious,
                picked: false,
            };
            div().size_full().p_6().child(
                player(
                    &self.bardo,
                    "sheet",
                    "Narration",
                    self.heard,
                    None,
                    move |act, _, _| asked.borrow_mut().push(act),
                )
                .marks(vec![mark(3, 25, true), mark(7, 100, false)])
                .child(
                    div()
                        .h(scaled(90.))
                        .debug_selector(|| "over-the-wave".into()),
                ),
            )
        }
    }

    type Asked = Rc<RefCell<Vec<PlayerAct>>>;

    fn sheet(cx: &mut TestAppContext) -> (Asked, &mut VisualTestContext) {
        let asked = Asked::default();
        let sheet = Sheet {
            bardo: crate::headless::bardo(),
            heard: Heard {
                playing: false,
                at: Duration::from_secs(3),
                length: LENGTH,
            },
            asked: Rc::clone(&asked),
        };
        crate::kit::tests::init(cx);
        let (_, cx) = cx.add_window_view(|_, _| sheet);
        cx.run_until_parked();
        (asked, cx)
    }

    fn asked(asked: &Asked) -> Vec<PlayerAct> {
        asked.take()
    }

    /// The pointer's `click_count`th press in a row at `position`, let go
    /// before another frame is drawn.
    pub(crate) fn tap(position: Point<Pixels>, click_count: usize, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            let button = MouseButton::Left;
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    click_count,
                    ..Default::default()
                }),
                cx,
            );
            window.dispatch_event(
                gpui_kit::PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position,
                    click_count,
                    ..Default::default()
                }),
                cx,
            );
        });
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_double_click_on_a_mark_is_none_on_the_wave(cx: &mut TestAppContext) {
        let (acts, cx) = sheet(cx);
        let mark = cx.debug_bounds("player-mark-3").unwrap().center();
        let wave = cx.debug_bounds("player-wave").unwrap().center();
        let there = PlayerAct::Go(LENGTH / 2);
        tap(mark, 1, cx);
        assert_eq!(asked(&acts), [PlayerAct::Mark(3)]);
        // The page moved, and the wave is under the pointer.
        tap(wave, 2, cx);
        assert!(acts.borrow().is_empty());
        // Clicks in a row that began on the wave all count.
        tap(wave, 1, cx);
        tap(wave, 2, cx);
        assert_eq!(asked(&acts), [there, there]);
    }

    #[gpui_kit::test]
    fn a_click_and_a_drag_go_along_the_wave(cx: &mut TestAppContext) {
        let (acts, cx) = sheet(cx);
        let wave = cx.debug_bounds("player-wave").unwrap();
        let at = |share: f32| point(wave.left() + wave.size.width * share, wave.center().y);
        let none = Modifiers::default();
        cx.simulate_click(at(0.5), none);
        assert_eq!(asked(&acts), [PlayerAct::Go(LENGTH / 2)]);

        // A tap lets go before another frame is drawn.
        tap(at(0.25), 1, cx);
        assert_eq!(asked(&acts), [PlayerAct::Go(LENGTH / 4)]);

        // A drag goes there once, where it ends, and past an end is the end.
        cx.simulate_mouse_down(at(0.2), MouseButton::Left, none);
        cx.run_until_parked();
        cx.simulate_mouse_move(at(0.4), MouseButton::Left, none);
        cx.run_until_parked();
        assert!(acts.borrow().is_empty());
        cx.simulate_mouse_move(at(1.2), MouseButton::Left, none);
        cx.run_until_parked();
        cx.simulate_mouse_up(at(1.2), MouseButton::Left, none);
        assert_eq!(asked(&acts), [PlayerAct::Go(LENGTH)]);
        cx.run_until_parked();
        cx.simulate_mouse_move(at(0.3), None, none);
        cx.simulate_mouse_up(at(0.3), MouseButton::Left, none);
        assert!(acts.borrow().is_empty(), "nothing is held any more");
    }

    #[gpui_kit::test]
    fn the_keyboard_plays_and_moves_five_seconds(cx: &mut TestAppContext) {
        let (acts, cx) = sheet(cx);
        // The button, then the wave.
        cx.update(|window, cx| {
            window.focus_next(cx);
            window.focus_next(cx);
        });
        cx.run_until_parked();
        for (key, act) in [
            ("space", PlayerAct::Toggle),
            ("right", PlayerAct::Go(Duration::from_secs(8))),
            ("left", PlayerAct::Go(Duration::ZERO)),
            ("home", PlayerAct::Go(Duration::ZERO)),
            ("end", PlayerAct::Go(LENGTH)),
        ] {
            cx.simulate_keystrokes(key);
            assert_eq!(asked(&acts), [act], "{key}");
        }
        cx.simulate_keystrokes("ctrl-right");
        assert!(acts.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn a_mark_stands_at_its_moment_and_says_which_it_is(cx: &mut TestAppContext) {
        let (acts, cx) = sheet(cx);
        let wave = cx.debug_bounds("player-wave").unwrap();
        for (mark, number, share) in [("player-mark-3", 3, 0.25), ("player-mark-7", 7, 1.)] {
            let mark = cx.debug_bounds(mark).unwrap();
            let off = mark.center().x - (wave.left() + wave.size.width * share);
            assert!(off.abs() < fixed(1.), "{off:?}");
            assert!(mark.bottom() <= wave.top());
            cx.simulate_click(mark.center(), Modifiers::default());
            assert_eq!(asked(&acts), [PlayerAct::Mark(number)]);
        }
    }

    #[gpui_kit::test]
    fn what_is_put_in_goes_over_the_wave(cx: &mut TestAppContext) {
        let (_, cx) = sheet(cx);
        let over = cx.debug_bounds("over-the-wave").unwrap();
        let mark = cx.debug_bounds("player-mark-3").unwrap();
        assert!(over.bottom() < mark.top());
        assert!(over.size.width > cx.debug_bounds("player-wave").unwrap().size.width);
    }
}
