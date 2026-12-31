//! The footage map (#477): long footage of the media bin read as text, in
//! place of the preview and the inspector while it is open. The player and
//! what is marked are on one side, the moments on the other: each with its
//! time, its picture and its words, drawn as they are scrolled to. A
//! stretch marked goes on the cut with its in and out points.
//!
//! It looks as the rest of the editor does, in its own colors and sizes.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    CommentaryExcerptId, JobState, MediaAsset, MediaAssetId, Placing, ReadStretches, SourceRange,
    moment_at,
};
use bardo_app::{
    BudgetConsent, ControlPlayer, EditAction, Editor, EditorView, FootageMap, FootageReading,
    ReadingError, ReadingStatus, Side, SourceReadingState, SpendEstimate, Text, reading_failure,
    sound_name,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Entity, Focusable as _, HighlightStyle, ImageSource, ListAlignment,
    ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, RenderImage,
    SharedString, StyledText, Subscription, Task, UnderlineStyle, Window, div, img, list, px,
};

use super::{
    ACCENT, APP, ERROR, EditorScreen, HAIRLINE, OUTLINE, PANEL, RAISED, RAISED_HOVER, TEXT, TEXT_2,
    TEXT_3, WARNING, color, compact, icon, label, on_app_ground, tool_button,
};
use crate::guide;
use crate::highlights::{Player, how_it_goes, in_sight, reveal};
use crate::icons::Lucide;
use crate::kit::{self, As, Press, Scrolls as _, Spoken as _, Ways, grouped, press};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};

/// How far past the screen moments are drawn.
const OVERDRAW: f32 = 300.;
/// A moment's picture, and in a narrow editor.
const PICTURE: (f32, f32) = (96., 54.);
const COMPACT_PICTURE: (f32, f32) = (64., 36.);
/// The player's picture over the moments of a narrow editor.
const COMPACT_PLAYER: (f32, f32) = (112., 63.);
/// How much of the accent lies under what is marked.
const MARKED: f32 = 0.3;
/// The most pictures waiting to be made: the ones asked for last, which
/// are the ones in sight.
const PICTURES_AHEAD: usize = 24;

/// What is marked of the footage.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    /// Moments, from the first to the last, in the order picked.
    Moments(usize, usize),
    /// Words, the same way.
    Words(usize, usize),
    /// Points of the player, which need nothing read.
    Points(Option<Duration>, Option<Duration>),
}

impl Mark {
    fn holds_moment(&self, moment: usize) -> bool {
        matches!(self, Self::Moments(one, other)
            if (*one.min(other)..=*one.max(other)).contains(&moment))
    }

    fn holds_word(&self, word: usize) -> bool {
        matches!(self, Self::Words(one, other)
            if (*one.min(other)..=*one.max(other)).contains(&word))
    }

    /// The stretch marked so far; `None` until both of its ends are.
    fn stretch(&self, map: &FootageMap) -> Option<SourceRange> {
        let (start, end) = match self {
            Self::Moments(one, other) => (
                map.moments.get(*one.min(other))?.stretch.start,
                map.moments.get(*one.max(other))?.stretch.end,
            ),
            Self::Words(one, other) => {
                let words = &map.transcript.text.words;
                (
                    words.get(*one.min(other))?.start,
                    words.get(*one.max(other))?.end,
                )
            }
            Self::Points(one, other) => ((*one)?, (*other)?),
        };
        (start < end).then_some(SourceRange { start, end })
    }
}

/// The footage map of one file, while it is open.
pub(super) struct FootageMapView {
    asset: MediaAsset,
    path: PathBuf,
    /// Which file it is now is being looked at.
    looking: Option<Task<()>>,
    /// Why it could not be.
    unseen: Option<Text>,
    status: Option<ReadingStatus>,
    /// What the map below was read at.
    seen: Option<(SourceRange, ReadStretches)>,
    map: Rc<FootageMap>,
    /// The offer, then a moment per item once something is read.
    list: ListState,
    search: Entity<InputState>,
    /// Where what is searched for is said, as ranges of words.
    hits: Vec<Range<usize>>,
    hit: usize,
    /// A reading that would reach a budget.
    ask: Option<(FootageReading, SpendEstimate)>,
    problem: Option<Text>,
    player: Option<Player>,
    seek: Entity<SliderState>,
    /// The user holds the seek line: playing does not move it.
    held: bool,
    /// The word and the moment heard last.
    heard: (Option<usize>, Option<usize>),
    /// Playing stops here.
    until: Option<Duration>,
    mark: Option<Mark>,
    /// The word clicked last, where a mark by *Shift* starts, and the
    /// moment.
    clicked: Option<usize>,
    clicked_moment: Option<usize>,
    /// The word the button went down on, while it is held.
    pressed: Option<usize>,
    /// The button went down on a word and picks to another: letting go is
    /// no click.
    picking: bool,
    /// What was marked is on the cut.
    added: bool,
    /// The excerpt just put on the cut, whose form is in the moments' place
    /// (#479).
    describing: Option<CommentaryExcerptId>,
    /// Where the playhead was before each stretch added since any other
    /// edit, and where adding it left the playhead.
    went: Vec<(Duration, Duration)>,
    /// The moments' pictures: `None` for one that cannot be made.
    pictures: HashMap<Duration, Option<PathBuf>>,
    /// The ones asked for and not made, the newest last.
    wanted: Vec<Duration>,
    making: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl FootageMapView {
    fn shows_moments(&self) -> bool {
        self.status.as_ref().is_some_and(|status| {
            status.read.missing_shots(status.range) != [status.range]
                || !self.map.transcript.text.words.is_empty()
        })
    }

    fn stretch(&self) -> Option<SourceRange> {
        self.mark?.stretch(&self.map)
    }

    fn is_playing(&self) -> bool {
        self.player
            .as_ref()
            .is_some_and(|player| player.player.is_playing())
    }

    fn position(&self) -> Duration {
        self.player
            .as_ref()
            .map_or(Duration::ZERO, |player| player.player.position())
    }

    fn set_mark(&mut self, mark: Option<Mark>) {
        self.mark = mark;
        self.added = false;
        self.describing = None;
    }

    /// The cut was edited: what was added may be off it again. Gives where
    /// the playhead goes back to when the edit took off the last stretch
    /// added and the playhead is still where that left it.
    pub(super) fn cut_edited(
        &mut self,
        action: &EditAction,
        playhead: Duration,
    ) -> Option<Duration> {
        // One more to undo, that took the playhead nowhere.
        if let EditAction::SetExcerptSound { .. } | EditAction::SetExcerptMix(_) = action {
            self.went.push((playhead, playhead));
            return None;
        }
        self.added = false;
        match action {
            EditAction::Undo => {
                let (from, to) = self.went.pop()?;
                (playhead == to).then_some(from)
            }
            EditAction::PlaceStretch { .. } => None,
            _ => {
                self.went.clear();
                None
            }
        }
    }

    fn find(&mut self, asked: &str) {
        self.hits = self.map.transcript.text.find(asked);
        self.hit = self.hit.min(self.hits.len().saturating_sub(1));
    }

    /// The moment a word is in.
    fn moment_of(&self, word: usize) -> Option<usize> {
        let after = self
            .map
            .moments
            .partition_point(|moment| moment.words.end <= word);
        (after < self.map.moments.len()).then_some(after)
    }

    fn show_hit(&self) {
        if let Some(moment) = self
            .hits
            .get(self.hit)
            .and_then(|hit| self.moment_of(hit.start))
        {
            reveal(&self.list, moment + 1);
        }
    }
}

/// `m:ss`, or `h:mm:ss`, with tenths: a stretch may be shorter than a
/// second.
fn fine(bardo: &bardo_app::Bardo, at: Duration) -> String {
    format!("{}.{}", bardo.clock(at.as_secs()), at.subsec_millis() / 100)
}

impl EditorScreen {
    pub(super) fn maps(&self, asset: MediaAssetId) -> bool {
        self.map.as_ref().is_some_and(|map| map.asset.id == asset)
    }

    /// The excerpt whose form the map shows.
    pub(super) fn map_describes(&self) -> Option<CommentaryExcerptId> {
        self.map.as_ref()?.describing
    }

    /// Whether the map's file goes on the cut in excerpts (#479).
    fn maps_excerpts(&self) -> bool {
        (self.map.as_ref().zip(self.excerpts()))
            .is_some_and(|(map, excerpts)| excerpts.takes(map.asset.id))
    }

    /// Opens the map of the video's footage `asset`, once the editor shows
    /// it.
    pub fn open_map_of(
        &mut self,
        asset: MediaAssetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let footage = self.editor.as_ref().and_then(|editor| {
            (editor.view().media.iter())
                .map(|media| &media.asset)
                .find(|footage| footage.id == asset)
                .cloned()
        });
        if let Some(footage) = footage
            && !self.maps(asset)
        {
            self.open_map(footage, window, cx);
        }
    }

    /// Opens the map of footage `asset`: the preview pauses under it.
    pub(super) fn open_map(
        &mut self,
        asset: MediaAsset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        let path = bardo.media_path(&asset);
        let search = cx.new(|cx| InputState::new(window, cx));
        let searched = cx.subscribe_in(&search, window, |this, search, event, _, cx| {
            match event {
                InputEvent::Change => {
                    let asked = search.read(cx).value();
                    if let Some(map) = this.map.as_mut() {
                        map.hit = 0;
                        map.find(&asked);
                        map.show_hit();
                    }
                }
                InputEvent::PressEnter { secondary, .. } => {
                    this.step_map_hit(if *secondary { -1 } else { 1 }, cx)
                }
                _ => {}
            }
            cx.notify();
        });
        let seek = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(asset.duration.as_secs_f32().max(0.1))
                .step(0.1)
                .default_value(0.)
        });
        let sought = cx.subscribe_in(&seek, window, |this, _, event, _, cx| {
            let Some(map) = this.map.as_mut() else {
                return;
            };
            match event {
                SliderEvent::Change(_) => map.held = true,
                SliderEvent::Release(value) => {
                    map.held = false;
                    let at = Duration::from_secs_f32(value.start().max(0.));
                    this.play_map_from(at, None, cx);
                }
            }
            cx.notify();
        });
        self.close_map(cx);
        self.with_editor(cx, Editor::hold_for_tour);
        self.map = Some(FootageMapView {
            asset,
            path,
            looking: None,
            unseen: None,
            status: None,
            seen: None,
            map: Rc::new(FootageMap {
                transcript: Default::default(),
                moments: Vec::new(),
            }),
            list: ListState::new(1, ListAlignment::Top, px(OVERDRAW)),
            search,
            hits: Vec::new(),
            hit: 0,
            ask: None,
            problem: None,
            player: None,
            seek,
            held: false,
            heard: (None, None),
            until: None,
            mark: None,
            clicked: None,
            clicked_moment: None,
            pressed: None,
            picking: false,
            added: false,
            describing: None,
            went: Vec::new(),
            pictures: HashMap::new(),
            wanted: Vec::new(),
            making: None,
            _subscriptions: [searched, sought],
        });
        self.load_map(cx);
        self.look_at_map(cx);
        cx.notify();
    }

    /// Closes the map and stops its sound; its picture goes with the next
    /// drawing, which has the window.
    pub(super) fn close_map(&mut self, cx: &mut Context<Self>) {
        if let Some(map) = self.map.take() {
            self.stale_frames
                .extend(map.player.and_then(|player| player.frame));
            cx.notify();
        }
    }

    /// Looks, off the interface's thread, at which file the footage has
    /// now: one replaced by another is mapped again.
    fn look_at_map(&mut self, cx: &mut Context<Self>) {
        let look = self.bardo.read(cx).footage_look();
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let asset = map.asset.clone();
        let id = asset.id;
        map.unseen = None;
        // A file that was away has its pictures asked for again.
        map.pictures.retain(|_, made| made.is_some());
        map.looking = Some(cx.spawn(async move |this, cx| {
            let looked = cx
                .background_executor()
                .spawn(async move { look.run(&asset) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(map) = this.map.as_mut().filter(|map| map.asset.id == id) else {
                    return;
                };
                map.looking = None;
                map.unseen = looked.err().map(|error| {
                    tracing::info!("footage was not looked at: {error}");
                    error.message()
                });
                this.load_map(cx);
                cx.notify();
            });
        }));
    }

    /// Asks again how the reading stands, and for the moments when more is
    /// read.
    pub(super) fn load_map(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.editor.as_ref().map(Editor::project) else {
            return;
        };
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let asset = map.asset.id;
        let read = bardo.footage_status(project, asset).and_then(|status| {
            let seen = status
                .as_ref()
                .map(|status| (status.range, status.read.clone()));
            let anew = seen != map.seen;
            map.status = status;
            if !anew {
                return Ok(());
            }
            let now = bardo.footage_map(project, asset)?;
            // What was counted may be others now; points stay.
            if now != *map.map {
                map.clicked = None;
                map.clicked_moment = None;
                map.pressed = None;
                map.mark = map.mark.filter(|mark| matches!(mark, Mark::Points(..)));
            }
            map.map = Rc::new(now);
            map.seen = seen;
            Ok(())
        });
        if let Err(error) = read {
            tracing::warn!("a footage map was not read: {error}");
            map.problem = Some(Text::ReadingNotLoaded);
        }
        let items = if map.shows_moments() {
            map.map.moments.len() + 1
        } else {
            1
        };
        if map.list.item_count() == items {
            map.list.remeasure_items(0..1);
        } else {
            // More of it was read: where the user reads stays.
            let at = map.list.logical_scroll_top();
            map.list.reset(items);
            map.list.scroll_to(at);
        }
        let asked = map.search.read(cx).value();
        map.find(&asked);
    }

    /// Follows the reading. The last request of a stopped one ends with no
    /// word of it, so it is asked about until then.
    pub(super) fn poll_map(&mut self, moved: bool, cx: &mut Context<Self>) {
        let stopping = self.map.as_ref().is_some_and(|map| {
            (map.status.as_ref()).is_some_and(|status| status.state == SourceReadingState::Stopping)
        });
        if self.map.is_some() && (moved || stopping) {
            self.load_map(cx);
            cx.notify();
        }
    }

    fn read_map(&mut self, what: FootageReading, consent: BudgetConsent, cx: &mut Context<Self>) {
        let (Some(map), Some(editor)) = (self.map.as_mut(), self.editor.as_ref()) else {
            return;
        };
        map.problem = None;
        map.ask = None;
        let started =
            self.bardo
                .read(cx)
                .read_footage(editor.project(), map.asset.id, what, consent);
        match started {
            Ok(_) => {}
            Err(ReadingError::OverBudget(estimate)) => map.ask = Some((what, estimate)),
            Err(error) => {
                tracing::info!("footage is not read: {error}");
                map.problem = Some(match error {
                    ReadingError::FileMissing => Text::FootageFileMissing,
                    error => error.message(),
                });
            }
        }
        self.load_map(cx);
        cx.notify();
    }

    fn stop_map_reading(&mut self, cx: &mut Context<Self>) {
        let job = (self.map.as_ref())
            .and_then(|map| map.status.as_ref()?.job.as_ref())
            .map(|job| job.id());
        if let Some(job) = job
            && let Err(error) = self.bardo.read(cx).cancel_job(job)
        {
            tracing::info!("a reading was not stopped: {error}");
        }
        self.load_map(cx);
        cx.notify();
    }

    fn step_map_hit(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let count = map.hits.len() as isize;
        if count > 0 {
            map.hit = (map.hit as isize + by).rem_euclid(count) as usize;
            map.show_hit();
            cx.notify();
        }
    }

    // Playing.

    fn with_map_player(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut ControlPlayer)) {
        // One at a time is heard.
        self.with_editor(cx, Editor::hold_for_tour);
        let (Some(map), Some(editor)) = (self.map.as_mut(), self.editor.as_ref()) else {
            return;
        };
        if map.player.is_none() {
            match (self.bardo.read(cx)).footage_player(editor.project(), map.asset.id) {
                Ok(player) => map.player = Some(Player::new(player)),
                Err(error) => {
                    tracing::info!("footage is not played: {error}");
                    map.unseen = Some(Text::FootageFileMissing);
                }
            }
        }
        if let Some(player) = map.player.as_mut() {
            act(&mut player.player);
        }
        cx.notify();
    }

    fn play_map_from(&mut self, at: Duration, until: Option<Duration>, cx: &mut Context<Self>) {
        self.with_map_player(cx, |player| player.play_from(at));
        if let Some(map) = self.map.as_mut() {
            map.until = until;
        }
    }

    /// ← and →: the footage `by` seconds on, playing or not.
    fn seek_map(&mut self, by: f32, cx: &mut Context<Self>) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        map.until = None;
        let to = (map.position().as_secs_f32() + by).clamp(0., map.asset.duration.as_secs_f32());
        self.with_map_player(cx, |player| player.go(Duration::from_secs_f32(to)));
    }

    fn toggle_map(&mut self, cx: &mut Context<Self>) {
        self.with_map_player(cx, |player| {
            if player.is_playing() {
                player.stop();
            } else {
                player.resume();
            }
        });
        if let Some(map) = self.map.as_mut() {
            map.until = None;
        }
    }

    pub(super) fn stop_map(&mut self) {
        if let Some(player) = self.map.as_mut().and_then(|map| map.player.as_mut()) {
            player.player.stop();
        }
    }

    /// Moves the player on, stops it at the end of what it plays, and keeps
    /// the moment heard in sight while the user follows it.
    pub(super) fn advance_map(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for frame in std::mem::take(&mut self.stale_frames) {
            cx.drop_image(frame, Some(window));
        }
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let Some(player) = map.player.as_mut() else {
            return;
        };
        if !player.player.needs_ticks() {
            return;
        }
        player.advance(window, cx);
        let at = player.player.position();
        // What plays to its end is what the user marked: it stays in sight.
        let follows = map.until.is_none();
        if player.player.is_playing() && map.until.is_some_and(|until| at >= until) {
            player.player.stop();
            map.until = None;
        }
        if !map.held {
            map.seek
                .update(cx, |seek, cx| seek.set_value(at.as_secs_f32(), window, cx));
        }
        let moment = moment_at(&map.map.moments, at);
        let from = map.heard.1;
        if follows
            && from != moment
            && let Some(to) = moment
            && map.shows_moments()
            && from.is_none_or(|from| in_sight(&map.list, from + 1, false))
        {
            reveal(&map.list, to + 1);
        }
        map.heard = (map.map.transcript.text.word_at(at), moment);
        window.request_animation_frame();
    }

    // Marking.

    /// A click on a moment's picture marks it and plays it; with *Shift*,
    /// the moments from the one clicked last are marked.
    fn moment_picked(&mut self, moment: usize, shift: bool, cx: &mut Context<Self>) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let from = map.clicked_moment.filter(|_| shift).unwrap_or(moment);
        map.clicked_moment = Some(from);
        map.set_mark(Some(Mark::Moments(from, moment)));
        if !shift && let Some(stretch) = map.stretch() {
            self.play_map_from(stretch.start, Some(stretch.end), cx);
        }
        cx.notify();
    }

    fn map_word_pressed(&mut self, word: usize, shift: bool, cx: &mut Context<Self>) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        map.picking = false;
        match map.clicked.filter(|_| shift) {
            Some(from) => {
                map.pressed = Some(from);
                map.picking = true;
                map.set_mark(Some(Mark::Words(from, word)));
                cx.notify();
            }
            None => {
                map.pressed = Some(word);
                map.clicked = Some(word);
            }
        }
    }

    fn map_word_dragged(&mut self, word: usize, cx: &mut Context<Self>) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let Some(from) = map.pressed else {
            return;
        };
        let mark = Some(Mark::Words(from, word));
        if (map.picking || word != from) && map.mark != mark {
            map.picking = true;
            map.set_mark(mark);
            cx.notify();
        }
    }

    /// A click on a word plays from it, unless it ended a mark.
    fn map_word_clicked(&mut self, word: usize, cx: &mut Context<Self>) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        if std::mem::take(&mut map.picking) {
            return;
        }
        if matches!(map.mark, Some(Mark::Words(..))) {
            map.set_mark(None);
        }
        let at = map.map.transcript.text.words.get(word);
        if let Some(at) = at.map(|word| word.start) {
            self.play_map_from(at, None, cx);
        }
    }

    /// Marks where the player is as the stretch's start or end.
    fn mark_map_point(&mut self, end: bool, cx: &mut Context<Self>) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        let at = map.position();
        // From here, the ends of what is marked are points.
        let (one, other) = match map.mark {
            Some(Mark::Points(one, other)) => (one, other),
            Some(_) => match map.stretch() {
                Some(stretch) => (Some(stretch.start), Some(stretch.end)),
                None => (None, None),
            },
            None => (None, None),
        };
        let mark = if end {
            Mark::Points(one.filter(|one| *one < at), Some(at))
        } else {
            Mark::Points(Some(at), other.filter(|other| *other > at))
        };
        map.set_mark(Some(mark));
        cx.notify();
    }

    fn clear_map_mark(&mut self, cx: &mut Context<Self>) {
        if let Some(map) = self.map.as_mut() {
            map.set_mark(None);
            map.picking = false;
            cx.notify();
        }
    }

    /// Puts what is marked on the cut, at the join nearest the playhead.
    fn add_marked(&mut self, cx: &mut Context<Self>) {
        let Some((asset, stretch)) = (self.map.as_ref())
            .and_then(|map| Some((map.asset.id, map.stretch()?)))
            .filter(|_| self.has_timeline())
        else {
            return;
        };
        let from = self.editor.as_ref().map(Editor::playhead);
        self.edit(EditAction::PlaceStretch { asset, stretch }, cx);
        if self.error.is_none() {
            self.after_adding(from, cx);
        }
    }

    /// Puts what is marked on the cut as an excerpt, and opens its form.
    fn add_excerpt(&mut self, placing: Placing, cx: &mut Context<Self>) {
        let Some((asset, stretch)) = (self.map.as_ref())
            .and_then(|map| Some((map.asset.id, map.stretch()?)))
            .filter(|_| self.has_timeline())
        else {
            return;
        };
        let from = self.editor.as_ref().map(Editor::playhead);
        let placed = self.placing(
            cx,
            |bardo, editor| bardo.place_excerpt(editor, asset, stretch, placing),
            |placed| placed.iter().copied().collect(),
        );
        match placed {
            Some(Some(id)) => {
                self.after_adding(from, cx);
                if let Some(map) = self.map.as_mut() {
                    map.describing = Some(id);
                }
            }
            Some(None) => self.error = Some(Text::ExcerptNotPlaced),
            None => {}
        }
    }

    /// Moves the playhead past what was just added, from `from`.
    fn after_adding(&mut self, from: Option<Duration>, cx: &mut Context<Self>) {
        let at = self.editor.as_ref().and_then(|editor| {
            let (at, length) = editor.view().span(editor.selection()?)?;
            // Past it, so that the next stretch goes after this one.
            Some(at + length)
        });
        if let Some(at) = at {
            self.seek_into_view(at, cx);
        }
        // Read back: the playhead stops at the cut's end and on a frame.
        let to = self.editor.as_ref().map(Editor::playhead);
        if let Some(map) = self.map.as_mut() {
            map.added = true;
            map.went.extend(from.zip(to));
        }
    }

    fn has_timeline(&self) -> bool {
        (self.editor.as_ref()).is_some_and(|editor| editor.view().timeline.is_some())
    }

    /// The keys of the map, while it is open: it takes the ones that play
    /// and mark. `false` leaves the key to the editor.
    pub(super) fn map_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        match key {
            "space" => self.toggle_map(cx),
            "left" => self.seek_map(-1., cx),
            "right" => self.seek_map(1., cx),
            "i" => self.mark_map_point(false, cx),
            "o" => self.mark_map_point(true, cx),
            "escape" if map.mark.is_some() || map.describing.is_some() => self.clear_map_mark(cx),
            "escape" => self.close_map(cx),
            _ => return false,
        }
        true
    }

    pub(super) fn types_in_map(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        (self.map.as_ref()).is_some_and(|map| map.search.focus_handle(cx).is_focused(window))
    }

    // The moments' pictures.

    /// Asks for the picture at `at`, which a moment in sight shows.
    fn want_picture(&mut self, at: Duration, cx: &mut Context<Self>) {
        let worker = self.bardo.read(cx).miniature_worker();
        let Some(map) = self.map.as_mut() else {
            return;
        };
        if map.pictures.contains_key(&at) || map.wanted.contains(&at) {
            return;
        }
        map.wanted.push(at);
        if map.wanted.len() > PICTURES_AHEAD {
            map.wanted.remove(0);
        }
        if map.making.is_some() {
            return;
        }
        let (asset, path) = (map.asset.id, map.path.clone());
        map.making = Some(cx.spawn(async move |this, cx| {
            // One at a time, those asked for last first.
            loop {
                let next = this.update(cx, |this, _| {
                    let map = this.map.as_mut().filter(|map| map.asset.id == asset)?;
                    let next = map.wanted.last().copied();
                    if next.is_none() {
                        map.making = None;
                    }
                    next
                });
                let Ok(Some(at)) = next else {
                    return;
                };
                let made = cx
                    .background_executor()
                    .spawn({
                        let (worker, path) = (worker.clone(), path.clone());
                        async move { worker.video_miniature(&path, at) }
                    })
                    .await;
                let alive = this.update(cx, |this, cx| {
                    if let Some(map) = this.map.as_mut().filter(|map| map.asset.id == asset) {
                        map.wanted.retain(|wanted| *wanted != at);
                        map.pictures.insert(at, made);
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        }));
    }

    // Drawing.

    /// The map, in place of the preview and the inspector.
    pub(super) fn render_map(
        &mut self,
        view: &EditorView,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.want_picture(Duration::ZERO, cx);
        let map = self.map.as_ref()?;
        let bardo = self.bardo.read(cx);
        let narrow = compact(cx);
        let close = tool_button("close-map", tr(bardo, Text::FootageClose), true, false)
            .flex_none()
            .border_1()
            .border_color(color(OUTLINE))
            .child(icon(IconName::Close, TEXT_2))
            .child(tr(bardo, Text::FootageClose))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_map(cx)));
        let (title, hint, page) = if self.maps_excerpts() {
            (
                Text::ExcerptMapTitle,
                Text::ExcerptMapHint,
                guide::refs::EDITOR_EXCERPTS,
            )
        } else {
            (
                Text::FootageTitle,
                Text::FootageHint,
                guide::refs::EDITOR_FOOTAGE,
            )
        };
        let header = h_flex()
            .flex_none()
            .h(px(36.))
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(color(HAIRLINE))
            .child(
                label(tr(bardo, title), TEXT)
                    .flex_none()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD),
            )
            .child(guide::info_inked(
                bardo,
                "footage-info",
                (color(TEXT_2), color(RAISED_HOVER)),
                tr(bardo, hint),
                page,
                cx,
            ))
            .child(
                label(map.asset.name.clone(), TEXT_2)
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis(),
            )
            .child(close);
        let player = self.map_player(map, narrow, cx);
        let marked = self.mark_row(map, view, cx);
        // With no words, nothing can be told not to be said.
        let said = !map.map.transcript.text.words.is_empty();
        // The form of an excerpt just placed takes the moments' place.
        let form = (map.describing).and_then(|id| self.placed_form(id, cx));
        let describes = form.is_some();
        let search = (said && !describes).then(|| self.map_search(map, cx));
        let items = list(
            map.list.clone(),
            cx.processor(move |this, ix: usize, _, cx| match ix {
                0 => this.map_head(cx),
                ix => this.moment_row(ix - 1, narrow, cx),
            }),
        );
        let moments = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .children(search)
            .child(match form {
                Some(form) => form,
                None => div()
                    .flex_1()
                    .min_h_0()
                    .child(grouped(
                        Ways::Both,
                        crate::kit::follows(items.size_full(), &map.list),
                    ))
                    .into_any_element(),
            });
        let body = if narrow {
            // There is no room for the footage over the form.
            let footage = (!describes).then(|| v_flex().flex_none().child(player).children(marked));
            v_flex()
                .flex_1()
                .min_h_0()
                .children(footage)
                .child(moments)
                .into_any_element()
        } else {
            h_flex()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .child(
                    v_flex()
                        .w(gpui_kit::relative(0.45))
                        .flex_none()
                        .min_h_0()
                        .border_r_1()
                        .border_color(color(HAIRLINE))
                        .child(player)
                        .children(marked),
                )
                .child(moments)
                .into_any_element()
        };
        Some(
            v_flex()
                .id("footage-map")
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(color(PANEL))
                .child(header)
                .child(body)
                .into_any_element(),
        )
    }

    /// The footage itself, with what plays it and marks points in it.
    fn map_player(&self, map: &FootageMapView, narrow: bool, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = gpui_kit::component::ActiveTheme::theme(&**cx)
            .mono_font_family
            .clone();
        let frame: Option<std::sync::Arc<RenderImage>> =
            map.player.as_ref().and_then(|player| player.frame.clone());
        // Before it plays, its first picture stands in.
        let picture = match frame {
            Some(frame) => Some(ImageSource::Render(frame)),
            None => (map.pictures.get(&Duration::ZERO).cloned().flatten()).map(ImageSource::from),
        };
        let screen = div()
            .bg(gpui_kit::black())
            .overflow_hidden()
            .children(picture.map(|image| img(image).size_full().object_fit(ObjectFit::Contain)));
        let playing = map.is_playing();
        let toggle = tool_button(
            "map-play",
            tr(
                bardo,
                if playing {
                    Text::ReadingPause
                } else {
                    Text::ReadingPlay
                },
            ),
            true,
            false,
        )
        .named_at(Side::Above)
        .child(icon(
            if playing {
                IconName::Pause
            } else {
                IconName::Play
            },
            TEXT,
        ))
        .tipped()
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_map(cx)));
        let at = if map.held {
            Duration::from_secs_f32(map.seek.read(cx).value().start().max(0.))
        } else {
            map.position()
        };
        let time = label(
            format!("{} / {}", fine(bardo, at), fine(bardo, map.asset.duration)),
            TEXT_2,
        )
        .font_family(mono);
        let points = [
            (
                false,
                "map-start",
                Lucide::ArrowRightFromLine,
                Text::FootageMarkStart,
                "I",
            ),
            (
                true,
                "map-end",
                Lucide::ArrowRightToLine,
                Text::FootageMarkEnd,
                "O",
            ),
        ]
        .map(|(end, id, glyph, name, key)| {
            tool_button(
                id,
                SharedString::from(format!("{} ({key})", bardo.text(name))),
                true,
                false,
            )
            .named_at(Side::Above)
            .child(
                gpui_kit::component::Icon::new(glyph)
                    .size_4()
                    .text_color(color(TEXT)),
            )
            .tipped()
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_map_point(end, cx)))
        });
        let error = (map.player.as_ref())
            .and_then(|player| player.player.error())
            .map(|error| match error {
                Text::EditorNoSound => Text::EditorNoSound,
                _ => Text::ReadingCannotPlay,
            });
        let controls = v_flex()
            .flex_none()
            .px_3()
            .py_1p5()
            .gap_1()
            .child(
                div()
                    .relative()
                    .w_full()
                    // What is not played yet: the slider's own line is too
                    // faint for the high contrast themes.
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .child(div().w_full().h_1p5().rounded_full().bg(color(OUTLINE))),
                    )
                    .child(crate::kit::called(
                        "map-seek",
                        tr(bardo, Text::PlayPosition),
                        Slider::new(&map.seek)
                            .horizontal()
                            // In the editor's look, not the app's.
                            .bg(color(ACCENT))
                            .text_color(color(TEXT)),
                    )),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(toggle)
                    .child(time)
                    .child(div().flex_1())
                    .child(grouped(Ways::Row, h_flex().gap_1().children(points))),
            )
            .children(error.map(|error| super::refusal(error, TEXT_2, bardo)));
        if narrow {
            h_flex()
                .flex_none()
                .pl_3()
                .pt_1p5()
                .child(
                    screen
                        .flex_none()
                        .w(px(COMPACT_PLAYER.0))
                        .h(px(COMPACT_PLAYER.1)),
                )
                .child(controls.flex_1().min_w_0())
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .min_h_0()
                .child(screen.flex_1().min_h_0())
                .child(controls)
                .into_any_element()
        }
    }

    /// What is marked, and the way to put it on the cut.
    fn mark_row(
        &self,
        map: &FootageMapView,
        view: &EditorView,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let mark = map.mark?;
        let bardo = self.bardo.read(cx);
        let stretch = map.stretch();
        let says = match (stretch, mark) {
            (Some(stretch), _) => bardo.text_with(
                Text::HighlightMarkRange,
                &[
                    ("from", &fine(bardo, stretch.start)),
                    ("to", &fine(bardo, stretch.end)),
                    ("length", &fine(bardo, stretch.length())),
                ],
            ),
            (None, Mark::Points(Some(from), _)) => {
                bardo.text_with(Text::HighlightMarkFrom, &[("from", &fine(bardo, from))])
            }
            (None, Mark::Points(None, Some(to))) => {
                bardo.text_with(Text::HighlightMarkTo, &[("to", &fine(bardo, to))])
            }
            (None, _) => return None,
        };
        let has_cut = view.timeline.is_some();
        let cut = has_cut && map.unseen.is_none();
        let play = stretch.map(|stretch| {
            tool_button("map-play-mark", tr(bardo, Text::ReadingPlay), true, false)
                .child(icon(IconName::Play, TEXT_2))
                .tipped()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.play_map_from(stretch.start, Some(stretch.end), cx)
                }))
        });
        // An excerpt goes over the voice, or the voice stops for it.
        let excerpts = self.maps_excerpts();
        let marked = (stretch.filter(|_| excerpts))
            .map(|stretch| bardo.marked_excerpt(stretch, map.asset.duration));
        let place = |id: &'static str, text: Text, hint: Text, placing: Placing| {
            // Once it is on the cut, the same mark does not go twice.
            let cut = cut && !map.added;
            add_button(id, tr(bardo, text), cut, placing == Placing::OverVoice)
                .tooltip(crate::kit::tip(tr(bardo, hint)))
                .when(cut, |button| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.add_excerpt(placing, cx);
                    }))
                })
        };
        let places = marked.is_some().then(|| {
            [
                place(
                    "map-in-pause",
                    Text::ExcerptInPause,
                    Text::ExcerptInPauseHint,
                    Placing::InPause,
                ),
                place(
                    "map-over-voice",
                    Text::ExcerptOverVoice,
                    Text::ExcerptOverVoiceHint,
                    Placing::OverVoice,
                ),
            ]
        });
        let add = stretch.filter(|_| !excerpts).map(|_| {
            add_button("map-add", tr(bardo, Text::FootageAdd), cut, !map.added).when(
                cut,
                |button| {
                    button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.add_marked(cx);
                    }))
                },
            )
        });
        let clear = tool_button(
            "map-clear",
            tr(bardo, Text::HighlightMarkClear),
            true,
            false,
        )
        .child(icon(IconName::Close, TEXT_2))
        .tipped()
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_map_mark(cx)));
        let note = if !has_cut && stretch.is_some() {
            Some(Text::FootageNoCut)
        } else {
            (map.added && !excerpts).then_some(Text::FootageAdded)
        };
        Some(
            v_flex()
                .flex_none()
                .px_3()
                .py_1p5()
                .gap_1()
                .border_t_1()
                .border_color(color(HAIRLINE))
                .bg(color(RAISED))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(label(says, TEXT).flex_1())
                        .children(play)
                        .child(clear)
                        .children(add)
                        .children(places.into_iter().flatten()),
                )
                .children(marked.map(|marked| {
                    h_flex()
                        .flex_wrap()
                        .gap_x_2()
                        .child(small(bardo.marked_excerpt_text(&marked), TEXT_2))
                        .children(
                            (bardo.marked_excerpt_notes(&marked).into_iter())
                                .map(|note| small(note, WARNING)),
                        )
                }))
                .children(note.map(|note| small(tr(bardo, note), TEXT_2)))
                .into_any_element(),
        )
    }

    /// What is said of the excerpt just placed, asked for right there.
    fn placed_form(&self, id: CommentaryExcerptId, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let form = self.excerpt_form(id, cx)?;
        let back = add_button("map-described", tr(bardo, Text::ExcerptDone), true, true)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_map_mark(cx)));
        let head = h_flex()
            .flex_none()
            .px_3()
            .py_1p5()
            .gap_3()
            .items_start()
            .border_b_1()
            .border_color(color(HAIRLINE))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(small(tr(bardo, Text::ExcerptAdded), TEXT_2))
                    .children(self.covered_line()),
            )
            .child(back.flex_none());
        Some(
            v_flex()
                .flex_1()
                .min_h_0()
                .child(head)
                .child(
                    div()
                        .id("map-excerpt")
                        .flex_1()
                        .min_h_0()
                        .scrolls_y()
                        .p_3()
                        .child(
                            v_flex()
                                .gap_3()
                                .children(self.excerpt_sound(id, cx))
                                .child(form),
                        ),
                )
                .into_any_element(),
        )
    }

    fn map_search(&self, map: &FootageMapView, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let hint = tr(bardo, Text::ReadingSearch);
        let empty = map.search.read(cx).value().is_empty();
        let asked = !map.search.read(cx).value().trim().is_empty();
        let found = asked.then(|| {
            let says = if map.hits.is_empty() {
                bardo.text(Text::ReadingNotFound).into_owned()
            } else {
                bardo.text_with(
                    Text::ReadingFound,
                    &[
                        ("at", &(map.hit + 1).to_string()),
                        ("count", &map.hits.len().to_string()),
                    ],
                )
            };
            label(says, TEXT_2).flex_none().ml_1()
        });
        let any = !map.hits.is_empty();
        let steps =
            asked.then(|| {
                [
                    (
                        "map-previous-hit",
                        IconName::ChevronUp,
                        Text::ReadingPrevious,
                        -1,
                    ),
                    ("map-next-hit", IconName::ChevronDown, Text::ReadingNext, 1),
                ]
                .map(|(id, glyph, name, by)| {
                    tool_button(id, tr(bardo, name), any, false)
                        .child(icon(glyph, TEXT_2))
                        .tipped()
                        .when(any, |button| {
                            button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.step_map_hit(by, cx)
                            }))
                        })
                })
            });
        h_flex()
            .relative()
            .flex_none()
            .px_3()
            .py_1p5()
            .gap_1()
            .border_b_1()
            .border_color(color(HAIRLINE))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    // The field keeps the focus a click gives it.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        // In the editor's dark look, not the app's.
                        kit::reached(
                            Input::new(&map.search)
                                .aria_label(hint.clone())
                                .small()
                                .bg(color(APP))
                                .text_color(color(TEXT))
                                .border_color(color(OUTLINE)),
                            &map.search,
                        ),
                    )
                    // The field would write its own in the app's ink.
                    .children(empty.then(|| {
                        div()
                            .absolute()
                            .inset_0()
                            .px_2()
                            .flex()
                            .items_center()
                            .child(label(hint, TEXT_3))
                    })),
            )
            .children(found)
            .children(steps.into_iter().flatten())
            .into_any_element()
    }

    /// What reading the footage takes, or how it is going, over its
    /// moments.
    fn map_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(map) = self.map.as_ref() else {
            return div().into_any_element();
        };
        let bardo = self.bardo.read(cx);
        let ask = map.ask.as_ref().map(|(what, estimate)| {
            let what = *what;
            on_app_ground(
                budget_question(
                    "footage-budget",
                    bardo,
                    estimate,
                    cx,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.read_map(what, BudgetConsent::Confirmed, cx)
                    }),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        if let Some(map) = this.map.as_mut() {
                            map.ask = None;
                            map.list.remeasure_items(0..1);
                        }
                        cx.notify();
                    }),
                ),
                cx,
            )
        });
        let problem = map
            .problem
            .map(|problem| super::refusal(problem, ERROR, bardo).into_any_element());
        let says: Vec<AnyElement> = match (&map.status, map.unseen) {
            (_, Some(unseen)) => {
                let again = tool_button(
                    "map-look-again",
                    tr(bardo, Text::FootageLookAgain),
                    true,
                    false,
                )
                .border_1()
                .border_color(color(OUTLINE))
                .child(tr(bardo, Text::FootageLookAgain))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.look_at_map(cx);
                    cx.notify();
                }));
                vec![
                    small(tr(bardo, unseen), ERROR).into_any_element(),
                    h_flex().child(again).into_any_element(),
                ]
            }
            (None, None) => vec![
                h_flex()
                    .gap_2()
                    .child(Spinner::new().small().color(color(TEXT_2)))
                    .child(label(tr(bardo, Text::FootageChecking), TEXT_2))
                    .into_any_element(),
            ],
            (Some(status), None) => self.map_reading(map, status, cx),
        };
        let moments = map.shows_moments();
        let hint = moments.then(|| {
            let hint = if map.map.transcript.text.words.is_empty() {
                Text::FootagePickShotsHint
            } else {
                Text::FootagePickHint
            };
            small(tr(bardo, hint), TEXT_3)
        });
        let nobody = (map.map.transcript.heard && map.map.transcript.text.words.is_empty())
            .then(|| small(tr(bardo, Text::ReadingNobody), TEXT_2));
        v_flex()
            .px_3()
            .py_2()
            .gap_2()
            .children(ask)
            .children(problem)
            .children(says)
            .children(nobody)
            .children(hint)
            .into_any_element()
    }

    fn map_reading(
        &self,
        map: &FootageMapView,
        status: &ReadingStatus,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        if let SourceReadingState::Reading(progress) = status.state {
            let percent = progress.percent();
            let usual = Text::ReadingWorking;
            let says = (status.job.as_ref()).map_or(usual, |job| how_it_goes(job, usual));
            let stop = tool_button("map-stop", tr(bardo, Text::ReadingStop), true, false)
                .border_1()
                .border_color(color(OUTLINE))
                .child(tr(bardo, Text::ReadingStop))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_map_reading(cx)));
            let bar = div()
                .flex_1()
                .h(px(4.))
                .rounded_full()
                .bg(color(RAISED_HOVER))
                .child(
                    div()
                        .h_full()
                        .w(gpui_kit::relative(f32::from(percent) / 100.))
                        .rounded_full()
                        .bg(color(ACCENT)),
                );
            return vec![
                label(tr(bardo, says), TEXT_2).into_any_element(),
                h_flex()
                    .gap_2()
                    .child(bar)
                    .child(label(format!("{percent}%"), TEXT_2))
                    .child(stop)
                    .into_any_element(),
            ];
        }
        if status.state == SourceReadingState::Stopping {
            return vec![
                h_flex()
                    .gap_2()
                    .child(Spinner::new().small().color(color(TEXT_2)))
                    .child(small(tr(bardo, Text::ReadingStopping), TEXT_2))
                    .into_any_element(),
            ];
        }
        let Some(plan) = status.plan.as_ref() else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        let failed = (status.job.as_ref())
            .filter(|job| job.state() == JobState::Failed)
            .and_then(|job| job.failure());
        if let Some(failure) = failed {
            let kept = status.state == SourceReadingState::Partly;
            let says: Vec<String> = [
                Some(Text::ReadingFailed),
                kept.then_some(Text::ReadingKept),
                Some(reading_failure(failure.kind)),
            ]
            .into_iter()
            .flatten()
            .map(|text| bardo.text(text).into_owned())
            .collect();
            lines.push(small(says.join(" "), ERROR).into_any_element());
        }
        let provider = bardo.text(Text::ProviderName(plan.provider));
        let shots_found = status.read.missing_shots(status.range).is_empty();
        let hears = !plan.sound.is_zero();
        let unread = !map.shows_moments();
        if unread && !plan.silent {
            lines.push(small(tr(bardo, Text::FootageUnread), TEXT_2).into_any_element());
        } else if shots_found && hears && !plan.extends {
            lines.push(small(tr(bardo, Text::FootageShotsFound), TEXT_2).into_any_element());
        }
        let sends = if plan.silent {
            bardo.text(Text::ReadingSilent).into_owned()
        } else if !hears {
            bardo.text(Text::ReadingSendsNothing).into_owned()
        } else {
            let text = if plan.extends {
                Text::ReadingSendsRest
            } else {
                Text::ReadingSends
            };
            bardo.text_with(
                text,
                &[
                    ("length", &bardo.clock(plan.sound.as_secs().max(1))),
                    ("provider", &provider),
                ],
            )
        };
        lines.push(small(sends, TEXT_2).into_any_element());
        let missing_key = plan.missing_key.filter(|_| hears);
        if let Some(provider) = missing_key {
            let says = ReadingError::MissingKey(provider).message();
            lines.push(super::refusal(says, TEXT, bardo).into_any_element());
        }
        // The amount in the button, the rest beside it (#875).
        let price = usual_price(bardo, &plan.estimate).filter(|_| hears);
        let (rest, crossings) = match &price {
            Some(price) => (price.rest.clone(), price.crossings.clone()),
            None => Default::default(),
        };
        let button = |id: &'static str, label: SharedString, enabled: bool, leads: bool| {
            tool_button(id, label.clone(), enabled, leads)
                .when(!leads, |button| {
                    button.border_1().border_color(color(OUTLINE))
                })
                .child(label)
        };
        let read = |what: FootageReading| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.read_map(what, BudgetConsent::Ask, cx)
            })
        };
        let speech = hears.then(|| {
            let text = if plan.extends {
                Text::ReadingStartMore
            } else if shots_found {
                Text::FootageReadSpeech
            } else {
                Text::FootageRead
            };
            let can = missing_key.is_none() && map.ask.is_none();
            let label = match price.as_ref().and_then(|price| price.amount.as_ref()) {
                Some(amount) => format!("{} · {amount}", bardo.text(text)).into(),
                None => tr(bardo, text),
            };
            button("map-read", label, can, true).when(can, |button| {
                button.on_click(read(FootageReading::SpeechAndShots))
            })
        });
        // On its own when there is nothing to hear.
        let shots = (!shots_found).then(|| {
            let text = if hears {
                Text::FootageShots
            } else {
                Text::FootageFindShots
            };
            button("map-shots", tr(bardo, text), true, !hears).on_click(read(FootageReading::Shots))
        });
        lines.push(
            h_flex()
                .relative()
                .flex_wrap()
                .gap_2()
                .items_center()
                .children(speech)
                .children(rest.map(|rest| small(rest, TEXT_2)))
                .children(shots)
                .into_any_element(),
        );
        lines.extend(
            (crossings.into_iter()).map(|crossing| small(crossing, WARNING).into_any_element()),
        );
        lines
    }

    /// One moment: its picture, when it is, and what is said in it.
    fn moment_row(&mut self, index: usize, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let at = (self.map.as_ref())
            .and_then(|map| map.map.moments.get(index))
            .map(|moment| moment.picture_at());
        if let Some(at) = at {
            self.want_picture(at, cx);
        }
        let (Some(map), Some(at)) = (self.map.as_ref(), at) else {
            return div().into_any_element();
        };
        let bardo = self.bardo.read(cx);
        let read = Rc::clone(&map.map);
        let moment = &read.moments[index];
        let start = moment.stretch.start;
        let heard = map.is_playing() && map.heard.1 == Some(index);
        let marked = map.mark.is_some_and(|mark| mark.holds_moment(index));
        let (width, height) = if narrow { COMPACT_PICTURE } else { PICTURE };
        let span = format!(
            "{} – {}",
            bardo.clock(start.as_secs()),
            bardo.clock(moment.stretch.end.as_secs())
        );
        let picture = press(
            ("moment-picture", index),
            format!("{}: {span}", bardo.text(Text::FootageMarkMoment)),
        )
        .ringed(color(TEXT), px(3.))
        .chosen(marked)
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(3.))
        .overflow_hidden()
        .bg(color(RAISED))
        .border_1()
        .border_color(color(if marked { ACCENT } else { HAIRLINE }))
        .cursor_pointer()
        .hover(|style| style.border_color(color(ACCENT)))
        .children(
            (map.pictures.get(&at).cloned().flatten())
                .map(|path| img(path).size_full().object_fit(ObjectFit::Cover)),
        )
        .tooltip(crate::kit::tip(tr(bardo, Text::FootageMarkMoment)))
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            this.moment_picked(index, event.modifiers().shift, cx)
        }));
        let time = press(
            ("moment-time", index),
            format!("{}: {span}", bardo.text(Text::ReadingPlay)),
        )
        .ringed(color(TEXT), px(3.))
        .clear_ring()
        .text_size(px(11.))
        .text_color(color(if heard { ACCENT } else { TEXT_3 }))
        .cursor_pointer()
        .hover(|style| style.text_color(color(TEXT)))
        .child(SharedString::from(span))
        .on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| this.play_map_from(start, None, cx)),
        );
        let row = h_flex()
            .w_full()
            .items_start()
            .px_2()
            .py_1p5()
            .gap_2()
            .rounded(px(4.))
            .when(marked, |row| row.bg(color(ACCENT).opacity(0.12)))
            .when(heard && !marked, |row| row.bg(color(RAISED)))
            .child(picture)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(time)
                    .children(self.moment_words(map, index, cx)),
            );
        div().w_full().px_1().child(row).into_any_element()
    }

    /// What is said in a moment, each word a place to play from; `None`
    /// where nothing is.
    fn moment_words(
        &self,
        map: &FootageMapView,
        index: usize,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let (line, words, sounds) = moment_line(&map.map, index, |told| match sound_name(told) {
            Some(name) => bardo.text(name).into_owned(),
            None => told.to_owned(),
        });
        if line.is_empty() {
            return None;
        }
        let playing = map.is_playing().then_some(map.heard.0).flatten();
        let mark = HighlightStyle {
            background_color: Some(color(ACCENT).opacity(MARKED)),
            ..HighlightStyle::default()
        };
        let holds = |word: usize| map.mark.is_some_and(|mark| mark.holds_word(word));
        let mut styled: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        for (position, (at, word)) in words.iter().enumerate() {
            let hit = map.hits.partition_point(|hit| hit.end <= *word);
            let found = map.hits.get(hit).is_some_and(|hit| hit.contains(word));
            // What is marked runs on over the spaces between its words.
            if position > 0 && holds(*word) && holds(words[position - 1].1) {
                styled.push((words[position - 1].0.end..at.start, mark));
            }
            let style = if playing == Some(*word) {
                Some(HighlightStyle {
                    color: Some(color(APP)),
                    background_color: Some(color(ACCENT)),
                    ..HighlightStyle::default()
                })
            } else if found && hit == map.hit {
                Some(HighlightStyle {
                    color: Some(color(APP)),
                    background_color: Some(color(TEXT)),
                    ..HighlightStyle::default()
                })
            } else if found {
                Some(HighlightStyle {
                    background_color: Some(color(RAISED_HOVER)),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(color(TEXT_2)),
                        wavy: false,
                    }),
                    ..HighlightStyle::default()
                })
            } else {
                holds(*word).then_some(mark)
            };
            styled.extend(style.map(|style| (at.clone(), style)));
        }
        styled.extend(sounds.into_iter().map(|at| {
            let quiet = HighlightStyle {
                color: Some(color(TEXT_3)),
                ..HighlightStyle::default()
            };
            (at, quiet)
        }));
        styled.sort_by_key(|(at, _)| at.start);
        let line = SharedString::from(line);
        let body = StyledText::new(line.clone()).with_highlights(styled);
        // A click is told from where it lands: one shorter than a frame
        // counts too.
        let layout = body.layout().clone();
        let starts: Vec<(usize, usize)> =
            words.iter().map(|(at, word)| (at.start, *word)).collect();
        let word_at = Rc::new(move |position| {
            let at = layout
                .index_for_position(position)
                .unwrap_or_else(|nearest| nearest);
            let after = starts.partition_point(|(start, _)| *start <= at);
            starts.get(after.saturating_sub(1)).map(|(_, word)| *word)
        });
        let press = cx.listener({
            let word_at = Rc::clone(&word_at);
            move |this, event: &MouseDownEvent, _, cx| {
                if let Some(word) = word_at(event.position) {
                    this.map_word_pressed(word, event.modifiers.shift, cx);
                }
            }
        });
        let drag = cx.listener({
            let word_at = Rc::clone(&word_at);
            move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    if let Some(map) = this.map.as_mut() {
                        map.pressed = None;
                    }
                } else if let Some(word) = word_at(event.position) {
                    this.map_word_dragged(word, cx);
                }
            }
        });
        let let_go = || {
            cx.listener(|this: &mut Self, _: &MouseUpEvent, _, _| {
                if let Some(map) = this.map.as_mut() {
                    map.pressed = None;
                }
            })
        };
        let play = cx.listener(move |this, event: &ClickEvent, _, cx| {
            if let Some(word) = word_at(event.position()) {
                this.map_word_clicked(word, cx);
            }
        });
        Some(
            div()
                .id(("moment-words", index))
                .w_full()
                .whitespace_normal()
                .text_size(px(12.))
                .text_color(color(TEXT))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, press)
                .on_mouse_move(drag)
                .on_mouse_up(MouseButton::Left, let_go())
                .on_mouse_up_out(MouseButton::Left, let_go())
                .on_press(As::Button, line, play)
                .child(body)
                .into_any_element(),
        )
    }
}

/// A line of small text that wraps.
/// A button that puts what is marked on the cut; the `first` thing to do
/// stands out.
fn add_button(id: &'static str, text: SharedString, enabled: bool, first: bool) -> Press {
    press(id, text.clone())
        .ringed(color(TEXT), px(4.))
        .when(enabled && first, Press::clear_ring)
        .flex_none()
        .h(px(28.))
        .px_3()
        .flex()
        .items_center()
        .rounded(px(4.))
        .text_size(px(12.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .map(|button| {
            if enabled && first {
                button.bg(color(ACCENT)).text_color(color(APP))
            } else {
                button
                    .border_1()
                    .border_color(color(OUTLINE))
                    .text_color(color(TEXT_2))
            }
        })
        .child(text)
        .map(|button| {
            if enabled {
                button.cursor_pointer().hover(|style| style.opacity(0.9))
            } else {
                button.opacity(0.5)
            }
        })
}

fn small(text: impl Into<SharedString>, ink: super::EditorColor) -> gpui_kit::Div {
    div()
        .text_size(px(11.))
        .text_color(color(ink))
        .child(text.into())
}

/// The line of a moment, with where in it each of its words is, and its
/// sounds.
#[allow(clippy::type_complexity)]
fn moment_line(
    map: &FootageMap,
    index: usize,
    sound: impl Fn(&str) -> String,
) -> (String, Vec<(Range<usize>, usize)>, Vec<Range<usize>>) {
    let text = &map.transcript.text;
    let moment = &map.moments[index];
    let (mut line, mut words, mut sounds) = (String::new(), Vec::new(), Vec::new());
    let mut heard = moment.sounds.clone().peekable();
    let add = |line: &mut String, piece: &str| {
        if !line.is_empty() {
            line.push(' ');
        }
        let start = line.len();
        line.push_str(piece);
        start..line.len()
    };
    let said = |index: usize| format!("[{}]", sound(text.sounds[index].text.trim()));
    for word in moment.words.clone() {
        while let Some(index) =
            heard.next_if(|index| text.sounds[*index].start < text.words[word].start)
        {
            sounds.push(add(&mut line, &said(index)));
        }
        words.push((add(&mut line, text.words[word].text.trim()), word));
    }
    for index in heard {
        sounds.push(add(&mut line, &said(index)));
    }
    (line, words, sounds)
}

#[cfg(test)]
mod tests {
    use bardo_app::SourceTranscript;
    use bardo_app::bardo_domain::{HeardSound, ReadText, ReadWord, footage_moments};

    use super::*;

    fn map() -> FootageMap {
        let at = Duration::from_secs;
        let word = |text: &str, start| ReadWord {
            text: text.into(),
            start: at(start),
            end: at(start + 1),
            speaker: None,
        };
        let text = ReadText {
            words: vec![word("Olá,", 1), word("você!", 4), word("Tchau.", 12)],
            sounds: vec![HeardSound {
                text: "laughter".into(),
                start: at(2),
                end: at(3),
            }],
            shots: vec![at(10)],
            passages: Vec::new(),
        };
        let range = SourceRange {
            start: Duration::ZERO,
            end: at(20),
        };
        FootageMap {
            moments: footage_moments(&text, range),
            transcript: SourceTranscript {
                text,
                ..SourceTranscript::default()
            },
        }
    }

    #[test]
    fn a_moment_reads_with_its_sounds_in_their_place() {
        let (line, words, sounds) = moment_line(&map(), 0, str::to_uppercase);
        assert_eq!(line, "Olá, [LAUGHTER] você!");
        let shown: Vec<_> = (words.iter())
            .map(|(at, word)| (&line[at.clone()], *word))
            .collect();
        assert_eq!(shown, [("Olá,", 0), ("você!", 1)]);
        assert_eq!(&line[sounds[0].clone()], "[LAUGHTER]");
    }

    #[test]
    fn what_is_marked_is_a_stretch_whichever_way_it_was_picked() {
        let at = Duration::from_secs;
        let stretch = |mark: Mark| mark.stretch(&map()).map(|it| (it.start, it.end));
        assert_eq!(stretch(Mark::Moments(1, 0)), Some((at(0), at(20))));
        assert_eq!(stretch(Mark::Words(1, 0)), Some((at(1), at(5))));
        assert_eq!(
            stretch(Mark::Points(Some(at(3)), Some(at(9)))),
            Some((at(3), at(9)))
        );
        assert_eq!(stretch(Mark::Points(Some(at(3)), None)), None);
        assert_eq!(stretch(Mark::Moments(0, 7)), None);
    }
}
