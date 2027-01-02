//! The editor's timeline (`docs/design/editor.md`, section 3): toolbar,
//! ruler, the five tracks with their 200 px headers, and the playhead.
//! It draws `EditorView` and the drag in progress; every edit goes through
//! `Bardo::edit` when the mouse is released.
//!
//! Dragging an item's edge trims it; dragging a clip drops it between two
//! others; dragging an audio item (narration, music, SFX) moves it. While
//! a drag runs, a ghost shows where the item will land (snapped, and
//! clamped as the domain will), and a line marks the word it snapped to.
//! Alt frees it from the words.
//!
//! Each audio lane's header carries its mute and solo buttons and its
//! level; clicking the header picks the lane, and the inspector shows its
//! mix. The music lane draws how the music ducks under the narration. The
//! music and SFX lanes show the imported audio placed there, with its
//! waveform.
//!
//! The caption lane shows each caption where the cut plays its words, as a
//! chip with its text; dragging a chip's edge retimes it.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    AudioItem, AudioLane, DUCK_RANGE, Decibels, DuckEnvelope, Ducking, Edge, ExcerptMix, ItemRef,
    LaneMix, PartPlace, PerformedSync, Track as Lane, timecode,
};
use bardo_app::{
    ClipMedia, ClipView, Control, EditAction, Editor, EditorView, LaneHeights, Side, Text,
    TourAnchor, fit_lanes, fit_tools,
};
use gpui_kit::component::{ActiveTheme as _, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, Div, DragMoveEvent, Global, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollWheelEvent, SharedString, Stateful,
    Window, canvas, div, fill, pattern_slash, point, px, size,
};

use super::retention::RETENTION_ROW;
use super::tokens::*;
use super::{EditorEvent, EditorScreen, clip_name, color, icon, label, sync_line, tool_button};
use crate::appearance::EditorColor;
use crate::kit::{
    As, Piece, Scrolls as _, Spoken as _, Ways, grouped, line, more_menu_inked, needs, press,
    press_on,
};
use crate::narrated::place_name;
use crate::parts::{More, MoreItem};
use crate::shell::tr;
use crate::tour::Anchored as _;

/// The track header column, shared with the toolbar's timecode.
const HEADER: f32 = 200.;
const RULER: f32 = 24.;
/// How far a label of the ruler stands from its line: clear of the head of
/// a playhead on that line, which is there at 0:00 whenever a cut opens.
const RULER_LABEL: f32 = PLAYHEAD_HEAD / 2. + 3.;
/// The square at the top of the playhead.
const PLAYHEAD_HEAD: f32 = 11.;
/// The line of tools over the ruler.
const TOOLBAR: f32 = 36.;
/// What the timeline takes of the editor's height until its edge is
/// dragged.
const SHARE: f32 = 0.4;
/// What a timeline made taller leaves over it: the top bar and a picture
/// large enough to follow, with its buttons.
const ABOVE: f32 = 284.;
/// The least change of height that makes the edge worth dragging.
const MIN_RESIZE: f32 = 8.;
/// The line heights of a header's name and of the figures under it, set
/// close so they fit the shortest lane.
const NAME_LINE: f32 = 14.;
const FIGURE_LINE: f32 = 12.;
/// The side of the button that opens the tools' menu.
const MORE: f32 = 28.;
/// The row under the ruler's timecodes that holds the cut suggestions' pins.
pub(super) const PIN_ROW: f32 = 16.;
/// Space kept after the last clip when the timeline fits the window.
const END_GAP: f32 = 24.;
/// Below this zoom the narration's words would overlap; they hide.
const WORDS_FROM: f32 = 60.;
const ZOOM_STEP: f32 = 1.5;
const MIN_ZOOM: f32 = 2.;
const MAX_ZOOM: f32 = 600.;
/// How close, on screen, a cut must come to a word to snap to it.
const SNAP_PX: f32 = 8.;
/// How far the mouse moves before a press becomes a drag.
const DRAG_PX: f32 = 3.;
/// The grab zone at each end of an item, for trimming.
const EDGE_PX: f32 = 6.;

/// What a drag holds of an item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Grip {
    Edge(Edge),
    Body,
}

/// A drag on the timeline, from press to release.
#[derive(Clone, Copy)]
struct Drag {
    item: ItemRef,
    grip: Grip,
    /// Where the mouse was pressed, on screen and in time.
    from_x: f32,
    from: Duration,
    /// What the grip held when pressed: the edge's time, or the item's
    /// start.
    anchor: Duration,
    /// The time under the mouse now.
    time: Duration,
    /// How far the mouse is before the cut's start: no time of its own.
    before: Duration,
    /// A voice that goes with its picture.
    tied: bool,
    /// Alt is held: no snapping.
    free: bool,
    moved: bool,
}

impl Drag {
    /// Where the grip is now: the anchor moved as far as the mouse.
    fn target(&self) -> Duration {
        if self.time >= self.from {
            self.anchor + (self.time - self.from)
        } else {
            self.anchor.saturating_sub(self.from - self.time)
        }
    }

    /// A clip's start pulled to before the cut's: how much of what it
    /// leaves out is asked back.
    fn lengthens(&self) -> Option<Duration> {
        let starts =
            self.grip == Grip::Edge(Edge::Start) && (self.item.track == Lane::Video || self.tied);
        (starts && !self.before.is_zero()).then(|| self.from + self.before)
    }
}

#[derive(Clone, Copy)]
enum Track {
    Captions,
    Video,
    Narration,
    Music,
    Sfx,
}

impl Track {
    const ALL: [Track; 5] = [
        Track::Captions,
        Track::Video,
        Track::Narration,
        Track::Music,
        Track::Sfx,
    ];

    /// How high its lane may be. At its least it still holds what the
    /// header says of it: the name, the level and, on the music, how it
    /// ducks. Captions are one line, so they gain nothing from more.
    fn heights(self) -> LaneHeights {
        let (least, ease, most) = match self {
            Track::Captions => (24., 30., 30.),
            Track::Video => (36., 64., 140.),
            Track::Narration => (37., 82., 160.),
            Track::Music => (40., 54., 130.),
            Track::Sfx => (28., 34., 80.),
        };
        LaneHeights { least, ease, most }
    }

    fn chip(self) -> &'static str {
        match self {
            Track::Captions => "CC",
            Track::Video => "V1",
            Track::Narration => "A1",
            Track::Music => "A2",
            Track::Sfx => "A3",
        }
    }

    fn name(self) -> Text {
        match self {
            Track::Captions => Text::EditorTrackCaptions,
            Track::Video => Text::EditorTrackVideo,
            Track::Narration => Text::EditorTrackNarration,
            Track::Music => Text::EditorTrackMusic,
            Track::Sfx => Text::EditorTrackSfx,
        }
    }

    /// The audio lane it is, for the mix.
    fn lane(self) -> Option<AudioLane> {
        match self {
            Track::Narration => Some(AudioLane::Narration),
            Track::Music => Some(AudioLane::Music),
            Track::Sfx => Some(AudioLane::Sfx),
            Track::Captions | Track::Video => None,
        }
    }

    /// The track its items are edited on.
    fn item_track(self) -> Option<Lane> {
        match self {
            Track::Captions => Some(Lane::Captions),
            Track::Video => Some(Lane::Video),
            Track::Narration => Some(Lane::Narration),
            Track::Music => Some(Lane::Music),
            Track::Sfx => Some(Lane::Sfx),
        }
    }

    fn tint(self) -> EditorColor {
        match self {
            Track::Captions => CAPTIONS,
            Track::Video => VIDEO_EDGE,
            Track::Narration => NARRATION,
            Track::Music => MUSIC,
            Track::Sfx => SFX_EDGE,
        }
    }
}

/// The tools of the timeline's line that may wait in its menu, in their
/// order there. Selecting and splitting always show.
#[derive(Clone, Copy)]
enum Tool {
    Transition,
    Snap,
    Cuts,
    Retention,
    Duck,
    Captions,
}

impl Tool {
    const ALL: [Tool; 6] = [
        Tool::Transition,
        Tool::Snap,
        Tool::Cuts,
        Tool::Retention,
        Tool::Duck,
        Tool::Captions,
    ];

    fn id(self) -> &'static str {
        match self {
            Tool::Transition => "tool-transition",
            Tool::Snap => "toggle-snap",
            Tool::Cuts => "toggle-cuts",
            Tool::Retention => "toggle-retention",
            Tool::Duck => "toggle-duck",
            Tool::Captions => "toggle-captions",
        }
    }

    /// What a tour points at it as.
    fn anchor(self) -> Option<TourAnchor> {
        match self {
            Tool::Transition => Some(TourAnchor::Control(Control::EditorTransitions)),
            Tool::Snap => Some(TourAnchor::Control(Control::EditorSnap)),
            Tool::Cuts => Some(TourAnchor::Control(Control::EditorSuggestions)),
            Tool::Retention => Some(TourAnchor::Control(Control::EditorRetention)),
            Tool::Duck => None,
            Tool::Captions => Some(TourAnchor::Control(Control::EditorCaptions)),
        }
    }
}

/// How an audio lane draws its items.
#[derive(Clone, Copy)]
struct PieceLook {
    /// The element id's prefix.
    id: &'static str,
    /// The track it is on, which names it where its file has no name.
    track: Track,
    fill: EditorColor,
    /// The waveform's and the outline's color.
    wave: EditorColor,
    /// Its name goes at the bottom: how the music ducks is drawn over the
    /// top.
    name_low: bool,
}

/// Zoom and scroll: view state the domain has no say in.
pub(crate) struct TimelineState {
    /// Pixels per second of timeline.
    zoom: f32,
    /// Whether the zoom follows the window so the whole cut shows.
    fit: bool,
    /// Pixels scrolled from the start.
    scroll: f32,
    /// Where the lanes were last drawn, for mouse positions and fitting.
    lanes: Rc<Cell<Bounds<Pixels>>>,
    /// The room the ruler and the lanes had when last drawn.
    room: Rc<Cell<Bounds<Pixels>>>,
    /// Where the lines over the timeline (what needs attention, the
    /// excerpts) were last drawn; empty while there are none.
    pub(super) banners: Rc<Cell<Bounds<Pixels>>>,
    /// Each lane's height in that room, in [`Track::ALL`]'s order.
    heights: [f32; 5],
    drag: Option<Drag>,
    /// A time to bring into view, once the lanes were drawn: where a
    /// click outside the timeline put the playhead.
    reveal: Option<Duration>,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            zoom: 40.,
            fit: true,
            scroll: 0.,
            lanes: Rc::default(),
            room: Rc::default(),
            banners: Rc::default(),
            heights: Track::ALL.map(|track| track.heights().ease),
            drag: None,
            reveal: None,
        }
    }
}

impl TimelineState {
    /// How far a cut may move to land on a word at this zoom.
    pub(crate) fn snap_reach(&self) -> Duration {
        Duration::from_secs_f32(SNAP_PX / self.zoom)
    }

    /// The reach for the drag in progress: none while Alt is held.
    fn drag_reach(&self, drag: &Drag) -> Duration {
        if drag.free {
            Duration::ZERO
        } else {
            self.snap_reach()
        }
    }

    pub(super) fn width(&self) -> f32 {
        self.lanes.get().size.width.into()
    }

    /// Settles zoom and scroll for a cut of `duration` in the current lanes.
    fn layout(&mut self, duration: Duration) {
        let width = self.width();
        let seconds = duration.as_secs_f32();
        if self.fit && width > END_GAP && seconds > 0. {
            self.zoom = ((width - END_GAP) / seconds).clamp(MIN_ZOOM, MAX_ZOOM);
        }
        let content = seconds * self.zoom + END_GAP;
        self.scroll = self.scroll.clamp(0., (content - width).max(0.));
    }

    /// Brings `time` into view the next time the timeline is drawn.
    pub(super) fn reveal(&mut self, time: Duration) {
        self.reveal = Some(time);
    }

    /// Keeps a playing playhead in view: a page on when it runs off.
    fn follow(&mut self, playhead: Duration) {
        let x = self.x(playhead);
        let width = self.width();
        if width > 0. && (x < 0. || x > width - END_GAP) {
            self.scroll = (playhead.as_secs_f32() * self.zoom - width * 0.1).max(0.);
        }
    }

    pub(super) fn x(&self, time: Duration) -> f32 {
        time.as_secs_f32() * self.zoom - self.scroll
    }

    /// The time under a window position.
    fn time_at(&self, position_x: Pixels) -> Duration {
        Duration::from_secs_f32(self.seconds_at(position_x).max(0.))
    }

    /// The same in seconds, negative before the cut's start.
    fn seconds_at(&self, position_x: Pixels) -> f32 {
        let left: f32 = self.lanes.get().origin.x.into();
        let x: f32 = position_x.into();
        (x - left + self.scroll) / self.zoom
    }

    /// Zooms by `factor` around the playhead, which stays where it is on
    /// screen; while it is out of view, around `at`, in px from the lanes'
    /// left edge.
    fn zoom_by(&mut self, factor: f32, playhead: Duration, at: f32) {
        let x = self.x(playhead);
        let x = if (0. ..=self.width()).contains(&x) {
            x
        } else {
            at
        };
        let seconds = (x + self.scroll) / self.zoom;
        self.fit = false;
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.scroll = (seconds * self.zoom - x).max(0.);
    }

    /// Shares the room last drawn, less the ruler, among the lanes. Before
    /// the first drawing they keep the height they have at ease.
    fn share_room(&mut self, ruler: f32) {
        let room = f32::from(self.room.get().size.height);
        if room > 0. {
            self.heights = fit_lanes(room - ruler, Track::ALL.map(Track::heights));
        }
    }

    fn height(&self, track: Track) -> f32 {
        self.heights[track as usize]
    }

    /// Ruler step: the shortest that leaves room for a label.
    fn ruler_step(&self) -> u64 {
        [1, 2, 5, 10, 15, 30, 60, 120, 300, 600]
            .into_iter()
            .find(|step| *step as f32 * self.zoom >= 72.)
            .unwrap_or(1200)
    }
}

/// An invisible layer that keeps where its parent is drawn in `kept`, and
/// draws again when that moved: what is sized by it follows.
pub(super) fn keep_bounds(kept: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            if kept.replace(bounds) != bounds {
                // A window does not take a refresh while it draws.
                window.defer(cx, |window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// How much taller or shorter ↑ and ↓ on its edge make the timeline.
const RESIZE_STEP: f32 = 24.;

/// The height the user dragged the timeline to, in px, for every video
/// opened until Bardo closes; `None` for its share of the window.
#[derive(Default)]
struct DraggedHeight(Option<f32>);

impl Global for DraggedHeight {}

/// The timeline's top edge, while it is dragged.
struct TimelineResize;

/// What that drag shows under the pointer: nothing, the timeline follows.
struct Unseen;

impl Render for Unseen {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// How high the timeline is in an editor `room` px high, given the height
/// it was dragged to: its share of the room until then. It keeps enough
/// for every lane at its least, and leaves the picture its own under the
/// top bar, over the lines between the two, `banners` px high. Past what
/// its lanes and a `ruler` px ruler can fill it grows no more.
fn pane_height(room: f32, banners: f32, ruler: f32, dragged: Option<f32>) -> f32 {
    let (least, most) = pane_range(room, banners, ruler);
    dragged.unwrap_or(room * SHARE).clamp(least, most)
}

/// The least and the most [`pane_height`] gives.
fn pane_range(room: f32, banners: f32, ruler: f32) -> (f32, f32) {
    let usual = room * SHARE;
    let filled = |lane: fn(LaneHeights) -> f32| {
        let lanes: f32 = Track::ALL.iter().map(|track| lane(track.heights())).sum();
        1. + TOOLBAR + ruler + lanes
    };
    let least = usual.min(filled(|lane| lane.least));
    let most = usual.max(filled(|lane| lane.most).min(room - ABOVE - banners));
    (least, most)
}

/// Where the narration's word `index` stands in a lane `lane` px high: on
/// two rows by turns, the second kept inside the piece.
fn word_top(index: usize, lane: f32) -> f32 {
    match index % 2 {
        0 => 5.,
        // Over the lane's line, the piece's margin and its outline.
        _ => (lane - 6. - FIGURE_LINE).min(20.),
    }
}

fn ruler_label(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl EditorScreen {
    /// The ruler's height: taller while the suggestions' pins or the
    /// retention curve show.
    pub(super) fn ruler_height(&self) -> f32 {
        let pins = if self.cuts.on { PIN_ROW } else { 0. };
        let retention = if self.retention.row() {
            RETENTION_ROW
        } else {
            0.
        };
        RULER + pins + retention
    }

    pub(super) fn render_timeline(
        &mut self,
        view: &EditorView,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.timeline.layout(view.duration());
        if let Some(editor) = self.editor.as_ref().filter(|editor| editor.is_playing()) {
            self.timeline.follow(editor.playhead());
            self.timeline.layout(view.duration());
        }
        if self.timeline.width() > 0.
            && let Some(time) = self.timeline.reveal.take()
        {
            self.timeline.follow(time);
            self.timeline.layout(view.duration());
        }
        self.timeline.share_room(self.ruler_height());
        let toolbar = self.render_timeline_toolbar(cx);
        let headers = v_flex()
            .w(px(HEADER))
            .flex_none()
            .bg(color(PANEL))
            .border_r_1()
            .border_color(color(HAIRLINE))
            .child(
                div()
                    .h(px(self.ruler_height()))
                    .border_b_1()
                    .border_color(color(HAIRLINE)),
            )
            .child(self.render_track_header(view, Track::Captions, cx))
            .child(
                v_flex()
                    .relative()
                    .child(self.render_track_header(view, Track::Video, cx))
                    .child(self.render_track_header(view, Track::Narration, cx))
                    .child(self.render_track_header(view, Track::Music, cx))
                    .child(self.render_track_header(view, Track::Sfx, cx))
                    .tour_anchor(TourAnchor::Control(Control::EditorMix), Side::Right, None),
            );

        // The zoom fits the lanes' width, and the lanes the room's height.
        let measure = keep_bounds(self.timeline.lanes.clone());
        let room = keep_bounds(self.timeline.room.clone());

        let selection = self.editor.as_ref().and_then(|editor| editor.selection());
        let playhead = self
            .editor
            .as_ref()
            .map_or(Duration::ZERO, |editor| editor.playhead());
        let mut video = Some(
            view.clips
                .iter()
                .enumerate()
                .filter_map(|(index, clip)| {
                    self.render_clip(index, clip, selection == Some(ItemRef::video(index)), cx)
                })
                .collect::<Vec<_>>(),
        );
        video
            .get_or_insert_default()
            .extend(self.render_transition_marks(view, selection, cx));
        video
            .get_or_insert_default()
            .extend(self.render_bridge_marks(view, cx));
        video
            .get_or_insert_default()
            .extend(self.render_end_card(view, cx));
        let mut narration = Some(self.render_narration(view, selection, cx));
        let mut music = Some(self.render_music(view, selection, cx));
        let mut sfx = Some(self.render_sfx(view, selection, cx));
        let mut captions = Some(self.render_captions(view, selection, cx));
        let (mut ghost, snap_line) = self.render_drag(view);
        let cut_marks = self.render_cut_marks(cx);
        let retention_marks = self.render_retention_row(self.ruler_height(), cx);
        let lanes = Track::ALL.map(|track| {
            let lane = div()
                .relative()
                .h(px(self.timeline.height(track)))
                .overflow_hidden()
                .border_b_1()
                .border_color(color(HAIRLINE));
            let lane = match track {
                Track::Captions => lane.children(captions.take().into_iter().flatten()),
                Track::Video => lane.children(video.take().into_iter().flatten()),
                Track::Narration => lane.children(narration.take().into_iter().flatten()),
                Track::Music => lane.children(music.take().into_iter().flatten()),
                Track::Sfx => lane.children(sfx.take().into_iter().flatten()),
            };
            let ghost = ghost
                .take_if(|(on, _)| track.item_track() == Some(*on))
                .map(|(_, elements)| elements);
            lane.children(ghost.into_iter().flatten())
        });
        let playhead_x = self.timeline.x(playhead);
        let playhead_line = (playhead_x >= 0. && playhead_x <= self.timeline.width()).then(|| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(playhead_x))
                .w(px(1.))
                .bg(color(ACCENT))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px((1. - PLAYHEAD_HEAD) / 2.))
                        .size(px(PLAYHEAD_HEAD))
                        .rounded(px(2.))
                        .bg(color(ACCENT)),
                )
        });
        let body = h_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .items_start()
            // Over the headers too: a clip's start is pulled out that way.
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.timeline.drag.is_some() {
                    this.drag_to(event, cx);
                }
            }))
            .child(grouped(Ways::Both, headers))
            .child(
                // Named where its keys are read: its own name would lie over
                // the ruler.
                press_on(
                    v_flex(),
                    "timeline-lanes",
                    tr(self.bardo.read(cx), Text::EditorTracks),
                )
                .ringed(color(TEXT), px(0.))
                .place(&self.tracks_focus)
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .cursor_pointer()
                .child(measure)
                .child(self.render_ruler(cx))
                .children(lanes)
                .children(snap_line)
                .children(playhead_line)
                .children(cut_marks)
                .children(retention_marks)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        let time = this.timeline.time_at(event.position.x);
                        this.seek(time, cx);
                        this.select(None, cx);
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                    if this.timeline.drag.is_none()
                            && event.pressed_button == Some(MouseButton::Left)
                            // The timeline's edge, dragged down over the lanes.
                            && !cx.has_active_drag()
                    {
                        let time = this.timeline.time_at(event.position.x);
                        this.seek(time, cx);
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseUpEvent, _, cx| this.drop_drag(cx)),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseUpEvent, _, cx| this.drop_drag(cx)),
                )
                .on_scroll_wheel(cx.listener(
                    |this, event: &ScrollWheelEvent, _, cx| {
                        let delta = event.delta.pixel_delta(px(16.));
                        let (dx, dy): (f32, f32) = (delta.x.into(), delta.y.into());
                        if event.modifiers.control {
                            let factor = if dy > 0. { ZOOM_STEP } else { 1. / ZOOM_STEP };
                            let left = this.timeline.lanes.get().origin.x;
                            this.zoom_timeline(factor, (event.position.x - left).into(), cx);
                        } else {
                            this.timeline.scroll -= if dx.abs() > dy.abs() { dx } else { dy };
                        }
                        cx.notify();
                    },
                )),
            )
            .tour_anchor(
                TourAnchor::Control(Control::EditorTracks),
                Side::Above,
                None,
            );
        v_flex()
            .size_full()
            .bg(color(APP))
            .child(toolbar)
            .child(
                div().relative().flex_1().min_h_0().child(room).child(
                    div()
                        .id("timeline-scroll")
                        .size_full()
                        .scrolls_y()
                        .child(body),
                ),
            )
            .into_any_element()
    }

    /// How high the timeline is in this window.
    pub(super) fn timeline_height(&self, window: &Window, cx: &mut Context<Self>) -> f32 {
        let (room, banners) = self.timeline_room(window);
        let dragged = cx.default_global::<DraggedHeight>().0;
        pane_height(room, banners, self.ruler_height(), dragged)
    }

    /// Whether dragging its edge would change it: a small window with
    /// notices over the timeline has no room to give either way.
    pub(super) fn timeline_resizes(&self, window: &Window) -> bool {
        let (room, banners) = self.timeline_room(window);
        let (least, most) = pane_range(room, banners, self.ruler_height());
        most - least >= MIN_RESIZE
    }

    /// The height the editor has, and what the notices take of it.
    fn timeline_room(&self, window: &Window) -> (f32, f32) {
        let room = window.viewport_size().height - crate::title_bar::height();
        let banners = self.timeline.banners.get().size.height;
        (room.into(), banners.into())
    }

    /// The timeline's top edge, which makes it taller or shorter as it is
    /// dragged, or by ↑ and ↓ on it; a double click, or Enter, gives it its
    /// usual height again.
    pub(super) fn render_timeline_edge(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        press("timeline-edge", tr(bardo, Text::EditorTimelineResize))
            .ringed(color(TEXT), px(0.))
            .absolute()
            .top(px(-3.))
            .left_0()
            .right_0()
            .h(px(6.))
            .cursor_row_resize()
            .hover(|edge| edge.bg(color(OUTLINE)))
            .tipped()
            .named_at(Side::Above)
            .on_drag(TimelineResize, |_, _, _, cx| cx.new(|_| Unseen))
            .on_click(cx.listener(|_, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 || matches!(event, ClickEvent::Keyboard(_)) {
                    cx.default_global::<DraggedHeight>().0 = None;
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let by = match event.keystroke.key.as_str() {
                    "up" => RESIZE_STEP,
                    "down" => -RESIZE_STEP,
                    _ => return,
                };
                if event.keystroke.modifiers.modified() || !crate::kit::ring_shows() {
                    return;
                }
                cx.stop_propagation();
                let (room, banners) = this.timeline_room(window);
                let (least, most) = pane_range(room, banners, this.ruler_height());
                let height = this.timeline_height(window, cx) + by;
                cx.default_global::<DraggedHeight>().0 = Some(height.clamp(least, most));
                cx.notify();
            }))
            .into_any_element()
    }

    /// `editor` with the timeline's edge followed while it is dragged.
    pub(super) fn follow_timeline_edge(
        editor: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        editor.on_drag_move(
            cx.listener(|_, event: &DragMoveEvent<TimelineResize>, _, cx| {
                let height = event.bounds.bottom() - event.event.position.y;
                cx.default_global::<DraggedHeight>().0 = Some(height.into());
                cx.notify();
            }),
        )
    }

    fn zoom_timeline(&mut self, factor: f32, at: f32, cx: &mut Context<Self>) {
        let playhead = (self.editor.as_ref()).map_or(Duration::ZERO, Editor::playhead);
        self.timeline.zoom_by(factor, playhead, at);
        cx.notify();
    }

    /// The tools' line: the playhead's time, the tools, and the zoom at the
    /// end. The tools with no room on it wait in a menu, the last first.
    fn render_timeline_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let editing = self
            .editor
            .as_ref()
            .is_some_and(|e| e.view().timeline.is_some());
        let mut head = h_flex()
            .relative()
            .gap_1()
            .child(
                tool_button(
                    "tool-select",
                    tr(self.bardo.read(cx), Text::EditorToolSelect),
                    true,
                    true,
                )
                .child(tr(self.bardo.read(cx), Text::EditorToolSelect)),
            )
            .child(
                tool_button(
                    "tool-split",
                    tr(self.bardo.read(cx), Text::EditorToolSplit),
                    editing,
                    false,
                )
                .child(tr(self.bardo.read(cx), Text::EditorToolSplit))
                .when(editing, |button| {
                    button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        let reach = this.timeline.snap_reach();
                        this.edit(EditAction::SplitAtPlayhead { reach }, cx);
                    }))
                }),
            )
            .tour_anchor(TourAnchor::Control(Control::EditorTools), Side::Above, None)
            .into_any_element();
        let mut tools: Vec<(AnyElement, MoreItem)> = Tool::ALL
            .into_iter()
            .map(|tool| (self.render_tool(tool, editing, cx), self.tool_row(tool, cx)))
            .collect();
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let playhead = self
            .editor
            .as_ref()
            .map_or(Duration::ZERO, |editor| editor.playhead());
        let more_tools = tr(bardo, Text::EditorMoreTools);
        let zoom = |id: &'static str, mark: IconName, name: Text, factor: f32| {
            tool_button(id, tr(bardo, name), true, false)
                .tipped()
                .child(icon(mark, TEXT_2))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.zoom_timeline(factor, this.timeline.width() / 2., cx);
                }))
        };
        let zooms = h_flex()
            .gap_1()
            .child(zoom(
                "zoom-out",
                IconName::Minus,
                Text::EditorZoomOut,
                1. / ZOOM_STEP,
            ))
            .child(zoom(
                "zoom-in",
                IconName::Plus,
                Text::EditorZoomIn,
                ZOOM_STEP,
            ));
        let mut zooms = grouped(Ways::Row, zooms);
        let gap = px(4.);
        let line = line(px(TOOLBAR - 1.), gap, move |room, window, cx| {
            let first = needs(&mut head, window, cx) + gap;
            let end = needs(&mut zooms, window, cx);
            let widths: Vec<f32> = tools
                .iter_mut()
                .map(|(tool, _)| needs(tool, window, cx).into())
                .collect();
            let shown = fit_tools((room - first).into(), &widths, MORE, end.into(), gap.into());
            let folded: Vec<MoreItem> = tools.drain(shown..).map(|(_, row)| row).collect();
            let mut taken = first + end;
            taken += widths[..shown].iter().map(|width| px(*width) + gap).sum();
            let mut pieces = vec![Piece::whole(head)];
            pieces.extend(tools.into_iter().map(|(tool, _)| Piece::whole(tool)));
            if !folded.is_empty() {
                let more = More {
                    back: None,
                    id: "timeline-more".into(),
                    name: more_tools,
                    items: folded,
                };
                let inks = (color(TEXT_2), color(RAISED_HOVER), color(TEXT));
                pieces.push(Piece::whole(more_menu_inked(more, px(MORE), inks, cx)));
                taken += px(MORE) + gap;
            }
            // The zoom stands at the line's end.
            let rest = (room - taken - gap).max(px(0.));
            pieces.push(Piece::whole(div().flex_none().w(rest)));
            pieces.push(Piece::whole(zooms));
            pieces
        });
        h_flex()
            .h(px(TOOLBAR))
            .flex_none()
            .items_center()
            .bg(color(PANEL))
            .border_b_1()
            .border_color(color(HAIRLINE))
            .child(
                div()
                    .w(px(HEADER))
                    .flex_none()
                    .px_3()
                    .child(label(timecode(playhead), ACCENT).font_family(mono)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .child(grouped(Ways::Row, line)),
            )
            .into_any_element()
    }

    /// Whether the music ducks, as the cut has it.
    fn ducking(&self) -> Option<Ducking> {
        let timeline = self.editor.as_ref()?.view().timeline.as_ref()?;
        Some(timeline.mix().ducking)
    }

    fn captions_shown(&self) -> bool {
        (self.editor.as_ref())
            .and_then(|editor| editor.view().timeline.as_ref())
            .is_some_and(|timeline| timeline.captions().shown())
    }

    fn tool_name(&self, tool: Tool) -> Text {
        match tool {
            Tool::Transition => Text::EditorToolTransition,
            Tool::Snap => Text::EditorSnapWords,
            Tool::Cuts => Text::EditorAiCuts,
            Tool::Retention => Text::EditorRetention,
            Tool::Duck => match (self.editor.as_ref()).is_some_and(|e| e.view().voice_is_tied()) {
                true => Text::EditorDuckMusicVoice,
                false => Text::EditorDuckMusic,
            },
            Tool::Captions => Text::EditorShowCaptions,
        }
    }

    fn tool_is_on(&self, tool: Tool) -> bool {
        match tool {
            Tool::Transition => false,
            Tool::Snap => self.editor.as_ref().is_some_and(Editor::snapping),
            Tool::Cuts => self.cuts.on,
            Tool::Retention => self.retention.on,
            Tool::Duck => self.ducking().is_some_and(|ducking| ducking.on),
            Tool::Captions => self.captions_shown(),
        }
    }

    /// What a tool does, from the line or from the menu.
    fn use_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        match tool {
            Tool::Transition => self.edit(EditAction::TransitionAtPlayhead, cx),
            Tool::Snap => self.with_editor(cx, |editor| editor.set_snapping(!editor.snapping())),
            Tool::Cuts => self.toggle_cuts(cx),
            Tool::Retention => self.toggle_retention(cx),
            Tool::Duck => {
                if let Some(ducking) = self.ducking() {
                    let on = !ducking.on;
                    self.edit(EditAction::SetDucking(Ducking { on, ..ducking }), cx);
                }
            }
            Tool::Captions => self.edit(EditAction::ShowCaptions(!self.captions_shown()), cx),
        }
    }

    fn render_tool(&self, tool: Tool, editing: bool, cx: &mut Context<Self>) -> AnyElement {
        let lit = match tool {
            Tool::Cuts => return self.render_cuts_toggle(editing, cx),
            Tool::Retention => return self.render_retention_toggle(editing, cx),
            Tool::Transition => None,
            Tool::Snap => Some(TEXT),
            Tool::Duck => Some(MUSIC),
            Tool::Captions => Some(CAPTIONS),
        };
        let on = self.tool_is_on(tool);
        let button = tool_button(
            tool.id(),
            tr(self.bardo.read(cx), self.tool_name(tool)),
            editing,
            on,
        )
        .when(lit.is_some(), |button| button.switched(on))
        .children(lit.map(|lit| {
            div()
                .size(px(6.))
                .rounded_full()
                .bg(color(if on { lit } else { OUTLINE }))
        }))
        .when(lit.is_some() && !on, |button| {
            button.border_1().border_color(color(HAIRLINE))
        })
        .child(tr(self.bardo.read(cx), self.tool_name(tool)))
        .when(editing, |button| {
            button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.use_tool(tool, cx)))
        });
        let button = match tool.anchor() {
            Some(anchor) => button.tour_anchor(anchor, Side::Above, None),
            None => button,
        };
        match tool {
            // Acts on the left of the rule, switches on its right.
            Tool::Transition => h_flex()
                .gap_1()
                .child(button)
                .child(div().w(px(1.)).h(px(18.)).mx_1().bg(color(HAIRLINE)))
                .into_any_element(),
            _ => button.into_any_element(),
        }
    }

    /// `tool` as a row of the menu.
    fn tool_row(&self, tool: Tool, cx: &mut Context<Self>) -> MoreItem {
        let name = tr(self.bardo.read(cx), self.tool_name(tool));
        let name = match tool {
            Tool::Cuts => match self.pending_cuts() {
                0 => name,
                count => format!("{name} · {count}").into(),
            },
            _ => name,
        };
        let editor = cx.entity().downgrade();
        MoreItem {
            checked: self.tool_is_on(tool),
            disabled: match tool {
                Tool::Retention => self.retention_unavailable(self.bardo.read(cx)),
                _ => None,
            },
            anchor: tool.anchor(),
            ..MoreItem::new(name, None, move |_, cx| {
                // The editor may have closed under the menu.
                let _ = editor.update(cx, |editor, cx| editor.use_tool(tool, cx));
            })
        }
    }

    /// A track's header: its chip and name, and for an audio lane its mute
    /// and solo buttons and its level (with the ducking on the music).
    /// Clicking an audio lane's header picks it for the inspector.
    fn render_track_header(
        &self,
        view: &EditorView,
        track: Track,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let chip = div()
            .px_1()
            .rounded(px(3.))
            .border_1()
            .border_color(color(track.tint()))
            .text_size(px(10.))
            .text_color(color(track.tint()))
            .child(track.chip());
        let name = match track {
            Track::Narration => self.voice_name(),
            track => track.name(),
        };
        let header = h_flex()
            .h(px(self.timeline.height(track)))
            .px_2()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(color(HAIRLINE));
        let readout = |text: String| {
            label(text, TEXT_3)
                .text_size(px(10.))
                .line_height(px(FIGURE_LINE))
                .font_family(mono.clone())
                .overflow_hidden()
                .text_ellipsis()
        };
        let whose = tr(bardo, name);
        let of_track = |says: Text| SharedString::from(format!("{}: {whose}", bardo.text(says)));
        let switch = |id: &'static str,
                      place: usize,
                      (short, says): (Text, SharedString),
                      on: bool,
                      set: EditAction| {
            press((id, place), says)
                .ringed(color(TEXT), px(3.))
                .clear_ring()
                .switched(on)
                .w(px(18.))
                .h(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .text_size(px(10.))
                .cursor_pointer()
                .border_1()
                .border_color(color(if on { TEXT_2 } else { OUTLINE }))
                .when(on, |button| button.bg(color(TEXT_2)).text_color(color(APP)))
                .when(!on, |button| {
                    button
                        .text_color(color(TEXT_3))
                        .hover(|style| style.bg(color(RAISED_HOVER)))
                })
                .child(tr(bardo, short))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.edit(set, cx);
                }))
        };
        let (Some(lane), Some(mix)) = (track.lane(), view.timeline.as_ref().map(|t| *t.mix()))
        else {
            let Some(excerpts) = matches!(track, Track::Video)
                .then(|| self.excerpts_playing())
                .flatten()
            else {
                return header
                    .child(chip)
                    .child(label(tr(bardo, name), TEXT_2))
                    .into_any_element();
            };
            // The excerpts' own sound (#752) is of this track's clips: its
            // level and mute are here, and a click opens their list.
            let level = bardo.decibels(excerpts.gain);
            // Muted, or another track is soloed.
            let silent = (view.timeline.as_ref()).is_some_and(|t| !t.mix().hears_excerpts());
            let says = if silent {
                bardo.text(Text::ExcerptsSoundSilent).into_owned()
            } else {
                bardo.text_with(Text::ExcerptsSoundReadout, &[("level", &level)])
            };
            let set = EditAction::SetExcerptMix(ExcerptMix {
                muted: !excerpts.muted,
                ..excerpts
            });
            return press_on(header, "video-header", tr(bardo, name))
                .ringed(color(TEXT), px(0.))
                .cursor_pointer()
                .hover(|style| style.bg(color(RAISED)))
                .child(chip)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            label(tr(bardo, name), TEXT_2)
                                .line_height(px(NAME_LINE))
                                .overflow_hidden()
                                .text_ellipsis(),
                        )
                        .child(readout(says)),
                )
                .child(
                    switch(
                        "excerpts-mute-short",
                        0,
                        (Text::EditorMuteShort, tr(bardo, Text::ExcerptsSoundMute)),
                        excerpts.muted,
                        set,
                    )
                    .tipped(),
                )
                // Under it, the other tracks have their solo.
                .child(div().flex_none().w(px(18.)))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show_excerpts(cx)))
                .into_any_element();
        };
        let lane_mix = mix.lane(lane);
        let picked = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.selected_lane() == Some(lane));
        let set = |mix: LaneMix| EditAction::SetLane { lane, mix };
        let mute = switch(
            "lane-mute",
            lane as usize,
            (Text::EditorMuteShort, of_track(Text::EditorMute)),
            lane_mix.muted,
            set(LaneMix {
                muted: !lane_mix.muted,
                ..lane_mix
            }),
        );
        let solo = switch(
            "lane-solo",
            lane as usize,
            (Text::EditorSoloShort, of_track(Text::EditorSolo)),
            lane_mix.solo,
            set(LaneMix {
                solo: !lane_mix.solo,
                ..lane_mix
            }),
        );
        let ducked = (lane == AudioLane::Music && mix.ducking.on).then(|| {
            let depth = bardo.decibels(Decibels::from_tenths(-mix.ducking.depth.tenths()));
            readout(bardo.text_with(Text::EditorDuckReadout, &[("depth", &depth)]))
        });
        let silent = !mix.is_audible(lane);
        press_on(header, ("lane-header", lane as usize), tr(bardo, name))
            .ringed(color(TEXT), px(0.))
            .chosen(picked)
            .cursor_pointer()
            .when(picked, |header| {
                header.bg(color(RAISED)).child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.))
                        .bg(color(ACCENT)),
                )
            })
            .hover(|style| style.bg(color(RAISED)))
            .child(chip)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        label(tr(bardo, name), if silent { TEXT_3 } else { TEXT_2 })
                            .line_height(px(NAME_LINE))
                            .overflow_hidden()
                            .text_ellipsis(),
                    )
                    .child(readout(bardo.decibels(lane_mix.gain)))
                    .children(ducked),
            )
            .child(mute)
            .child(solo)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.with_editor(cx, |editor| editor.select_lane(Some(lane)));
            }))
            .into_any_element()
    }

    /// The music lane: the music placed there, or a note that there is
    /// none, with the ducking envelope drawn where it will lower it.
    fn render_music(
        &self,
        view: &EditorView,
        selection: Option<ItemRef>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut elements = self.render_audio_lane(view, AudioLane::Music, selection, cx);
        // Music scrolled out of view is still music.
        if (view.timeline.as_ref()).is_some_and(|timeline| timeline.music().is_empty()) {
            let bardo = self.bardo.read(cx);
            // Where the video would do with some, the way to it (#856).
            let go = view.lacks_music().then(|| {
                press_on(
                    label(tr(bardo, Text::MusicGo), ACCENT),
                    "editor-go-to-music",
                    tr(bardo, Text::MusicGo),
                )
                .ringed(color(TEXT), px(3.))
                .clear_ring()
                .debug_selector(|| "editor-go-to-music".into())
                .text_size(px(11.))
                .cursor_pointer()
                .hover(|link| link.text_color(color(TEXT)))
                // The lanes under it would move the playhead.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(EditorEvent::OpenMusic)))
            });
            elements.push(
                h_flex()
                    .gap_2()
                    .absolute()
                    .left(px(8.))
                    .bottom(px(4.))
                    .child(label(tr(bardo, Text::EditorNoMusic), TEXT_3).text_size(px(11.)))
                    .children(go)
                    .into_any_element(),
            );
        }
        if let Some(envelope) = view.ducking.clone() {
            elements.push(self.envelope(envelope));
        }
        elements
    }

    /// The SFX lane: the sounds placed there.
    fn render_sfx(
        &self,
        view: &EditorView,
        selection: Option<ItemRef>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.render_audio_lane(view, AudioLane::Sfx, selection, cx)
    }

    /// The imported audio on the music or SFX lane, each item with its
    /// file's name and waveform.
    fn render_audio_lane(
        &self,
        view: &EditorView,
        lane: AudioLane,
        selection: Option<ItemRef>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(timeline) = &view.timeline else {
            return Vec::new();
        };
        let silent = !timeline.mix().is_audible(lane);
        let look = match lane {
            AudioLane::Music => PieceLook {
                id: "music",
                track: Track::Music,
                fill: MUSIC_FILL,
                wave: MUSIC,
                name_low: true,
            },
            AudioLane::Sfx | AudioLane::Narration => PieceLook {
                id: "sfx",
                track: Track::Sfx,
                fill: SFX_FILL,
                wave: SFX_EDGE,
                name_low: false,
            },
        };
        timeline
            .audio(lane)
            .iter()
            .enumerate()
            .filter_map(|(index, piece)| {
                let item = ItemRef::audio(lane, index);
                let media = view.media_file(&piece.file);
                let peaks = media.and_then(|media| media.peaks.clone());
                let name = media.map(|media| media.asset.name.clone());
                self.render_piece(
                    item,
                    piece,
                    peaks,
                    look,
                    name,
                    selection == Some(item),
                    silent,
                    cx,
                )
            })
            .collect()
    }

    /// The ducking envelope across the lane: a line at the top that dips as
    /// deep, in proportion, as the music will go.
    fn envelope(&self, envelope: DuckEnvelope) -> AnyElement {
        let timeline = &self.timeline;
        let (zoom, scroll, width) = (timeline.zoom, timeline.scroll, timeline.width());
        let depth = envelope.depth.db() / DUCK_RANGE.1.db();
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let top = f32::from(bounds.origin.y) + 6.;
                let room = f32::from(bounds.size.height) - 16.;
                let origin = f32::from(bounds.origin.x);
                let level = |x: f32| {
                    let time = Duration::from_secs_f32(((x + scroll) / zoom).max(0.));
                    top + envelope.amount_at(time) * depth * room
                };
                // Each step spans from the previous level so steep ramps stay joined.
                let (mut x, mut last) = (0., level(0.));
                while x < width {
                    let y = level(x);
                    let (high, low) = (y.min(last), y.max(last));
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(origin + x), px(high)),
                            size(px(2.), px(low - high + 1.5)),
                        ),
                        color(MUSIC),
                    ));
                    last = y;
                    x += 2.;
                }
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }

    fn render_ruler(&self, cx: &mut Context<Self>) -> AnyElement {
        let mono = cx.theme().mono_font_family.clone();
        let timeline = &self.timeline;
        let step = timeline.ruler_step();
        let first = (timeline.scroll / timeline.zoom) as u64 / step * step;
        let last = ((timeline.scroll + timeline.width()) / timeline.zoom) as u64 + step;
        let ticks = (first..=last).step_by(step as usize).map(|second| {
            let x = timeline.x(Duration::from_secs(second));
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(x))
                .pl(px(RULER_LABEL))
                .border_l_1()
                .border_color(color(OUTLINE))
                .child(
                    label(ruler_label(second), TEXT_3)
                        .text_size(px(10.))
                        .font_family(mono.clone()),
                )
        });
        div()
            .relative()
            .h(px(self.ruler_height()))
            .flex_none()
            .overflow_hidden()
            .bg(color(PANEL))
            .border_b_1()
            .border_color(color(HAIRLINE))
            .children(ticks)
            .into_any_element()
    }

    /// The end card after a highlight's last clip (#713): no clip, so
    /// nothing to pick or drag.
    fn render_end_card(&self, view: &EditorView, cx: &Context<Self>) -> Option<AnyElement> {
        let (at, duration) = view.timeline.as_ref()?.end_card_span()?;
        let left = self.timeline.x(at);
        let width = (duration.as_secs_f32() * self.timeline.zoom).max(2.);
        if left + width < 0. || left > self.timeline.width() {
            return None;
        }
        Some(
            div()
                .absolute()
                .top(px(4.))
                .bottom(px(4.))
                .left(px(left))
                .w(px(width))
                .flex()
                .items_center()
                .px_2()
                .overflow_hidden()
                .rounded(px(4.))
                .border_1()
                .border_color(color(OUTLINE))
                .bg(color(RAISED))
                .child(label(
                    tr(self.bardo.read(cx), Text::TouchesTimelineCard),
                    TEXT_2,
                ))
                .into_any_element(),
        )
    }

    fn render_clip(
        &self,
        index: usize,
        clip: &ClipView,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let left = self.timeline.x(clip.at);
        let width = (clip.duration.as_secs_f32() * self.timeline.zoom).max(2.);
        if left + width < 0. || left > self.timeline.width() {
            return None;
        }
        let (fill_color, edge) = match clip.media {
            ClipMedia::Missing => (ERROR_FILL, ERROR),
            ClipMedia::ProxyFailed(_) | ClipMedia::ProxyCancelled => (ERROR_FILL, ERROR),
            _ => (VIDEO_FILL, VIDEO_EDGE),
        };
        let hatched = matches!(
            clip.media,
            ClipMedia::Building | ClipMedia::ProxyFailed(_) | ClipMedia::ProxyCancelled
        );
        let state = match &clip.media {
            ClipMedia::Ready => None,
            ClipMedia::Building => {
                Some((IconName::LoaderCircle, Text::EditorProxyBuilding, TEXT_2))
            }
            ClipMedia::Missing => Some((IconName::TriangleAlert, Text::EditorMediaMissing, ERROR)),
            ClipMedia::ProxyFailed(_) => {
                Some((IconName::TriangleAlert, Text::EditorProxyFailed, ERROR))
            }
            ClipMedia::ProxyCancelled => {
                Some((IconName::TriangleAlert, Text::EditorProxyCancelled, ERROR))
            }
        };
        let thumbnail = self
            .thumbnail(clip.thumbnail.as_ref())
            .filter(|_| width > 96. && clip.media != ClipMedia::Missing)
            .map(|picture| match clip.thumbnail {
                // The frame of a clip is shown whole, so its slot takes its
                // width: that follows only a height in pixels, the lane's
                // less its line, the clip's insets and its borders.
                Some((_, Some(_))) => {
                    let border = if selected { 2. } else { 1. };
                    let height = self.timeline.height(Track::Video) - 1. - 2. * (4. + border);
                    picture.h(px(height)).max_w(px(96.))
                }
                _ => picture.h_full().w(px(96.)),
            })
            .map(|picture| picture.flex_none().opacity(0.85));
        let name = clip_name(bardo, clip);
        let said = name.clone();
        let off_sync = clip
            .performance
            .as_ref()
            .filter(|performance| performance.sync != PerformedSync::InSync && state.is_none())
            .map(|performance| sync_line(bardo, performance.sync));
        let element = div()
            .id(("clip", index))
            .debug_selector(move || format!("clip-video-{index}"))
            .absolute()
            .top(px(4.))
            .bottom(px(4.))
            .left(px(left))
            .w(px(width))
            .flex()
            .overflow_hidden()
            .rounded(px(3.))
            .bg(color(fill_color))
            .when(hatched, |clip| {
                clip.bg(pattern_slash(color(edge).opacity(0.35), 2., 6.))
            })
            .border_1()
            .border_color(color(edge))
            .when(
                matches!(
                    clip.media,
                    ClipMedia::ProxyFailed(_) | ClipMedia::ProxyCancelled
                ),
                |clip| clip.border_dashed(),
            )
            .when(selected, |clip| clip.border_2().border_color(color(ACCENT)))
            .children(thumbnail)
            .child(
                v_flex()
                    .min_w_0()
                    .px_1p5()
                    // Close, so a short lane still shows what is wrong.
                    .py(px(1.))
                    .child(
                        label(name, TEXT)
                            .line_height(px(NAME_LINE))
                            .overflow_hidden()
                            .text_ellipsis(),
                    )
                    .children(state.map(|(state_icon, text, tint)| {
                        h_flex()
                            .gap_1()
                            .child(icon(state_icon, tint).size_3())
                            .child(
                                label(tr(bardo, text), tint)
                                    .text_size(px(11.))
                                    .line_height(px(FIGURE_LINE))
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis(),
                            )
                    }))
                    // A performed clip off its narration says so.
                    .children(off_sync.map(|(text, tint)| {
                        h_flex()
                            .gap_1()
                            .child(icon(IconName::TriangleAlert, tint).size_3())
                            .child(
                                label(text, tint)
                                    .text_size(px(11.))
                                    .line_height(px(FIGURE_LINE))
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis(),
                            )
                    })),
            )
            .spoken(As::Row { chosen: selected }, said)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let time = this.timeline.time_at(event.position.x);
                    this.seek(time, cx);
                    this.grab(ItemRef::video(index), Grip::Body, event, window, cx);
                }),
            )
            .children(self.edge_handles(ItemRef::video(index), width, cx));
        Some(element.into_any_element())
    }

    /// A band low on V1 over each transition as it plays, from where the
    /// clip after starts to where the clip before ends. Clicking one
    /// selects the clip it leads into, whose inspector sets it.
    fn render_transition_marks(
        &self,
        view: &EditorView,
        selection: Option<ItemRef>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let Some(timeline) = view.timeline.as_ref() else {
            return Vec::new();
        };
        timeline
            .transitions()
            .into_iter()
            .filter_map(|(index, played)| {
                let left = self.timeline.x(played.start);
                let width = (played.duration().as_secs_f32() * self.timeline.zoom).max(6.);
                if left + width < 0. || left > self.timeline.width() {
                    return None;
                }
                let selected = selection == Some(ItemRef::video(index));
                let name = (width > 64.).then(|| {
                    label(tr(bardo, Text::TransitionName(played.kind)), APP)
                        .text_size(px(9.))
                        .overflow_hidden()
                        .text_ellipsis()
                });
                let cut = played.cut;
                Some(
                    div()
                        .id(("transition-mark", index))
                        .absolute()
                        .bottom(px(1.))
                        .h(px(11.))
                        .left(px(left))
                        .w(px(width))
                        .px_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .rounded(px(3.))
                        .bg(color(ACCENT).opacity(if selected { 1. } else { 0.75 }))
                        .border_1()
                        .border_color(color(if selected { TEXT } else { ACCENT }))
                        .cursor_pointer()
                        .children(name)
                        .spoken(
                            As::Row { chosen: selected },
                            tr(bardo, Text::TransitionName(played.kind)),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.seek(cut, cx);
                                this.select(Some(ItemRef::video(index)), cx);
                            }),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// The grab zones at an item's two ends, for trimming.
    fn edge_handles(&self, item: ItemRef, width: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.edge_handles_at(item, width, &[Edge::Start, Edge::End], cx)
    }

    /// The grab zones at some of an item's ends.
    fn edge_handles_at(
        &self,
        item: ItemRef,
        width: f32,
        edges: &[Edge],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if width < EDGE_PX * 3. {
            return Vec::new();
        }
        edges
            .iter()
            .copied()
            .map(|edge| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(px(EDGE_PX))
                    .when(edge == Edge::Start, |handle| handle.left_0())
                    .when(edge == Edge::End, |handle| handle.right_0())
                    .cursor_ew_resize()
                    .hover(|style| style.bg(color(TEXT).opacity(0.25)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.grab(item, Grip::Edge(edge), event, window, cx);
                        }),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// Starts a drag on `item` (selecting it); the lanes do not see the
    /// press.
    fn grab(
        &mut self,
        item: ItemRef,
        grip: Grip,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        // As a press anywhere else in the editor: its shortcuts work from
        // here on, also where the field that had the keyboard goes away.
        window.focus(&self.focus, cx);
        self.select(Some(item), cx);
        // A highlight's voice goes where its picture goes.
        let tied = item.track == Lane::Narration
            && (self.editor.as_ref()).is_some_and(|editor| editor.view().voice_is_tied());
        if tied && matches!(grip, Grip::Body) {
            return;
        }
        let Some((at, duration)) = self.editor.as_ref().and_then(|e| e.view().span(item)) else {
            return;
        };
        let from = self.timeline.time_at(event.position.x);
        self.timeline.drag = Some(Drag {
            item,
            grip,
            from_x: event.position.x.into(),
            from,
            anchor: match grip {
                Grip::Edge(Edge::End) => at + duration,
                Grip::Edge(Edge::Start) | Grip::Body => at,
            },
            time: from,
            before: Duration::ZERO,
            tied,
            free: event.modifiers.alt,
            moved: false,
        });
    }

    fn drag_to(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let time = self.timeline.time_at(event.position.x);
        let before = (-self.timeline.seconds_at(event.position.x)).max(0.);
        if let Some(drag) = self.timeline.drag.as_mut() {
            let x: f32 = event.position.x.into();
            drag.moved |= (x - drag.from_x).abs() > DRAG_PX;
            drag.time = time;
            drag.before = Duration::from_secs_f32(before);
            drag.free = event.modifiers.alt;
            cx.notify();
        }
    }

    /// Ends the drag with the edit it shows.
    fn drop_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.timeline.drag.take() else {
            return;
        };
        cx.notify();
        let Some(editor) = self.editor.as_ref().filter(|_| drag.moved) else {
            return;
        };
        let reach = self.timeline.drag_reach(&drag);
        let item = drag.item;
        let action = match (drag.grip, item.track) {
            (Grip::Edge(_), _) if drag.lengthens().is_some() => EditAction::Lengthen {
                item,
                by: drag.lengthens().unwrap_or_default(),
            },
            (Grip::Edge(edge), _) => EditAction::Trim {
                item,
                edge,
                to: drag.target(),
                reach,
            },
            (Grip::Body, Lane::Video) => match editor.reorder_target(item.index, drag.time) {
                Some(to) if to != item.index => EditAction::Reorder {
                    from: item.index,
                    to,
                },
                _ => return,
            },
            (Grip::Body, Lane::Narration | Lane::Music | Lane::Sfx) => EditAction::Move {
                item,
                to: drag.target(),
            },
            // A caption keeps to its words; only its ends move.
            (Grip::Body, Lane::Captions) => return,
        };
        self.edit(action, cx);
    }

    /// The drag in progress: a ghost of the item where it will land, on
    /// the item's track, and the line of the word it snaps to.
    fn render_drag(
        &self,
        view: &EditorView,
    ) -> (Option<(Lane, Vec<AnyElement>)>, Option<AnyElement>) {
        let (Some(drag), Some(editor)) = (self.timeline.drag, self.editor.as_ref()) else {
            return (None, None);
        };
        if !drag.moved {
            return (None, None);
        }
        let timeline = &self.timeline;
        let ghost = |at: Duration, duration: Duration| {
            div()
                .absolute()
                .top(px(2.))
                .bottom(px(2.))
                .left(px(timeline.x(at)))
                .w(px((duration.as_secs_f32() * timeline.zoom).max(2.)))
                .rounded(px(3.))
                .border_2()
                .border_color(color(ACCENT))
                .bg(color(ACCENT).opacity(0.12))
                .into_any_element()
        };
        let reach = timeline.drag_reach(&drag);
        let mut snapped = None;
        let mut elements = Vec::new();
        match (drag.grip, drag.item.track) {
            // The clips after it make room, so it grows to the right.
            (Grip::Edge(_), _) if drag.lengthens().is_some() => {
                let by = drag.lengthens().unwrap_or_default();
                if let Some((at, duration)) = editor.lengthen_preview(drag.item, by) {
                    elements.push(ghost(at, duration));
                }
            }
            (Grip::Edge(edge), _) => {
                if let Some((at, duration)) =
                    editor.trim_preview(drag.item, edge, drag.target(), reach)
                {
                    elements.push(ghost(at, duration));
                    let (cut, on_word) = editor.snapped(drag.target(), reach);
                    let edge_at = match edge {
                        Edge::Start => at,
                        Edge::End => at + duration,
                    };
                    snapped = (on_word && cut == edge_at).then_some(cut);
                }
            }
            (Grip::Body, Lane::Video) => {
                if let (Some((_, duration)), Some(to)) = (
                    view.span(drag.item),
                    editor.reorder_target(drag.item.index, drag.time),
                ) {
                    elements.push(ghost(drag.target(), duration));
                    // The slot it drops into.
                    let slot = if to > drag.item.index {
                        view.clips[to].at + view.clips[to].duration
                    } else {
                        view.clips[to].at
                    };
                    elements.push(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(px(timeline.x(slot) - 1.))
                            .w(px(3.))
                            .bg(color(ACCENT))
                            .into_any_element(),
                    );
                }
            }
            (Grip::Body, Lane::Narration | Lane::Music | Lane::Sfx) => {
                if let (Some((_, duration)), Some(at)) = (
                    view.span(drag.item),
                    editor.move_preview(drag.item, drag.target()),
                ) {
                    elements.push(ghost(at, duration));
                }
            }
            (Grip::Body, Lane::Captions) => {}
        }
        let line = snapped.map(|at| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(timeline.x(at)))
                .w(px(1.))
                .bg(color(TEXT))
                .into_any_element()
        });
        (Some((drag.item.track, elements)), line)
    }

    /// The caption lane: a chip with each caption's text wherever the cut
    /// plays its words, dimmed while the captions are off. Only a
    /// caption's first and last stretches carry its ends.
    fn render_captions(
        &self,
        view: &EditorView,
        selection: Option<ItemRef>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(timeline) = &view.timeline else {
            return Vec::new();
        };
        let captions = timeline.captions();
        let state = &self.timeline;
        // Each caption's first start and last end on the timeline.
        let mut hulls: HashMap<usize, (Duration, Duration)> = HashMap::new();
        for span in &view.captions {
            hulls
                .entry(span.index)
                .and_modify(|(start, end)| {
                    *start = (*start).min(span.at);
                    *end = (*end).max(span.end());
                })
                .or_insert((span.at, span.end()));
        }
        view.captions
            .iter()
            .enumerate()
            .filter_map(|(position, span)| {
                let left = state.x(span.at);
                let width = (span.duration.as_secs_f32() * state.zoom).max(2.);
                if left + width < 0. || left > state.width() {
                    return None;
                }
                let item = ItemRef::caption(span.index);
                // As the picture has it: with no filler the cut left out, and
                // covered words covered. The inspector has what is written.
                let text = timeline
                    .shown_caption(span)
                    .map_or_else(String::new, |shown| shown.text);
                let (start, end) = hulls[&span.index];
                let edges: Vec<Edge> = [
                    (span.at == start).then_some(Edge::Start),
                    (span.end() == end).then_some(Edge::End),
                ]
                .into_iter()
                .flatten()
                .collect();
                let selected = selection == Some(item);
                Some(
                    div()
                        .id(("caption", position))
                        .absolute()
                        .top(px(4.))
                        .bottom(px(4.))
                        .left(px(left))
                        .w(px(width))
                        .px_1()
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .rounded(px(3.))
                        .bg(color(CAPTIONS))
                        .when(selected, |chip| chip.border_2().border_color(color(ACCENT)))
                        .when(!captions.shown(), |chip| chip.opacity(0.4))
                        .spoken(As::Row { chosen: selected }, text.clone())
                        .child(
                            label(text, CAPTIONS_INK)
                                .text_size(px(11.))
                                .overflow_hidden()
                                .text_ellipsis(),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                let time = this.timeline.time_at(event.position.x);
                                this.seek(time, cx);
                                this.grab(item, Grip::Body, event, window, cx);
                            }),
                        )
                        .children(self.edge_handles_at(item, width, &edges, cx))
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// The narration lane: each piece of the narration where the cut
    /// plays it, with its stretch of the waveform, and the words on top.
    fn render_narration(
        &self,
        view: &EditorView,
        selection: Option<ItemRef>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (Some(narration), Some(timeline)) = (&view.narration, &view.timeline) else {
            return Vec::new();
        };
        let silent = !timeline.mix().is_audible(AudioLane::Narration);
        let bardo = self.bardo.read(cx);
        let [before, after] =
            PartPlace::ALL.map(|place| bardo.text(place_name(place)).into_owned());
        let mut elements: Vec<AnyElement> = timeline
            .narration()
            .iter()
            .enumerate()
            .filter_map(|(index, piece)| {
                let item = ItemRef::narration(index);
                let said = piece.narrated();
                let peaks = match said {
                    Some(_) => (narration.parts.iter())
                        .find(|(file, _)| *file == piece.file)
                        .map(|(_, peaks)| peaks.clone()),
                    None => narration.peaks.clone(),
                };
                self.render_piece(
                    item,
                    &piece.in_its_file(),
                    peaks,
                    PieceLook {
                        id: "narration",
                        track: Track::Narration,
                        fill: NARRATION_FILL,
                        wave: NARRATION,
                        name_low: false,
                    },
                    said.map(|place| match place {
                        PartPlace::Opening => before.clone(),
                        PartPlace::Closing => after.clone(),
                    }),
                    selection == Some(item),
                    silent,
                    cx,
                )
            })
            .collect();
        let state = &self.timeline;
        let lane = state.height(Track::Narration);
        if state.zoom >= WORDS_FROM {
            elements.extend(
                narration
                    .words
                    .iter()
                    .enumerate()
                    .filter_map(|(index, word)| {
                        let x = state.x(word.start);
                        let end = state.x(word.end);
                        (end >= 0. && x <= state.width()).then(|| {
                            div()
                                .absolute()
                                .left(px(x))
                                .top(px(word_top(index, lane)))
                                .pl_0p5()
                                .border_l_1()
                                .border_color(color(NARRATION))
                                .child(
                                    // Clear of the waveform it lies on.
                                    label(word.text.clone(), TEXT_2)
                                        .pr_0p5()
                                        .bg(color(NARRATION_FILL))
                                        .text_size(px(10.))
                                        .line_height(px(FIGURE_LINE)),
                                )
                                .into_any_element()
                        })
                    }),
            );
        }
        elements
    }

    /// An audio item where the cut plays it: its stretch of the waveform,
    /// its fades and, when given, its file's name.
    #[allow(clippy::too_many_arguments)]
    fn render_piece(
        &self,
        item: ItemRef,
        piece: &AudioItem,
        peaks: Option<(u32, Vec<f32>)>,
        look: PieceLook,
        name: Option<String>,
        selected: bool,
        silent: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let timeline = &self.timeline;
        let left = timeline.x(piece.at);
        let width = (piece.duration.as_secs_f32() * timeline.zoom).max(2.);
        if left + width < 0. || left > timeline.width() {
            return None;
        }
        let track = tr(self.bardo.read(cx), look.track.name());
        let said = name.clone().map_or(track, SharedString::from);
        let zoom = timeline.zoom;
        let wave = look.wave;
        let source_start = piece.start.as_secs_f32();
        let (fade_in, fade_out) = piece.fades();
        let (fade_in, fade_out) = (fade_in.as_secs_f32() * zoom, fade_out.as_secs_f32() * zoom);
        // Drawn from the piece's own left edge, which may be off screen;
        // only the bars on screen are painted.
        let (from_x, to_x) = ((-left).max(0.), (timeline.width() - left).min(width));
        let waveform = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let top: f32 = bounds.origin.y.into();
                let height: f32 = bounds.size.height.into();
                // On a whole pixel, so every piece's bars look alike.
                let origin = f32::from(bounds.origin.x).round();
                if let Some((per_second, peaks)) = peaks {
                    let middle = top + height / 2.;
                    let per_pixel = per_second as f32 / zoom;
                    let first = source_start * per_second as f32;
                    // One bar every 2 px of what is on screen.
                    let mut x = (from_x / 2.).floor() * 2.;
                    while x < to_x {
                        let from = (first + x * per_pixel) as usize;
                        let to = ((first + (x + 2.) * per_pixel) as usize).max(from + 1);
                        let peak = peaks
                            .get(from..to.min(peaks.len()))
                            .unwrap_or_default()
                            .iter()
                            .fold(0f32, |max, peak| max.max(*peak));
                        let bar = (peak.clamp(0., 1.) * height * 0.9).max(1.);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(origin + x), px(middle - bar / 2.)),
                                size(px(1.), px(bar)),
                            ),
                            color(wave),
                        ));
                        x += 2.;
                    }
                }
                // The fades: a line rising from the bottom corner, and one
                // falling to the other.
                let bottom = top + height - 2.;
                let mut ramp = |from: f32, length: f32, rising: bool| {
                    let mut x = from.max(from_x);
                    while x < (from + length).min(to_x) {
                        let level = (x - from) / length;
                        let level = if rising { level } else { 1. - level };
                        window.paint_quad(fill(
                            Bounds::new(
                                point(px(origin + x), px(bottom - level * (height - 4.))),
                                size(px(2.), px(1.5)),
                            ),
                            color(TEXT),
                        ));
                        x += 2.;
                    }
                };
                if fade_in > 0. {
                    ramp(0., fade_in, true);
                }
                if fade_out > 0. {
                    ramp(width - fade_out, fade_out, false);
                }
            },
        )
        .absolute()
        .inset_0();
        Some(
            div()
                .id((look.id, item.index))
                .absolute()
                .top(px(4.))
                .bottom(px(4.))
                .left(px(left))
                .w(px(width))
                .overflow_hidden()
                .rounded(px(3.))
                .bg(color(look.fill))
                .border_1()
                .border_color(color(look.wave).opacity(0.6))
                .when(selected, |piece| {
                    piece.border_2().border_color(color(ACCENT))
                })
                .when(silent, |piece| piece.opacity(0.4))
                .child(waveform)
                .spoken(As::Row { chosen: selected }, said)
                .children(name.filter(|_| width > 48.).map(|name| {
                    h_flex()
                        .absolute()
                        .map(|at| match look.name_low {
                            true => at.bottom(px(1.)),
                            false => at.top(px(1.)),
                        })
                        .left(px(2.))
                        .right(px(2.))
                        .child(
                            // On the piece's own color, clear of its wave.
                            label(name, TEXT)
                                .px(px(2.))
                                .bg(color(look.fill))
                                .text_size(px(10.))
                                .line_height(px(FIGURE_LINE))
                                .overflow_hidden()
                                .text_ellipsis(),
                        )
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        let time = this.timeline.time_at(event.position.x);
                        this.seek(time, cx);
                        this.grab(item, Grip::Body, event, window, cx);
                    }),
                )
                .children(self.edge_handles(item, width, cx))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the ruler and the lanes have of a window `height` high: less
    /// the title bar, the timeline's border and its tools.
    fn lanes_room(height: f32) -> f32 {
        pane_height(height - 32., 0., RULER, None) - 1. - TOOLBAR
    }

    fn state(width: f32, room: f32) -> TimelineState {
        let state = TimelineState::default();
        let bounds = |width: f32, height: f32| Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(width), px(height)),
        };
        state.lanes.set(bounds(width, room));
        state.room.set(bounds(width, room));
        state
    }

    /// Issue #877: every track in view without scrolling.
    #[test]
    fn every_lane_is_in_view_from_the_smallest_window() {
        for height in [600., 700., 780., 1040.] {
            let room = lanes_room(height);
            let mut timeline = state(800., room);
            timeline.share_room(RULER);
            let lanes: f32 = timeline.heights.iter().sum();
            assert!(RULER + lanes <= room, "{height}: {lanes} in {room}");
        }
        // With the suggestions' pins or the retention curve too.
        let room = lanes_room(700.);
        let mut timeline = state(800., room);
        for ruler in [RULER + PIN_ROW, RULER + RETENTION_ROW] {
            timeline.share_room(ruler);
            assert!(ruler + timeline.heights.iter().sum::<f32>() <= room);
        }
    }

    #[test]
    fn a_taller_timeline_gives_its_lanes_more() {
        let room = 700. - 32.;
        assert!(pane_height(room, 0., RULER, Some(380.)) > pane_height(room, 0., RULER, None));
        // The picture keeps its room, and the lanes theirs.
        assert_eq!(pane_height(room, 0., RULER, Some(5000.)), room - ABOVE);
        assert_eq!(
            pane_height(room, 74., RULER, Some(5000.)),
            room - ABOVE - 74.
        );
        assert_eq!(pane_height(room, 0., RULER, Some(0.)), 226.);
        // A tall window has no empty ground under the last lane: 1 + 36 +
        // 24 and the lanes' most.
        assert_eq!(pane_height(1600., 0., RULER, Some(5000.)), 640.);
        assert_eq!(pane_height(1400., 0., RULER, Some(5000.)), 601.);
        let (mut usual, mut taller) = (state(800., 206.), state(800., 340.));
        usual.share_room(RULER);
        taller.share_room(RULER);
        assert!(taller.height(Track::Music) > usual.height(Track::Music));
    }

    #[test]
    fn a_small_window_under_notices_has_no_edge_to_drag() {
        let gives = |height: f32, banners: f32| {
            let (least, most) = pane_range(height - 32., banners, RULER);
            most - least >= MIN_RESIZE
        };
        assert!(gives(700., 0.));
        assert!(gives(780., 130.));
        assert!(!gives(600., 130.));
    }

    #[test]
    fn the_narrations_words_stay_inside_its_piece() {
        let heights = Track::Narration.heights();
        for lane in [heights.least, 45., 60., heights.ease, heights.most] {
            let (first, second) = (word_top(0, lane), word_top(1, lane));
            assert!(first + FIGURE_LINE <= second, "{lane}");
            // The lane's line, the piece's margin and its outline.
            assert!(second + FIGURE_LINE <= lane - 6., "{lane}");
        }
    }

    #[test]
    fn zooming_keeps_the_playhead_where_it_is() {
        let mut timeline = state(1000., 200.);
        let duration = Duration::from_secs(60);
        let playhead = Duration::from_secs(50);
        timeline.layout(duration);
        for _ in 0..6 {
            let before = timeline.x(playhead);
            timeline.zoom_by(ZOOM_STEP, playhead, 0.);
            timeline.layout(duration);
            assert!((timeline.x(playhead) - before).abs() < 0.5);
        }
        for _ in 0..12 {
            timeline.zoom_by(1. / ZOOM_STEP, playhead, 0.);
            timeline.layout(duration);
            assert!((0. ..=1000.).contains(&timeline.x(playhead)));
        }
    }

    #[test]
    fn zooming_away_from_the_playhead_keeps_what_is_under_the_pointer() {
        let mut timeline = state(1000., 200.);
        timeline.fit = false;
        timeline.zoom = 100.;
        timeline.scroll = 2000.;
        timeline.zoom_by(2., Duration::ZERO, 300.);
        // 23 s were there.
        assert!((timeline.x(Duration::from_secs(23)) - 300.).abs() < 0.5);
    }
}
