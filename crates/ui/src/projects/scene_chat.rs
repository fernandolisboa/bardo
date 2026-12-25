//! The scene chat on the Scenes and Clips stages (#368, #369, ADR-0049):
//! beside the picked scene's image or clip, the user writes what should
//! change, Claude answers with what it understood and the options with
//! their prices, and applying one starts the edit or the new clip, which
//! waits for review like every new image and clip.
//!
//! The chat shows where the profile places it (#371): beside the scene in
//! the inspector, in a dock at the bottom of the screen, or in a box
//! floating next to the picked scene. Docked and floating, it follows the
//! picked scene; in a narrow window it stays beside the scene.

use crate::kit::Leading as _;
use crate::kit::TextRoles as _;
use gpui_kit::component::Selectable as _;
use std::cell::Cell;
use std::rc::Rc;

use bardo_app::bardo_domain::{
    Applied, ChatOptionKind, ChatPlacement, ChatTarget, JobFailure, SceneChatMessageId,
    ScenePlanId, VideoProjectId,
};
use bardo_app::{
    AppliedState, BudgetConsent, ChatAvailability, ChatLine, Control, SceneChatView, SceneError,
    SpendEstimate, Text, TourAnchor,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, ClickEvent, DragMoveEvent, Edges, Entity, MouseButton,
    MouseDownEvent, ObjectFit, Pixels, Point, SharedString, Window, anchored, canvas, div, img,
    point, relative,
};

use super::ProjectsScreen;
use crate::appearance::look;
use crate::guide;
use crate::kit::Tipped as _;
use crate::kit::{self, Tone};
use crate::layout;
use crate::parts::ScreenParts;
use crate::shell::tr;
use crate::spend::budget_question;

/// The dock's height when it first opens, and the least and most it takes
/// (the most as a share of the window's height).
const DOCK_HEIGHT: f32 = 240.;
const DOCK_MIN_HEIGHT: f32 = 160.;
const DOCK_MAX_SHARE: f32 = 0.7;
/// The floating box's width and tallest height.
const FLOAT_WIDTH: f32 = 380.;
const FLOAT_MAX_HEIGHT: f32 = 480.;
/// The room between the picked scene's picture and the box, and around
/// the window's edge.
const FLOAT_GAP: f32 = 12.;
/// The box never goes over the title bar.
const FLOAT_TOP: f32 = 44.;
/// The dock's picture of the scene.
/// Where the floating chat starts before a scene's picture is drawn:
/// this far from the window's top, under the header.
const FLOAT_UNDER_HEADER: f32 = 120.;
const DOCK_THUMB_WIDTH: f32 = 176.;

/// A drag of the dock's top edge.
struct DockResize;

/// A drag of the floating box by its bar.
struct FloatMove;

/// What a drag shows under the pointer: nothing, as the dock or the box
/// itself moves.
struct NoDragPreview;

impl Render for NoDragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Where an element was drawn last, written as it is laid out.
pub(in crate::projects) type Drawn = Rc<Cell<Option<Bounds<Pixels>>>>;

/// An invisible layer over its parent that writes the parent's bounds to
/// `drawn`, and draws again when they moved, so what is placed by them
/// (the floating box) follows.
pub(in crate::projects) fn record_bounds(drawn: Drawn) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            if drawn.get() != Some(bounds) {
                drawn.set(Some(bounds));
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// What the chat sends that a budget held back.
#[derive(Clone)]
pub(super) enum ChatAsk {
    /// What the text box holds when it is sent.
    Send,
    Apply(SceneChatMessageId, usize),
}

/// The scene chat as the projects screen holds it.
pub(super) struct SceneChat {
    /// The scene whose chat is open: its plan and position.
    open: Option<(ScenePlanId, usize)>,
    /// What the next request is about: the image, or the clip (#369).
    target: ChatTarget,
    view: Option<SceneChatView>,
    /// The request being typed; made again on each open, so its
    /// placeholder is in the language of the moment.
    input: Option<Entity<TextareaState>>,
    error: Option<Text>,
    /// A request or an option held back at a budget, and what it costs.
    ask: Option<(ChatAsk, SpendEstimate)>,
    /// The dock's height, as last dragged; kept while Bardo is open.
    dock_height: f32,
    /// Where the floating box was dragged to, in the window; `None` while
    /// it sits next to the picked scene. Closing the chat forgets it.
    float_at: Option<Point<Pixels>>,
    /// A drag of the box under way: where the pointer went down, and where
    /// the box was then.
    float_drag: Option<(Point<Pixels>, Point<Pixels>)>,
    /// The picked scene's picture and the floating box, as last drawn.
    picked: Drawn,
    float_drawn: Drawn,
}

impl SceneChat {
    pub(super) fn new() -> Self {
        Self {
            open: None,
            target: ChatTarget::Image,
            view: None,
            input: None,
            error: None,
            ask: None,
            dock_height: DOCK_HEIGHT,
            float_at: None,
            float_drag: None,
            picked: Rc::default(),
            float_drawn: Rc::default(),
        }
    }

    /// Closes the chat: another video, or the plan it belonged to went.
    /// The dock keeps its height.
    pub(super) fn reset(&mut self) {
        let dock_height = self.dock_height;
        *self = Self::new();
        self.dock_height = dock_height;
    }

    /// The scene whose chat is open, by its position in the plan.
    pub(super) fn open_index(&self) -> Option<usize> {
        self.open.map(|(_, index)| index)
    }

    /// Where the picked scene's picture writes its bounds, while the
    /// floating box needs them.
    pub(super) fn picked_recorder(&self) -> Drawn {
        self.picked.clone()
    }

    /// Whether scene `index` of `plan` has its chat open.
    fn is_open(&self, plan: ScenePlanId, index: usize) -> bool {
        self.open == Some((plan, index))
    }
}

impl ProjectsScreen {
    /// Reads the open chat again, after the scenes did; a chat whose plan
    /// went closes.
    pub(super) fn load_scene_chat(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        let Some((plan, index)) = self.scene_chat.open else {
            return;
        };
        let current = self
            .scenes
            .as_ref()
            .and_then(|view| view.plan.as_ref())
            .map(|plan| plan.id);
        if current != Some(plan) {
            self.scene_chat.reset();
            return;
        }
        match self.bardo.read(cx).scene_chat(id, index) {
            Ok(view) => self.scene_chat.view = Some(view),
            Err(error) => {
                self.scene_chat.view = None;
                self.scene_chat.error = Some(error.message());
            }
        }
    }

    fn open_scene_chat(
        &mut self,
        index: usize,
        target: ChatTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((id, plan)) = self.project.zip(
            self.scenes
                .as_ref()
                .and_then(|view| view.plan.as_ref())
                .map(|plan| plan.id),
        ) else {
            return;
        };
        self.scene_chat.reset();
        self.scene_chat.open = Some((plan, index));
        // The chat speaks of the scene in the inspector, which stays put.
        self.selected_scene = Some(index);
        self.set_chat_target(target, window, cx);
        self.load_scene_chat(id, cx);
        cx.notify();
    }

    /// Points the open chat's next request at `target`; what is typed
    /// stays, under the target's placeholder.
    /// Opens the chat about the image of scene `index` with `said` written
    /// in it, after what the user was already typing there. Nothing is
    /// sent.
    pub(super) fn open_scene_chat_with(
        &mut self,
        index: usize,
        target: ChatTarget,
        said: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = self
            .scene_chat
            .input
            .as_ref()
            .filter(|_| self.scene_chat.open_index() == Some(index))
            .map(|input| input.read(cx).value().trim().to_owned())
            .filter(|typed| !typed.is_empty() && !typed.contains(&said));
        self.open_scene_chat(index, target, window, cx);
        let text = match typed {
            Some(typed) => format!("{typed}\n{said}"),
            None => said,
        };
        if let Some(input) = &self.scene_chat.input {
            input.update(cx, |input, cx| {
                input.set_value(text, window, cx);
                input.focus(window, cx);
            });
        }
        // In the inspector the chat comes last, below the notes.
        if self.chat_shown(cx) == ChatPlacement::Beside {
            self.inspector_scroll.scroll_to_bottom();
        }
    }

    fn set_chat_target(&mut self, target: ChatTarget, window: &mut Window, cx: &mut Context<Self>) {
        self.scene_chat.target = target;
        self.scene_chat.error = None;
        self.scene_chat.ask = None;
        let typed = self
            .scene_chat
            .input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        let placeholder = self
            .bardo
            .read(cx)
            .text(match target {
                ChatTarget::Image => Text::SceneChatPlaceholder,
                ChatTarget::Clip => Text::SceneChatPlaceholderClip,
            })
            .to_string();
        self.scene_chat.input = Some(cx.new(|cx| {
            let mut input = TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(placeholder);
            input.set_value(typed, window, cx);
            input
        }));
        cx.notify();
    }

    pub(super) fn close_scene_chat(&mut self, cx: &mut Context<Self>) {
        self.scene_chat.reset();
        cx.notify();
    }

    /// Sends the typed request, or applies an option; a budget in the way
    /// is asked in the chat.
    fn run_scene_chat(
        &mut self,
        action: ChatAsk,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((id, (_, index))) = self.project.zip(self.scene_chat.open) else {
            return;
        };
        self.scene_chat.ask = None;
        let bardo = self.bardo.read(cx);
        let result = match &action {
            ChatAsk::Send => {
                let text = self
                    .scene_chat
                    .input
                    .as_ref()
                    .map(|input| input.read(cx).value().to_string())
                    .unwrap_or_default();
                bardo.send_scene_chat(id, index, self.scene_chat.target, &text, consent)
            }
            ChatAsk::Apply(message, option) => {
                bardo.apply_scene_chat_option(id, *message, *option, consent)
            }
        };
        self.scene_chat.error = match result {
            Ok(_) => {
                if matches!(action, ChatAsk::Send)
                    && let Some(input) = &self.scene_chat.input
                {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                None
            }
            Err(error) => match error.over_budget() {
                Some(estimate) => {
                    self.scene_chat.ask = Some((action, estimate.clone()));
                    None
                }
                None => Some(error.message()),
            },
        };
        self.load(window, cx);
        cx.notify();
    }

    fn send_scene_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_scene_chat(ChatAsk::Send, BudgetConsent::Ask, window, cx);
    }

    /// The chat part of scene `index`'s inspector: the button that opens
    /// it on `target` (the stage's: the image on Scenes, the clip on
    /// Clips), or the open chat, whichever stage opened it. `None` while
    /// `can_open` is false (no image, or no clip) and no chat is open.
    pub(super) fn render_scene_chat(
        &self,
        index: usize,
        target: ChatTarget,
        can_open: bool,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let plan = self
            .scenes
            .as_ref()
            .and_then(|view| view.plan.as_ref())
            .map(|plan| plan.id)?;
        if !self.scene_chat.is_open(plan, index) {
            let bardo = self.bardo.read(cx);
            // The prompt being typed would be written over by an edit.
            return (can_open && !editing).then(|| {
                kit::anchor(
                    TourAnchor::Control(Control::SceneChat),
                    h_flex().child(
                        kit::button(
                            ("open-scene-chat", index),
                            tr(bardo, Text::SceneChatOpen),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.open_scene_chat(index, target, window, cx)
                            },
                        )),
                    ),
                )
                .into_any_element()
            });
        }
        // Docked or floating, the chat is drawn there instead.
        if self.chat_shown(cx) != ChatPlacement::Beside {
            return None;
        }
        // Chosen elsewhere, but the window is too narrow: said in a line.
        let narrow = (self.bardo.read(cx).chat_placement() != ChatPlacement::Beside).then(|| {
            let bardo = self.bardo.read(cx);
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(tr(bardo, Text::SceneChatNarrow))
                .into_any_element()
        });
        Some(
            kit::anchor(
                TourAnchor::Control(Control::SceneChat),
                kit::card(cx)
                    .p_3()
                    .min_w_0()
                    .gap_2()
                    .children(narrow)
                    .children(self.chat_body(index, editing, cx)),
            )
            .into_any_element(),
        )
    }

    /// Whether an open chat floats now.
    pub(super) fn chat_floats(&self, cx: &App) -> bool {
        self.chat_shown(cx) == ChatPlacement::Floating
    }

    /// Where the chat shows now: the profile's choice, unless the window
    /// is too narrow for it.
    fn chat_shown(&self, cx: &App) -> ChatPlacement {
        self.bardo
            .read(cx)
            .chat_placement()
            .shown(layout::narrow_for_chat(cx))
    }

    /// Moves a docked or floating chat to scene `index`, just picked: it
    /// always speaks of the scene in the inspector. What is typed stays.
    pub(super) fn follow_scene_chat(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((plan, open)) = self.scene_chat.open else {
            return;
        };
        if open == index || !self.chat_shown(cx).follows_selection() {
            return;
        }
        self.scene_chat.open = Some((plan, index));
        // The new scene's picture places the box from the next frame.
        self.scene_chat.picked.set(None);
        self.scene_chat.view = None;
        self.scene_chat.error = None;
        self.scene_chat.ask = None;
        if let Some(id) = self.project {
            self.load_scene_chat(id, cx);
        }
        cx.notify();
    }

    /// Saves where the chat shows, from the chat's own menu; it moves
    /// there at once.
    fn place_scene_chat(&mut self, placement: ChatPlacement, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_chat_placement(placement);
            cx.notify();
            result
        });
        if result.is_err() {
            self.scene_chat.error = Some(Text::ChatPlacementNotSaved);
        }
        // A new place starts next to the scene.
        self.scene_chat.float_at = None;
        cx.notify();
    }

    /// The open chat's parts placed outside the inspector: the dock under
    /// the screen, or the box over it. Nothing while it shows beside the
    /// scene or is closed.
    pub(super) fn scene_chat_parts(
        &self,
        selected: Option<usize>,
        parts: &mut ScreenParts,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.scene_chat.open_index() else {
            return;
        };
        // The scene in the inspector changed some other way (the placement
        // changed, the window widened, the shown scene moved on): the chat
        // goes there after this frame.
        if let Some(selected) = selected.filter(|selected| *selected != index)
            && self.chat_shown(cx).follows_selection()
        {
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                this.update(cx, |this, cx| this.follow_scene_chat(selected, cx))
                    .ok();
            });
        }
        let editing = self
            .editing_scene
            .is_some_and(|(_, editing, _)| editing == index);
        match self.chat_shown(cx) {
            ChatPlacement::Beside => {}
            ChatPlacement::Bottom => parts.dock = Some(self.chat_dock(index, editing, cx)),
            // Never over the video's settings dialog: it would take
            // clicks the dialog holds back.
            ChatPlacement::Floating => {
                if !self.bardo.read(cx).video_settings_open(self.project) {
                    parts.overlay = Some(self.chat_float(index, editing, cx));
                }
            }
        }
    }

    /// The chat in a dock under the screen: its top edge resizes it; the
    /// scene's picture on its left, the chat beside it.
    fn chat_dock(&self, index: usize, editing: bool, cx: &mut Context<Self>) -> AnyElement {
        let body = self.chat_body(index, editing, cx);
        let bardo = self.bardo.read(cx);
        let tokens = &look(cx).tokens;
        let picture = self.chat_picture(index, cx);
        let handle = div()
            .id("scene-chat-dock-edge")
            .w_full()
            .h(kit::scaled(6.))
            .flex_none()
            .cursor_row_resize()
            .border_t(tokens.border_width)
            .border_color(tokens.border)
            .hover(|edge| edge.bg(tokens.hover))
            .tooltip({
                let text = tr(bardo, Text::SceneChatResize);
                crate::kit::tip(text.clone())
            })
            .on_drag(DockResize, |_, _, _, cx| cx.new(|_| NoDragPreview));
        v_flex()
            .id("scene-chat-dock")
            .w_full()
            .h(kit::scaled(self.scene_chat.dock_height))
            // A window made shorter since never loses the screen to it.
            .max_h(relative(DOCK_MAX_SHARE))
            .flex_none()
            .bg(tokens.surface)
            .text_color(tokens.text)
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DockResize>, window, cx| {
                    // The height is kept in px at 100% interface size.
                    let measure = crate::appearance::measure;
                    let most = measure(window.viewport_size().height) * DOCK_MAX_SHARE;
                    let height = measure(event.bounds.bottom() - event.event.position.y);
                    this.scene_chat.dock_height =
                        height.clamp(DOCK_MIN_HEIGHT, most.max(DOCK_MIN_HEIGHT));
                    cx.notify();
                }),
            )
            .child(handle)
            .child(
                kit::anchor(
                    TourAnchor::Control(Control::SceneChat),
                    h_flex()
                        .size_full()
                        .min_h_0()
                        .items_start()
                        .gap_3()
                        .px_4()
                        .py_3()
                        .child(
                            v_flex()
                                .w(kit::scaled(DOCK_THUMB_WIDTH))
                                .flex_none()
                                .gap_1()
                                .children(picture),
                        )
                        .child(
                            v_flex()
                                .id("scene-chat-dock-scroll")
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .overflow_y_scroll()
                                .gap_2()
                                .children(body),
                        ),
                )
                .flex_1()
                .min_h_0()
                .w_full(),
            )
            .into_any_element()
    }

    /// The scene the docked chat is about: its picture and its number.
    fn chat_picture(&self, index: usize, cx: &App) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let tokens = &look(cx).tokens;
        let Some((view, scene)) = self.scenes.as_ref().and_then(|view| {
            view.plan
                .as_ref()
                .and_then(|plan| plan.scenes().get(index))
                .map(|scene| (view, scene))
        }) else {
            return Vec::new();
        };
        let frame = div()
            .w_full()
            .aspect_ratio(16. / 9.)
            .rounded(tokens.radius)
            .overflow_hidden()
            .bg(tokens.sunken)
            .children(
                bardo
                    .scene_picture_path(view.project.id, scene)
                    .map(|path| img(path).size_full().object_fit(ObjectFit::Cover)),
            );
        let label = bardo.text_with(
            Text::SceneLabel,
            &[
                ("n", &(index + 1).to_string()),
                ("start", &super::clock(scene.start)),
                ("end", &super::clock(scene.end)),
            ],
        );
        vec![
            frame.into_any_element(),
            div()
                .text_caption()
                .text_color(tokens.text2)
                .child(SharedString::from(label))
                .into_any_element(),
        ]
    }

    /// The chat in a box over the screen, beside the picked scene's
    /// picture until dragged by its bar; the window's edges keep it in.
    fn chat_float(&self, index: usize, editing: bool, cx: &mut Context<Self>) -> AnyElement {
        let body = self.chat_body(index, editing, cx);
        let bardo = self.bardo.read(cx);
        let tokens = &look(cx).tokens;
        let at = self.scene_chat.float_at.unwrap_or_else(|| {
            match self.scene_chat.picked.get() {
                // Right of the picture when the box fits there, else left
                // of it, so the picked scene stays in sight.
                Some(picture) => {
                    let (gap, width) = (kit::scaled_px(FLOAT_GAP), kit::scaled_px(FLOAT_WIDTH));
                    let window = kit::scaled_px(layout::window_width(cx));
                    let right = picture.right() + gap;
                    let x = if right + width + gap <= window {
                        right
                    } else {
                        picture.left() - gap - width
                    };
                    point(x, picture.top())
                }
                // Not drawn yet: at the top right, under the header.
                None => {
                    let window = layout::window_width(cx);
                    point(
                        kit::scaled_px(window - FLOAT_WIDTH - 2. * FLOAT_GAP),
                        kit::scaled_px(FLOAT_UNDER_HEADER),
                    )
                }
            }
        });
        let bar = h_flex()
            .id("scene-chat-float-bar")
            .w_full()
            .h(kit::scaled(14.))
            .flex_none()
            .justify_center()
            .items_center()
            .cursor_grab()
            .rounded_t(tokens.radius_lg)
            .hover(|bar| bar.bg(tokens.hover))
            .tooltip({
                let text = tr(bardo, Text::SceneChatMove);
                crate::kit::tip(text.clone())
            })
            .child(
                div()
                    .w(kit::scaled(36.))
                    .h(kit::scaled(4.))
                    .rounded_full()
                    .bg(tokens.border),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    let from = this.scene_chat.float_drawn.get().map(|drawn| drawn.origin);
                    if let Some(from) = from {
                        this.scene_chat.float_drag = Some((event.position, from));
                    }
                }),
            )
            .on_drag(FloatMove, |_, _, _, cx| cx.new(|_| NoDragPreview));
        let float = kit::overlay(cx)
            .id("scene-chat-float")
            .relative()
            .w(kit::scaled(FLOAT_WIDTH))
            .max_h(kit::scaled(FLOAT_MAX_HEIGHT))
            .occlude()
            .border_color(tokens.frame)
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<FloatMove>, _, cx| {
                    if let Some((down, from)) = this.scene_chat.float_drag {
                        this.scene_chat.float_at = Some(from + (event.event.position - down));
                        cx.notify();
                    }
                }),
            )
            .child(bar)
            .child(
                kit::anchor(
                    TourAnchor::Control(Control::SceneChat),
                    v_flex()
                        .id("scene-chat-float-scroll")
                        .w_full()
                        .max_h(kit::scaled(FLOAT_MAX_HEIGHT - 14.))
                        .overflow_y_scroll()
                        .px_3()
                        .pb_3()
                        .gap_2()
                        .children(body),
                )
                .w_full(),
            )
            .child(record_bounds(self.scene_chat.float_drawn.clone()));
        // Drawn in its turn, not deferred: the jobs panel and the dialogs
        // drawn after the screen stay over it.
        anchored()
            .anchor(Anchor::TopLeft)
            .position(at)
            .snap_to_window_with_margin(Edges {
                top: kit::scaled_px(FLOAT_TOP),
                right: kit::scaled_px(FLOAT_GAP),
                bottom: kit::scaled_px(FLOAT_GAP),
                left: kit::scaled_px(FLOAT_GAP),
            })
            .child(float)
            .into_any_element()
    }

    /// The chat itself: its header, the messages, what happened and the
    /// box to write in.
    fn chat_body(&self, index: usize, editing: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let placement_menu = self.placement_menu(index, cx);
        let target = self.scene_chat.target;
        // An option is not applied while the scenes are at work, the chat
        // takes nothing (an out-of-date plan) or the prompt is being typed.
        let blocked = editing
            || self.scenes.as_ref().is_some_and(|view| view.is_busy())
            || self
                .scene_chat
                .view
                .as_ref()
                .is_some_and(|view| view.availability != ChatAvailability::Open);
        let lines: Vec<AnyElement> = match self.scene_chat.view.as_ref() {
            Some(view) => view
                .lines
                .iter()
                .enumerate()
                .map(|(n, line)| self.render_chat_line(n, line, view, blocked, cx))
                .collect(),
            None => Vec::new(),
        };
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let view = self.scene_chat.view.as_ref();
        let template = view.map_or(1, |view| view.template);
        let title = match target {
            ChatTarget::Image => Text::SceneChatTitle,
            ChatTarget::Clip => Text::SceneChatTitleClip,
        };
        // The target switch: the clip only once the scene has one.
        let has_clip = view.is_some_and(|view| {
            view.clip_availability != ChatAvailability::NoClip
                && view.clip_availability != ChatAvailability::NoImage
        });
        let switch = (has_clip || target == ChatTarget::Clip).then(|| {
            let tab = |which: ChatTarget, id: &'static str, label: Text| {
                let picked = which == target;
                kit::button((id, index), tr(bardo, label), kit::Rank::Quiet)
                    // The target picked is told as chosen, not as an action.
                    .selected(picked)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if this.scene_chat.target != which {
                            this.set_chat_target(which, window, cx);
                        }
                    }))
            };
            h_flex()
                .gap_1()
                .child(tab(
                    ChatTarget::Image,
                    "scene-chat-image",
                    Text::SceneChatTargetImage,
                ))
                .child(tab(
                    ChatTarget::Clip,
                    "scene-chat-clip",
                    Text::SceneChatTargetClip,
                ))
        });
        let header = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .min_w_0()
                    .text_body()
                    .font_semibold()
                    .child(tr(bardo, title)),
            )
            .child(guide::info(
                bardo,
                ("scene-chat-info", index),
                SharedString::from(
                    bardo.text_with(Text::SceneChatHint, &[("n", &template.to_string())]),
                ),
                match target {
                    ChatTarget::Image => guide::refs::SCENES_CHAT,
                    ChatTarget::Clip => guide::refs::CLIPS_CHAT,
                },
            ))
            .child(div().flex_1())
            .child(placement_menu)
            .child(
                kit::button(
                    ("close-scene-chat", index),
                    tr(bardo, Text::SceneChatClose),
                    kit::Rank::Quiet,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_scene_chat(cx))),
            );
        let header = v_flex().gap_1().child(header).children(switch);

        let answering = view.is_some_and(SceneChatView::is_answering);
        let lines = if lines.is_empty() {
            vec![
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(
                        bardo,
                        match target {
                            ChatTarget::Image => Text::SceneChatNoMessages,
                            ChatTarget::Clip => Text::SceneChatNoMessagesClip,
                        },
                    ))
                    .into_any_element(),
            ]
        } else {
            lines
        };
        let answering_note = answering.then(|| {
            h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().xsmall())
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::SceneChatAnswering)),
                )
                .into_any_element()
        });
        let failure = view.and_then(SceneChatView::failure).map(|failure| {
            kit::notice(
                Tone::Danger,
                failed_line(bardo, Text::SceneChatReplyFailed, failure),
                cx,
            )
            .text_caption()
            .into_any_element()
        });
        let cancelled = view.is_some_and(SceneChatView::cancelled).then(|| {
            kit::notice(Tone::Info, tr(bardo, Text::SceneChatReplyCancelled), cx)
                .text_caption()
                .into_any_element()
        });
        let availability = view.map_or(ChatAvailability::Open, |view| match target {
            ChatTarget::Image => view.availability,
            ChatTarget::Clip => view.clip_availability,
        });
        let closed_note = match availability {
            ChatAvailability::Open => None,
            ChatAvailability::NoImage => Some(Text::SceneChatNoImage),
            ChatAvailability::NoClip => Some(Text::SceneChatNoClip),
            ChatAvailability::Composed => Some(Text::SceneChatComposed),
            ChatAvailability::Found => Some(Text::SceneChatFound),
            ChatAvailability::OutOfDate => Some(SceneError::PlanOutOfDate.message()),
        }
        .map(|text| {
            kit::notice(Tone::Info, tr(bardo, text), cx)
                .text_caption()
                .into_any_element()
        });
        let error = self.scene_chat.error.map(|error| {
            kit::notice(Tone::Danger, tr(bardo, error), cx)
                .text_caption()
                .into_any_element()
        });
        let ask = self.scene_chat.ask.as_ref().map(|(action, estimate)| {
            let action = action.clone();
            budget_question(
                "scene-chat-budget",
                bardo,
                estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_scene_chat(action.clone(), BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.scene_chat.ask = None;
                    cx.notify();
                }),
            )
        });
        let open = availability == ChatAvailability::Open;
        let composer = self.scene_chat.input.as_ref().map(|input| {
            let price = view.map(|view| bardo.money(view.send_estimate.total()));
            let label = match &price {
                Some(price) => bardo.text_with(Text::SceneChatSend, &[("price", price)]),
                None => bardo.text(Text::SceneChatSend).to_string(),
            };
            v_flex()
                .w_full()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .child(kit::text_area(input).disabled(!open || answering)),
                )
                .child(
                    h_flex().child(
                        // Disabled before `paid`, which may disable it too.
                        self.paid(
                            kit::button(
                                ("send-scene-chat", index),
                                SharedString::from(label),
                                kit::Rank::Secondary,
                            )
                            .disabled(!open || answering),
                            cx,
                        )
                        .leading(("send-scene-chat", index), kit::Lead::Decision)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.send_scene_chat(window, cx)
                        }))
                        .tip_if(
                            gpui_kit::ElementId::from(("send-scene-chat", index)),
                            self.held(cx),
                        ),
                    ),
                )
                .into_any_element()
        });

        std::iter::once(header.into_any_element())
            .chain(Some(v_flex().gap_2().children(lines).into_any_element()))
            .chain(answering_note)
            .chain(failure)
            .chain(cancelled)
            .chain(closed_note)
            .chain(error)
            .chain(ask)
            .chain(composer)
            .collect()
    }

    /// The chat's menu of where it shows, named by where it shows now.
    fn placement_menu(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.chat_placement();
        let screen = cx.entity().downgrade();
        let names: Vec<(ChatPlacement, SharedString)> = ChatPlacement::ALL
            .into_iter()
            .map(|placement| (placement, tr(bardo, Text::ChatPlacementName(placement))))
            .collect();
        let id = ("scene-chat-placement", index);
        let shown = tr(bardo, Text::ChatPlacementName(self.chat_shown(cx)));
        let button = kit::button(id, shown, kit::Rank::Quiet);
        kit::menu_button(
            button,
            id,
            tr(bardo, Text::SceneChatPlacement),
            move |menu, _, _| {
                names.iter().fold(menu, |menu, (placement, name)| {
                    let placement = *placement;
                    let screen = screen.clone();
                    menu.item(
                        kit::menu_item(name.clone())
                            .checked(placement == chosen)
                            .on_click(move |_, _, cx| {
                                let _ = screen.update(cx, |this, cx| {
                                    this.place_scene_chat(placement, cx);
                                });
                            }),
                    )
                })
            },
        )
        .into_any_element()
    }

    /// One message: the user's request, or Claude's reply with its options
    /// and where the applied one stands.
    fn render_chat_line(
        &self,
        n: usize,
        line: &ChatLine,
        view: &SceneChatView,
        blocked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let message = &line.message;
        let request = message.is_request();
        let who = if request {
            Text::SceneChatYou
        } else {
            Text::SceneChatClaude
        };
        // The user's words in a well, set in from the left; Claude's in a
        // frame, set in from the right, as chats read.
        let tokens = &look(cx).tokens;
        let bubble = if request {
            kit::well(cx).ml_6()
        } else {
            div()
                .border(tokens.border_width)
                .border_color(tokens.border)
                .rounded(tokens.radius)
                .px_3()
                .py_2()
                .text_body()
                .mr_6()
        };
        let bubble = bubble
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, who)),
            )
            .child(SharedString::from(message.text.clone()));
        let options = message.proposal().map(|proposal| {
            let applied = message.applied();
            v_flex()
                .gap_1()
                .children(
                    proposal
                        .options()
                        .iter()
                        .enumerate()
                        .map(|(option, choice)| {
                            let name = match choice.kind {
                                ChatOptionKind::EditImage => Text::SceneChatOptionEditImage,
                                ChatOptionKind::EditClip => Text::SceneChatOptionEditClip,
                                ChatOptionKind::NewClip => Text::SceneChatOptionNewClip,
                                ChatOptionKind::EditImageThenClip => {
                                    Text::SceneChatOptionEditThenClip
                                }
                                ChatOptionKind::ChangeGuide => Text::SceneChatOptionChangeGuide,
                            };
                            // A guide checked by a model apart from the
                            // writer has a usual price and a most (#788).
                            let usual = view.option_usual(choice.kind);
                            let price = view.option_estimate(choice.kind).map(|estimate| {
                                usual
                                    .and_then(|usual| {
                                        estimate.ceiling_line(Text::EstimateCost, Some(usual))
                                    })
                                    .map_or_else(
                                        || bardo.money(estimate.total()),
                                        |line| bardo.cost_line_text(&line.bare()),
                                    )
                            });
                            // The checks that follow a drawing or a clip by
                            // themselves are in the price, and said (#791,
                            // #792).
                            let follows = |clips: bool| {
                                self.scenes.as_ref().is_some_and(|view| match clips {
                                    true => view.clip_reviews.follows,
                                    false => view.reviews.follows,
                                })
                            };
                            let draws = matches!(
                                choice.kind,
                                ChatOptionKind::EditImage | ChatOptionKind::EditImageThenClip
                            );
                            let checks = [
                                (draws && follows(false)).then_some(Text::PictureReviewIncluded),
                                (choice.kind.makes_clip() && follows(true))
                                    .then_some(Text::ClipReviewIncluded),
                            ];
                            let price = price.map(|price| {
                                checks.into_iter().flatten().fold(price, |price, with| {
                                    format!("{price} · {}", bardo.text(with))
                                })
                            });
                            let label = match &price {
                                Some(price) => {
                                    bardo.text_with(Text::SceneChatApply, &[("price", price)])
                                }
                                None => bardo.text(Text::SceneChatApplyUnpriced).to_string(),
                            };
                            // What it sends: the edit's instruction (of the
                            // image or of the clip), else the new clip's
                            // motion.
                            let sent = match choice.kind {
                                ChatOptionKind::NewClip => choice.motion.clone(),
                                _ => choice.instruction.clone(),
                            };
                            // What stays, or what comes after, in a line.
                            let note = match choice.kind {
                                ChatOptionKind::EditImageThenClip => {
                                    Some(Text::SceneChatTwoStepNote)
                                }
                                ChatOptionKind::EditClip => Some(Text::SceneChatEditClipNote),
                                ChatOptionKind::ChangeGuide => Some(Text::SceneChatChangeGuideNote),
                                _ => None,
                            };
                            let recommended = option == proposal.recommended();
                            let chosen = applied.as_ref().is_some_and(|a| a.option == option);
                            let id = message.id;
                            // The option's name and whether it is the one
                            // recommended, what it sends, then its button.
                            v_flex()
                                .gap_1()
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .items_center()
                                        .flex_wrap()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .text_body()
                                                .font_semibold()
                                                .child(tr(bardo, name)),
                                        )
                                        .when(recommended, |row| {
                                            row.child(kit::chip(
                                                Tone::Info,
                                                tr(bardo, Text::SceneChatRecommended),
                                                cx,
                                            ))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_caption()
                                        .text_color(theme.muted_foreground)
                                        .child(SharedString::from(sent.clone())),
                                )
                                // A name of the dossier's real people is not
                                // sent (#435).
                                .children(self.real_person_note(&sent, cx))
                                .when_some(note, |column, note| {
                                    column.child(
                                        div()
                                            .text_caption()
                                            .text_color(theme.muted_foreground)
                                            .child(tr(bardo, note)),
                                    )
                                })
                                .child(
                                    h_flex().child(
                                        self.paid(
                                            kit::button(
                                                ("apply-scene-chat", n * 10 + option),
                                                SharedString::from(label),
                                                kit::Rank::Secondary,
                                            )
                                            .disabled(!line.applies || blocked || price.is_none()),
                                            cx,
                                        )
                                        // One per option of every reply:
                                        // none leads the screen.
                                        .selected(recommended)
                                        .on_click(cx.listener(
                                            move |this, _: &ClickEvent, window, cx| {
                                                this.run_scene_chat(
                                                    ChatAsk::Apply(id, option),
                                                    BudgetConsent::Ask,
                                                    window,
                                                    cx,
                                                )
                                            },
                                        ))
                                        .tip_if(
                                            gpui_kit::ElementId::from((
                                                "apply-scene-chat",
                                                n * 10 + option,
                                            )),
                                            self.held(cx),
                                        ),
                                    ),
                                )
                                .when(chosen, |column| {
                                    column.children(line.applied.as_ref().zip(applied).map(
                                        |(state, applied)| {
                                            applied_line(
                                                bardo,
                                                state,
                                                choice.kind,
                                                applied,
                                                n * 10 + option,
                                                cx,
                                            )
                                        },
                                    ))
                                })
                        }),
                )
        });
        // Options proposed for an image the scene no longer shows.
        let stale = (message.proposal().is_some()
            && !line.applies
            && line.applied.is_none()
            && view.availability == ChatAvailability::Open)
            .then(|| {
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::SceneChatStaleOption))
            });
        v_flex()
            .gap_1()
            .child(bubble)
            .children(options)
            .children(stale)
            .into_any_element()
    }
}

/// Where an applied option of `kind` stands, as a short line; a failure
/// keeps the provider's own words under *Details* (`id` tells it apart).
fn applied_line(
    bardo: &bardo_app::Bardo,
    state: &AppliedState,
    kind: ChatOptionKind,
    applied: Applied,
    id: usize,
    cx: &App,
) -> AnyElement {
    // Whether the review that ended was of a clip: a new or edited clip's,
    // or the two-step option's once its clip was made.
    let of_clip = matches!(kind, ChatOptionKind::NewClip | ChatOptionKind::EditClip)
        || applied.then.is_some();
    // A guide change (#645) is reviewed by approving the guide.
    let of_guide = kind.changes_guide();
    let (tone, text): (Tone, SharedString) = match state {
        AppliedState::Working if of_guide => (Tone::Info, tr(bardo, Text::SceneChatGuideWorking)),
        AppliedState::GuideReview => (Tone::Warning, tr(bardo, Text::SceneChatGuideReview)),
        AppliedState::GuideApproved => (Tone::Success, tr(bardo, Text::SceneChatGuideApproved)),
        AppliedState::Failed(Some(failure)) if of_guide => (
            Tone::Danger,
            failed_line(bardo, Text::SceneChatGuideFailed, failure),
        ),
        AppliedState::Failed(None) if of_guide => {
            (Tone::Info, tr(bardo, Text::SceneChatGuideStopped))
        }
        AppliedState::Ended if of_guide => (Tone::Info, tr(bardo, Text::SceneChatGuideEnded)),
        AppliedState::Working => (Tone::Info, tr(bardo, Text::SceneChatWorking)),
        AppliedState::Review => (Tone::Warning, tr(bardo, Text::SceneChatReview)),
        AppliedState::Animating => (Tone::Info, tr(bardo, Text::SceneChatAnimating)),
        AppliedState::ClipReview => (Tone::Warning, tr(bardo, Text::SceneChatClipReview)),
        AppliedState::Used if of_clip => (Tone::Success, tr(bardo, Text::SceneChatClipUsed)),
        AppliedState::Used => (Tone::Success, tr(bardo, Text::SceneChatUsed)),
        AppliedState::Kept if of_clip => (Tone::Info, tr(bardo, Text::SceneChatClipKept)),
        AppliedState::Kept if kind.makes_clip() => {
            (Tone::Info, tr(bardo, Text::SceneChatImageKeptNoClip))
        }
        AppliedState::Kept => (Tone::Info, tr(bardo, Text::SceneChatKept)),
        AppliedState::ImageOnly => (Tone::Warning, tr(bardo, Text::SceneChatImageOnly)),
        AppliedState::Failed(Some(failure)) if of_clip => (
            Tone::Danger,
            failed_line(bardo, Text::SceneChatClipFailed, failure),
        ),
        AppliedState::Failed(None) if of_clip => {
            (Tone::Info, tr(bardo, Text::SceneChatClipStopped))
        }
        AppliedState::Ended if of_clip => (Tone::Info, tr(bardo, Text::SceneChatClipEnded)),
        AppliedState::Failed(Some(failure)) => (
            Tone::Danger,
            failed_line(bardo, Text::SceneChatAppliedFailed, failure),
        ),
        AppliedState::Failed(None) => (Tone::Info, tr(bardo, Text::SceneChatAppliedStopped)),
        AppliedState::Ended => (Tone::Info, tr(bardo, Text::SceneChatEnded)),
    };
    let detail = match state {
        AppliedState::Failed(Some(failure)) if !failure.detail.trim().is_empty() => {
            Some(failure.detail.clone())
        }
        _ => None,
    };
    // A notice, not a status pill: it wraps in a narrow inspector.
    v_flex()
        .gap_1()
        .child(kit::notice(tone, text, cx).text_caption())
        .children(detail.map(|detail| {
            h_flex().child(kit::details(
                ("scene-chat-failure-details", id),
                tr(bardo, Text::Details),
                vec![SharedString::from(detail)],
            ))
        }))
        .into_any_element()
}

/// `lead` followed by what kind of failure it was.
fn failed_line(bardo: &bardo_app::Bardo, lead: Text, failure: &JobFailure) -> SharedString {
    SharedString::from(format!(
        "{} {}",
        bardo.text(lead),
        bardo.text(Text::JobFailureKindName(failure.kind))
    ))
}
