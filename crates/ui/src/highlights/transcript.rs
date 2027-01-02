//! The *Transcript* tab of a source video (#706): what reading it takes,
//! its progress, who speaks, and the words, searched and played from. A
//! transcript may run for hours, so its passages are drawn as they are
//! scrolled to; the source's player stays at the foot.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::kit::Button;
use bardo_app::bardo_domain::{
    HighlightEnd, HighlightId, Job, JobState, Person, Piece, ReadStretches, ReadText, SourceRange,
    SourceVideoId, may_be_highlight,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, ControlPlayer, Destination, ReadingError, ReadingPlan,
    ReadingStatus, SourceReadingState, SourceTranscript, SpendEstimate, Text, TourAnchor, WayOut,
    reading_failure, sound_name,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, HighlightStyle, ImageSource, InteractiveText,
    ListAlignment, ListOffset, ListState, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, RenderImage, SharedString, StyledText, Subscription, UnderlineStyle,
    Window, div, img, list,
};

use super::HighlightsScreen;
use crate::icons::Lucide;
use crate::kit::{self, Tone};
use crate::kit::{As, Spoken as _, TextRoles as _};
use crate::parts::{Inspector, More, MoreItem, ShownPlace};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};
use crate::{guide, kit::Tabs, layout};

/// How many people are listed before the rest wait behind a link.
const PEOPLE_SHOWN: usize = 4;
/// What stands in the words where the shot changes.
const SHOT_MARK: &str = "│";
/// How far past the screen passages are drawn, in pixels.
const OVERDRAW: f32 = 400.;
/// The widest a person's name field is.
const NAME_WIDTH: f32 = 240.;
/// How much of the accent lies under the words marked.
const MARKED: f32 = 0.3;
/// How wide the time a person speaks is.
const TALK_WIDTH: f32 = 52.;
/// The player's picture, at its two sizes: how high, and the most it is
/// wide.
const SMALL: (f32, f32) = (72., 128.);
const LARGE: (f32, f32) = (240., 427.);
/// The small one in a narrow window, where the player keeps to one line.
const NARROW: (f32, f32) = (32., 57.);
/// A window narrower than this is narrow for the player.
const NARROW_WINDOW: f32 = 800.;
/// And a record narrower than this, however wide the window.
const NARROW_BAR: f32 = 440.;
/// What the player's buttons and its time take beside the picture, the
/// space between them included.
const CONTROLS: f32 = 300.;
/// The same in a narrow window, where they take two lines and the time is
/// short.
const NARROW_CONTROLS: f32 = 200.;
/// The most of the window's height the picture takes: the words stay in
/// sight in a small one.
const PICTURE_SHARE: f32 = 0.25;
/// The same for a picture with its buttons under it, them included, and
/// how high they are with the space over them.
const STACKED_SHARE: f32 = 0.3;
const STACKED_CONTROLS: f32 = 76.;

/// How large the player's picture is drawn, `height` high when there is
/// room for it, and whether its buttons go under it: beside it they leave
/// more of the words in sight.
fn picture_size(
    (height, most): (f32, f32),
    shape: f32,
    bar: f32,
    room: f32,
    controls: f32,
) -> (f32, f32, bool) {
    let held = |height: f32| ((height * shape).min(most), height);
    let (width, beside) = held(height.min(room * PICTURE_SHARE));
    if bar >= width + controls {
        return (width, beside, false);
    }
    let stacked = (room * STACKED_SHARE - STACKED_CONTROLS).max(SMALL.0);
    let (width, height) = held(beside.min(stacked));
    (width, height, true)
}

pub(super) fn is_narrow(window: &Window) -> bool {
    crate::appearance::measure(window.viewport_size().width) < NARROW_WINDOW
}

/// The seconds between the two times shown for a stretch, both without
/// their fractions.
pub(super) fn shown_length(stretch: SourceRange) -> u64 {
    stretch.end.as_secs() - stretch.start.as_secs()
}

/// What stands over a job's progress: `usual`, or that it waits to try
/// again.
pub(crate) fn how_it_goes(job: &Job, usual: Text) -> Text {
    if job.state() == JobState::Queued && job.retry_at().is_some() {
        Text::ReadingTryingAgain
    } else {
        usual
    }
}

/// The way to the keys, by the other buttons of a job that failed for want
/// of one. What it lacked is in its details: a job keeps no provider.
pub(crate) fn open_keys(id: &'static str, bardo: &bardo_app::Bardo) -> Button {
    kit::way_out(id, WayOut::Keys, kit::Rank::Secondary, bardo)
}

/// The source's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SourceTab {
    #[default]
    Details,
    Highlights,
    Transcript,
}

impl SourceTab {
    /// The tab a control is on; `None` for one both show.
    pub(super) fn holding(control: Control) -> Option<Self> {
        match control {
            Control::SourceFile
            | Control::SourceLink
            | Control::SourceCredit
            | Control::SourceActions => Some(Self::Details),
            Control::SourceFind
            | Control::SourceBatch
            | Control::BatchTouches
            | Control::BatchSound
            | Control::BatchLanguages
            | Control::SourceResults
            | Control::SourcePosting
            | Control::SourceHighlights => Some(Self::Highlights),
            Control::SourceRead
            | Control::SourcePeople
            | Control::SourceSearch
            | Control::SourceMark => Some(Self::Transcript),
            _ => None,
        }
    }
}

pub(crate) struct Player {
    pub(crate) player: ControlPlayer,
    pub(crate) frame: Option<Arc<RenderImage>>,
}

impl Player {
    pub(crate) fn new(player: ControlPlayer) -> Self {
        Self {
            player,
            frame: None,
        }
    }

    /// Moves it on, and swaps in a new picture when one is due.
    pub(crate) fn advance(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(frame) = self.player.tick(Instant::now()) {
            let size = frame.size;
            // RenderImage holds BGRA in an RGBA-typed buffer; no swizzle.
            if let Some(buffer) = image::RgbaImage::from_raw(size.width, size.height, frame.bgra) {
                let next = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                if let Some(old) = self.frame.replace(next) {
                    cx.drop_image(old, Some(window));
                }
            }
        }
    }

    /// Frees it with its picture, and stops its sound.
    pub(crate) fn free(self, window: &mut Window, cx: &mut App) {
        if let Some(frame) = self.frame {
            cx.drop_image(frame, Some(window));
        }
    }
}

/// The line under the player's buttons that shows and sets where it is.
struct Seek {
    state: Entity<SliderState>,
    /// How long the file is.
    length: Duration,
    /// The user holds it: playing does not move it.
    held: bool,
    _moved: Subscription,
}

/// What is being marked as a highlight by hand.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    /// Words of the transcript, from the first to the last, in the order
    /// they were picked.
    Words(usize, usize),
    /// Moments of the player, the second one once it is given.
    Points(Option<Duration>, Option<Duration>),
}

impl Mark {
    fn holds(&self, word: usize) -> bool {
        matches!(self, Self::Words(one, other) if (*one.min(other)..=*one.max(other)).contains(&word))
    }

    /// The stretch marked so far; `None` until both of its ends are.
    fn stretch(&self, text: &ReadText) -> Option<SourceRange> {
        let (one, other) = match self {
            Self::Words(one, other) => {
                let words = [one.min(other), one.max(other)].map(|word| text.words.get(*word));
                (words[0]?.start, words[1]?.end)
            }
            Self::Points(one, other) => ((*one)?, (*other)?),
        };
        Some(SourceRange {
            start: one.min(other),
            end: one.max(other),
        })
    }
}

/// A stretch being played: it stops at its end.
#[derive(Debug, Clone, Copy)]
struct Until {
    highlight: Option<HighlightId>,
    end: Duration,
}

/// A person's name field.
struct NameField {
    input: Entity<InputState>,
    _typed: Subscription,
}

pub(super) struct Transcript {
    source: Option<SourceVideoId>,
    status: Option<ReadingStatus>,
    /// What the text below was read at.
    seen: Option<(SourceRange, ReadStretches)>,
    text: Rc<SourceTranscript>,
    /// The head, then a passage per item.
    list: ListState,
    search: Entity<InputState>,
    /// Where what is searched for is said, as ranges of words.
    hits: Vec<Range<usize>>,
    /// The one shown.
    hit: usize,
    names: HashMap<u32, NameField>,
    all_people: bool,
    ask: Option<SpendEstimate>,
    problem: Option<Text>,
    player: Option<Player>,
    seek: Option<Seek>,
    pub(super) large: bool,
    /// The word last heard while playing.
    heard: Option<usize>,
    until: Option<Until>,
    mark: Option<Mark>,
    /// The word clicked last: a mark by *Shift* starts there.
    clicked: Option<usize>,
    /// The word the button went down on, while it is held: a drag that
    /// began elsewhere, as on the seek line, marks nothing.
    pressed: Option<usize>,
    /// The button went down on a word and picks to another: letting go
    /// is no click.
    picking: bool,
    revision: u64,
    _searched: Subscription,
}

impl Transcript {
    pub(super) fn new(window: &mut Window, cx: &mut Context<HighlightsScreen>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let searched = cx.subscribe_in(&search, window, |this, _, event, _, cx| match event {
            InputEvent::Change => this.search_changed(cx),
            InputEvent::PressEnter { secondary, .. } => {
                this.step_hit(if *secondary { -1 } else { 1 }, cx)
            }
            _ => {}
        });
        Self {
            source: None,
            status: None,
            seen: None,
            text: Rc::default(),
            list: ListState::new(1, ListAlignment::Top, kit::fixed(OVERDRAW)),
            search,
            hits: Vec::new(),
            hit: 0,
            names: HashMap::new(),
            all_people: false,
            ask: None,
            problem: None,
            player: None,
            seek: None,
            large: false,
            heard: None,
            until: None,
            mark: None,
            clicked: None,
            pressed: None,
            picking: false,
            revision: 0,
            _searched: searched,
        }
    }

    /// The search field's placeholder follows the interface language.
    pub(super) fn relabel(&self, placeholder: SharedString, window: &mut Window, cx: &mut App) {
        self.search.update(cx, |search, cx| {
            search.set_placeholder(placeholder, window, cx)
        });
    }

    /// The end of a highlight moved: played, it stops there.
    pub(super) fn end_moved(&mut self, highlight: HighlightId, end: Duration) {
        if let Some(until) = self.until.as_mut()
            && until.highlight == Some(highlight)
        {
            until.end = end;
        }
    }

    /// Whether a word is on screen to show.
    fn has_text(&self) -> bool {
        !self.text.text.passages.is_empty()
    }
}

/// A passage as one run of text, and where each of its pieces is in it.
fn passage_line(
    text: &SourceTranscript,
    passage: usize,
    sound: impl Fn(&str) -> String,
) -> (String, Vec<(Range<usize>, Piece)>) {
    let mut line = String::new();
    let mut pieces = Vec::new();
    for piece in &text.text.passages[passage].pieces {
        if !line.is_empty() {
            line.push(' ');
        }
        let start = line.len();
        match piece {
            Piece::Word(index) => line.push_str(text.text.words[*index].text.trim()),
            Piece::Sound(index) => {
                line.push('[');
                line.push_str(&sound(text.text.sounds[*index].text.trim()));
                line.push(']');
            }
            Piece::Shot(_) => line.push_str(SHOT_MARK),
        }
        pieces.push((start..line.len(), *piece));
    }
    (line, pieces)
}

/// Whether `item` is on screen, `whole` or some of it. The list measures
/// an item only once it was near the screen, so what it says of one is
/// only so when all between it and the top were measured too.
pub(crate) fn in_sight(list: &ListState, item: usize, whole: bool) -> bool {
    let top = list.logical_scroll_top().item_ix;
    if item < top || !(top..item).all(|ix| list.bounds_for_item(ix).is_some()) {
        return false;
    }
    let screen = list.viewport_bounds();
    list.bounds_for_item(item).is_some_and(|item| {
        if whole {
            item.top() >= screen.top() && item.bottom() <= screen.bottom()
        } else {
            item.top() < screen.bottom() && item.bottom() > screen.top()
        }
    })
}

/// Scrolls to `item`, unless all of it is on screen.
pub(crate) fn reveal(list: &ListState, item: usize) {
    if !in_sight(list, item, true) {
        list.scroll_to(ListOffset {
            item_ix: item,
            offset_in_item: kit::fixed(0.),
        });
    }
}

/// How a person is called: by the name given, or by number.
pub(crate) fn called(bardo: &Bardo, number: u32, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => bardo.text_with(Text::ReadingSpeaker, &[("number", &number.to_string())]),
    }
}

impl HighlightsScreen {
    /// Shows what the open form's source has: another source, or none.
    pub(super) fn show_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_transcript(window, cx);
        self.show_finding(window, cx);
    }

    fn show_transcript(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.form.id();
        if self.transcript.source != source {
            self.keep_names(cx);
            self.close_player(window, cx);
            let tab = &mut self.transcript;
            tab.source = source;
            tab.status = None;
            tab.seen = None;
            tab.text = Rc::default();
            tab.names.clear();
            tab.all_people = false;
            tab.ask = None;
            tab.problem = None;
            tab.mark = None;
            tab.clicked = None;
            tab.pressed = None;
            tab.hits.clear();
            tab.list.reset(1);
            tab.search
                .update(cx, |search, cx| search.set_value("", window, cx));
            tab.seek = None;
        }
        self.load_transcript(false, cx);
        self.make_seek(window, cx);
    }

    /// Asks again how the reading stands, and for the words when more of
    /// them are read, or `anew`.
    fn load_transcript(&mut self, anew: bool, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.transcript.revision = bardo.jobs_revision();
        let Some(source) = self.transcript.source else {
            return;
        };
        let status = match bardo.reading_status(source) {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!("the reading of a source was not read: {error}");
                self.transcript.problem = Some(Text::ReadingNotLoaded);
                return;
            }
        };
        let seen = Some((status.range, status.read.clone()));
        let load = anew || self.transcript.seen != seen;
        self.transcript.status = Some(status);
        if load {
            match bardo.source_transcript(source) {
                Ok(text) => {
                    let tab = &mut self.transcript;
                    let before = tab.text.text.passages.len();
                    let after = text.text.passages.len();
                    // The words it counted may be others now.
                    if text.text.words != tab.text.text.words {
                        tab.clicked = None;
                        tab.pressed = None;
                        tab.mark = tab.mark.filter(|mark| matches!(mark, Mark::Points(..)));
                    }
                    tab.text = Rc::new(text);
                    tab.seen = seen;
                    // More of it was read: where the user reads stays.
                    if before == after {
                        tab.list.remeasure();
                    } else {
                        let at = tab.list.logical_scroll_top();
                        tab.list.reset(after + 1);
                        tab.list.scroll_to(at);
                    }
                    self.find(cx);
                }
                Err(error) => {
                    tracing::warn!("a transcript was not read: {error}");
                    self.transcript.problem = Some(Text::ReadingNotLoaded);
                }
            }
        } else {
            self.transcript.list.remeasure_items(0..1);
        }
    }

    /// Follows the jobs: a reading that moved shows how far it is and what
    /// it added, and so does its source's row.
    pub(super) fn poll_reading(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        // The last request of a stopped reading ends with no word of it.
        let stopping = self
            .transcript
            .status
            .as_ref()
            .is_some_and(|status| status.state == SourceReadingState::Stopping)
            || self
                .rows
                .iter()
                .any(|row| row.reading == SourceReadingState::Stopping)
            // So does a stopped search, of whichever source.
            || self.rows.iter().any(|row| row.finding);
        // Out of sight nothing is asked: the first look back catches up.
        if (revision == self.transcript.revision && !stopping)
            || cx.try_global::<ShownPlace>() != Some(&ShownPlace(Destination::Highlights))
        {
            return;
        }
        self.transcript.revision = revision;
        self.refresh_rows(cx);
        self.load_transcript(false, cx);
        if self.finding_moved(cx) {
            self.load_finding(cx);
        } else if self.batch_moves() || self.batch_asks() || self.posts_move() {
            self.load_batch(cx);
        }
        self.read_texts(true, cx);
        cx.notify();
    }

    /// What each source's row says of its reading, its highlights and its
    /// credit, which a search may fill.
    pub(super) fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let now = self.bardo.read(cx).source_videos().unwrap_or_default();
        for row in &mut self.rows {
            if let Some(now) = now.iter().find(|now| now.id == row.id) {
                row.reading = now.reading;
                row.finding = now.finding;
                row.suggested = now.suggested;
                if Some(row.id) == self.form.id()
                    && (row.author != now.author || row.title != now.title)
                {
                    self.credit_moved = true;
                }
                row.title.clone_from(&now.title);
                row.author.clone_from(&now.author);
                row.credited = now.credited;
            }
        }
    }

    fn read_source(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(source) = self.transcript.source else {
            return;
        };
        let started = self.bardo.read(cx).read_source(source, consent);
        let tab = &mut self.transcript;
        tab.problem = None;
        tab.ask = None;
        match started {
            Ok(_) => {}
            Err(ReadingError::OverBudget(estimate)) => tab.ask = Some(estimate),
            Err(error) => {
                tracing::info!("a source is not read: {error}");
                tab.problem = Some(error.message());
            }
        }
        self.poll_reading(cx);
        self.transcript.list.remeasure_items(0..1);
        cx.notify();
    }

    fn stop_reading(&mut self, cx: &mut Context<Self>) {
        let job = self
            .transcript
            .status
            .as_ref()
            .and_then(|status| status.job.as_ref())
            .map(|job| job.id());
        if let Some(job) = job
            && let Err(error) = self.bardo.read(cx).cancel_job(job)
        {
            tracing::info!("a reading was not stopped: {error}");
        }
        self.poll_reading(cx);
        cx.notify();
    }

    // Who speaks.

    /// A name field per person, made as they are first shown.
    fn name_field(
        &mut self,
        person: &Person,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let number = person.number;
        if let Some(field) = self.transcript.names.get(&number) {
            return field.input.clone();
        }
        let name = person.name.clone().unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let typed = cx.subscribe_in(&input, window, move |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.name_person(number, cx);
            }
        });
        self.transcript.names.insert(
            number,
            NameField {
                input: input.clone(),
                _typed: typed,
            },
        );
        input
    }

    /// Saves the names typed and not left yet: their fields are about to
    /// go.
    fn keep_names(&mut self, cx: &mut Context<Self>) {
        let numbers: Vec<u32> = self.transcript.names.keys().copied().collect();
        for number in numbers {
            self.name_person(number, cx);
        }
    }

    fn name_person(&mut self, number: u32, cx: &mut Context<Self>) {
        let (Some(source), Some(field)) =
            (self.transcript.source, self.transcript.names.get(&number))
        else {
            return;
        };
        let name = field.input.read(cx).value();
        if name.trim() == self.transcript.text.name(number).unwrap_or_default() {
            return;
        }
        let named = self.bardo.read(cx).name_speaker(source, number, &name);
        self.speakers_changed(named, cx);
    }

    fn speakers_changed(&mut self, changed: Result<(), ReadingError>, cx: &mut Context<Self>) {
        self.transcript.problem = changed.err().map(|error| {
            tracing::info!("a speaker was not changed: {error}");
            error.message()
        });
        self.load_transcript(true, cx);
        cx.notify();
    }

    fn join_people(&mut self, number: u32, other: u32, cx: &mut Context<Self>) {
        let Some(source) = self.transcript.source else {
            return;
        };
        self.keep_names(cx);
        let joined = self.bardo.read(cx).join_speakers(source, number, other);
        // Either may have another name now: their fields are made again.
        self.transcript.names.remove(&number);
        self.transcript.names.remove(&other);
        self.speakers_changed(joined, cx);
    }

    fn separate_person(&mut self, number: u32, cx: &mut Context<Self>) {
        let Some(source) = self.transcript.source else {
            return;
        };
        self.keep_names(cx);
        let separated = self.bardo.read(cx).separate_speaker(source, number);
        self.transcript.names.remove(&number);
        self.speakers_changed(separated, cx);
    }

    // Searching.

    fn find(&mut self, cx: &App) {
        let asked = self.transcript.search.read(cx).value();
        let tab = &mut self.transcript;
        tab.hits = tab.text.text.find(&asked);
        tab.hit = tab.hit.min(tab.hits.len().saturating_sub(1));
    }

    fn search_changed(&mut self, cx: &mut Context<Self>) {
        self.transcript.hit = 0;
        self.find(cx);
        self.show_hit();
        cx.notify();
    }

    fn step_hit(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.transcript.hits.len() as isize;
        if count == 0 {
            return;
        }
        self.transcript.hit = (self.transcript.hit as isize + by).rem_euclid(count) as usize;
        self.show_hit();
        cx.notify();
    }

    fn show_hit(&mut self) {
        let tab = &self.transcript;
        if let Some(passage) = tab
            .hits
            .get(tab.hit)
            .and_then(|hit| tab.text.text.passage_of(hit.start))
        {
            reveal(&tab.list, passage + 1);
        }
    }

    // Playing.

    /// Frees the player with its picture, and stops its sound.
    pub(super) fn close_player(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(player) = self.transcript.player.take() {
            player.free(window, cx);
        }
        self.transcript.heard = None;
        self.transcript.until = None;
        self.close_results(window, cx);
    }

    /// Stops the sound when nobody sees the player any more.
    pub fn stop_playing(&mut self, cx: &mut App) {
        self.stop_results();
        self.stop_held();
        self.batch.stop_soundtrack(cx);
        if let Some(player) = self.transcript.player.as_mut() {
            player.player.stop();
        }
    }

    pub fn is_playing(&self) -> bool {
        self.plays_source() || self.plays_held()
    }

    fn plays_source(&self) -> bool {
        self.transcript
            .player
            .as_ref()
            .is_some_and(|player| player.player.is_playing())
    }

    fn with_player(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut ControlPlayer)) {
        let Some(source) = self.transcript.source else {
            return;
        };
        self.leave_results();
        if self.transcript.player.is_none() {
            match self.bardo.read(cx).source_player(source) {
                Ok(player) => {
                    self.transcript.player = Some(Player::new(player));
                }
                Err(error) => {
                    self.transcript.problem = Some(error.message());
                    self.finding.say(error.message());
                    cx.notify();
                    return;
                }
            }
        }
        if let Some(player) = self.transcript.player.as_mut() {
            act(&mut player.player);
        }
        cx.notify();
    }

    /// The line of the open source's file, once per file.
    fn make_seek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let length = self.pristine.file().map(|file| file.facts.length);
        let tab = &mut self.transcript;
        if tab.seek.as_ref().map(|seek| seek.length) == length {
            return;
        }
        let start = tab
            .status
            .as_ref()
            .map_or(Duration::ZERO, |status| status.range.start);
        tab.seek = length.map(|length| {
            let state = cx.new(|_| {
                SliderState::new()
                    .min(0.)
                    .max(length.as_secs_f32().max(1.))
                    .step(1.)
                    .default_value(start.as_secs_f32())
            });
            let moved = cx.subscribe_in(&state, window, |this, _, event, _, cx| match event {
                SliderEvent::Change(_) => {
                    if let Some(seek) = this.transcript.seek.as_mut() {
                        seek.held = true;
                    }
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    if let Some(seek) = this.transcript.seek.as_mut() {
                        seek.held = false;
                    }
                    this.play_from(Duration::from_secs_f32(value.start().max(0.)), cx);
                }
            });
            Seek {
                state,
                length,
                held: false,
                _moved: moved,
            }
        });
    }

    fn play_from(&mut self, at: Duration, cx: &mut Context<Self>) {
        self.transcript.until = None;
        self.with_player(cx, |player| player.play_from(at));
    }

    /// Whether the highlight is what plays now.
    pub(super) fn plays(&self, highlight: HighlightId) -> bool {
        self.plays_stretch(Some(highlight))
    }

    fn plays_stretch(&self, highlight: Option<HighlightId>) -> bool {
        self.plays_source()
            && self
                .transcript
                .until
                .is_some_and(|until| until.highlight == highlight)
    }

    /// Plays a stretch from its start to its end, or stops it.
    pub(super) fn play_stretch(
        &mut self,
        highlight: Option<HighlightId>,
        stretch: SourceRange,
        cx: &mut Context<Self>,
    ) {
        if self.plays_stretch(highlight) {
            self.stop_playing(cx);
            cx.notify();
            return;
        }
        self.with_player(cx, |player| player.play_from(stretch.start));
        self.transcript.until = Some(Until {
            highlight,
            end: stretch.end,
        });
    }

    // Marking.

    /// The button went down on a word: with *Shift*, the words from the
    /// one clicked last are marked.
    fn word_pressed(&mut self, word: usize, shift: bool, cx: &mut Context<Self>) {
        let tab = &mut self.transcript;
        tab.picking = false;
        match tab.clicked.filter(|_| shift) {
            Some(from) => {
                tab.pressed = Some(from);
                tab.picking = true;
                tab.mark = Some(Mark::Words(from, word));
                cx.notify();
            }
            None => {
                tab.pressed = Some(word);
                tab.clicked = Some(word);
            }
        }
    }

    /// The pointer moved to a word with the button down.
    fn word_dragged(&mut self, word: usize, cx: &mut Context<Self>) {
        let tab = &mut self.transcript;
        let Some(from) = tab.pressed else {
            return;
        };
        if (tab.picking || word != from) && tab.mark != Some(Mark::Words(from, word)) {
            tab.picking = true;
            tab.mark = Some(Mark::Words(from, word));
            cx.notify();
        }
    }

    /// A click on a word plays from it, unless it ended a mark.
    fn word_clicked(&mut self, word: usize, cx: &mut Context<Self>) {
        let tab = &mut self.transcript;
        if std::mem::take(&mut tab.picking) {
            return;
        }
        if matches!(tab.mark, Some(Mark::Words(..))) {
            tab.mark = None;
        }
        let at = tab.text.text.words.get(word).map(|word| word.start);
        if let Some(at) = at {
            self.play_from(at, cx);
        }
    }

    /// Marks where the player is as an end of a highlight.
    fn mark_point(&mut self, end: HighlightEnd, cx: &mut Context<Self>) {
        let at = self.player_position();
        let (one, other) = match self.transcript.mark {
            Some(Mark::Points(one, other)) => (one, other),
            _ => (None, None),
        };
        self.transcript.mark = Some(match end {
            HighlightEnd::Start => Mark::Points(Some(at), other.filter(|other| *other > at)),
            HighlightEnd::End => Mark::Points(one.filter(|one| *one < at), Some(at)),
        });
        cx.notify();
    }

    /// Where the player is, or would start from.
    fn player_position(&self) -> Duration {
        let tab = &self.transcript;
        tab.player.as_ref().map_or_else(
            || {
                tab.status
                    .as_ref()
                    .map_or(Duration::ZERO, |status| status.range.start)
            },
            |player| player.player.position(),
        )
    }

    fn clear_mark(&mut self, cx: &mut Context<Self>) {
        self.transcript.mark = None;
        self.transcript.picking = false;
        cx.notify();
    }

    /// Makes a highlight of what is marked, and opens it in its tab.
    fn mark_highlight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(source), Some(mark)) = (self.transcript.source, self.transcript.mark) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let marked = match mark {
            Mark::Words(one, other) => bardo.mark_words(source, one, other),
            Mark::Points(Some(one), Some(other)) => bardo.mark_highlight(source, one, other),
            Mark::Points(..) => return,
        };
        match marked {
            Ok(id) => {
                self.clear_mark(cx);
                self.show_marked(id, window, cx);
            }
            Err(error) => {
                tracing::info!("no highlight was marked: {error}");
                self.transcript.problem = Some(error.message());
                self.finding.say(error.message());
                cx.notify();
            }
        }
    }

    pub(super) fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        self.with_player(cx, |player| {
            if player.is_playing() {
                player.stop();
            } else {
                player.resume();
            }
        });
    }

    /// Moves the player on, swaps in a new picture when one is due, and
    /// keeps the passage being heard in sight while the user follows it.
    pub(super) fn advance_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(player) = self.transcript.player.as_mut() else {
            return;
        };
        if !player.player.needs_ticks() {
            return;
        }
        player.advance(window, cx);
        let tab = &mut self.transcript;
        if let (Some(player), Some(until)) = (tab.player.as_mut(), tab.until)
            && player.player.is_playing()
            && player.player.position() >= until.end
        {
            player.player.stop();
            tab.until = None;
        }
        if let (Some(player), Some(seek)) = (&tab.player, &tab.seek)
            && !seek.held
        {
            let at = player.player.position().as_secs_f32();
            seek.state
                .update(cx, |state, cx| state.set_value(at, window, cx));
        }
        let heard = tab
            .player
            .as_ref()
            .and_then(|player| tab.text.text.word_at(player.player.position()));
        if heard != tab.heard {
            let passage =
                |word: Option<usize>| word.and_then(|word| tab.text.text.passage_of(word));
            let (from, to) = (passage(tab.heard), passage(heard));
            if from != to
                && let Some(to) = to
                && from.is_none_or(|from| in_sight(&tab.list, from + 1, false))
            {
                reveal(&tab.list, to + 1);
            }
            tab.heard = heard;
        }
        window.request_animation_frame();
    }

    // Drawing.

    /// The source's tabs; none while a source is being added.
    pub(super) fn source_tabs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.form.id()?;
        let bardo = self.bardo.read(cx);
        let screen = cx.entity().downgrade();
        let tabs = Tabs {
            id: "source-tabs",
            labels: vec![
                tr(bardo, Text::ReadingTabDetails),
                tr(bardo, Text::HighlightsTab),
                tr(bardo, Text::ReadingTabTranscript),
            ],
            selected: self.tab as usize,
            on_pick: Rc::new(move |ix, window, cx| {
                let _ = screen.update(cx, |this, cx| {
                    let tab = match ix {
                        0 => SourceTab::Details,
                        1 => SourceTab::Highlights,
                        _ => SourceTab::Transcript,
                    };
                    this.choose_tab(tab, window, cx);
                });
            }),
            more: tr(bardo, Text::TabsMore),
        };
        Some(
            kit::anchor_in(
                TourAnchor::Control(Control::SourceTabs),
                kit::tab_row(tabs, cx),
                None,
            )
            .into_any_element(),
        )
    }

    /// The user picks a tab: it stays from one source to the next.
    pub(super) fn choose_tab(
        &mut self,
        tab: SourceTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_picked = true;
        self.pick_tab(tab, window, cx);
    }

    pub(super) fn pick_tab(&mut self, tab: SourceTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        // Only *Highlights* shows the results' player.
        self.close_results(window, cx);
        self.form_scroll.set_offset(Default::default());
        self.opened.ask();
        match tab {
            SourceTab::Details => {
                self.close_player(window, cx);
                // A search may have found whom to credit.
                self.refresh_form(window, cx);
            }
            SourceTab::Highlights | SourceTab::Transcript => self.show_tabs(window, cx),
        }
        cx.notify();
    }

    /// The *Transcript* tab, under the source's tabs.
    pub(super) fn transcript_inspector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Inspector {
        // There is nothing to hear, nor a player to mark with.
        if self.awaits_file() {
            let needs = self.needs_file("choose-to-read", Text::ReadingNeedsFile, None, cx);
            return Inspector::new(vec![needs.into_any_element()]);
        }
        self.advance_player(window, cx);
        let has_text = self.transcript.has_text();
        let search = has_text.then(|| self.search_row(cx));
        let problem = self
            .transcript
            .problem
            .map(|text| kit::said(Tone::Danger, text, self.bardo.read(cx), cx).into_any_element());
        let mut inspector = Inspector::new(problem.into_iter().chain(search).collect());
        if has_text {
            // The head scrolls away with the words.
            let items = list(
                self.transcript.list.clone(),
                cx.processor(|this, ix: usize, window, cx| match ix {
                    0 => div()
                        .pb_4()
                        .child(this.transcript_head(window, cx))
                        .into_any_element(),
                    ix => this.passage(ix - 1, cx),
                }),
            );
            inspector.fill =
                Some(kit::follows(items.size_full(), &self.transcript.list).into_any_element());
        } else {
            inspector.body.push(self.transcript_head(window, cx));
        }
        inspector.pinned = self.player_foot(window, cx);
        inspector
    }

    fn search_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let tab = &self.transcript;
        let asked = !tab.search.read(cx).value().trim().is_empty();
        let found = asked.then(|| {
            let text = if tab.hits.is_empty() {
                tr(bardo, Text::ReadingNotFound)
            } else {
                SharedString::from(bardo.text_with(
                    Text::ReadingFound,
                    &[
                        ("at", &(tab.hit + 1).to_string()),
                        ("count", &tab.hits.len().to_string()),
                    ],
                ))
            };
            div()
                .flex_none()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        });
        let step = |id: &'static str, icon, name, by: isize| {
            kit::icon_button(id, icon, tr(bardo, name), kit::Rank::Quiet)
                .disabled(tab.hits.is_empty())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.step_hit(by, cx)))
        };
        // The way through what is found comes with something to find.
        let steps = asked.then(|| {
            [
                step(
                    "previous-hit",
                    IconName::ChevronUp,
                    Text::ReadingPrevious,
                    -1,
                ),
                step("next-hit", IconName::ChevronDown, Text::ReadingNext, 1),
            ]
        });
        kit::anchor(
            TourAnchor::Control(Control::SourceSearch),
            h_flex()
                .gap_2()
                .items_center()
                .child(div().flex_1().min_w_0().child(kit::input(&tab.search)))
                .children(found)
                .children(steps.into_iter().flatten()),
        )
        .into_any_element()
    }

    /// What reading the source takes or how it is going, and who speaks.
    fn transcript_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let reading = self.reading_state(cx);
        let ask = self.transcript.ask.as_ref().map(|estimate| {
            budget_question(
                "reading-budget",
                self.bardo.read(cx),
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.read_source(BudgetConsent::Confirmed, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.transcript.ask = None;
                    this.transcript.list.remeasure_items(0..1);
                    cx.notify();
                }),
            )
        });
        let people = self.people(window, cx);
        let bardo = self.bardo.read(cx);
        let text = &self.transcript.text;
        let nobody = (text.heard && text.text.words.is_empty())
            .then(|| kit::notice(Tone::Neutral, tr(bardo, Text::ReadingNobody), cx));
        let untold = text
            .untold
            .iter()
            .flat_map(|untold| {
                [
                    (untold.speakers, Text::ReadingNoSpeakers),
                    (untold.sounds, Text::ReadingNoSounds),
                ]
                .into_iter()
                .filter(|(missing, _)| *missing)
                .map(|(_, text)| {
                    bardo.text_with(
                        text,
                        &[("provider", &bardo.text(Text::ProviderName(untold.provider)))],
                    )
                })
            })
            .map(|note| kit::field_note(note, cx));
        let marking = self.transcript.has_text().then(|| {
            guide::note(
                bardo,
                "mark-hint",
                tr(bardo, Text::HighlightMarkHint),
                guide::refs::HIGHLIGHTS_MARK,
                cx,
            )
        });
        v_flex()
            .gap_4()
            .children(ask)
            .children(reading)
            .children(nobody)
            .children(people)
            .children(untold)
            .children(marking)
            .into_any_element()
    }

    fn reading_state(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let status = self.transcript.status.as_ref()?;
        if let SourceReadingState::Reading(progress) = status.state {
            return Some(self.reading_progress(status.job.as_ref(), progress.percent(), cx));
        }
        if status.state == SourceReadingState::Stopping {
            let text = tr(self.bardo.read(cx), Text::ReadingStopping);
            return Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().text_body().child(text))
                    .into_any_element(),
            );
        }
        let kept = status.state == SourceReadingState::Partly;
        let plan = status.plan.as_ref()?;
        let bardo = self.bardo.read(cx);
        let failed = status
            .job
            .as_ref()
            .filter(|job| job.state() == JobState::Failed)
            .and_then(|job| job.failure())
            .map(|failure| {
                v_flex()
                    .gap_1()
                    .child(kit::notice(
                        Tone::Danger,
                        SharedString::from(
                            [
                                Some(Text::ReadingFailed),
                                kept.then_some(Text::ReadingKept),
                                Some(reading_failure(failure.kind)),
                            ]
                            .into_iter()
                            .flatten()
                            .map(|text| bardo.text(text).into_owned())
                            .collect::<Vec<_>>()
                            .join(" "),
                        ),
                        cx,
                    ))
                    .child(kit::details(
                        "reading-failure",
                        tr(bardo, Text::Details),
                        vec![SharedString::from(failure.detail.clone())],
                    ))
            });
        Some(
            v_flex()
                .gap_3()
                .children(failed)
                .child(kit::anchor(
                    TourAnchor::Control(Control::SourceRead),
                    self.reading_offer(plan, cx),
                ))
                .into_any_element(),
        )
    }

    fn reading_progress(
        &self,
        job: Option<&Job>,
        percent: u8,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let says = job.map_or(Text::ReadingWorking, |job| {
            how_it_goes(job, Text::ReadingWorking)
        });
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_1()
            .child(div().text_body().child(tr(bardo, says)))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(kit::progress(
                        "reading-progress",
                        f32::from(percent),
                        None,
                        cx,
                    )))
                    .child(
                        div()
                            .text_caption()
                            .text_color(cx.theme().muted_foreground)
                            .child(SharedString::from(format!("{percent}%"))),
                    )
                    .child(
                        kit::button(
                            "stop-reading",
                            tr(bardo, Text::ReadingStop),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_reading(cx))),
                    ),
            )
            .into_any_element()
    }

    /// The way out of a file that is not where it was.
    pub(super) fn locate_button(&self, id: &'static str, cx: &Context<Self>) -> Button {
        kit::button(
            id,
            tr(self.bardo.read(cx), Text::SourceLocate),
            kit::lead_if(true, kit::Lead::Decision),
        )
        // What comes of it, or a question, shows in Details.
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.pick_tab(SourceTab::Details, window, cx);
            this.choose(window, cx);
        }))
    }

    /// The action, with what leaves the computer and what it costs; or
    /// what holds it back, with the way out.
    fn reading_offer(&self, plan: &ReadingPlan, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let provider = bardo.text(Text::ProviderName(plan.provider));
        let missing_file = self.is_missing();
        let held = if missing_file {
            Some(Text::ReadingFileMissing)
        } else {
            plan.missing_key
                .map(|provider| ReadingError::MissingKey(provider).message())
        };
        let locate = missing_file.then(|| self.locate_button("locate-to-read", cx));
        let sends = if plan.silent {
            bardo.text(Text::ReadingSilent).into_owned()
        } else if plan.sound.is_zero() {
            bardo.text(Text::ReadingSendsNothing).into_owned()
        } else {
            bardo.text_with(
                Text::ReadingSends,
                &[
                    ("length", &bardo.clock(plan.sound.as_secs())),
                    ("provider", &provider),
                ],
            )
        };
        let cannot = [
            (!plan.tells.speakers, Text::ReadingNoSpeakers),
            (!plan.tells.sounds, Text::ReadingNoSounds),
        ]
        .into_iter()
        .filter(|(missing, _)| *missing && !plan.sound.is_zero())
        .map(|(_, text)| bardo.text_with(text, &[("provider", &provider)]));
        // With words there already, one line, and the rest behind its mark.
        let (hint, said): (Option<AnyElement>, Vec<AnyElement>) = if plan.silent {
            (None, vec![kit::field_note(sends, cx).into_any_element()])
        } else if plan.extends {
            let line = if plan.sound.is_zero() {
                sends.clone()
            } else {
                bardo.text_with(
                    Text::ReadingSendsRest,
                    &[
                        ("length", &bardo.clock(plan.sound.as_secs())),
                        ("provider", &provider),
                    ],
                )
            };
            let more = (!plan.sound.is_zero()).then(|| {
                let more: Vec<String> = [Text::ReadingExtends]
                    .map(|text| bardo.text(text).into_owned())
                    .into_iter()
                    .chain([sends.clone()])
                    .chain(cannot)
                    .collect();
                guide::info(
                    bardo,
                    "reading-rest-info",
                    more.join(" ").into(),
                    guide::refs::HIGHLIGHTS_READING,
                )
            });
            let line = h_flex()
                .gap_1()
                .items_center()
                .child(kit::field_note(line, cx))
                .children(more)
                .into_any_element();
            (None, vec![line])
        } else {
            let hint = guide::note(
                bardo,
                "reading-hint",
                tr(bardo, Text::ReadingHint),
                guide::refs::HIGHLIGHTS_READING,
                cx,
            );
            let said = std::iter::once(sends)
                .chain(cannot)
                .map(|text| kit::field_note(text, cx).into_any_element())
                .collect();
            (Some(hint.into_any_element()), said)
        };
        let label = if plan.extends {
            Text::ReadingStartMore
        } else {
            Text::ReadingStart
        };
        let start = kit::paid(
            "read-source",
            tr(bardo, label),
            kit::lead_if(
                held.is_none() && self.transcript.ask.is_none() && !plan.silent,
                kit::Lead::Decision,
            ),
            (!plan.sound.is_zero() && !missing_file)
                .then(|| usual_price(bardo, &plan.estimate))
                .flatten(),
        )
        .disabled(held.is_some() || self.transcript.ask.is_some())
        .on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| this.read_source(BudgetConsent::Ask, cx)),
        );

        // Nothing can be sent of a file that is away.
        let said = if missing_file { Vec::new() } else { said };
        v_flex()
            .gap_2()
            .children(hint)
            .children(said)
            .children(held.map(|text| kit::said(Tone::Warning, text, bardo, cx)))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .children(locate)
                    .child(start),
            )
            .into_any_element()
    }

    /// Who speaks, whoever speaks the most first: a name to type, and who
    /// is the same person.
    fn people(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = Rc::clone(&self.transcript.text);
        let people = text.by_talk();
        if people.is_empty() {
            return None;
        }
        let shown = if self.transcript.all_people {
            people.len()
        } else {
            people.len().min(PEOPLE_SHOWN)
        };
        let rows: Vec<AnyElement> = people[..shown]
            .iter()
            .map(|person| {
                let input = self.name_field(person, window, cx);
                let placeholder = called(self.bardo.read(cx), person.number, None);
                input.update(cx, |input, cx| {
                    input.set_placeholder(placeholder, window, cx)
                });
                self.person_row(person, &people, &input, cx)
            })
            .collect();
        let bardo = self.bardo.read(cx);
        let fold = (people.len() > PEOPLE_SHOWN).then(|| {
            let label = if self.transcript.all_people {
                tr(bardo, Text::ReadingFewerPeople)
            } else {
                SharedString::from(bardo.text_with(
                    Text::ReadingAllPeople,
                    &[("count", &people.len().to_string())],
                ))
            };
            h_flex().child(kit::link("all-people", label).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.transcript.all_people = !this.transcript.all_people;
                    this.transcript.list.remeasure_items(0..1);
                    cx.notify();
                },
            )))
        });
        Some(
            kit::anchor(
                TourAnchor::Control(Control::SourcePeople),
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(kit::section_heading(tr(bardo, Text::ReadingPeople)))
                            .child(guide::info(
                                bardo,
                                "reading-people-info",
                                tr(bardo, Text::ReadingPeopleHint),
                                guide::refs::HIGHLIGHTS_SPEAKERS,
                            )),
                    )
                    .children(rows)
                    .children(fold),
            )
            .into_any_element(),
        )
    }

    fn person_row(
        &self,
        person: &Person,
        people: &[&Person],
        input: &Entity<InputState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let number = person.number;
        let name = called(bardo, number, person.name.as_deref());
        let also = (!person.joined.is_empty()).then(|| {
            let joined: Vec<String> = person
                .joined
                .iter()
                .map(|number| called(bardo, *number, None))
                .collect();
            let also = bardo.text_with(Text::ReadingAlso, &[("names", &joined.join(", "))]);
            kit::field_note(also, cx)
        });
        let screen = cx.entity().downgrade();
        let mut items: Vec<MoreItem> = people
            .iter()
            .filter(|other| other.number != number)
            .map(|other| {
                let (screen, other) = (screen.clone(), *other);
                let into = other.number;
                MoreItem::new(
                    bardo.text_with(
                        Text::ReadingSamePerson,
                        &[("name", &called(bardo, into, other.name.as_deref()))],
                    ),
                    None,
                    move |_, cx| {
                        let _ = screen.update(cx, |this, cx| this.join_people(number, into, cx));
                    },
                )
            })
            .collect();
        for (ix, joined) in person.joined.iter().copied().enumerate() {
            let screen = screen.clone();
            let mut item = MoreItem::new(
                bardo.text_with(
                    Text::ReadingSeparate,
                    &[("name", &called(bardo, joined, None))],
                ),
                None,
                move |_, cx| {
                    let _ = screen.update(cx, |this, cx| this.separate_person(joined, cx));
                },
            );
            item.separated = ix == 0 && people.len() > 1;
            items.push(item);
        }
        let menu = (!items.is_empty()).then(|| {
            kit::more_menu(More {
                back: None,
                id: ("person-more", number as usize).into(),
                name: bardo
                    .text_with(Text::ReadingSpeakerMenu, &[("name", &name)])
                    .into(),
                items,
            })
        });
        let row = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(kit::scaled(NAME_WIDTH))
                    .child(kit::input(input)),
            )
            .children(menu)
            .child(
                // Wide enough for hours: the fields line up.
                div()
                    .flex_none()
                    .w(kit::scaled(TALK_WIDTH))
                    .text_right()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(SharedString::from(bardo.clock(person.talk.as_secs()))),
            );
        v_flex()
            .gap_1()
            .child(row)
            .children(also)
            .into_any_element()
    }

    /// What one person says in one go: when, who, and the words, each a
    /// place to play from.
    fn passage(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let tab = &self.transcript;
        let text = Rc::clone(&tab.text);
        let Some(passage) = text.text.passages.get(ix) else {
            return div().into_any_element();
        };
        let bardo = self.bardo.read(cx);
        let tokens = crate::appearance::look(cx).tokens;
        let muted = cx.theme().muted_foreground;
        let (line, pieces) = passage_line(&text, ix, |told| match sound_name(told) {
            Some(name) => bardo.text(name).into_owned(),
            None => told.to_owned(),
        });
        let playing = self.is_playing().then_some(tab.heard).flatten();
        let mut styled = Vec::new();
        let mut ended = None;
        let mut words = Vec::new();
        // Clear of the word heard, which is the accent whole, and of what
        // the search found, in every theme.
        let marked = HighlightStyle {
            background_color: Some(tokens.accent.opacity(MARKED)),
            underline: Some(UnderlineStyle {
                thickness: kit::fixed(1.),
                color: Some(tokens.accent),
                wavy: false,
            }),
            ..HighlightStyle::default()
        };
        for (at, piece) in &pieces {
            let style = match piece {
                Piece::Word(word) => {
                    words.push((at.start, *word));
                    let hit = tab.hits.partition_point(|hit| hit.end <= *word);
                    let found = tab.hits.get(hit).is_some_and(|range| range.contains(word));
                    if playing == Some(*word) {
                        Some(HighlightStyle {
                            color: Some(tokens.on_accent),
                            background_color: Some(tokens.accent),
                            ..HighlightStyle::default()
                        })
                    } else if found {
                        let current = hit == tab.hit;
                        Some(if current {
                            // The text's own colors turned over: apart from
                            // the word heard, which has the accent, in
                            // every theme.
                            HighlightStyle {
                                color: Some(cx.theme().background),
                                background_color: Some(cx.theme().foreground),
                                ..HighlightStyle::default()
                            }
                        } else {
                            HighlightStyle {
                                background_color: Some(tokens.selected),
                                underline: Some(UnderlineStyle {
                                    thickness: kit::fixed(1.),
                                    color: Some(muted),
                                    wavy: false,
                                }),
                                ..HighlightStyle::default()
                            }
                        })
                    } else if tab.mark.is_some_and(|mark| mark.holds(*word)) {
                        Some(marked)
                    } else {
                        None
                    }
                }
                Piece::Sound(_) | Piece::Shot(_) => Some(HighlightStyle {
                    color: Some(muted),
                    ..HighlightStyle::default()
                }),
            };
            // What is marked runs on over the spaces between its words.
            if let (Some(before), Piece::Word(word)) = (ended, piece)
                && tab.mark.is_some_and(|mark| mark.holds(*word))
            {
                styled.push((before..at.start, marked));
            }
            ended = match piece {
                Piece::Word(word) if tab.mark.is_some_and(|mark| mark.holds(*word)) => Some(at.end),
                _ => None,
            };
            styled.extend(style.map(|style| (at.clone(), style)));
        }
        let shots: Vec<Range<usize>> = pieces
            .iter()
            .filter(|(_, piece)| matches!(piece, Piece::Shot(_)))
            .map(|(at, _)| at.clone())
            .collect();
        let shot_tip = tr(bardo, Text::ReadingShotMark);
        let line = SharedString::from(line);
        let body = StyledText::new(line.clone()).with_highlights(styled);
        // A click is told from where it lands, not by `InteractiveText`,
        // which misses one shorter than a frame: a tap, or a tool's.
        let layout = body.layout().clone();
        // Beside the words it is of the nearest one.
        let word_at = Rc::new(move |position| {
            let at = layout
                .index_for_position(position)
                .unwrap_or_else(|nearest| nearest);
            let after = words.partition_point(|(start, _)| *start <= at);
            words.get(after.saturating_sub(1)).map(|(_, word)| *word)
        });
        let press = cx.listener({
            let word_at = Rc::clone(&word_at);
            move |this, event: &MouseDownEvent, _, cx| {
                if let Some(word) = word_at(event.position) {
                    this.word_pressed(word, event.modifiers.shift, cx);
                }
            }
        });
        let drag = cx.listener({
            let word_at = Rc::clone(&word_at);
            move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.transcript.pressed = None;
                } else if let Some(word) = word_at(event.position) {
                    this.word_dragged(word, cx);
                }
            }
        });
        // Wherever it is let go: over another passage, or out of the words.
        let let_go = || {
            cx.listener(|this: &mut Self, _: &MouseUpEvent, _, _| this.transcript.pressed = None)
        };
        let (up, up_out) = (let_go(), let_go());
        let play = cx.listener(move |this, event: &ClickEvent, _, cx| {
            if let Some(word) = word_at(event.position()) {
                this.word_clicked(word, cx);
            }
        });
        let body = InteractiveText::new(("passage", ix), body).tooltip(move |at, window, cx| {
            shots
                .iter()
                .any(|shot| shot.contains(&at))
                .then(|| kit::tip(shot_tip.clone())(window, cx))
        });
        let start = passage.start;
        let time = kit::link(("play-passage", ix), bardo.clock(start.as_secs()))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.play_from(start, cx)));
        let who = passage.speaker.map(|number| {
            div()
                .min_w_0()
                .truncate()
                .text_body()
                .font_semibold()
                .child(SharedString::from(called(bardo, number, text.name(number))))
        });
        v_flex()
            .pb_4()
            .gap_1()
            .child(h_flex().gap_2().items_center().children(who).child(time))
            .child(
                div()
                    .id(("passage-words", ix))
                    .text_body()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, press)
                    .on_mouse_move(drag)
                    .on_mouse_up(MouseButton::Left, up)
                    .on_mouse_up_out(MouseButton::Left, up_out)
                    .on_press(As::Button, line, play)
                    .child(body),
            )
            .into_any_element()
    }

    /// What stays at the foot of the tabs: what is being marked, over the
    /// player.
    pub(super) fn player_foot(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let mark = self.mark_bar(is_narrow(window), cx);
        let player = self.player_bar(window, cx);
        if mark.is_none() {
            return player;
        }
        Some(
            v_flex()
                .w_full()
                .gap_2()
                .children(mark)
                .children(player)
                .into_any_element(),
        )
    }

    /// What is marked so far, and the way to make a highlight of it.
    fn mark_bar(&self, narrow: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = &self.transcript;
        let mark = tab.mark?;
        let bardo = self.bardo.read(cx);
        let stretch = mark.stretch(&tab.text.text);
        let says = match (stretch, mark) {
            // All of it on one line, over the words being marked.
            (Some(stretch), _) if narrow => format!(
                "{}–{}",
                bardo.clock(stretch.start.as_secs()),
                bardo.clock(stretch.end.as_secs())
            ),
            (Some(stretch), _) => bardo.text_with(
                Text::HighlightMarkRange,
                &[
                    ("from", &bardo.clock(stretch.start.as_secs())),
                    ("to", &bardo.clock(stretch.end.as_secs())),
                    ("length", &bardo.clock(shown_length(stretch))),
                ],
            ),
            (None, Mark::Points(None, Some(to))) => {
                bardo.text_with(Text::HighlightMarkTo, &[("to", &bardo.clock(to.as_secs()))])
            }
            (None, Mark::Points(Some(from), _)) => bardo.text_with(
                Text::HighlightMarkFrom,
                &[("from", &bardo.clock(from.as_secs()))],
            ),
            (None, _) => return None,
        };
        let fits = stretch.is_some_and(may_be_highlight);
        let refused = stretch.is_some() && !fits;
        let limits =
            (refused && narrow).then(|| kit::field_note(tr(bardo, Text::HighlightMarkLimits), cx));
        let why = (refused && !narrow)
            .then(|| kit::field_note(tr(bardo, Text::HighlightStretchRefused), cx));
        let playing = self.plays_stretch(None);
        // In a narrow window the player's own button plays it.
        let heard = stretch.filter(|_| !narrow && !self.is_missing());
        let play = heard.map(|stretch| {
            let (icon, name) = if playing {
                (IconName::Pause, Text::ReadingPause)
            } else {
                (IconName::Play, Text::ReadingPlay)
            };
            kit::icon_button("play-mark", icon, tr(bardo, name), kit::Rank::Quiet).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.play_stretch(None, stretch, cx)
                }),
            )
        });
        let make = stretch.filter(|_| limits.is_none()).map(|_| {
            let says = if narrow {
                Text::HighlightMarkShort
            } else {
                Text::HighlightMark
            };
            kit::button(
                "mark-highlight",
                tr(bardo, says),
                kit::lead_if(fits, kit::Lead::Decision),
            )
            .disabled(!fits)
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.mark_highlight(window, cx)),
            )
        });
        let clear = kit::icon_button(
            "clear-mark",
            IconName::Close,
            tr(bardo, Text::HighlightMarkClear),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_mark(cx)));
        Some(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .when(narrow, |says| says.flex_1())
                                .min_w_0()
                                .text_body()
                                .child(SharedString::from(says)),
                        )
                        .children(play)
                        .when(!narrow, |bar| bar.child(div().flex_1()))
                        .children(limits)
                        .children(make)
                        .child(clear),
                )
                .children(why)
                .into_any_element(),
        )
    }

    /// The source's player: its picture, and what plays and stops it.
    fn player_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let source = self.transcript.source?;
        if self.is_missing() {
            return None;
        }
        let row = self.rows.iter().find(|row| row.id == source)?;
        self.transcript.status.as_ref()?;
        let bardo = self.bardo.read(cx);
        let tab = &self.transcript;
        let player = tab.player.as_ref();
        let facts = &self.pristine.file()?.facts;
        // Beside the list and the jobs panel it may have less than a small
        // window gives it.
        let narrow = is_narrow(window) || layout::filled_record(cx) < NARROW_BAR;
        let (height, most) = match (tab.large, narrow) {
            (true, _) => LARGE,
            (false, false) => SMALL,
            (false, true) => NARROW,
        };
        let room = crate::appearance::measure(window.viewport_size().height);
        let controls = if narrow { NARROW_CONTROLS } else { CONTROLS };
        let (width, height, under) = picture_size(
            (height, most),
            facts.width as f32 / facts.height.max(1) as f32,
            layout::filled_record(cx),
            room,
            controls,
        );
        // The small one always has its buttons beside it.
        let under = tab.large && under;
        // Before it plays, its row's picture stands in.
        let picture = match player.and_then(|player| player.frame.clone()) {
            Some(frame) => Some(ImageSource::Render(frame)),
            None => self
                .miniatures
                .ready_at(row.path.as_deref(), row.miniature_at())
                .map(ImageSource::from),
        };
        let screen = div()
            .flex_none()
            .w(kit::scaled(width))
            .h(kit::scaled(height))
            .max_w_full()
            .bg(gpui_kit::black())
            .rounded_md()
            .overflow_hidden()
            .children(
                picture.map(|picture| img(picture).size_full().object_fit(ObjectFit::Contain)),
            );
        let playing = self.is_playing();
        // What is marked has no button of its own in a narrow window.
        let marked = tab
            .mark
            .filter(|_| narrow)
            .and_then(|mark| mark.stretch(&tab.text.text));
        let toggle = kit::icon_button(
            "play-source",
            if playing {
                IconName::Pause
            } else {
                IconName::Play
            },
            tr(
                bardo,
                if playing {
                    Text::ReadingPause
                } else {
                    Text::ReadingPlay
                },
            ),
            kit::Rank::Secondary,
        )
        .on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| match marked {
                Some(stretch) if !playing => this.play_stretch(None, stretch, cx),
                _ => this.toggle_playing(cx),
            }),
        );
        let size = kit::icon_button(
            "source-picture-size",
            if tab.large {
                IconName::Minimize
            } else {
                IconName::Maximize
            },
            tr(
                bardo,
                if tab.large {
                    Text::ReadingSmaller
                } else {
                    Text::ReadingLarger
                },
            ),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.transcript.large = !this.transcript.large;
            cx.notify();
        }));
        let position = self.player_position();
        // Where a held line would play from.
        let position = tab
            .seek
            .as_ref()
            .filter(|seek| seek.held)
            .map_or(position, |seek| {
                Duration::from_secs_f32(seek.state.read(cx).value().start().max(0.))
            });
        let at = bardo.clock(position.as_secs());
        let time = div()
            .flex_none()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(SharedString::from(if narrow {
                at
            } else {
                format!("{at} / {}", bardo.clock(facts.length.as_secs()))
            }));
        let error = player.and_then(|player| player.player.error()).copied();
        // It plays all the same: a mark, and nothing moves.
        let silent = (error == Some(Text::EditorNoSound)).then(|| {
            div()
                .id("source-no-sound")
                .flex_none()
                .tooltip(kit::tip(tr(bardo, Text::EditorNoSound)))
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .small()
                        .text_color(cx.theme().warning),
                )
        });
        let failed = error
            .filter(|error| *error != Text::EditorNoSound)
            .map(|_| kit::field_note(tr(bardo, Text::ReadingCannotPlay), cx));
        let points = [
            (
                HighlightEnd::Start,
                "mark-start",
                Lucide::ArrowRightFromLine,
                Text::HighlightMarkStart,
            ),
            (
                HighlightEnd::End,
                "mark-end",
                Lucide::ArrowRightToLine,
                Text::HighlightMarkEnd,
            ),
        ]
        .map(|(end, id, icon, name)| {
            kit::icon_button(id, icon, tr(bardo, name), kit::Rank::Quiet)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_point(end, cx)))
        });
        let marks = kit::anchor(
            TourAnchor::Control(Control::SourceMark),
            h_flex().children(points),
        )
        .flex_none();
        let line = tab.seek.as_ref().map(|seek| {
            let line = Slider::new(&seek.state).horizontal();
            kit::called("reading-seek", tr(bardo, Text::PlayPosition), line)
        });
        let above = h_flex()
            .gap_2()
            .items_center()
            .child(toggle)
            .child(time)
            .child(div().flex_1());
        // In a narrow window not all fit beside the picture: what is left
        // over goes to the end of the seek line.
        let (above, below) = if narrow {
            (
                above.child(marks),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().children(line))
                    .children(silent)
                    .child(size),
            )
        } else {
            (
                above.children(silent).child(marks).child(size),
                h_flex().child(div().flex_1().min_w_0().children(line)),
            )
        };
        let controls = v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(above)
            .child(below)
            .children(failed);
        // A large picture may leave no room beside it, in a small window or
        // in one that a larger interface fills.
        let bar = if under {
            v_flex()
                .items_start()
                .child(screen)
                .child(controls.w_full())
        } else {
            // While words are marked in a narrow window, they are what
            // there is to see.
            let marking = narrow && matches!(tab.mark, Some(Mark::Words(..)));
            h_flex()
                .items_center()
                .when(!marking, |bar| bar.child(screen))
                .child(controls)
        };
        let bar = bar
            .w_full()
            .gap_3()
            .debug_selector(|| "source-player".to_owned());
        Some(bar.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::{HeardSound, Passage, ReadText, ReadWord};

    use super::*;

    #[test]
    fn a_large_picture_leaves_the_words_in_sight() {
        let wide = 16. / 9.;
        // A low window whose record has room for the buttons beside it.
        let (width, height, under) = picture_size(LARGE, wide, 560., 600., NARROW_CONTROLS);
        assert!(!under && height == 150. && width < 560. - NARROW_CONTROLS);
        // With no room beside it, it gives some of its height to them.
        let (_, height, under) = picture_size(LARGE, wide, 400., 600., NARROW_CONTROLS);
        assert!(under && height + STACKED_CONTROLS <= 0.3 * 600. + 1.);
        // Never smaller than the small one of a wide window.
        let (_, height, under) = picture_size(LARGE, wide, 300., 400., NARROW_CONTROLS);
        assert!(under && height == SMALL.0);
        // A tall window shows all of it.
        let (_, height, _) = picture_size(LARGE, wide, 400., 1_400., NARROW_CONTROLS);
        assert_eq!(height, LARGE.0);
    }

    #[test]
    fn a_passage_reads_with_what_is_heard_and_seen_in_its_place() {
        let at = Duration::from_secs;
        let word = |text: &str, start| ReadWord {
            text: text.into(),
            start: at(start),
            end: at(start + 1),
            speaker: Some(1),
        };
        let text = SourceTranscript {
            text: ReadText {
                words: vec![word("Olá,", 0), word("você!", 1)],
                sounds: vec![HeardSound {
                    text: "laughter".into(),
                    start: at(2),
                    end: at(3),
                }],
                shots: vec![at(1)],
                passages: vec![Passage {
                    start: at(0),
                    end: at(3),
                    speaker: Some(1),
                    pieces: vec![
                        Piece::Word(0),
                        Piece::Shot(at(1)),
                        Piece::Word(1),
                        Piece::Sound(0),
                    ],
                }],
            },
            ..SourceTranscript::default()
        };
        let (line, pieces) = passage_line(&text, 0, str::to_uppercase);
        assert_eq!(line, "Olá, │ você! [LAUGHTER]");
        let shown: Vec<&str> = pieces.iter().map(|(at, _)| &line[at.clone()]).collect();
        assert_eq!(shown, ["Olá,", "│", "você!", "[LAUGHTER]"]);
    }
}
