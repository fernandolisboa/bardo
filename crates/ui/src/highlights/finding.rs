//! The *Highlights* tab of a source video (#707): what finding them takes,
//! how it goes, and the highlights themselves, to play, change, keep or
//! discard. What is asked, checked and scored lives in `bardo_app`.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use crate::kit::Button;
use bardo_app::bardo_domain::{
    EndMove, EndStep, FoundIn, Highlight, HighlightEnd, HighlightId, HighlightLength,
    HighlightOrigin, HighlightState, Job, JobFailureKind, JobState, MOST_HIGHLIGHTS, ReadingState,
    SourceVideoId, VideoFormat, VideoProjectId,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, FindRequest, FindingPlan, FindingState, HighlightDetail,
    HighlightError, HighlightsView, JobActionError, MakingPlan, SourceReadingState, SpendEstimate,
    Stage, Text, TourAnchor, finding_failure, highlight_length, keeps_answers,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, StyledExt as _,
    h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, SharedString, Subscription, Window, div,
};

use super::HighlightsScreen;
use super::transcript::{SourceTab, how_it_goes, is_narrow, open_keys, shown_length};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::layout;
use crate::miniatures::MiniatureLoader;
use crate::overview::OpenVideo;
use crate::parts::{Fact, Form, FormField, FormGroup, Inspector};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};

/// How high a highlight's picture is.
const PICTURE: f32 = 44.;
/// In a narrow window, where two highlights are to be seen at once.
const NARROW_PICTURE: f32 = 32.;
/// The narrowest a highlight's card is where they fill the width, in px
/// at 100%: its picture, its words and its buttons on a line.
const HIGHLIGHT_LEAST: f32 = 460.;
/// What is said in a highlight shows in this many lines, and all of it
/// when asked for, past these many letters in a wide window and in a
/// narrow one.
const WORDS_LINES: usize = 6;
const WORDS_FOLD: (usize, usize) = (420, 200);
/// The least room a highlight's words keep beside its buttons, before
/// those go under them.
const WORDS_WIDTH: f32 = 190.;
/// The room an end's name and time take: both rows of buttons line up.
const END_WIDTH: f32 = 116.;
/// How far into a highlight its picture is taken: past the cut.
pub(super) const PICTURE_AT: Duration = Duration::from_secs(1);

/// One choice of a picker.
#[derive(Clone, PartialEq)]
pub(crate) struct Choice<T> {
    pub(crate) value: T,
    pub(crate) title: SharedString,
}

impl<T: Clone + PartialEq + 'static> SearchableListItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &T {
        &self.value
    }
}

pub(crate) type Picker<T> = Entity<SelectState<SearchableVec<Choice<T>>>>;

/// The highlight that is open, with its fields.
struct Opened {
    detail: HighlightDetail,
    title: Entity<InputState>,
    opening: Entity<InputState>,
    /// All that is said in it shows, however long.
    all_words: bool,
    _typed: [Subscription; 2],
}

/// Where the keyboard goes after a decision made with it: the same button of
/// the next moment, or *Make N highlights* once none is left.
#[derive(Default)]
pub(super) struct NextFocus {
    keep: Rc<Cell<bool>>,
    discard: Rc<Cell<bool>>,
    pub(super) make: Rc<Cell<bool>>,
}

pub(super) struct Finding {
    /// What takes the keyboard's focus as it is drawn, after a decision.
    pub(super) next: NextFocus,
    source: Option<SourceVideoId>,
    view: Option<HighlightsView>,
    /// What `view` was read by.
    seen: Seen,
    /// What a search with the form as it is would take, or why there is
    /// none.
    plan: Option<Result<FindingPlan, Text>>,
    /// What making the open highlight a video takes; `None` when it is not
    /// kept, or is one already.
    making: Option<MakingPlan>,
    /// The form was asked for; it shows by itself while there is nothing
    /// to list.
    asking: bool,
    /// What a search goes by.
    found_in: FoundIn,
    /// All that is kept was to be made, and there is only the link.
    file_needed: bool,
    count: Picker<Option<u32>>,
    /// `None` is a range typed under it.
    length: Picker<Option<HighlightLength>>,
    shortest: Entity<InputState>,
    longest: Entity<InputState>,
    looking: Entity<InputState>,
    chosen_count: Option<u32>,
    chosen_length: Option<HighlightLength>,
    ask: Option<Asked>,
    problem: Option<Text>,
    opened: Option<Opened>,
    discarded: bool,
    /// The highlight just opened from elsewhere scrolls into view.
    reveal: Rc<Cell<bool>>,
    /// The open card's way to a video shows whole at its next frame.
    reveal_make: Rc<Cell<bool>>,
    /// Why this highlight was not made a video.
    not_made: Option<(HighlightId, Text)>,
    pub(super) pictures: MiniatureLoader,
    /// The pictures listed last.
    pictured: Vec<(PathBuf, Duration)>,
    _changes: Vec<Subscription>,
}

/// What the tab's view may change with, cheap to ask for.
#[derive(Default, PartialEq)]
struct Seen {
    search: Option<Job>,
    reading: Option<SourceReadingState>,
}

/// What the tab says of the search, over the form, and what stands under
/// it.
#[derive(Default)]
struct SearchBlock {
    said: Vec<AnyElement>,
    form: Option<Form>,
    offer: Vec<AnyElement>,
    /// The way to a batch stands among what it says already.
    offers_batch: bool,
    /// What else can be asked for, once nothing waits for a choice.
    ways: Option<AnyElement>,
}

impl SearchBlock {
    fn saying(said: Vec<AnyElement>) -> Self {
        Self {
            said,
            ..Self::default()
        }
    }
}

/// What would pass a budget, waiting for the user's answer.
struct Asked {
    estimate: SpendEstimate,
    what: AskedFor,
}

/// What waits for the answer.
#[derive(Clone, Copy)]
enum AskedFor {
    /// A new search.
    Search,
    /// A search that goes on.
    GoOn(bardo_app::bardo_domain::JobId),
    /// A highlight's video, with what is not read of it heard first.
    Video(HighlightId),
}

impl Finding {
    /// How many moments wait for a decision.
    pub(super) fn suggested(&self) -> usize {
        (self.view.as_ref()).map_or(0, |view| view.count(HighlightState::Suggested))
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<HighlightsScreen>) -> Self {
        let count = cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let length =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let usual = HighlightLength::default();
        let [shortest, longest] = [usual.shortest(), usual.longest()].map(|length| {
            let text = format!("{}:{:02}", length.as_secs() / 60, length.as_secs() % 60);
            cx.new(|cx| InputState::new(window, cx).default_value(text))
        });
        let looking = cx.new(|cx| InputState::new(window, cx));
        let mut changes = vec![
            cx.subscribe(
                &count,
                |this, _, event: &SelectEvent<SearchableVec<Choice<Option<u32>>>>, cx| {
                    let SelectEvent::Confirm(count) = event;
                    this.finding.chosen_count = count.flatten();
                    this.plan_search(cx);
                },
            ),
            cx.subscribe(
                &length,
                |this,
                 _,
                 event: &SelectEvent<SearchableVec<Choice<Option<HighlightLength>>>>,
                 cx| {
                    let SelectEvent::Confirm(length) = event;
                    this.finding.chosen_length = length.flatten();
                    this.plan_search(cx);
                },
            ),
        ];
        for input in [&shortest, &longest] {
            changes.push(cx.subscribe(input, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.plan_search(cx);
                }
            }));
        }
        changes.push(cx.subscribe(&looking, |this, _, event, cx| {
            // A few words change what it costs by next to nothing.
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.plan_search(cx);
            }
        }));
        Self {
            next: NextFocus::default(),
            source: None,
            view: None,
            seen: Seen::default(),
            plan: None,
            making: None,
            asking: false,
            found_in: FoundIn::default(),
            file_needed: false,
            count,
            length,
            shortest,
            longest,
            looking,
            chosen_count: None,
            chosen_length: Some(usual),
            ask: None,
            problem: None,
            opened: None,
            discarded: false,
            reveal: Rc::default(),
            reveal_make: Rc::default(),
            not_made: None,
            pictures: MiniatureLoader::default(),
            pictured: Vec::new(),
            _changes: changes,
        }
    }

    /// The pickers and placeholders follow the interface language.
    pub(super) fn relabel(&self, bardo: &Entity<Bardo>, window: &mut Window, cx: &mut App) {
        let bardo = bardo.read(cx);
        let automatic = Choice {
            value: None,
            title: tr(bardo, Text::HighlightCountAuto),
        };
        let counts = (1..=MOST_HIGHLIGHTS).map(|count| Choice {
            value: Some(count),
            title: count.to_string().into(),
        });
        let counts: Vec<_> = std::iter::once(automatic).chain(counts).collect();
        let other = Choice {
            value: None,
            title: tr(bardo, Text::HighlightLengthOther),
        };
        let lengths: Vec<_> = HighlightLength::OFFERED
            .into_iter()
            .map(|length| Choice {
                value: Some(length),
                title: length_text(bardo, length).into(),
            })
            .chain([other])
            .collect();
        let looking = tr(bardo, Text::HighlightLookingPlaceholder);
        let (count, length) = (self.chosen_count, self.chosen_length);
        self.count.update(cx, |select, cx| {
            select.set_items(SearchableVec::new(counts), window, cx);
            select.set_selected_value(&count, window, cx);
        });
        self.length.update(cx, |select, cx| {
            select.set_items(SearchableVec::new(lengths), window, cx);
            select.set_selected_value(&length, window, cx);
        });
        self.looking
            .update(cx, |input, cx| input.set_placeholder(looking, window, cx));
    }

    /// Puts the search's form away.
    pub(super) fn stop_asking(&mut self) {
        self.asking = false;
        self.ask = None;
    }

    pub(super) fn say(&mut self, problem: Text) {
        self.problem = Some(problem);
    }

    fn request(&self, cx: &App) -> Result<FindRequest, Text> {
        let length = match self.chosen_length {
            Some(length) => length,
            None => highlight_length(
                &self.shortest.read(cx).value(),
                &self.longest.read(cx).value(),
            )?,
        };
        Ok(FindRequest {
            found_in: self.found_in,
            count: self.chosen_count,
            length,
            looking_for: self.looking.read(cx).value().to_string(),
        })
    }

    fn opened_id(&self) -> Option<HighlightId> {
        self.opened
            .as_ref()
            .map(|opened| opened.detail.highlight.id)
    }
}

fn length_text(bardo: &Bardo, length: HighlightLength) -> String {
    bardo.text_with(
        Text::HighlightLengthRange,
        &[
            ("from", &bardo.clock(length.shortest().as_secs())),
            ("to", &bardo.clock(length.longest().as_secs())),
        ],
    )
}

/// A moment to the tenth of a second: a word more moves an end by less
/// than a second.
fn moment(bardo: &Bardo, at: Duration) -> String {
    let tenths = at.as_millis() / 100;
    let whole = bardo.clock((tenths / 10) as u64);
    bardo.localized_decimal(&format!("{whole}.{}", tenths % 10))
}

/// A move's button: its icon and what it says.
fn move_look(step: EndStep, later: bool, by_words: bool) -> (Lucide, Text) {
    match (step, later, by_words) {
        (EndStep::Large, false, true) => (Lucide::ChevronsLeft, Text::HighlightSentenceEarlier),
        (EndStep::Small, false, true) => (Lucide::ChevronLeft, Text::HighlightWordEarlier),
        (EndStep::Small, true, true) => (Lucide::ChevronRight, Text::HighlightWordLater),
        (EndStep::Large, true, true) => (Lucide::ChevronsRight, Text::HighlightSentenceLater),
        (EndStep::Large, false, false) => (Lucide::ChevronsLeft, Text::HighlightFiveEarlier),
        (EndStep::Small, false, false) => (Lucide::ChevronLeft, Text::HighlightHalfEarlier),
        (EndStep::Small, true, false) => (Lucide::ChevronRight, Text::HighlightHalfLater),
        (EndStep::Large, true, false) => (Lucide::ChevronsRight, Text::HighlightFiveLater),
    }
}

impl HighlightsScreen {
    /// Shows what the open form's source has: another source, or none.
    pub(super) fn show_finding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = self.form.id();
        if self.finding.source != source {
            self.keep_words(cx);
            let tab = &mut self.finding;
            tab.source = source;
            tab.view = None;
            tab.plan = None;
            tab.asking = false;
            tab.file_needed = false;
            tab.ask = None;
            tab.problem = None;
            tab.not_made = None;
            tab.opened = None;
            tab.discarded = false;
            tab.looking
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.show_batch(source, window, cx);
        }
        self.load_finding(cx);
        if let Some(id) = self.finding.opened_id() {
            self.open_highlight(Some(id), window, cx);
        }
    }

    /// Asks again for the highlights and how a search of them goes.
    pub(super) fn load_finding(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.finding.source else {
            return;
        };
        self.finding.seen = self.seen_now(cx);
        match self.bardo.read(cx).source_highlights(source) {
            Ok(view) => {
                // A source just opened: where there are no words to go by,
                // what is seen is what there is.
                if self.finding.view.is_none() {
                    let wordless = view.reading == ReadingState::Read && !view.talk;
                    self.finding.found_in = if view.at_link.is_some() || wordless {
                        FoundIn::Picture
                    } else {
                        FoundIn::Speech
                    };
                }
                self.finding.view = Some(view);
            }
            Err(error) => {
                tracing::warn!("the highlights of a source were not read: {error}");
                self.finding.problem = Some(Text::HighlightsNotLoaded);
            }
        }
        // One that is gone closes: a new search took its place.
        if let Some(id) = self.finding.opened_id()
            && !self
                .finding
                .view
                .as_ref()
                .is_some_and(|view| view.highlights.iter().any(|held| held.id == id))
        {
            self.finding.opened = None;
        }
        self.plan_making(cx);
        self.plan_search(cx);
        self.load_batch(cx);
    }

    /// The highlights shown, with what a search left of them.
    pub(super) fn shown_highlights(&self) -> Option<&HighlightsView> {
        self.finding.view.as_ref()
    }

    /// Whether the open source's search or its reading is not as the tab
    /// last saw it. What the tab shows is worked out from the whole
    /// transcript, so other jobs' progress is no reason to ask for it.
    pub(super) fn finding_moved(&self, cx: &App) -> bool {
        let busy = self
            .finding
            .view
            .as_ref()
            .is_none_or(|view| view.finding.is_busy());
        busy || self.finding.seen != self.seen_now(cx)
    }

    fn seen_now(&self, cx: &App) -> Seen {
        let source = self.finding.source;
        Seen {
            search: source.and_then(|source| self.bardo.read(cx).latest_finding(source)),
            reading: self
                .rows
                .iter()
                .find(|row| Some(row.id) == source)
                .map(|row| row.reading),
        }
    }

    /// Works out what making the open highlight a video takes.
    fn plan_making(&mut self, cx: &App) {
        let kept = self
            .finding
            .opened
            .as_ref()
            .map(|opened| &opened.detail.highlight)
            .filter(|highlight| highlight.state == HighlightState::Kept)
            .map(|highlight| highlight.id)
            .filter(|id| self.video_of(*id).is_none());
        self.finding.making = kept.and_then(|id| {
            self.bardo
                .read(cx)
                .making_plan(id)
                .inspect_err(|error| tracing::info!("no video is offered: {error}"))
                .ok()
        });
    }

    pub(super) fn video_of(&self, id: HighlightId) -> Option<VideoProjectId> {
        self.finding.view.as_ref()?.video_of(id)
    }

    /// *Make video* on a highlight's row: at once when all of it is read,
    /// else its card opens and says what hearing the rest takes.
    fn make_or_ask(&mut self, id: HighlightId, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_words(cx);
        // Its card says what making it takes: the file.
        if self.awaits_file() {
            if self.finding.opened_id() != Some(id) {
                self.open_highlight(Some(id), window, cx);
            }
            self.finding.reveal_make.set(true);
            cx.notify();
            return;
        }
        match self.bardo.read(cx).making_plan(id) {
            Ok(plan) if plan.unread.is_zero() => self.make_video(id, false, BudgetConsent::Ask, cx),
            Ok(_) => {
                if self.finding.opened_id() != Some(id) {
                    self.open_highlight(Some(id), window, cx);
                }
                self.finding.reveal_make.set(true);
            }
            Err(error) => self.finding.problem = Some(error.message()),
        }
        cx.notify();
    }

    /// Makes the highlight a video and shows it, its cut under way.
    fn make_video(
        &mut self,
        id: HighlightId,
        hear: bool,
        consent: BudgetConsent,
        cx: &mut Context<Self>,
    ) {
        self.keep_words(cx);
        self.finding.problem = None;
        self.finding.not_made = None;
        self.finding.ask = None;
        match self.bardo.read(cx).make_highlight(id, hear, consent) {
            Ok(video) => {
                self.load_finding(cx);
                self.open_video(video, cx);
            }
            Err(HighlightError::OverBudget(estimate)) => {
                self.finding.ask = Some(Asked {
                    estimate,
                    what: AskedFor::Video(id),
                });
                self.finding.reveal_make.set(true);
            }
            Err(error) => {
                tracing::info!("a highlight was not made a video: {error}");
                if self.makes_in_card(id) {
                    self.finding.not_made = Some((id, error.message()));
                    self.finding.reveal_make.set(true);
                } else {
                    self.finding.problem = Some(error.message());
                    self.form_scroll.set_offset(Default::default());
                }
            }
        }
        cx.notify();
    }

    /// Whether `id` is open with its way to a video: what making it asks
    /// or fails with is said there.
    fn makes_in_card(&self, id: HighlightId) -> bool {
        self.finding.opened_id() == Some(id)
            && self.finding.making.is_some()
            && self.video_of(id).is_none()
    }

    /// The highlight just opened from elsewhere scrolls into view.
    pub(super) fn reveal_opened(&self) {
        self.finding.reveal.set(true);
    }

    /// Says that making the highlights videos takes the source's file.
    pub(super) fn say_file_needed(&mut self, cx: &mut Context<Self>) {
        self.finding.file_needed = true;
        cx.notify();
    }

    pub(super) fn open_video(&self, video: VideoProjectId, cx: &mut Context<Self>) {
        cx.emit(OpenVideo {
            video,
            stage: Some(Stage::Highlight),
        });
    }

    /// Works out what the form as it is would take.
    fn plan_search(&mut self, cx: &mut Context<Self>) {
        // Out of sight nothing is worked out: the transcript is long.
        if self.tab != SourceTab::Highlights {
            return;
        }
        let tab = &self.finding;
        let shown = tab.source.zip(tab.view.as_ref()).filter(|(_, view)| {
            let heard = view.reading == ReadingState::Read && view.talk;
            (heard || tab.found_in == FoundIn::Picture) && !view.finding.is_busy()
        });
        let plan = shown.map(|(source, _)| {
            self.finding.request(cx).and_then(|request| {
                self.bardo
                    .read(cx)
                    .finding_plan(source, &request)
                    .map_err(|error| {
                        tracing::info!("no search is offered: {error}");
                        error.message()
                    })
            })
        });
        self.finding.plan = plan;
        cx.notify();
    }

    fn find_highlights(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(source) = self.finding.source else {
            return;
        };
        let started = match self.finding.request(cx) {
            Ok(request) => self
                .bardo
                .read(cx)
                .find_highlights(source, &request, consent),
            // The field says what is wrong with it.
            Err(_) => return,
        };
        let tab = &mut self.finding;
        tab.problem = None;
        tab.ask = None;
        match started {
            Ok(_) => tab.asking = false,
            Err(HighlightError::OverBudget(estimate)) => {
                tab.ask = Some(Asked {
                    estimate,
                    what: AskedFor::Search,
                })
            }
            Err(error) => {
                tracing::info!("no highlights are looked for: {error}");
                tab.problem = Some(error.message());
            }
        }
        self.poll_reading(cx);
        cx.notify();
    }

    /// Runs a search that failed or was stopped from where it was.
    fn go_on(
        &mut self,
        job: bardo_app::bardo_domain::JobId,
        consent: BudgetConsent,
        cx: &mut Context<Self>,
    ) {
        let again = self.bardo.read(cx).retry_job_with(job, consent);
        let tab = &mut self.finding;
        tab.problem = None;
        tab.ask = None;
        match again {
            Ok(()) => {}
            Err(JobActionError::OverBudget(estimate)) => {
                tab.ask = Some(Asked {
                    estimate: *estimate,
                    what: AskedFor::GoOn(job),
                })
            }
            Err(error) => {
                tracing::info!("a search did not go on: {error}");
                tab.problem = Some(error.message());
            }
        }
        self.poll_reading(cx);
        cx.notify();
    }

    fn stop_finding(&mut self, cx: &mut Context<Self>) {
        let job = match self.finding.view.as_ref().map(|view| &view.finding) {
            Some(FindingState::Working(job)) => job.id(),
            _ => return,
        };
        if let Err(error) = self.bardo.read(cx).cancel_job(job) {
            tracing::info!("a search was not stopped: {error}");
        }
        self.poll_reading(cx);
        cx.notify();
    }

    // One highlight.

    /// Opens a highlight with its fields, or closes the one that is open.
    pub(super) fn open_highlight(
        &mut self,
        id: Option<HighlightId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_words(cx);
        self.finding.opened = None;
        self.finding.making = None;
        // A question about another highlight's video goes with its card.
        let asks = self.finding.ask.as_ref().map(|asked| asked.what);
        if matches!(asks, Some(AskedFor::Video(of)) if Some(of) != id) {
            self.finding.ask = None;
        }
        cx.notify();
        let Some(id) = id else {
            return;
        };
        let detail = match self.bardo.read(cx).highlight_detail(id) {
            Ok(detail) => detail,
            Err(error) => {
                self.finding.problem = Some(error.message());
                return;
            }
        };
        let [title, opening] = [&detail.highlight.title, &detail.highlight.opening].map(|text| {
            let text = text.clone();
            cx.new(|cx| InputState::new(window, cx).default_value(text))
        });
        let typed = [&title, &opening].map(|input| {
            cx.subscribe(input, |this, _, event, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.keep_words(cx),
                InputEvent::Change => this.touch_words(cx),
                _ => {}
            })
        });
        self.finding.opened = Some(Opened {
            detail,
            title,
            opening,
            all_words: false,
            _typed: typed,
        });
        self.plan_making(cx);
    }

    /// Shows a highlight marked elsewhere: its tab, with it open.
    pub(super) fn show_marked(
        &mut self,
        id: HighlightId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_tab(SourceTab::Highlights, window, cx);
        self.load_finding(cx);
        self.open_highlight(Some(id), window, cx);
        self.finding.reveal.set(true);
        self.refresh_rows(cx);
    }

    /// The open highlight's stretch plays to its end as it is now.
    fn follow_ends(&mut self) {
        if let Some(opened) = self.finding.opened.as_ref() {
            let held = &opened.detail.highlight;
            self.transcript.end_moved(held.id, held.stretch.end);
        }
    }

    /// Saves the open highlight's title and opening line, when they were
    /// changed.
    pub(super) fn keep_words(&mut self, cx: &mut Context<Self>) {
        let Some(opened) = self.finding.opened.as_ref() else {
            return;
        };
        let held = &opened.detail.highlight;
        let (title, opening) = (
            opened.title.read(cx).value(),
            opened.opening.read(cx).value(),
        );
        if title.trim() == held.title && opening.trim() == held.opening {
            return;
        }
        let saved = self
            .bardo
            .read(cx)
            .reword_highlight(held.id, &title, &opening);
        self.changed_highlight(saved.map(|saved| saved.id), cx);
    }

    /// From its first letter the open highlight is the user's: a search
    /// that ends now would take an untouched one away. The words wait for
    /// the field to be left, since half a title is none.
    fn touch_words(&mut self, cx: &mut Context<Self>) {
        let untouched = self
            .finding
            .opened
            .as_ref()
            .map(|opened| &opened.detail.highlight)
            .filter(|highlight| !highlight.stays())
            .map(|highlight| highlight.id);
        if let Some(id) = untouched {
            let touched = self.bardo.read(cx).touch_highlight(id).map(|()| id);
            self.changed_highlight(touched, cx);
        }
    }

    /// Shows a change of a highlight, or why there was none.
    fn changed_highlight(
        &mut self,
        changed: Result<HighlightId, HighlightError>,
        cx: &mut Context<Self>,
    ) {
        self.finding.problem = changed.as_ref().err().map(|error| {
            tracing::info!("a highlight was not changed: {error}");
            error.message()
        });
        if let Ok(id) = changed
            && let Some(opened) = self.finding.opened.as_mut()
            && opened.detail.highlight.id == id
            && let Ok(detail) = self.bardo.read(cx).highlight_detail(id)
        {
            opened.detail = detail;
        }
        self.follow_ends();
        self.load_finding(cx);
        self.refresh_rows(cx);
        cx.notify();
    }

    fn decide(&mut self, id: HighlightId, state: HighlightState, cx: &mut Context<Self>) {
        self.keep_words(cx);
        let decided = self.bardo.read(cx).decide_highlight(id, state).map(|()| id);
        if state == HighlightState::Discarded && self.finding.opened_id() == Some(id) {
            self.finding.opened = None;
        }
        self.changed_highlight(decided, cx);
    }

    /// After a decision made by keyboard the same one of the next moment
    /// takes the focus, so Enter goes through them and never decides the
    /// other way; with none left, the button that makes what was kept.
    fn next_by_key(&self, made: HighlightState, event: &ClickEvent) {
        let next = &self.finding.next;
        let left = self.keep_leads().is_some();
        let discards = made == HighlightState::Discarded;
        let key = event.is_keyboard();
        next.keep.set(key && left && !discards);
        next.discard.set(key && left && discards);
        next.make.set(key && !left && self.batch_count() > 0);
    }

    fn move_end(&mut self, id: HighlightId, asked: EndMove, cx: &mut Context<Self>) {
        self.keep_words(cx);
        let moved = self
            .bardo
            .read(cx)
            .move_highlight(id, asked)
            .map(|moved| moved.id);
        self.changed_highlight(moved, cx);
    }

    /// Asks for the pictures of the highlights listed, once per list.
    fn want_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self
            .rows
            .iter()
            .find(|row| Some(row.id) == self.finding.source)
            .and_then(|row| row.path.clone())
            .filter(|_| !self.is_missing())
        else {
            return;
        };
        let listed: Vec<(PathBuf, Duration)> = self
            .finding
            .view
            .iter()
            .flat_map(|view| &view.highlights)
            .map(|highlight| (path.clone(), highlight.stretch.start + PICTURE_AT))
            .collect();
        if listed == self.finding.pictured {
            return;
        }
        self.finding.pictured = listed.clone();
        let bardo = self.bardo.clone();
        self.finding.pictures.want_frames(
            listed,
            &bardo,
            |this: &mut Self| &mut this.finding.pictures,
            cx,
        );
    }

    // Drawing.

    /// The *Highlights* tab, under the source's tabs.
    pub(super) fn highlights_inspector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Inspector {
        self.advance_player(window, cx);
        self.advance_results(window, cx);
        self.want_pictures(cx);
        let mut inspector = Inspector::new(Vec::new());
        let problem = self
            .finding
            .problem
            .map(|text| kit::said(Tone::Danger, text, self.bardo.read(cx), cx).into_any_element());
        // What a highlight's video would pass is asked in its card.
        let ask = self.budget_ask(cx).filter(|_| {
            !matches!(
                self.finding.ask.as_ref().map(|asked| asked.what),
                Some(AskedFor::Video(id)) if self.makes_in_card(id)
            )
        });
        // Posting takes the whole tab: one thing is decided at a time.
        if let Some((mut form, body)) = self.posting_form(window, cx) {
            let said = problem.into_iter().chain(ask);
            form.notices = said.chain(std::mem::take(&mut form.notices)).collect();
            inspector.form = Some(form);
            inspector.body = body;
            return inspector;
        }
        let mut search = self.search_block(window, cx);
        // One form at a time: what the batch asks takes the search's place.
        if let Some(form) = self.batch_form(window, cx) {
            search = SearchBlock {
                said: Vec::new(),
                form: Some(form),
                offer: self.batch_offer(cx),
                offers_batch: true,
                ways: None,
            };
        } else if !search.offers_batch {
            search.offer.extend(self.batch_line(cx));
        }
        let first = problem.into_iter().chain(ask).chain(search.said);
        // While moments wait for a choice they come first, and what else can
        // be asked for after them (#1020).
        let waits = self.finding.suggested() > 0;
        let (over, after) = match search.ways {
            Some(ways) if waits => (None, Some(ways)),
            ways => (ways, None),
        };
        let first = first.chain(over);
        // The form comes before the body: what was said goes over it.
        match search.form {
            Some(mut form) => {
                form.notices = first.collect();
                inspector.form = Some(form);
            }
            None => inspector.body = first.collect(),
        }
        inspector.body.extend(search.offer);
        if self.finding.file_needed && self.awaits_file() {
            let needs = self.needs_file("choose-to-make", Text::HighlightMakeNeedsFile, None, cx);
            inspector.body.push(needs.into_any_element());
        }
        // The moments to decide on come before the videos made (#879).
        let mut groups = self.groups(window, cx);
        inspector.wide.extend(groups.drain(..usize::from(waits)));
        inspector.wide.extend(after);
        inspector.wide.extend(self.results(window, cx));
        inspector.wide.extend(groups);
        let shown = kit::show_leader(&self.opened, &self.form_scroll);
        inspector.wide.push(shown.into_any_element());
        inspector.pinned = match self.results_foot(window, cx) {
            Some(foot) => Some(foot),
            None => self.player_foot(window, cx),
        };
        inspector
    }

    fn budget_ask(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let asked = self.finding.ask.as_ref()?;
        let what = asked.what;
        Some(
            budget_question(
                "finding-budget",
                self.bardo.read(cx),
                &asked.estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, _, cx| match what {
                    AskedFor::Search => this.find_highlights(BudgetConsent::Confirmed, cx),
                    AskedFor::GoOn(job) => this.go_on(job, BudgetConsent::Confirmed, cx),
                    AskedFor::Video(id) => this.make_video(id, true, BudgetConsent::Confirmed, cx),
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.finding.ask = None;
                    cx.notify();
                }),
            )
            .into_any_element(),
        )
    }

    /// The search: how it goes, what holds it back, or what to ask for.
    fn search_block(&self, window: &Window, cx: &mut Context<Self>) -> SearchBlock {
        let Some(view) = self.finding.view.as_ref() else {
            return SearchBlock::default();
        };
        let lit = |element: AnyElement| {
            kit::anchor(TourAnchor::Control(Control::SourceFind), element).into_any_element()
        };
        match &view.finding {
            FindingState::Working(job) => {
                return SearchBlock::saying(vec![lit(self.finding_progress(job, cx))]);
            }
            FindingState::Stopping => {
                let line = h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(
                        div()
                            .text_body()
                            .child(tr(self.bardo.read(cx), Text::HighlightStopping)),
                    );
                return SearchBlock::saying(vec![lit(line.into_any_element())]);
            }
            _ => {}
        }
        let mut lines = Vec::new();
        if let FindingState::Unfinished(job) = &view.finding {
            // One line of ways on, when the form is not there to start anew.
            let form = self.finding.asking || view.highlights.is_empty();
            let again = (!form).then(|| self.find_again(cx));
            let stopped = self.unfinished(job, again, cx);
            lines.push(if form { stopped } else { lit(stopped) });
        }
        if view.finding == FindingState::NothingFound {
            let text = tr(self.bardo.read(cx), Text::HighlightNothingFound);
            let nothing = kit::notice(Tone::Neutral, text, cx);
            lines.push(nothing.into_any_element());
        }
        if self.finding.asking || view.highlights.is_empty() {
            let held = self.held_back(view, cx);
            return SearchBlock {
                said: lines,
                form: Some(self.search_form(held.is_none(), window, cx)),
                offer: match held {
                    Some(held) => {
                        let close = self.close_find(cx).map(|close| h_flex().child(close));
                        vec![
                            v_flex()
                                .gap_2()
                                .child(held)
                                .children(close)
                                .into_any_element(),
                        ]
                    }
                    None => self.search_offer(view, window, cx),
                },
                offers_batch: false,
                ways: None,
            };
        }
        if !matches!(view.finding, FindingState::Unfinished(_)) {
            let batch = self.batch_button(cx);
            let again = self.find_again(cx);
            let ways = h_flex().flex_wrap().gap_2().children(batch);
            return SearchBlock {
                offers_batch: true,
                ways: Some(ways.child(lit(again.into_any_element())).into_any_element()),
                ..SearchBlock::saying(lines)
            };
        }
        SearchBlock::saying(lines)
    }

    /// The way back to the form, once there is something to list.
    fn find_again(&self, cx: &mut Context<Self>) -> Button {
        kit::button(
            "find-again",
            tr(self.bardo.read(cx), Text::HighlightFindAgain),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.finding.asking = true;
            this.finding.file_needed = false;
            this.close_batch(cx);
            this.close_posting(cx);
            this.form_scroll.set_offset(Default::default());
            this.plan_search(cx);
        }))
    }

    /// What keeps a search by what is chosen from being asked for, with
    /// the way on.
    fn held_back(&self, view: &HighlightsView, cx: &mut Context<Self>) -> Option<AnyElement> {
        match self.finding.found_in {
            FoundIn::Picture if view.at_link.is_none() && self.is_missing() => {
                Some(self.unread(view, cx))
            }
            FoundIn::Picture => None,
            FoundIn::Speech if view.at_link.is_some() => Some(
                self.needs_file("choose-to-find", Text::ReadingNeedsFile, None, cx)
                    .into_any_element(),
            ),
            FoundIn::Speech if view.reading != ReadingState::Read => Some(self.unread(view, cx)),
            FoundIn::Speech if !view.talk => {
                let text = tr(self.bardo.read(cx), Text::HighlightsNothingSaid);
                Some(kit::notice(Tone::Neutral, text, cx).into_any_element())
            }
            FoundIn::Speech => None,
        }
    }

    /// Why nothing can be looked for yet, and the way to the reading.
    fn unread(&self, view: &HighlightsView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let missing = self.is_missing();
        let why = match view.reading {
            _ if missing => Text::ReadingFileMissing,
            ReadingState::Partly => Text::HighlightsPartlyRead,
            _ => Text::HighlightsNotRead,
        };
        let hint = view.highlights.is_empty().then(|| {
            guide::note(
                bardo,
                "highlights-hint",
                tr(bardo, Text::HighlightHint),
                guide::refs::HIGHLIGHTS_FIND,
                cx,
            )
        });
        v_flex()
            .gap_2()
            .children(hint)
            .child(kit::said(Tone::Neutral, why, bardo, cx))
            .child(h_flex().child(if missing {
                self.locate_button("locate-to-find", cx)
            } else {
                kit::button(
                    "open-transcript",
                    tr(bardo, Text::HighlightOpenTranscript),
                    kit::lead_if(true, kit::Lead::Decision),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.choose_tab(SourceTab::Transcript, window, cx)
                }))
            }))
            .into_any_element()
    }

    fn finding_progress(&self, job: &Job, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let percent = job.progress().percent();
        v_flex()
            .gap_1()
            .child(
                div()
                    .text_body()
                    .child(tr(bardo, how_it_goes(job, Text::HighlightFinding))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(kit::progress(
                        "finding-progress",
                        f32::from(percent),
                        None,
                        cx,
                    )))
                    .child(kit::field_note(format!("{percent}%"), cx).flex_none())
                    .child(
                        kit::button(
                            "stop-finding",
                            tr(bardo, Text::ReadingStop),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_finding(cx))),
                    ),
            )
            .into_any_element()
    }

    /// A search that ended before its end, with the way to go on.
    fn unfinished(&self, job: &Job, again: Option<Button>, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let id = job.id();
        let failure = job.failure().filter(|_| job.state() == JobState::Failed);
        let said = [
            Some(Text::HighlightFindFailed),
            failure.map(|failure| finding_failure(job, failure.kind)),
            keeps_answers(job).then_some(Text::HighlightFindKept),
        ]
        .into_iter()
        .flatten()
        .map(|text| bardo.text(text).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
        let tone = if failure.is_some() {
            Tone::Danger
        } else {
            Tone::Neutral
        };
        let details = failure.map(|failure| {
            kit::details(
                "finding-failure",
                tr(bardo, Text::Details),
                vec![SharedString::from(failure.detail.clone())],
            )
        });
        let keys = failure
            .filter(|failure| failure.kind == JobFailureKind::MissingKey)
            .map(|_| open_keys("open-keys-to-continue", bardo));
        v_flex()
            .gap_2()
            .child(kit::notice(tone, SharedString::from(said), cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::button(
                            "continue-finding",
                            tr(bardo, Text::HighlightFindContinue),
                            kit::Rank::Secondary,
                        )
                        .disabled(self.finding.ask.is_some())
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.go_on(id, BudgetConsent::Ask, cx)
                            },
                        )),
                    )
                    .children(again)
                    .children(keys)
                    .children(details),
            )
            .into_any_element()
    }

    /// What to look for and in what; `open` when nothing holds a search
    /// back, else only what it goes by.
    fn search_form(&self, open: bool, window: &Window, cx: &mut Context<Self>) -> Form {
        let bardo = self.bardo.read(cx);
        let tab = &self.finding;
        let planned = tab.plan.as_ref().and_then(|plan| plan.as_ref().ok());
        let most = planned.filter(|_| tab.chosen_count.is_none()).map(|plan| {
            kit::field_note(
                bardo.text_with(
                    Text::HighlightCountNote,
                    &[("count", &plan.count.to_string())],
                ),
                cx,
            )
        });
        let find_in = kit::segmented(
            "find-in",
            FoundIn::ALL.map(|found_in| tr(bardo, Text::HighlightFoundIn(found_in))),
            FoundIn::ALL
                .into_iter()
                .position(|found_in| found_in == tab.found_in),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(found_in) = FoundIn::ALL.get(*picked).copied() {
                    this.finding.found_in = found_in;
                    this.finding.ask = None;
                    this.plan_search(cx);
                }
            }),
            cx,
        );
        let seen = (tab.found_in == FoundIn::Picture).then(|| {
            guide::note(
                bardo,
                "find-in-hint",
                tr(bardo, Text::HighlightFindInHint),
                guide::refs::HIGHLIGHTS_SEEN,
                cx,
            )
        });
        let mut group = FormGroup::unnamed().field(
            FormField::new(
                tr(bardo, Text::HighlightFindIn),
                h_flex().min_w_0().child(find_in),
            )
            .after(seen)
            .wide(),
        );
        let form = |group: FormGroup| Form {
            heading: None,
            notices: Vec::new(),
            groups: vec![group.anchor(TourAnchor::Control(Control::SourceFind))],
        };
        if !open {
            return form(group);
        }
        group = group
            .field(
                FormField::new(tr(bardo, Text::HighlightCount), kit::select(&tab.count))
                    .after(most),
            )
            .field(FormField::new(
                tr(bardo, Text::HighlightLengthLabel),
                kit::select(&tab.length),
            ));
        if tab.chosen_length.is_none() {
            let wrong = tab.request(cx).err().map(|error| tr(bardo, error));
            let typing = kit::holds_focus(&tab.shortest, window, cx)
                || kit::holds_focus(&tab.longest, window, cx);
            group = group
                .field(
                    FormField::new(
                        tr(bardo, Text::HighlightLengthFrom),
                        kit::input(&tab.shortest),
                    )
                    .error(wrong)
                    .hint(guide::hint(
                        bardo,
                        tr(bardo, Text::HighlightLengthHint),
                        guide::refs::HIGHLIGHTS_FIND,
                        typing,
                    )),
                )
                .field(FormField::new(
                    tr(bardo, Text::HighlightLengthTo),
                    kit::input(&tab.longest),
                ));
        }
        group = group.field(
            FormField::new(tr(bardo, Text::HighlightLooking), kit::input(&tab.looking)).wide(),
        );
        form(group)
    }

    /// Puts the form away, where there is something to go back to.
    fn close_find(&self, cx: &mut Context<Self>) -> Option<Button> {
        self.finding.asking.then(|| {
            kit::button(
                "close-find",
                tr(self.bardo.read(cx), Text::SourceCancel),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.finding.asking = false;
                this.finding.ask = None;
                cx.notify();
            }))
        })
    }

    /// What leaves the computer, what it costs, and the way to start; or
    /// what holds it back.
    fn search_offer(
        &self,
        view: &HighlightsView,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let tab = &self.finding;
        let plan = match &tab.plan {
            Some(Ok(plan)) => Some(plan),
            // The field says it.
            Some(Err(_)) if tab.request(cx).is_err() => None,
            Some(Err(problem)) => {
                return vec![kit::said(Tone::Warning, *problem, bardo, cx).into_any_element()];
            }
            None => None,
        };
        let engine = bardo.text(Text::ProviderName(bardo.decision_engine().provider()));
        let mut said = Vec::new();
        if view.highlights.is_empty() {
            said.push(
                guide::note(
                    bardo,
                    "highlights-hint",
                    tr(
                        bardo,
                        // The transcript takes the file.
                        if view.at_link.is_some() {
                            Text::HighlightHintLink
                        } else {
                            Text::HighlightHint
                        },
                    ),
                    guide::refs::HIGHLIGHTS_FIND,
                    cx,
                )
                .into_any_element(),
            );
        } else {
            let keeps = match tab.found_in {
                FoundIn::Speech => Text::HighlightKeeps,
                FoundIn::Picture => Text::HighlightKeepsSeen,
            };
            said.push(kit::note_said(keeps, bardo, cx).into_any_element());
        }
        let sends = plan.map(|plan| {
            let scores = if plan.scores {
                Text::HighlightScores
            } else {
                Text::HighlightNoScores
            };
            let sends = match (tab.found_in, &view.at_link) {
                (FoundIn::Speech, _) => bardo.text(Text::HighlightSends),
                (FoundIn::Picture, None) if view.silent => bardo.text(Text::HighlightSendsSilent),
                (FoundIn::Picture, None) => bardo.text(Text::HighlightSendsPicture),
                (FoundIn::Picture, Some(_)) => bardo.text(Text::HighlightSendsLink),
            };
            format!(
                "{sends} {}",
                bardo.text_with(scores, &[("provider", &engine)])
            )
        });
        // How long a video at a link is, is not known: which part of it is
        // watched is said, and where to change it.
        let watches = plan.filter(|_| view.at_link.is_some()).map(|plan| {
            let [from, to] = [plan.range.start, plan.range.end].map(|at| bardo.clock(at.as_secs()));
            let text = bardo.text_with(Text::HighlightWatches, &[("from", &from), ("to", &to)]);
            div().text_body().child(SharedString::from(text))
        });
        said.extend(sends.map(|text| kit::field_note(text, cx).into_any_element()));
        let missing = plan.and_then(|plan| plan.missing_key);
        let held = missing.map(|provider| {
            let why = HighlightError::MissingKey(provider).message();
            kit::said(Tone::Warning, why, bardo, cx)
        });
        let ready = plan.is_some() && missing.is_none() && tab.ask.is_none();
        let start = kit::paid(
            "find-highlights",
            tr(bardo, Text::HighlightFindStart),
            kit::lead_if(ready, kit::Lead::Decision),
            plan.and_then(|plan| usual_price(bardo, &plan.estimate)),
        )
        .disabled(!ready)
        .on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| this.find_highlights(BudgetConsent::Ask, cx)),
        );
        let close = self.close_find(cx);

        let start = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(start)
            .children(close)
            .into_any_element();
        // In a narrow window the button stays by the fields, in sight.
        if is_narrow(window) {
            said.insert(0, start);
        } else {
            said.push(start);
        }
        vec![
            v_flex()
                .gap_2()
                .children(held)
                .children(watches)
                .children(said)
                .into_any_element(),
        ]
    }

    /// The suggested moment whose *Keep* leads (#968): the open one, else
    /// the first; none while a form over them asks for something else.
    fn keep_leads(&self) -> Option<HighlightId> {
        if self.finding.asking || self.asks_batch() || self.finding.ask.is_some() {
            return None;
        }
        let view = self.finding.view.as_ref()?;
        let waits = || {
            (view.highlights.iter())
                .filter(|held| held.state == HighlightState::Suggested)
                .filter(|held| self.video_of(held.id).is_none())
                .map(|held| held.id)
        };
        let open = self.finding.opened_id();
        waits()
            .find(|id| Some(*id) == open)
            .or_else(|| waits().next())
    }

    /// The highlights: suggested, kept, and the discarded behind a link.
    fn groups(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.finding.view.as_ref() else {
            return Vec::new();
        };
        let leads = self.keep_leads();
        // From 1600 px they are cards that share the width of their row,
        // and the open one takes a row for itself (#901).
        let cards = layout::record_cards(HIGHLIGHT_LEAST, cx);
        let groups = [
            (HighlightState::Suggested, Text::HighlightSuggested),
            (HighlightState::Kept, Text::HighlightKept),
            (HighlightState::Discarded, Text::HighlightDiscarded),
        ]
        .into_iter()
        .filter_map(|(state, name)| {
            let count = view.count(state);
            if count == 0 {
                return None;
            }
            let folds = state == HighlightState::Discarded;
            let title = format!("{} ({count})", self.bardo.read(cx).text(name));
            let heading = if folds {
                h_flex()
                    .child(
                        kit::link("discarded-highlights", title).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.finding.discarded = !this.finding.discarded;
                                cx.notify();
                            },
                        )),
                    )
                    .into_any_element()
            } else {
                let hint = (state == HighlightState::Suggested).then(|| {
                    let bardo = self.bardo.read(cx);
                    guide::info(
                        bardo,
                        "highlights-review-info",
                        tr(bardo, Text::HighlightReviewHint),
                        guide::refs::HIGHLIGHTS_REVIEW,
                    )
                });
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(title))
                    .children(hint)
                    .into_any_element()
            };
            let rows: Vec<AnyElement> = view
                .highlights
                .iter()
                .enumerate()
                .filter(|(_, highlight)| highlight.state == state)
                .filter(|_| !folds || self.finding.discarded)
                .map(|(ix, highlight)| {
                    // Its details are a card already.
                    let open = self.finding.opened_id() == Some(highlight.id);
                    let carded = cards.is_some() && !open;
                    let row = {
                        let leads = leads == Some(highlight.id);
                        self.highlight_row(ix, highlight, leads, is_narrow(window), carded, cx)
                    };
                    if cards.is_none() || carded {
                        return row;
                    }
                    div()
                        .col_span_full()
                        .max_w(kit::scaled(layout::page_measure(cx)))
                        .child(row)
                        .into_any_element()
                })
                .collect();
            let group = v_flex().w_full().gap_1().child(heading);
            Some(match cards {
                Some(columns) if !rows.is_empty() => group.child(
                    div()
                        .grid()
                        .w_full()
                        .grid_cols(columns)
                        .gap_3()
                        .pt_1()
                        .children(rows),
                ),
                _ => group.children(rows),
            })
        })
        .enumerate()
        .map(|(ix, group)| match ix {
            // A tour lights the first of them.
            0 => {
                let anchor = TourAnchor::Control(Control::SourceHighlights);
                kit::anchor(anchor, group).into_any_element()
            }
            _ => group.into_any_element(),
        });
        groups.collect()
    }

    /// A highlight: its picture, title, length, score and reason, and what
    /// can be done with it; open, with its fields under it. `carded`, it is
    /// a card as a whole, which the pointer lights.
    fn highlight_row(
        &self,
        ix: usize,
        highlight: &Highlight,
        leads: bool,
        narrow: bool,
        carded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let id = highlight.id;
        let open = self.finding.opened_id() == Some(id);
        let path = self
            .rows
            .iter()
            .find(|row| Some(row.id) == self.finding.source)
            .and_then(|row| row.path.as_deref());
        // Bardo takes no picture of a video at a link.
        let pictured = path.is_some();
        let mut miniature = self.finding.pictures.miniature(None, VideoFormat::Long);
        miniature.picture = self
            .finding
            .pictures
            .ready_at(path, highlight.stretch.start + PICTURE_AT);
        let at = bardo.clock(highlight.stretch.start.as_secs());
        let mut facts = vec![
            Fact::new(bardo.text_with(Text::HighlightStartsAt, &[("at", &at)])),
            Fact::new(bardo.clock(shown_length(highlight.stretch))),
        ];
        for fact in &mut facts {
            fact.figure = true;
        }
        match &highlight.ranking {
            Some(ranking) => facts.push(Fact::new(bardo.text_with(
                Text::HighlightScore,
                &[("score", &ranking.score().value().to_string())],
            ))),
            None if highlight.found_by.is_some() => {
                facts.push(Fact::new(tr(bardo, Text::HighlightNoScore)))
            }
            None => {}
        }
        let kind = highlight
            .kind
            .map_or(Text::HighlightMarked, Text::HighlightKindName);
        // In a narrow window it waits for the row to open: the facts keep
        // to one line, and more highlights show.
        if !narrow || open || highlight.kind.is_none() {
            facts.push(Fact::new(tr(bardo, kind)));
        }
        let reason = (!open && !highlight.reason.is_empty())
            .then(|| kit::field_note(highlight.reason.clone(), cx));
        let title = div()
            .text_body()
            .font_semibold()
            .child(SharedString::from(highlight.title.clone()));
        let facts = kit::facts(&facts, cx);
        let playing = self.plays(id);
        let away = self.is_missing();
        // With no file here it plays where the video is.
        let at_link = (self.finding.view.as_ref())
            .and_then(|view| view.at_link.as_ref())
            .map(|video| video.address_at(highlight.stretch.start));
        let watch = at_link.map(|address| {
            kit::icon_button(
                ("watch-highlight", ix),
                IconName::ExternalLink,
                tr(bardo, Text::SourceWatchLink),
                kit::Rank::Quiet,
            )
            .on_click(move |_: &ClickEvent, _, cx| {
                cx.stop_propagation();
                cx.open_url(&address);
            })
        });
        let play = kit::icon_button(
            ("play-highlight", ix),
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
            kit::Rank::Quiet,
        )
        .disabled(away)
        .with_button(|button| button.selected(playing))
        .on_click(cx.listener({
            let stretch = highlight.stretch;
            move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.play_stretch(Some(id), stretch, cx);
            }
        }));
        // A button that has nothing to do leaves its place empty: the
        // others stay in their columns from one group to the next.
        let video = self.video_of(id);
        // The buttons keep their columns from one row to the next, except
        // where a narrow row puts a video's two on a line of their own.
        let blank = || {
            div()
                .flex_none()
                .when(!(narrow && video.is_some()), |blank| {
                    blank.w(crate::appearance::tokens().control)
                })
                .into_any_element()
        };
        let kept = highlight.state == HighlightState::Kept;
        // One marked by hand was never a suggestion to go back to.
        // Nor is there anything to decide about one that is a video.
        let keep = if video.is_some() || (kept && highlight.origin == HighlightOrigin::Marked) {
            blank()
        } else {
            let (says, state) = if kept {
                (Text::HighlightPutBack, HighlightState::Suggested)
            } else {
                (Text::HighlightKeep, HighlightState::Kept)
            };
            let press = cx.listener(move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                // The next moment takes the place of this one, under the
                // pointer: a double click decides on one alone.
                if event.click_count() > 1 {
                    return;
                }
                this.decide(id, state, cx);
                this.next_by_key(state, event);
            });
            let next = &self.finding.next.keep;
            // In a column of ticks, a filled one alone reads as already
            // kept: the one that leads says its name where it has room.
            if leads && !narrow {
                kit::button(("keep-highlight", ix), tr(bardo, says), kit::Lead::Decision)
                    .icon(IconName::Check)
                    .taking_focus(next)
                    .on_click(press)
                    .into_any_element()
            } else {
                let rank = if leads {
                    kit::Lead::Decision.into()
                } else {
                    kit::Asked::from(kit::Rank::Quiet)
                };
                let keep = kit::icon_button(
                    ("keep-highlight", ix),
                    IconName::Check,
                    tr(bardo, says),
                    rank,
                )
                .with_button(|button| button.selected(kept));
                let keep = keep.when(leads, |keep| {
                    keep.with_button(|button| button.taking_focus(next))
                });
                keep.on_click(press).into_any_element()
            }
        };
        let keep = div()
            .when(leads, |keep| {
                keep.debug_selector(|| "keep-leads".to_owned())
            })
            .child(keep);
        let discard = if video.is_some() || highlight.state == HighlightState::Discarded {
            blank()
        } else {
            kit::icon_button(
                ("discard-highlight", ix),
                IconName::Close,
                tr(bardo, Text::HighlightDiscard),
                kit::Rank::Quiet,
            )
            .when(leads, |discard| {
                let next = &self.finding.next.discard;
                discard.with_button(|button| button.taking_focus(next))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                if event.click_count() > 1 {
                    return;
                }
                this.decide(id, HighlightState::Discarded, cx);
                this.next_by_key(HighlightState::Discarded, event);
            }))
            .into_any_element()
        };
        let discard = div()
            .when(leads, |discard| {
                discard.debug_selector(|| "discard-leads".to_owned())
            })
            .child(discard);
        let toggle = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.open_highlight((!open).then_some(id), window, cx)
        };
        let more = kit::icon_button(
            ("open-highlight", ix),
            if open {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            },
            tr(bardo, Text::Details),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            toggle(this, window, cx);
        }));
        let buttons = h_flex()
            .flex_none()
            // At the end of the line wherever a narrow row puts them.
            .ml_auto()
            .child(watch.unwrap_or(play))
            .child(keep)
            .child(discard)
            .child(more);
        // What a kept one becomes: its card says what it takes, so there the
        // button is the card's.
        let becomes = match video {
            Some(video) => Some(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(kit::chip(
                        Tone::Success,
                        tr(bardo, Text::HighlightIsVideo),
                        cx,
                    ))
                    .child(
                        kit::button(
                            ("open-highlight-video", ix),
                            tr(bardo, Text::HighlightOpenVideo),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                this.open_video(video, cx);
                            },
                        )),
                    ),
            ),
            None if kept && !open => Some(
                h_flex().child(
                    kit::button(
                        ("make-highlight-video", ix),
                        tr(bardo, Text::HighlightMake),
                        kit::Rank::Secondary,
                    )
                    .disabled(away)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            this.make_or_ask(id, window, cx);
                        },
                    )),
                ),
            ),
            None => None,
        };
        let words = if narrow {
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .items_start()
                        .children(pictured.then(|| kit::miniature(&miniature, NARROW_PICTURE, cx)))
                        .child(title.flex_1().min_w_0().line_clamp(2).text_ellipsis()),
                )
                .child(facts)
                // The one to decide on keeps its buttons in the first screen.
                .children(reason.map(|reason| {
                    let lines = if leads { 1 } else { 2 };
                    reason.line_clamp(lines).text_ellipsis()
                }))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .children(becomes)
                        .child(buttons),
                )
        } else {
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_start()
                .children(pictured.then(|| kit::miniature(&miniature, PICTURE, cx)))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(kit::scaled(WORDS_WIDTH))
                        .gap_1()
                        .child(title)
                        .child(facts)
                        .children(reason)
                        .children(becomes),
                )
                .child(buttons)
        };
        let name = SharedString::from(highlight.title.clone());
        let row = if carded {
            let hover = crate::appearance::look(cx).tokens.hover;
            kit::press_on(kit::card(cx), ("highlight", ix), name)
                .debug_selector(move || format!("highlight-card-{ix}"))
                .flex_1()
                .p_3()
                .cursor_pointer()
                .hover(move |card| card.bg(hover))
        } else {
            kit::press_over(
                kit::list_row(("highlight", ix), open, cx),
                ("highlight", ix),
                name,
            )
        };
        let row = row
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| toggle(this, window, cx)))
            .child(words);
        let detail = self
            .finding
            .opened
            .as_ref()
            .filter(|_| open)
            .map(|opened| self.highlight_card(opened, narrow, cx));
        let revealed = open
            .then(|| kit::reveal_once(Rc::clone(&self.finding.reveal), Some(&self.form_scroll)));
        v_flex()
            .relative()
            .gap_1()
            .child(row)
            .children(detail)
            .children(revealed)
            .into_any_element()
    }

    /// What making the open highlight a video gives and takes, and the way
    /// to it.
    fn make_block(&self, id: HighlightId, plan: &MakingPlan, cx: &mut Context<Self>) -> AnyElement {
        // The question takes the buttons' place: it has its own.
        let ask = (self.finding.ask.as_ref())
            .filter(|asked| matches!(asked.what, AskedFor::Video(of) if of == id))
            .and_then(|_| self.budget_ask(cx));
        let bardo = self.bardo.read(cx);
        let unread = !plan.unread.is_zero();
        let away = self.is_missing();
        let asked = self.finding.ask.is_some();
        let provider = bardo.text(Text::ProviderName(plan.provider.provider()));
        let takes = if unread {
            bardo.text_with(
                Text::HighlightMakeUnread,
                &[
                    // Cut to the second as the card's own length is, and a
                    // fraction of one is no 0:00.
                    ("length", &bardo.clock(plan.unread.as_secs().max(1))),
                    ("provider", &provider),
                ],
            )
        } else {
            bardo.text(Text::HighlightMakeFree).into_owned()
        };
        let held = plan.missing_key.then(|| {
            let why = HighlightError::MissingVoiceKey(plan.provider).message();
            kit::said(Tone::Warning, why, bardo, cx)
        });
        let make = |name: &'static str, text: Text, rank: kit::Rank, hear: bool| {
            let price = hear.then(|| usual_price(bardo, &plan.estimate)).flatten();
            kit::paid(name, tr(bardo, text), rank, price)
                .disabled(away || asked || (hear && plan.missing_key))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.make_video(id, hear, BudgetConsent::Ask, cx)
                }))
        };

        let failed = (self.finding.not_made)
            .filter(|(of, _)| *of == id)
            .map(|(_, text)| kit::said(Tone::Danger, text, bardo, cx));
        let buttons = ask.is_none().then(|| {
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(make(
                    "make-video",
                    Text::HighlightMake,
                    kit::Rank::Secondary,
                    unread,
                ))
                .children(unread.then(|| {
                    make(
                        "make-video-uncaptioned",
                        Text::HighlightMakeWithout,
                        kit::Rank::Quiet,
                        false,
                    )
                }))
        });

        kit::well(cx)
            .relative()
            .p_3()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::HighlightMakeTitle)),
                    )
                    .child(guide::info(
                        bardo,
                        "make-video-info",
                        tr(bardo, Text::HighlightMakeWhat),
                        guide::refs::HIGHLIGHTS_MAKE,
                    )),
            )
            .child(kit::field_note(takes, cx))
            .children(held)
            .children(failed)
            .children(ask)
            .children(buttons)
            .child(kit::reveal_once(
                Rc::clone(&self.finding.reveal_make),
                Some(&self.form_scroll),
            ))
            .into_any_element()
    }

    /// What the open highlight holds: its fields, its ends, what is said
    /// in it and why it was suggested.
    fn highlight_card(&self, opened: &Opened, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let detail = &opened.detail;
        let highlight = &detail.highlight;
        let id = highlight.id;
        // A video holds its own copy: there it is changed from then on.
        let made = self.video_of(id).is_some();
        let becomes = if made {
            Some(kit::field_note(tr(bardo, Text::HighlightMadeHint), cx).into_any_element())
        } else if self.awaits_file() && highlight.state == HighlightState::Kept {
            let heading = div()
                .text_body()
                .font_semibold()
                .child(tr(bardo, Text::HighlightMakeTitle));
            let needs = self.needs_file(
                "choose-to-make-one",
                Text::HighlightMakeNeedsFile,
                Some(id),
                cx,
            );
            Some(
                kit::well(cx)
                    .relative()
                    .p_3()
                    .gap_3()
                    .child(heading)
                    .child(needs)
                    .child(kit::reveal_once(
                        Rc::clone(&self.finding.reveal_make),
                        Some(&self.form_scroll),
                    ))
                    .into_any_element(),
            )
        } else {
            self.finding
                .making
                .as_ref()
                .map(|plan| self.make_block(id, plan, cx))
        };
        let bardo = self.bardo.read(cx);
        let field = |ix, field| kit::form_field(field, (0, ix), None, cx);
        let title = field(
            0,
            FormField::new(
                tr(bardo, Text::HighlightTitle),
                kit::input(&opened.title).disabled(made),
            ),
        );
        let opening = field(
            1,
            FormField::new(
                tr(bardo, Text::HighlightOpening),
                kit::input(&opened.opening).disabled(made),
            )
            .after([kit::field_note(tr(bardo, Text::HighlightOpeningHint), cx)]),
        );
        let ends = [
            (
                HighlightEnd::Start,
                Text::HighlightStart,
                highlight.stretch.start,
            ),
            (HighlightEnd::End, Text::HighlightEnd, highlight.stretch.end),
        ]
        .into_iter()
        .enumerate()
        .map(|(row, (end, name, at))| {
            let name = tr(bardo, name);
            let moves =
                [
                    (EndStep::Large, false),
                    (EndStep::Small, false),
                    (EndStep::Small, true),
                    (EndStep::Large, true),
                ]
                .into_iter()
                .enumerate()
                .map(|(ix, (step, later))| {
                    let asked = EndMove { end, step, later };
                    let (icon, says) = move_look(step, later, detail.by_words);
                    let says = bardo.text_with(
                        Text::HighlightMoveAt,
                        &[("end", &name), ("move", &bardo.text(says))],
                    );
                    kit::icon_button(("move-end", row * 4 + ix), icon, says, kit::Rank::Quiet)
                        .disabled(made || !detail.can(asked))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.move_end(id, asked, cx)
                        }))
                })
                .collect::<Vec<_>>();
            let fact = kit::fact(
                &Fact {
                    label: Some(name.clone()),
                    figure: true,
                    ..Fact::new(moment(bardo, at))
                },
                cx,
            );
            let moves = h_flex().flex_none().children(moves);
            if narrow {
                v_flex().child(fact).child(moves)
            } else {
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(kit::scaled(END_WIDTH)).child(fact))
                    .child(moves)
            }
        })
        .collect::<Vec<_>>();
        let seconds = (!detail.by_words).then(|| {
            let why = if detail.heard {
                Text::HighlightBySecondsSilent
            } else {
                Text::HighlightBySeconds
            };
            kit::field_note(tr(bardo, why), cx)
        });
        let fold = if narrow { WORDS_FOLD.1 } else { WORDS_FOLD.0 };
        let long = detail.words.chars().count() > fold;
        let folded = long && !opened.all_words;
        let unfold =
            long.then(|| {
                let says = if folded {
                    Text::HighlightWordsAll
                } else {
                    Text::HighlightWordsLess
                };
                h_flex().child(kit::link("highlight-all-words", tr(bardo, says)).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        if let Some(opened) = this.finding.opened.as_mut() {
                            opened.all_words = !opened.all_words;
                            cx.notify();
                        }
                    }),
                ))
            });
        let part = |name: Text, text: &str, folded: bool| {
            (!text.is_empty()).then(|| {
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_caption()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(bardo, name)),
                    )
                    .child(
                        div()
                            .text_body()
                            .when(folded, |words| {
                                words.line_clamp(WORDS_LINES).text_ellipsis()
                            })
                            .child(kit::prose(text.to_owned())),
                    )
            })
        };
        let scores = highlight.ranking.as_ref().map(|ranking| {
            let facts: Vec<Fact> = [
                (Text::HighlightHook, Some(ranking.hook)),
                (Text::HighlightStandsAlone, Some(ranking.stands_alone)),
                (Text::HighlightPayoff, Some(ranking.payoff)),
                (Text::HighlightFit, ranking.fit),
            ]
            .into_iter()
            .filter_map(|(name, reason)| {
                Some(Fact {
                    label: Some(tr(bardo, name)),
                    figure: true,
                    ..Fact::new(reason?.score.value().to_string())
                })
            })
            .collect();
            kit::facts(&facts, cx)
        });
        kit::opened(cx)
            .p_4()
            .gap_3()
            .children(becomes)
            .children(part(Text::HighlightReason, &highlight.reason, false))
            .children(scores)
            .child(title)
            .child(opening)
            .child(v_flex().gap_1().children(ends).children(seconds))
            .children(part(Text::HighlightStrongest, &detail.strongest, false))
            .children(part(Text::HighlightWords, &detail.words, folded))
            .children(unfold)
            .into_any_element()
    }
}
