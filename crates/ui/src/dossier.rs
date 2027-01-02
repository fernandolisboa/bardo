//! The Dossier stage of a narrated or loose video (#435): what is known
//! about its topic before its script. A video without a dossier offers
//! *Start the dossier*; once started, the **Research** tab holds the
//! title and the angle as one line and the marks the video uses, and the
//! **Entries** tab the entries, typed, edited, confirmed, rejected and
//! deleted by hand, one compact row each (#463). Rules and storage live in
//! `bardo_app`; this file maps them to the screen.
//! The Research tab also researches the topic on the web, in passes (#436):
//! the one paid action here, shown with the most it can cost and asked
//! about first past a budget; its open questions and its runs are listed
//! beside it. With *Fiction* ticked, the Research tab also writes the story
//! bible (#437), paid the same way, and a confirmed fiction person or
//! place on the Entries tab can be saved to the World.
//! The stage's bar (#969) holds the tabs and, over the entries, the button
//! of their AI review (#794), read beside the notes of the research that
//! wrote them, and what is done to the whole list; on each row stands what
//! the review says of that one.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    CandidateId, ConfirmedAll, Dossier, DossierEntry, DossierEntryId, DossierText, EntryDraft,
    EntryFieldError, EntryKind, EntryOrigin, EntryState, FindingWeight, Finish, JobId, JobState,
    MAX_DOSSIER_QUESTIONS, Mark, Marks, Money, ResearchDepth, ResearchLimits, UnseenThing,
    VideoProjectId,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, DossierError, DossierHelp, DossierPage, DossierReview,
    DossierRun, DossierShown, DossierView, EntriesLead, EntryAction, EntryFindingView,
    EntryReviewView, GuideRef, SpendEstimate, Stage, Text, TourAnchor, UnseenList, start_refusal,
};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, ClickEvent, Div, Entity, EventEmitter, Point, ScrollHandle,
    SharedString, Subscription, Task, Window, div,
};

use crate::aside::{Aside, tells_of};
use crate::dossier_media::DossierMediaPanel;
use crate::findings::{ChecksStand, Note, checks_button, fold, note_ruled};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::media_pool::UnseenDecided;
use crate::parts::{Action, Toolbar};
use crate::shell::tr;
use crate::spend::{budget_question, ceiling_price, check_price, check_refusal, including};

/// How often the panel looks at its research run while one is shown.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// What the panel last saw of the dossier's runs: each run's state and
/// progress, whether one is at work and whether one is still stopping. A
/// run retried from Jobs is an older one, so every run counts. The review
/// of the entries counts with them.
type Seen = (Vec<(JobId, JobState, u16)>, bool, Option<bool>);

fn seen(view: &DossierView) -> Seen {
    (
        view.runs
            .iter()
            .map(|run| &run.job)
            .chain(view.review.iter().filter_map(|review| review.job.as_ref()))
            .map(|job| (job.id(), job.state(), job.progress().permille()))
            .collect(),
        view.busy,
        view.stopping,
    )
}

/// The run at work: one at a time, a research or a story bible (a run
/// retried from Jobs may be an older one).
fn at_work(view: &DossierView) -> Option<&DossierRun> {
    view.runs
        .iter()
        .rev()
        .find(|run| run.job.state().is_active())
}

/// The run a card follows: of the research (`bible` false) or of the story
/// bible, the one at work, else the newest.
fn current(view: &DossierView, bible: bool) -> Option<&DossierRun> {
    let mut of_kind = view.runs.iter().rev().filter(|run| run.bible == bible);
    of_kind
        .clone()
        .find(|run| run.job.state().is_active())
        .or_else(|| of_kind.next())
}

/// Whether a dossier with these marks is researched: fiction is not.
fn researched(marks: Marks) -> bool {
    marks.uses(Mark::Fact) || marks.uses(Mark::Myth)
}

/// The dossier changed: the stages and what reads it are read again.
pub struct DossierChanged;

/// The tab on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DossierTab {
    Research,
    Entries,
    Media,
}

/// What the panel says after the last action.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Notice {
    Done(Text),
    ConfirmedAll(ConfirmedAll),
    Error(Text),
}

/// What the entry form is doing, while open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Add,
    Edit(DossierEntryId),
}

impl Form {
    fn text(self) -> DossierText {
        match self {
            Form::Add => DossierText::NewEntry,
            Form::Edit(entry) => DossierText::Entry(entry),
        }
    }
}

/// Which entries the list shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Filter {
    waiting_only: bool,
    /// Those the AI review left an open note on.
    with_notes: bool,
    mark: Option<Mark>,
    kind: Option<EntryKind>,
}

impl Filter {
    /// `noted`: whether the AI review left an open note on `entry`.
    fn shows(self, entry: &DossierEntry, noted: bool) -> bool {
        (!self.waiting_only || entry.state == EntryState::Suggested)
            && (!self.with_notes || noted)
            && self.mark.is_none_or(|mark| entry.mark == mark)
            && self.kind.is_none_or(|kind| entry.kind == kind)
    }
}

pub struct DossierPanel {
    bardo: Entity<Bardo>,
    video: Option<VideoProjectId>,
    view: Option<DossierView>,
    /// What a run ahead confirmed and nobody looked at yet (#506).
    unseen: UnseenList,
    /// Why the stage could not be read.
    unavailable: Option<Text>,
    tab: DossierTab,
    /// The Media tab: declared imports and own footage.
    media: Entity<DossierMediaPanel>,
    /// The anchor the guide lit when last drawn.
    guided: Option<TourAnchor>,
    /// The marks *Start the dossier* starts with.
    start_marks: Marks,
    filter: Filter,
    /// The entry the unseen list led to.
    picked: Option<kit::Picked<DossierEntryId>>,
    form: Option<Form>,
    /// What the form opened with, as saved.
    form_was: EntryDraft,
    /// What was typed for an entry or a question whose editor is on another
    /// now (#1011).
    aside: Aside,
    /// The video whose words, kept while it was closed, the fields took in.
    holds: Option<VideoProjectId>,
    form_mark: Mark,
    form_kind: EntryKind,
    name: Entity<InputState>,
    when: Entity<InputState>,
    text: Entity<TextareaState>,
    address: Entity<InputState>,
    field_errors: Vec<EntryFieldError>,
    /// The entry *Delete* asks about.
    asking_delete: Option<DossierEntryId>,
    /// *Confirm all waiting* is asking first.
    asking_confirm_all: bool,
    /// The entry form's name holds the keyboard: its hint shows the
    /// guide's link.
    name_focused: bool,
    notice: Option<Notice>,
    /// The depth the next run goes to: the video's default until changed.
    depth: ResearchDepth,
    /// What the next run researches first, when typed.
    instruction: Entity<InputState>,
    /// What a run at `depth` costs at most, and usually costs.
    estimate: Option<(SpendEstimate, Option<Money>)>,
    /// A run past a budget, asking first.
    ask: Option<SpendEstimate>,
    /// Why the run asked for did not start.
    refused: Option<Text>,
    /// What the story bible should be, when typed.
    wish: Entity<InputState>,
    /// What a story bible costs at most, and usually costs.
    bible_estimate: Option<(SpendEstimate, Option<Money>)>,
    /// A story bible past a budget, asking first.
    bible_ask: Option<SpendEstimate>,
    /// Why the story bible asked for did not start.
    bible_refused: Option<Text>,
    /// Why the last change of the open questions was refused.
    question_refused: Option<Text>,
    /// A question typed to add.
    new_question: Entity<InputState>,
    /// The question being edited, as it is saved: a run may move it.
    editing_question: Option<String>,
    question_edit: Entity<InputState>,
    /// Who does the video's AI checks.
    checker: Option<String>,
    /// Who writes the video's text: a panel is drawn after the screen it is
    /// in, so the texts that name who writes are told here again (#1055).
    writer: Option<bardo_app::bardo_domain::TextModelRef>,
    /// The review of the entries shows, under the bar whose button opens it.
    review_open: bool,
    /// The page *Add an entry* opened its form in, or *Show* an editor: the
    /// field that takes the keyboard is brought into view there once.
    name_shown: Option<(Rc<Cell<bool>>, ScrollHandle)>,
    /// A review of the entries past a budget, asking first.
    review_ask: Option<SpendEstimate>,
    /// Why the review asked for did not start.
    review_refused: Option<Text>,
    /// The entry whose dismissed notes are on show.
    dismissed: Option<DossierEntryId>,
    /// What the panel last saw of the runs, and of the job list.
    seen: Seen,
    revision: u64,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<DossierChanged> for DossierPanel {}

impl DossierPanel {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let when = cx.new(|cx| InputState::new(window, cx));
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("https://"));
        let instruction = cx.new(|cx| InputState::new(window, cx));
        let wish = cx.new(|cx| InputState::new(window, cx));
        let placeholder = tr(bardo.read(cx), Text::DossierQuestionPlaceholder);
        let new_question = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let question_edit = cx.new(|cx| InputState::new(window, cx));
        let media = cx.new(|cx| DossierMediaPanel::new(bardo.clone(), window, cx));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let mut subscriptions = Vec::new();
        let pool = media.read(cx).pool().clone();
        subscriptions
            .push(cx.subscribe(&pool, |_, _, _: &UnseenDecided, cx| cx.emit(DossierChanged)));
        // Typing clears what the last save was refused with.
        for input in [&name, &when, &address] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.field_errors.clear();
                    cx.notify();
                }
            }));
        }
        subscriptions.push(cx.subscribe(&text, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.field_errors.clear();
                cx.notify();
            }
        }));
        subscriptions.extend(tells_of(
            &[&instruction, &wish, &new_question, &question_edit],
            cx,
        ));
        Self {
            bardo,
            video: None,
            view: None,
            unseen: UnseenList::default(),
            unavailable: None,
            tab: DossierTab::Research,
            media,
            guided: None,
            start_marks: Marks::default(),
            filter: Filter::default(),
            picked: None,
            form: None,
            form_was: no_entry(Mark::Fact),
            aside: Aside::default(),
            holds: None,
            form_mark: Mark::Fact,
            form_kind: EntryKind::Event,
            name,
            when,
            text,
            address,
            field_errors: Vec::new(),
            asking_delete: None,
            asking_confirm_all: false,
            name_focused: false,
            notice: None,
            depth: ResearchDepth::default(),
            instruction,
            estimate: None,
            ask: None,
            wish,
            bible_estimate: None,
            bible_ask: None,
            refused: None,
            bible_refused: None,
            question_refused: None,
            new_question,
            editing_question: None,
            question_edit,
            checker: None,
            writer: None,
            review_open: false,
            name_shown: None,
            review_ask: None,
            review_refused: None,
            dismissed: None,
            seen: (Vec::new(), false, None),
            revision: 0,
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the Dossier stage of `video` as it is stored now. Returns
    /// whether the video has a dossier. Another video starts on its
    /// Research tab with nothing said; the same one keeps its tab, its
    /// filters and an entry being typed.
    /// The Media tab.
    pub fn media(&self) -> &Entity<DossierMediaPanel> {
        &self.media
    }

    pub fn show(
        &mut self,
        video: Option<VideoProjectId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let other = self.video != video;
        self.video = video;
        self.reload(other, cx);
        self.media
            .update(cx, |media, cx| media.show(video, window, cx));
        // A key asked for may have been saved since. This also runs while
        // any job moves, so what is still missing stays said.
        let bardo = self.bardo.read(cx);
        let stands = |why: &Text| !bardo.is_over(*why);
        self.refused = self.refused.filter(stands);
        self.bible_refused = self.bible_refused.filter(stands);
        if other {
            let started = self.dossier().is_some_and(|d| !d.entries().is_empty());
            self.tab = if started {
                DossierTab::Entries
            } else {
                DossierTab::Research
            };
            self.filter = Filter::default();
            self.leave_picked(cx);
            self.notice = None;
            self.asking_delete = None;
            self.asking_confirm_all = false;
            self.ask = None;
            self.bible_ask = None;
            self.refused = None;
            self.bible_refused = None;
            self.question_refused = None;
            self.review_open = false;
            self.review_ask = None;
            self.review_refused = None;
            self.dismissed = None;
            self.editing_question = None;
            self.aside.clear();
            self.holds = None;
            self.instruction
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.wish
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.new_question
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.close_form(window, cx);
        }
        cx.notify();
        self.dossier().is_some()
    }

    /// Reads the video's stage again. `other`: it is another video, which
    /// starts at its own default depth.
    fn reload(&mut self, other: bool, cx: &mut Context<Self>) {
        self.unseen = self
            .video
            .and_then(|video| self.bardo.read(cx).unseen_list(video).ok())
            .unwrap_or_default();
        let read = self
            .video
            .map(|video| self.bardo.read(cx).dossier_view(video));
        match read {
            Some(Ok(view)) => {
                self.unavailable = None;
                if other || self.view.is_none() {
                    self.start_marks = view.suggested_marks;
                    self.depth = view.depth;
                }
                self.seen = seen(&view);
                self.view = Some(view);
            }
            Some(Err(error)) => {
                self.view = None;
                self.unavailable = Some(error.message().unwrap_or(Text::DossierNotLoaded));
            }
            None => {
                self.view = None;
                self.unavailable = None;
            }
        }
        let models = self
            .video
            .and_then(|video| self.bardo.read(cx).video_models(video).ok());
        self.checker = models.as_ref().map(|models| {
            let model = models.checker.model().unwrap_or(&models.text);
            bardo_app::model_name(model.model()).to_owned()
        });
        self.writer = models.map(|models| models.text);
        // With no note left, its filter would hide everything.
        if self.review().is_none_or(|review| review.flagged == 0) {
            self.filter.with_notes = false;
        }
        self.leave_gone(cx);
        // A mark the video no longer uses filters nothing: its tab is gone.
        if let Some(mark) = self.filter.mark
            && !self.dossier().is_some_and(|d| d.marks().uses(mark))
        {
            self.filter.mark = None;
        }
        self.estimate_again(cx);
    }

    /// What a run at the chosen depth costs, while the dossier can be
    /// researched, and what a story bible costs, while it uses fiction.
    fn estimate_again(&mut self, cx: &mut Context<Self>) {
        self.estimate = match (self.video, self.dossier()) {
            (Some(video), Some(dossier)) if researched(dossier.marks()) => self
                .bardo
                .read(cx)
                .dossier_research_estimate(video, self.depth)
                .ok(),
            _ => None,
        };
        self.bible_estimate = match (self.video, self.dossier()) {
            (Some(video), Some(dossier)) if dossier.marks().uses(Mark::Fiction) => {
                self.bardo.read(cx).story_bible_estimate(video).ok()
            }
            _ => None,
        };
    }

    /// Reads the stage again when its research run moved, and tells the
    /// stage: a run that ends has added entries.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let revision = self.bardo.read(cx).jobs_revision();
        if revision == self.revision {
            return;
        }
        self.revision = revision;
        let Ok(view) = self.bardo.read(cx).dossier_view(video) else {
            return;
        };
        if seen(&view) != self.seen {
            // The run a change was refused for has ended.
            if !view.busy {
                if matches!(self.notice, Some(Notice::Error(Text::DossierBusy))) {
                    self.notice = None;
                }
                let over = |why: &Text| *why != Text::DossierBusy;
                self.refused = self.refused.filter(over);
                self.bible_refused = self.bible_refused.filter(over);
            }
            self.reload(false, cx);
            cx.emit(DossierChanged);
            cx.notify();
        }
    }

    /// Starts a research of the dossier at the chosen depth.
    fn research(&mut self, consent: BudgetConsent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.ask = None;
        self.refused = None;
        self.notice = None;
        let instruction = self.instruction.read(cx).value().to_string();
        let started =
            self.bardo
                .read(cx)
                .research_dossier(video, self.depth, &instruction, consent);
        match started {
            Ok(_) => {
                self.instruction
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.reload(false, cx);
                cx.emit(DossierChanged);
            }
            Err(DossierError::OverBudget(estimate)) => self.ask = Some(*estimate),
            Err(error) => self.refused = error.message(),
        }
        cx.notify();
    }

    /// Writes the story bible.
    fn write_bible(&mut self, consent: BudgetConsent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.bible_ask = None;
        self.bible_refused = None;
        self.notice = None;
        let wish = self.wish.read(cx).value().to_string();
        match self.bardo.read(cx).write_story_bible(video, &wish, consent) {
            Ok(_) => {
                self.wish
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.reload(false, cx);
                cx.emit(DossierChanged);
            }
            Err(DossierError::OverBudget(estimate)) => self.bible_ask = Some(*estimate),
            Err(error) => self.bible_refused = error.message(),
        }
        cx.notify();
    }

    /// Saves a fiction person or place to the project's World, or to the
    /// global library's with `global`.
    fn save_to_world(
        &mut self,
        entry: DossierEntryId,
        global: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(video) = self.video else {
            return;
        };
        let saved = self
            .bardo
            .read(cx)
            .save_dossier_entry_to_world(video, entry, global);
        self.show(self.video, window, cx);
        self.notice = Some(match saved {
            Ok(saved) if saved.picked => Notice::Done(Text::DossierSavedToWorld),
            Ok(_) => Notice::Done(Text::DossierSavedToWorldNotPicked),
            Err(error) => Notice::Error(error.message()),
        });
        cx.emit(DossierChanged);
        cx.notify();
    }

    /// Grades the video's cut in the suggested `finish` (#445).
    fn apply_finish(&mut self, finish: Finish, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        if self.bardo.read(cx).apply_finish(video, finish).is_err() {
            self.notice = Some(Notice::Error(Text::DossierFinishNotApplied));
        }
        self.reload(false, cx);
        cx.notify();
    }

    /// Stops the run at work; what it already sent is finished first.
    fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.view.as_ref().and_then(at_work) else {
            return;
        };
        if self.bardo.read(cx).cancel_job(run.job.id()).is_err() {
            self.notice = Some(Notice::Error(Text::DossierNotSaved));
        }
        self.reload(false, cx);
        cx.notify();
    }

    fn set_depth(&mut self, depth: ResearchDepth, cx: &mut Context<Self>) {
        self.depth = depth;
        self.ask = None;
        self.estimate_again(cx);
        cx.notify();
    }

    /// Takes a change of the open questions. They stand far down the page,
    /// so why one was refused shows in their card.
    fn question_changed<T>(
        &mut self,
        changed: Result<T, DossierError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let taken = self
            .changed(changed, |_| Notice::Done(Text::DossierSaved), window, cx)
            .is_some();
        self.question_refused = match self.notice.take() {
            // The card says it by itself for as long as the run goes.
            Some(Notice::Error(why)) if why != Text::DossierBusy => Some(why),
            _ => None,
        };
        taken
    }

    fn add_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let text = self.new_question.read(cx).value().to_string();
        let added = self.bardo.read(cx).add_dossier_question(video, &text);
        if self.question_changed(added, window, cx) {
            self.new_question
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn edit_question(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.dossier().and_then(|d| d.questions().get(index)) else {
            return;
        };
        let was = question.text.clone();
        self.aside.put(self.question_typed(cx));
        let text = (self.aside.take(kept::question(&was))).unwrap_or_else(|| was.clone());
        self.editing_question = Some(was);
        self.question_edit
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.notice = None;
        self.question_refused = None;
        cx.notify();
    }

    fn save_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(video), Some(index)) = (self.video, self.question_open()) else {
            return;
        };
        let text = self.question_edit.read(cx).value().to_string();
        let edited = self
            .bardo
            .read(cx)
            .edit_dossier_question(video, index, &text);
        if edited.is_ok()
            && let Some(was) = self.editing_question.take()
        {
            self.aside.forget(kept::question(&was));
        }
        self.question_changed(edited, window, cx);
    }

    fn move_question(
        &mut self,
        index: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(video) = self.video else {
            return;
        };
        let moved = self.bardo.read(cx).move_dossier_question(video, index, to);
        self.question_changed(moved, window, cx);
    }

    fn remove_question(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let gone = (self.dossier().and_then(|d| d.questions().get(index)))
            .map(|question| kept::question(&question.text));
        let removed = self.bardo.read(cx).remove_dossier_question(video, index);
        if let Some(gone) = gone.filter(|_| removed.is_ok()) {
            self.discard(gone, window, cx);
        }
        self.question_changed(removed, window, cx);
    }

    fn review(&self) -> Option<&DossierReview> {
        self.view.as_ref()?.review.as_ref()
    }

    /// Whether the filters show `entry`.
    fn shows(&self, entry: &DossierEntry) -> bool {
        let noted = self
            .review()
            .and_then(|review| review.said.get(&entry.id))
            .is_some_and(|said| !said.open.is_empty());
        self.filter.shows(entry, noted)
    }

    fn dossier(&self) -> Option<&Dossier> {
        self.view.as_ref().and_then(|view| view.dossier.as_ref())
    }

    /// What the help menu says of the stage now (#555): the sentences the
    /// info marks beside its titles and buttons held, for the tab on
    /// screen and what it shows, each with the guide section that says
    /// more.
    pub fn help(&self, cx: &App) -> Vec<(SharedString, GuideRef)> {
        let bardo = self.bardo.read(cx);
        let started = self.view.as_ref().map(|view| (view, view.dossier.as_ref()));
        let (page, shown) = match started {
            None => (DossierPage::Unavailable, DossierShown::default()),
            Some((_, None)) => (DossierPage::Start, DossierShown::default()),
            Some((view, Some(dossier))) => match self.tab {
                DossierTab::Research => (
                    DossierPage::Research,
                    DossierShown {
                        finish: view.suggests_finish,
                        questions: researched(dossier.marks()) || !dossier.questions().is_empty(),
                        ..DossierShown::default()
                    },
                ),
                DossierTab::Entries => {
                    // A row offers the World as its leading action,
                    // unless its form is open in its place or *Delete*
                    // is asking.
                    let editing = match self.form {
                        Some(Form::Edit(id)) => Some(id),
                        _ => None,
                    };
                    let save_to_world = dossier.entries().iter().any(|entry| {
                        self.shows(entry)
                            && editing != Some(entry.id)
                            && self.asking_delete != Some(entry.id)
                            && matches!(
                                view.entry_actions(entry).lead,
                                Some(EntryAction::SaveToProjectWorld | EntryAction::SaveToLibrary)
                            )
                    });
                    (
                        DossierPage::Entries,
                        DossierShown {
                            confirm_all: dossier.waiting() > 0,
                            save_to_world,
                            ..DossierShown::default()
                        },
                    )
                }
                DossierTab::Media => (DossierPage::Media, DossierShown::default()),
            },
        };
        DossierHelp::of(page, shown)
            .into_iter()
            .map(|sentence| {
                let section = match sentence {
                    DossierHelp::About | DossierHelp::Optional | DossierHelp::Start => {
                        guide::refs::DOSSIER_START
                    }
                    DossierHelp::Marks => guide::refs::DOSSIER_MARKS,
                    DossierHelp::Finish(_) => guide::refs::DOSSIER_FINISH,
                    DossierHelp::Questions => guide::refs::DOSSIER_QUESTIONS,
                    DossierHelp::Runs => guide::refs::DOSSIER_RUNS,
                    DossierHelp::Entries => guide::refs::DOSSIER_ENTRIES,
                    DossierHelp::ConfirmAll => guide::refs::DOSSIER_REVIEW,
                    DossierHelp::SaveToWorld => guide::refs::DOSSIER_WORLD,
                    DossierHelp::Pool => guide::refs::DOSSIER_MEDIA_POOL,
                    DossierHelp::PoolTerms => guide::refs::DOSSIER_MEDIA_TERMS,
                    DossierHelp::Declared => guide::refs::DOSSIER_DECLARED,
                    DossierHelp::OwnFootage => guide::refs::DOSSIER_OWN_FOOTAGE,
                    DossierHelp::CreditsOnScreen => guide::refs::DOSSIER_CREDITS_ON_SCREEN,
                };
                (SharedString::from(bardo.dossier_help(sentence)), section)
            })
            .collect()
    }

    /// Shows how a change ended and tells the stage.
    fn changed<T>(
        &mut self,
        changed: Result<T, DossierError>,
        done: impl FnOnce(&T) -> Notice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        let out = match changed {
            Ok(value) => {
                self.notice = Some(done(&value));
                self.field_errors.clear();
                Some(value)
            }
            Err(error) => {
                self.field_errors = error.field_errors().to_vec();
                self.notice = error.message().map(Notice::Error);
                None
            }
        };
        self.show(self.video, window, cx);
        cx.emit(DossierChanged);
        out
    }

    /// *Open*, on an entry nobody looked at: its row, whatever the filters
    /// hid. `scroll` is the page's.
    pub fn show_entry(
        &mut self,
        entry: DossierEntryId,
        scroll: ScrollHandle,
        cx: &mut Context<Self>,
    ) {
        self.leave_picked(cx);
        self.tab = DossierTab::Entries;
        self.filter = Filter::default();
        self.picked = Some(kit::Picked::new(entry, scroll));
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn show_media_for_tests(&mut self, cx: &mut Context<Self>) {
        self.tab = DossierTab::Media;
        cx.notify();
    }

    /// The same on found media: its card on the Media tab.
    pub fn show_found(&mut self, found: CandidateId, scroll: ScrollHandle, cx: &mut Context<Self>) {
        self.leave_picked(cx);
        self.tab = DossierTab::Media;
        let pool = self.media.read(cx).pool().clone();
        pool.update(cx, |pool, cx| {
            pool.pick(Some(kit::Picked::new(found, scroll)), cx)
        });
        cx.notify();
    }

    /// What *Open* led to is no longer drawn as chosen.
    fn leave_picked(&mut self, cx: &mut Context<Self>) {
        self.picked = None;
        let pool = self.media.read(cx).pool().clone();
        pool.update(cx, |pool, cx| pool.pick(None, cx));
    }

    /// A tour step or a pointer that lights a control of one of the tabs
    /// opens that tab, once per anchor, so the light finds its control.
    fn follow_the_guide(&mut self, cx: &App) {
        let bardo = self.bardo.read(cx);
        let anchor = bardo
            .tour_step(false)
            .and_then(|step| step.anchor)
            .or_else(|| bardo.pointer().and_then(|pointer| pointer.anchor));
        if anchor == self.guided {
            return;
        }
        self.guided = anchor;
        if let Some(TourAnchor::Control(
            Control::DossierDeclare
            | Control::DossierDeclared
            | Control::DossierOwnFootage
            | Control::DossierCreditsOnScreen
            | Control::DossierMediaTerms
            | Control::DossierBankSearch
            | Control::DossierPool
            | Control::DossierMediaReview,
        )) = anchor
        {
            self.tab = DossierTab::Media;
        }
        if let Some(TourAnchor::Control(
            Control::DossierAdd
            | Control::DossierEntries
            | Control::DossierConfirmAll
            | Control::DossierReview,
        )) = anchor
        {
            self.tab = DossierTab::Entries;
        }
        if let Some(TourAnchor::Control(
            Control::DossierMarks
            | Control::DossierResearch
            | Control::DossierQuestions
            | Control::DossierRuns
            | Control::DossierBible,
        )) = anchor
        {
            self.tab = DossierTab::Research;
        }
    }

    /// Starts the dossier; `research`: and its first research at once.
    fn start(&mut self, research: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let started = self.bardo.read(cx).start_dossier(video, self.start_marks);
        if self
            .changed(started, |_| Notice::Done(Text::DossierStarted), window, cx)
            .is_some()
        {
            if research {
                // The Research tab shows the run, or the budget question.
                self.tab = DossierTab::Research;
                self.estimate_again(cx);
                self.research(BudgetConsent::Ask, window, cx);
            } else {
                self.tab = DossierTab::Entries;
            }
        }
    }

    fn set_mark(&mut self, mark: Mark, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(video), Some(marks)) = (self.video, self.dossier().map(Dossier::marks)) else {
            return;
        };
        let changed = self
            .bardo
            .read(cx)
            .set_dossier_marks(video, marks.with(mark, on));
        // Nothing to say when it worked: the box shows it.
        let ok = changed.is_ok();
        self.changed(changed, |_| Notice::Done(Text::DossierSaved), window, cx);
        if ok {
            self.notice = None;
        }
    }

    fn open_form(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        let draft = match form {
            Form::Add => {
                let marks = self.dossier().map(Dossier::marks).unwrap_or_default();
                // A new entry starts with the first mark the video uses.
                no_entry(marks.marks().first().copied().unwrap_or(Mark::Fact))
            }
            Form::Edit(id) => match self.dossier().and_then(|d| d.entry(id)) {
                Some(entry) => EntryDraft::of(entry),
                None => return,
            },
        };
        self.aside.put(self.form_typed(cx));
        self.form = Some(form);
        self.form_was = draft.clone();
        let draft = self.aside.take_form(form.text()).unwrap_or(draft);
        self.form_mark = draft.mark;
        self.form_kind = draft.kind;
        self.fill_inputs(&draft, window, cx);
        self.field_errors.clear();
        self.notice = None;
        self.asking_delete = None;
        cx.notify();
    }

    fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.field_errors.clear();
        self.fill_inputs(&no_entry(Mark::Fact), window, cx);
    }

    fn fill_inputs(&mut self, draft: &EntryDraft, window: &mut Window, cx: &mut Context<Self>) {
        let (name, when, text, address) = (
            draft.name.clone(),
            draft.when.clone(),
            draft.text.clone(),
            draft.address.clone(),
        );
        self.name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.when
            .update(cx, |input, cx| input.set_value(when, window, cx));
        self.text
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.address
            .update(cx, |input, cx| input.set_value(address, window, cx));
    }

    fn draft(&self, cx: &App) -> EntryDraft {
        EntryDraft {
            mark: self.form_mark,
            kind: self.form_kind,
            name: self.name.read(cx).value().to_string(),
            when: self.when.read(cx).value().to_string(),
            text: self.text.read(cx).value().to_string(),
            address: self.address.read(cx).value().to_string(),
        }
    }

    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(video), Some(form)) = (self.video, self.form) else {
            return;
        };
        let draft = self.draft(cx);
        let saved = match form {
            Form::Add => {
                let before = self.dossier().map(Dossier::marks).unwrap_or_default();
                let added = self.bardo.read(cx).add_dossier_entry(video, &draft);
                self.changed(
                    added,
                    |(dossier, _)| {
                        // Typing an entry with a mark the video did not
                        // use ticks that mark on: say so.
                        Notice::Done(
                            if before.uses(draft.mark) || !dossier.marks().uses(draft.mark) {
                                Text::DossierAdded
                            } else {
                                Text::DossierAddedMarkOn
                            },
                        )
                    },
                    window,
                    cx,
                )
                .is_some()
            }
            Form::Edit(entry) => {
                let edited = self.bardo.read(cx).edit_dossier_entry(video, entry, &draft);
                self.changed(edited, |_| Notice::Done(Text::DossierSaved), window, cx)
                    .is_some()
            }
        };
        if saved {
            self.discard(form.text(), window, cx);
        }
    }

    fn set_state(
        &mut self,
        entry: DossierEntryId,
        state: EntryState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(video) = self.video else {
            return;
        };
        let changed = self
            .bardo
            .read(cx)
            .set_dossier_entry_state(video, entry, state);
        let notice = if state == EntryState::Rejected {
            Text::DossierRejectedNotice
        } else {
            Text::DossierConfirmedNotice
        };
        self.changed(changed, |_| Notice::Done(notice), window, cx);
    }

    fn delete(&mut self, entry: DossierEntryId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.asking_delete = None;
        let deleted = self.bardo.read(cx).delete_dossier_entry(video, entry);
        if deleted.is_ok() {
            self.discard(DossierText::Entry(entry), window, cx);
        }
        self.changed(
            deleted,
            |_| Notice::Done(Text::DossierDeletedNotice),
            window,
            cx,
        );
    }

    fn confirm_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.asking_confirm_all = false;
        let confirmed = self.bardo.read(cx).confirm_all_dossier_entries(video);
        self.changed(
            confirmed,
            |(_, done)| Notice::ConfirmedAll(*done),
            window,
            cx,
        );
    }

    fn render_notice(&self, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        self.notice.as_ref().map(|notice| {
            match notice {
                Notice::Done(text) => kit::said(Tone::Success, *text, bardo, cx),
                Notice::ConfirmedAll(done) => {
                    let mut said = bardo.text_with(
                        if done.skipped == 0 {
                            Text::DossierConfirmAllDoneAll
                        } else {
                            Text::DossierConfirmAllDone
                        },
                        &[
                            ("confirmed", &done.confirmed.to_string()),
                            ("skipped", &done.skipped.to_string()),
                        ],
                    );
                    if done.flagged > 0 {
                        said = format!(
                            "{said} {}",
                            bardo.text_with(
                                Text::DossierConfirmAllFlagged,
                                &[("n", &done.flagged.to_string())],
                            )
                        );
                    }
                    kit::notice(
                        if done.skipped + done.flagged == 0 {
                            Tone::Success
                        } else {
                            Tone::Warning
                        },
                        SharedString::from(said),
                        cx,
                    )
                }
                Notice::Error(text) => kit::said(Tone::Danger, *text, bardo, cx),
            }
            .into_any_element()
        })
    }

    /// One tick box per mark, with what the mark means.
    fn mark_boxes(
        &self,
        id: &'static str,
        marks: Marks,
        on_click: fn(&mut Self, Mark, bool, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        v_flex()
            .gap_2()
            .children(Mark::ALL.map(|mark| {
                v_flex()
                    .gap(kit::scaled(2.))
                    .child(
                        kit::checkbox(
                            (id, mark as usize),
                            tr(bardo, Text::DossierMarkName(mark)),
                            marks.uses(mark),
                        )
                        .on_click(cx.listener(
                            move |this, checked: &bool, window, cx| {
                                on_click(this, mark, *checked, window, cx)
                            },
                        )),
                    )
                    .child(
                        div()
                            .pl_6()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::DossierMarkHint(mark))),
                    )
            }))
            .when(marks.is_dramatized(), |boxes| {
                boxes.child(h_flex().child(kit::chip(
                    Tone::Info,
                    tr(bardo, Text::DossierDramatized),
                    cx,
                )))
            })
            .into_any_element()
    }

    /// *Start the dossier*, before there is one.
    fn render_start(&self, cx: &mut Context<Self>) -> AnyElement {
        let boxes = self.mark_boxes(
            "dossier-start-mark",
            self.start_marks,
            |this, mark, on, _, cx| {
                this.start_marks = this.start_marks.with(mark, on);
                this.notice = None;
                cx.notify();
            },
            cx,
        );
        let bardo = self.bardo.read(cx);
        let card = kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::DossierStartTitle)))
            .child(muted(cx, tr(bardo, Text::DossierStartHint)))
            .child(boxes)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        kit::button(
                            "dossier-start",
                            tr(bardo, Text::DossierStart),
                            kit::lead_if(!self.start_marks.is_empty(), kit::Lead::NextStep),
                        )
                        .disabled(self.start_marks.is_empty())
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.start(false, window, cx),
                        )),
                    )
                    .when(researched(self.start_marks), |row| {
                        row.child(
                            kit::button(
                                "dossier-start-research",
                                tr(bardo, Text::DossierStartAndResearch),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.start(true, window, cx),
                            )),
                        )
                    }),
            )
            // A disabled start says what is missing.
            .children(
                start_refusal(self.start_marks)
                    .map(|missing| kit::said(Tone::Neutral, missing, bardo, cx).text_caption()),
            );
        kit::anchor(TourAnchor::Control(Control::DossierStart), card).into_any_element()
    }

    /// The Research tab: the title and the angle as one line, the marks,
    /// the research, its questions, the story bible and the runs.
    fn render_topic(
        &self,
        view: &DossierView,
        dossier: &Dossier,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let boxes = self.mark_boxes(
            "dossier-mark",
            dossier.marks(),
            |this, mark, on, window, cx| this.set_mark(mark, on, window, cx),
            cx,
        );
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let (title, angle) = view.summary();
        let note = if view.project.is_loose() {
            Text::DossierTopicLooseNote
        } else {
            Text::DossierTopicThemeNote
        };
        // Read only here, so a line and not a card: the title, the angle
        // and where they are changed.
        let topic =
            h_flex()
                .flex_wrap()
                .gap_x_2()
                .gap_y(kit::scaled(2.))
                .items_baseline()
                .child(
                    div()
                        .min_w_0()
                        .text_body()
                        .font_semibold()
                        .child(SharedString::from(title.to_owned())),
                )
                .child(match angle {
                    Some(angle) => div()
                        .text_body()
                        .child(SharedString::from(format!("· {angle}"))),
                    None => div().text_body().text_color(theme.muted_foreground).child(
                        SharedString::from(format!("· {}", tr(bardo, Text::DossierTopicNoAngle))),
                    ),
                })
                .child(
                    div()
                        .min_w_0()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, note)),
                );
        let marks = kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::DossierMarksTitle)))
            .child(muted(cx, tr(bardo, Text::DossierMarksHint)))
            .child(boxes)
            .when(view.suggests_drawn_look, |card| {
                card.child(kit::notice(
                    Tone::Info,
                    tr(bardo, Text::DossierDrawnLookSuggestion),
                    cx,
                ))
            });
        let mut cards = vec![
            topic.into_any_element(),
            kit::anchor(TourAnchor::Control(Control::DossierMarks), marks).into_any_element(),
        ];
        // The plan has found scenes and the cut no finish: the stage
        // suggests one, and the user applies it (#445).
        if let Some(finish) = view.suggests_finish {
            let name = bardo.text(Text::FinishName(finish));
            let fill = [("finish", name.as_ref())];
            cards.push(
                kit::card(cx)
                    .p_4()
                    .gap_3()
                    .child(kit::notice(
                        Tone::Info,
                        bardo.text_with(Text::DossierFinishSuggestion, &fill),
                        cx,
                    ))
                    // What the finish does to every picture is a sentence
                    // of the help, while it is suggested.
                    .child(
                        h_flex().child(
                            kit::button(
                                "dossier-use-finish",
                                bardo.text_with(Text::DossierUseFinish, &fill),
                                kit::Lead::Decision,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.apply_finish(finish, cx);
                                },
                            )),
                        ),
                    )
                    .into_any_element(),
            );
        }
        cards.push(self.render_research(view, dossier, cx));
        if researched(dossier.marks()) || !dossier.questions().is_empty() {
            cards.push(self.render_questions(view, dossier, cx));
        }
        if dossier.marks().uses(Mark::Fiction) {
            cards.push(self.render_bible(view, dossier, cx));
        }
        cards.push(self.render_runs(view, cx));
        cards
    }

    /// The research: its depth, an instruction, what it costs and where
    /// the last run stands.
    fn render_research(
        &self,
        view: &DossierView,
        dossier: &Dossier,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let hint = |text: SharedString| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let heading = h_flex()
            .gap_1()
            .items_center()
            .child(kit::section_heading(tr(bardo, Text::DossierResearchTitle)))
            .child(guide::info(
                bardo,
                "dossier-research-info",
                tr(bardo, Text::DossierResearchInfo),
                guide::refs::DOSSIER_RESEARCH,
            ));
        let card = kit::card(cx).p_4().gap_3().child(heading);
        if !researched(dossier.marks()) {
            let card = card.child(muted(cx, tr(bardo, Text::DossierResearchOnlyFiction)));
            return kit::anchor(TourAnchor::Control(Control::DossierResearch), card)
                .into_any_element();
        }
        let busy = view.busy;
        let held = busy || self.ask.is_some();
        let limits = ResearchLimits::PRODUCT;
        let depths = kit::choices(
            "dossier-depth",
            ResearchDepth::ALL.map(|depth| {
                kit::Segment::from(tr(bardo, Text::DossierDepthName(depth))).disabled(held)
            }),
            ResearchDepth::ALL
                .into_iter()
                .position(|depth| depth == self.depth),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(depth) = ResearchDepth::ALL.get(*picked) {
                    this.set_depth(*depth, cx);
                }
            }),
            cx,
        );
        let ask = self.ask.as_ref().map(|estimate| {
            budget_question(
                "dossier-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.research(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.ask = None;
                    cx.notify();
                }),
            )
        });
        let active = current(view, false).is_some_and(|run| run.job.state().is_active());
        let researched_before = view.runs.iter().any(|run| !run.bible);
        let leads = self
            .video
            .map(|video| bardo.dossier_index_leads(video))
            .unwrap_or_default();
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                kit::paid(
                    "dossier-research",
                    tr(
                        bardo,
                        if researched_before {
                            Text::DossierResearchAgain
                        } else {
                            Text::DossierResearch
                        },
                    ),
                    kit::lead_if(!held, kit::Lead::NextStep),
                    self.estimate.as_ref().and_then(|(estimate, usual)| {
                        let price = ceiling_price(bardo, estimate, *usual);
                        including(
                            bardo,
                            price,
                            view.review_follows,
                            Text::DossierReviewIncluded,
                        )
                    }),
                )
                .loading(active)
                .disabled(held)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.research(BudgetConsent::Ask, window, cx)
                })),
            )
            .when(active && view.stopping.is_none(), |row| {
                row.child(
                    kit::button(
                        "dossier-research-stop",
                        tr(bardo, Text::DossierResearchStop),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop(cx))),
                )
            });
        let card = card
            .child(hint(SharedString::from(bardo.text_with(
                Text::DossierResearchHint,
                &[
                    ("searches", &limits.searches.to_string()),
                    ("fetches", &limits.fetches.to_string()),
                ],
            ))))
            .child(kit::field(
                tr(bardo, Text::DossierDepth),
                None,
                depths.into_any_element(),
                None,
            ))
            .child(kit::field(
                tr(bardo, Text::DossierInstruction),
                None,
                kit::input(&self.instruction)
                    .disabled(held)
                    .into_any_element(),
                Some(hint(tr(bardo, Text::DossierInstructionHint)).into_any_element()),
            ))
            .children(ask)
            .child(buttons)
            .children(
                self.refused
                    .map(|why| refusal("dossier-research-refused", bardo, why, cx)),
            )
            // The index lookups a run makes cost nothing: said beside
            // what the run can cost.
            .children((!leads.is_empty()).then(|| {
                let names: Vec<String> = leads
                    .iter()
                    .map(|index| bardo.text(Text::IndexKindName(*index)).into_owned())
                    .collect();
                hint(SharedString::from(bardo.text_with(
                    Text::DossierLeadsFree,
                    &[("indexes", &names.join(", "))],
                )))
            }))
            .children(self.render_run_status(view, false, cx));
        kit::anchor(TourAnchor::Control(Control::DossierResearch), card).into_any_element()
    }

    /// The story bible: the person's wish, what it costs and where the
    /// last one stands. Shown while the video uses fiction.
    fn render_bible(
        &self,
        view: &DossierView,
        dossier: &Dossier,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let hint = |text: SharedString| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let busy = view.busy;
        let held = busy || self.bible_ask.is_some();
        let ask = self.bible_ask.as_ref().map(|estimate| {
            budget_question(
                "dossier-bible-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.write_bible(BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.bible_ask = None;
                    cx.notify();
                }),
            )
        });
        let active = current(view, true).is_some_and(|run| run.job.state().is_active());
        let written_before = view.runs.iter().any(|run| run.bible);
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                kit::paid(
                    "dossier-bible",
                    tr(
                        bardo,
                        if written_before {
                            Text::DossierBibleWriteAgain
                        } else {
                            Text::DossierBibleWrite
                        },
                    ),
                    kit::Rank::Secondary,
                    self.bible_estimate
                        .as_ref()
                        .and_then(|(estimate, usual)| ceiling_price(bardo, estimate, *usual)),
                )
                .loading(active)
                .disabled(held)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.write_bible(BudgetConsent::Ask, window, cx)
                })),
            )
            .when(active && view.stopping.is_none(), |row| {
                row.child(
                    kit::button(
                        "dossier-bible-stop",
                        tr(bardo, Text::DossierResearchStop),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop(cx))),
                )
            });
        let card = kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::DossierBibleTitle)))
                    .child(guide::info(
                        bardo,
                        "dossier-bible-info",
                        tr(bardo, Text::DossierBibleInfo),
                        guide::refs::DOSSIER_BIBLE,
                    )),
            )
            .child(hint(tr(bardo, Text::DossierBibleHint)))
            .when(dossier.marks().is_dramatized(), |card| {
                card.child(hint(tr(bardo, Text::DossierBibleHintDramatized)))
            })
            .child(kit::field(
                tr(bardo, Text::DossierBibleWish),
                None,
                kit::input(&self.wish).disabled(held).into_any_element(),
                Some(hint(tr(bardo, Text::DossierBibleWishHint)).into_any_element()),
            ))
            .children(ask)
            .child(buttons)
            .children(
                self.bible_refused
                    .map(|why| refusal("dossier-bible-refused", bardo, why, cx)),
            )
            .children(self.render_run_status(view, true, cx));
        kit::anchor(TourAnchor::Control(Control::DossierBible), card).into_any_element()
    }

    /// Where the last research run, or the last story bible with `bible`,
    /// stands.
    fn render_run_status(&self, view: &DossierView, bible: bool, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let run = current(view, bible)?;
        let working = |text: SharedString| {
            h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_body()
                        .text_color(theme.muted_foreground)
                        .child(text),
                )
                .into_any_element()
        };
        // Only the card of the run that is stopping says so.
        if view.stopping == Some(bible) {
            return Some(working(tr(bardo, Text::DossierResearchStopping)));
        }
        Some(match run.job.state() {
            JobState::Queued => working(tr(bardo, Text::DossierResearchWaiting)),
            JobState::Running if run.bible => working(tr(bardo, Text::DossierBibleWriting)),
            JobState::Running if run.is_planning() => {
                working(tr(bardo, Text::DossierResearchPlanning))
            }
            JobState::Running if run.is_researching() => {
                working(SharedString::from(bardo.text_with(
                    Text::DossierResearchPass,
                    &[
                        ("pass", &(run.passes + 1).to_string()),
                        ("passes", &run.depth.passes().to_string()),
                    ],
                )))
            }
            JobState::Running => working(tr(bardo, Text::DossierResearchWriting)),
            JobState::Done => {
                let taken = run.taken.unwrap_or_default();
                v_flex()
                    .gap_2()
                    .child(kit::notice(
                        Tone::Success,
                        bardo.text_with(
                            if run.bible {
                                Text::DossierBibleDone
                            } else {
                                Text::DossierResearchDone
                            },
                            &[("added", &taken.added.to_string())],
                        ),
                        cx,
                    ))
                    .when(taken.over > 0, |column| {
                        column.child(kit::notice(
                            Tone::Warning,
                            bardo.text_with(
                                Text::DossierRunOver,
                                &[("over", &taken.over.to_string())],
                            ),
                            cx,
                        ))
                    })
                    .into_any_element()
            }
            JobState::Cancelled => kit::notice(
                Tone::Neutral,
                tr(
                    bardo,
                    if run.bible {
                        Text::DossierBibleStopped
                    } else {
                        Text::DossierResearchStopped
                    },
                ),
                cx,
            )
            .into_any_element(),
            JobState::Failed => kit::notice(
                Tone::Danger,
                tr(
                    bardo,
                    if run.bible {
                        Text::DossierBibleFailed
                    } else {
                        Text::DossierResearchFailed
                    },
                ),
                cx,
            )
            .into_any_element(),
        })
    }

    /// The open questions: typed, planned, reordered, edited, removed.
    fn render_questions(
        &self,
        view: &DossierView,
        dossier: &Dossier,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let busy = view.busy;
        let questions = dossier.questions();
        let last = questions.len().saturating_sub(1);
        let rows = questions.iter().enumerate().map(|(ix, question)| {
            let editing = self.editing_question.as_ref() == Some(&question.text);
            let shown = editing.then(|| self.reveal()).flatten();
            let text: AnyElement = if editing {
                kit::input(&self.question_edit)
                    .called(tr(bardo, Text::DossierQuestionPlaceholder))
                    .into_any_element()
            } else {
                div()
                    .text_body()
                    .when(question.done, |line| {
                        line.text_color(theme.muted_foreground)
                    })
                    .child(question.text.clone())
                    .into_any_element()
            };
            let act = |id: &'static str, label: Text| {
                kit::button((id, ix), tr(bardo, label), kit::Rank::Quiet).disabled(busy)
            };
            let actions =
                if editing {
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(act("dossier-question-save", Text::DossierSave).on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.save_question(window, cx)
                            }),
                        ))
                        .child(
                            act("dossier-question-cancel", Text::DossierCancel).on_click(
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    if let Some(was) = &this.editing_question {
                                        this.discard(kept::question(was), window, cx);
                                    }
                                }),
                            ),
                        )
                } else {
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .when(ix > 0, |row| {
                            row.child(
                                act("dossier-question-up", Text::DossierQuestionUp).on_click(
                                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                                        this.move_question(ix, ix - 1, window, cx)
                                    }),
                                ),
                            )
                        })
                        .when(ix < last, |row| {
                            row.child(
                                act("dossier-question-down", Text::DossierQuestionDown).on_click(
                                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                                        this.move_question(ix, ix + 1, window, cx)
                                    }),
                                ),
                            )
                        })
                        .child(act("dossier-question-edit", Text::DossierEdit).on_click(
                            cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.edit_question(ix, window, cx)
                            }),
                        ))
                        .child(
                            act("dossier-question-remove", Text::DossierQuestionRemove).on_click(
                                cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.remove_question(ix, window, cx)
                                }),
                            ),
                        )
                };
            v_flex()
                .gap_1()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .relative()
                .children(shown)
                .child(
                    h_flex()
                        .gap_2()
                        .items_start()
                        .child(
                            div()
                                .text_body()
                                .text_color(theme.muted_foreground)
                                .child(format!("{}.", ix + 1)),
                        )
                        .child(div().flex_1().min_w_0().child(text))
                        .when(question.done, |row| {
                            row.child(kit::chip(
                                Tone::Neutral,
                                tr(bardo, Text::DossierQuestionLookedUp),
                                cx,
                            ))
                        }),
                )
                .child(actions)
        });
        let full = questions.len() >= MAX_DOSSIER_QUESTIONS;
        let shown = self.question_open().is_none().then(|| self.reveal());
        let add = h_flex()
            .gap_2()
            .items_center()
            .relative()
            .children(shown.flatten())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(kit::input(&self.new_question).disabled(busy || full)),
            )
            .child(
                kit::button(
                    "dossier-question-add",
                    tr(bardo, Text::DossierQuestionAdd),
                    kit::Rank::Secondary,
                )
                .disabled(busy || full)
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.add_question(window, cx)),
                ),
            );
        let card = kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::DossierQuestionsTitle)))
            .child(muted(cx, tr(bardo, Text::DossierQuestionsHint)))
            .when(busy, |card| {
                card.child(kit::notice(Tone::Info, tr(bardo, Text::DossierBusy), cx))
            })
            .when(questions.is_empty(), |card| {
                card.child(muted(cx, tr(bardo, Text::DossierQuestionsNone)))
            })
            .child(v_flex().children(rows))
            .child(add)
            .when(full && !busy, |card| {
                card.child(muted(cx, tr(bardo, Text::DossierQuestionsFull)))
            })
            .children(
                self.question_refused
                    .map(|why| refusal("dossier-question-refused", bardo, why, cx)),
            );
        kit::anchor(TourAnchor::Control(Control::DossierQuestions), card).into_any_element()
    }

    /// Every research run, newest first, with what it did and cost.
    fn render_runs(&self, view: &DossierView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let line = |run: &DossierRun| {
            let mut parts = vec![
                if run.bible {
                    tr(bardo, Text::DossierRunBible).to_string()
                } else {
                    tr(bardo, Text::DossierDepthName(run.depth)).to_string()
                },
                tr(bardo, Text::JobStateName(run.job.state())).to_string(),
            ];
            if !run.bible {
                let mut passes = bardo.text_with(
                    Text::DossierRunPasses,
                    &[
                        ("passes", &run.passes.to_string()),
                        ("most", &run.depth.passes().to_string()),
                    ],
                );
                if run.ended_early {
                    passes = format!("{passes}, {}", bardo.text(Text::DossierRunEndedEarly));
                }
                parts.push(passes);
            }
            if let Some(taken) = run.taken {
                parts.push(bardo.text_with(
                    Text::DossierRunTaken,
                    &[
                        ("added", &taken.added.to_string()),
                        ("known", &taken.known.to_string()),
                        ("dropped", &taken.dropped.to_string()),
                    ],
                ));
            }
            parts.push(match run.cost {
                Some(cost) => {
                    bardo.text_with(Text::DossierRunCost, &[("amount", &bardo.money(cost))])
                }
                None => bardo.text(Text::DossierRunUnpriced).into_owned(),
            });
            v_flex()
                .gap(kit::scaled(2.))
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .child(div().text_body().child(parts.join(" · ")))
                .children(run.instruction.as_ref().map(|text| {
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(bardo.text_with(
                            if run.bible {
                                Text::DossierRunWish
                            } else {
                                Text::DossierRunInstruction
                            },
                            &[("text", text)],
                        ))
                }))
                // What each pass looked up in the indexes, and what it got.
                .children(run.lookups.iter().map(|pass| {
                    let found: Vec<String> = pass
                        .lookups
                        .iter()
                        .map(|lookup| {
                            let index = bardo.text(Text::IndexKindName(lookup.index));
                            match lookup.outcome {
                                Ok(0) => bardo
                                    .text_with(Text::DossierRunLookupNothing, &[("index", &index)]),
                                Ok(leads) => bardo.text_with(
                                    Text::DossierRunLookupFound,
                                    &[("index", &index), ("leads", &leads.to_string())],
                                ),
                                Err(kind) => bardo.text_with(
                                    Text::DossierRunLookupFailed,
                                    &[
                                        ("index", &index),
                                        ("why", &bardo.text(Text::JobFailureKindName(kind))),
                                    ],
                                ),
                            }
                        })
                        .collect();
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(bardo.text_with(
                            Text::DossierRunLookup,
                            &[
                                ("pass", &pass.pass.to_string()),
                                ("query", &pass.query),
                                ("found", &found.join(" · ")),
                            ],
                        ))
                }))
        };
        let card = kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::DossierRunsTitle)))
            .when(view.runs.is_empty(), |card| {
                card.child(muted(cx, tr(bardo, Text::DossierRunsNone)))
            })
            .child(v_flex().children(view.runs.iter().rev().map(line)));
        kit::anchor(TourAnchor::Control(Control::DossierRuns), card).into_any_element()
    }

    /// The form that adds or edits an entry.
    fn render_form(&self, form: Form, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let error = |field: EntryFieldError| -> Option<AnyElement> {
            self.field_errors.contains(&field).then(|| {
                div()
                    .text_caption()
                    .text_color(theme.danger)
                    .child(tr(bardo, Text::DossierFieldError(field)))
                    .into_any_element()
            })
        };
        let hint = |text: Text| -> AnyElement {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, text))
                .into_any_element()
        };
        let below = |field: EntryFieldError, text: Text| -> Option<AnyElement> {
            Some(error(field).unwrap_or_else(|| hint(text)))
        };
        // A mark the video does not use yet is offered too: saving ticks
        // it on.
        let mark = kit::segmented(
            "dossier-form-mark",
            Mark::ALL.map(|mark| tr(bardo, Text::DossierMarkName(mark))),
            Mark::ALL
                .into_iter()
                .position(|mark| self.form_mark == mark),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(mark) = Mark::ALL.get(*picked) {
                    this.form_mark = *mark;
                    cx.notify();
                }
            }),
            cx,
        );
        let kind = kit::segmented(
            "dossier-form-kind",
            EntryKind::ALL.map(|kind| tr(bardo, Text::DossierKindName(kind))),
            EntryKind::ALL
                .into_iter()
                .position(|kind| self.form_kind == kind),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(kind) = EntryKind::ALL.get(*picked) {
                    this.form_kind = *kind;
                    this.field_errors.clear();
                    cx.notify();
                }
            }),
            cx,
        );
        let title = match form {
            Form::Add => Text::DossierAddTitle,
            Form::Edit(_) => Text::DossierEditTitle,
        };
        let name_error =
            error(EntryFieldError::NameRequired).or_else(|| error(EntryFieldError::NameTooLong));
        let text_error =
            error(EntryFieldError::TextRequired).or_else(|| error(EntryFieldError::TextTooLong));
        kit::well(cx)
            .p_3()
            .gap_3()
            .child(kit::section_heading(tr(bardo, title)))
            .child(kit::field(
                tr(bardo, Text::DossierFieldMark),
                None,
                h_flex().flex_wrap().child(mark).into_any_element(),
                None,
            ))
            .child(kit::field(
                tr(bardo, Text::DossierFieldKind),
                None,
                h_flex().flex_wrap().child(kind).into_any_element(),
                None,
            ))
            .when(self.form_kind.has_name(), |well| {
                // The hint always says who counts as a real person; while
                // the field holds the focus it ends with the guide's
                // link, where an ⓘ stood beside the label.
                // An error takes the hint's words, never the link.
                let link = self.name_focused.then(|| {
                    kit::link(
                        "dossier-real-people-more",
                        tr(bardo, Text::GuideMoreInGuide),
                    )
                    .on_click(|_, window, cx| {
                        guide::open_section(guide::refs::DOSSIER_REAL_PEOPLE, window, cx)
                    })
                });
                let below = v_flex()
                    .min_w_0()
                    .items_start()
                    .child(name_error.unwrap_or_else(|| hint(Text::DossierFieldNameHint)))
                    .children(link)
                    .into_any_element();
                let shown = self.reveal();
                well.child(
                    div()
                        .debug_selector(|| "dossier-form-name".into())
                        .relative()
                        .child(kit::field(
                            tr(bardo, Text::DossierFieldName),
                            None,
                            kit::input(&self.name).into_any_element(),
                            Some(below),
                        ))
                        .children(shown),
                )
            })
            .when(self.form_kind.has_when(), |well| {
                well.child(kit::field(
                    tr(bardo, Text::DossierFieldWhen),
                    None,
                    kit::input(&self.when).into_any_element(),
                    below(EntryFieldError::WhenTooLong, Text::DossierFieldWhenHint),
                ))
            })
            .child(
                div()
                    .relative()
                    .child(kit::field(
                        tr(bardo, Text::DossierFieldText),
                        None,
                        kit::text_area(&self.text).into_any_element(),
                        Some(text_error.unwrap_or_else(|| hint(Text::DossierFieldTextHint))),
                    ))
                    // With no name, the form is found by its text.
                    .children(
                        (!self.form_kind.has_name())
                            .then(|| self.reveal())
                            .flatten(),
                    ),
            )
            .child(kit::field(
                tr(bardo, Text::DossierFieldAddress),
                None,
                kit::input(&self.address).into_any_element(),
                below(
                    EntryFieldError::AddressInvalid,
                    Text::DossierFieldAddressHint,
                ),
            ))
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            "dossier-form-save",
                            tr(bardo, Text::DossierSave),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.save_form(window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            "dossier-form-cancel",
                            tr(bardo, Text::DossierCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                if let Some(form) = this.form {
                                    this.discard(form.text(), window, cx);
                                }
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// Does to `entry` what its row or its menu offered.
    fn act(
        &mut self,
        entry: DossierEntryId,
        action: EntryAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            EntryAction::Confirm => self.set_state(entry, EntryState::Confirmed, window, cx),
            EntryAction::Reject => self.set_state(entry, EntryState::Rejected, window, cx),
            EntryAction::Edit => self.open_form(Form::Edit(entry), window, cx),
            EntryAction::Delete => {
                self.asking_delete = Some(entry);
                self.notice = None;
                cx.notify();
            }
            EntryAction::SaveToProjectWorld => self.save_to_world(entry, false, window, cx),
            EntryAction::SaveToLibrary => self.save_to_world(entry, true, window, cx),
        }
    }

    /// One entry as a compact row (#463): its kind, name and when with
    /// its state and warnings, what it says, and its sources beside their
    /// label; at the right the one action its state calls for, the rest
    /// under the menu. What stands where is decided in `app`
    /// (`DossierView::entry_actions`).
    fn render_entry(&self, ix: usize, entry: &DossierEntry, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let id = entry.id;
        let Some(view) = self.view.as_ref() else {
            return div().into_any_element();
        };
        let in_world = view.in_world.contains(&id);
        let offered = view.entry_actions(entry);
        let reveal = self.picked.as_ref().and_then(|picked| picked.reveal(&id));
        let chosen = kit::RowLook::on_screen(reveal.is_some(), false, cx);
        let faint = |text: SharedString| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let state_tone = match entry.state {
            EntryState::Confirmed => Tone::Success,
            EntryState::Suggested => Tone::Warning,
            EntryState::Rejected => Tone::Neutral,
        };
        let mut heading = tr(bardo, Text::DossierKindName(entry.kind)).to_string();
        if let Some(name) = &entry.name {
            heading.push_str(" · ");
            heading.push_str(name);
        }
        if let Some(when) = &entry.when {
            heading.push_str(" · ");
            heading.push_str(when);
        }
        let head = h_flex()
            .flex_wrap()
            .gap_x_2()
            .gap_y_1()
            .items_center()
            .children(chosen.marked.then(|| kit::chosen_mark(cx)))
            .child(faint(SharedString::from(heading)).font_semibold())
            .child(kit::chip(
                state_tone,
                tr(bardo, Text::DossierStateName(entry.state)),
                cx,
            ))
            .when(
                entry.state != EntryState::Rejected && entry.is_real_person(),
                |head| {
                    head.child(kit::chip(
                        Tone::Info,
                        tr(bardo, Text::DossierRealPerson),
                        cx,
                    ))
                },
            )
            .when(
                entry.state == EntryState::Suggested && entry.checks_numbers(),
                |head| {
                    head.child(kit::chip(
                        Tone::Warning,
                        tr(bardo, Text::DossierCheckNumbers),
                        cx,
                    ))
                },
            )
            .when(self.unseen.is_unseen(UnseenThing::entry(id)), |head| {
                head.child(kit::chip(Tone::Info, tr(bardo, Text::UnseenLabel), cx))
            })
            .when(in_world, |head| {
                head.child(kit::chip(
                    Tone::Neutral,
                    tr(bardo, Text::DossierInWorld),
                    cx,
                ))
            });
        // The sources stand beside their label, each a link when it opens;
        // who wrote the entry ends the line.
        let origin = tr(
            bardo,
            match entry.origin {
                EntryOrigin::Typed => Text::DossierTyped,
                EntryOrigin::Model => Text::DossierByModel,
            },
        );
        let sources = h_flex()
            .flex_wrap()
            .gap_x_1()
            .items_center()
            .child(faint(tr(
                bardo,
                if entry.sources.is_empty() {
                    Text::DossierNoSource
                } else {
                    Text::DossierSources
                },
            )))
            .children(entry.sources.iter().enumerate().map(|(n, source)| {
                if source.opens() {
                    let url = source.address.clone();
                    kit::link(
                        SharedString::from(format!("dossier-source-{ix}-{n}")),
                        SharedString::from(url.clone()),
                    )
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .into_any_element()
                } else {
                    let label = if source.title.trim().is_empty() {
                        source.address.clone()
                    } else {
                        source.title.clone()
                    };
                    div()
                        .min_w_0()
                        .text_caption()
                        .truncate()
                        .child(SharedString::from(label))
                        .into_any_element()
                }
            }))
            .child(faint(SharedString::from(format!("· {origin}"))));
        // What the mark means goes on as many lines as it needs (#1021).
        let person_rule = (entry.state != EntryState::Rejected && entry.is_real_person())
            .then(|| faint(tr(bardo, Text::DossierRealPersonRule)));
        let said = view.review.as_ref().and_then(|review| review.said.get(&id));
        let head = head.when(said.is_some_and(|said| said.held), |head| {
            head.child(kit::chip(
                Tone::Success,
                tr(bardo, Text::DossierReviewHeld),
                cx,
            ))
        });
        let notes = said.map(|said| self.render_notes(ix, id, said, cx));
        let asking = self.asking_delete == Some(id);
        let ask = asking.then(|| {
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .min_w_0()
                        .text_body()
                        .child(tr(bardo, Text::DossierDeleteAsk)),
                )
                .child(
                    kit::button(
                        ("dossier-delete-yes", ix),
                        tr(bardo, Text::DossierDeleteYes),
                        kit::Rank::Danger,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| this.delete(id, window, cx),
                    )),
                )
                .child(
                    kit::button(
                        ("dossier-delete-no", ix),
                        tr(bardo, Text::DossierDeleteNo),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.asking_delete = None;
                        cx.notify();
                    })),
                )
        });
        // While *Delete* asks, its question is all the row offers.
        let actions = (!asking).then(|| {
            let lead = offered.lead.map(|action| {
                kit::button(
                    ("dossier-lead", ix),
                    tr(bardo, action.label()),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.act(id, action, window, cx)
                }))
            });
            let panel = cx.entity();
            let items: Vec<(EntryAction, SharedString)> = offered
                .menu
                .iter()
                .map(|action| (*action, tr(bardo, action.label())))
                .collect();
            let more = kit::icon_button(
                ("dossier-more", ix),
                IconName::Ellipsis,
                tr(bardo, Text::VideoMoreActions),
                kit::Rank::Quiet,
            )
            .opening(move |mut menu, _, _| {
                for (action, label) in &items {
                    let (panel, action) = (panel.clone(), *action);
                    // What cannot be taken back stands apart.
                    if action == EntryAction::Delete {
                        menu = menu.separator();
                    }
                    menu = menu.item(kit::menu_item(label.clone()).on_click(
                        move |_, window, cx| {
                            panel.update(cx, |this, cx| this.act(id, action, window, cx));
                        },
                    ));
                }
                menu
            })
            // The menu opens inward, under the button's right edge.
            .anchor(Anchor::TopRight);
            h_flex()
                .flex_none()
                .gap_1()
                .items_center()
                .children(lead)
                .child(more)
        });
        let row = h_flex()
            .items_start()
            .gap_3()
            .child(
                // A long address is cut at the column's edge, never run
                // under the row's buttons.
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_1()
                    .child(head)
                    .children(person_rule)
                    .child(
                        div()
                            .text_body()
                            .when(entry.state == EntryState::Rejected, |text| {
                                text.text_color(theme.muted_foreground).line_through()
                            })
                            .child(SharedString::from(entry.text.clone())),
                    )
                    .child(sources)
                    .children(ask),
            )
            .children(actions);
        // The notes run under the row's button too: words need the width.
        kit::about(v_flex(), ("dossier-entry", ix), entry.text.clone())
            .relative()
            .gap_1()
            .py_2()
            .border_t_1()
            .border_color(theme.border)
            .when_some(chosen.ground, |entry, ground| {
                entry
                    .px_2()
                    .border_1()
                    .border_color(chosen.edge.unwrap_or(theme.border))
                    .rounded_md()
                    .bg(ground)
            })
            .child(row)
            .children(notes.into_iter().flatten())
            .children(reveal)
            .into_any_element()
    }

    /// Has the entries a research wrote read beside its notes.
    fn check(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.review_ask = None;
        self.review_refused = None;
        self.notice = None;
        match self.bardo.read(cx).review_dossier_entries(video, consent) {
            Ok(_) => self.reload(false, cx),
            Err(DossierError::OverBudget(estimate)) => self.review_ask = Some(*estimate),
            Err(error) => self.review_refused = error.message(),
        }
        cx.notify();
    }

    fn dismiss(&mut self, note: &EntryFindingView, aside: bool, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let done = self.bardo.read(cx).dismiss_entry_finding(
            video,
            note.kept_with,
            note.reviewed_at,
            note.index,
            aside,
        );
        self.notice = done
            .err()
            .and_then(|error| error.message())
            .map(Notice::Error);
        self.reload(false, cx);
        cx.notify();
    }

    /// What the AI review says of an entry, under its text: the open notes,
    /// and those put aside behind a line.
    fn render_notes(
        &self,
        ix: usize,
        id: DossierEntryId,
        said: &EntryReviewView,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let well = |n: usize, note: &EntryFindingView, aside: bool| {
            let turned = note.clone();
            let turn = kit::button(
                SharedString::from(format!("dossier-note-{ix}-{aside}-{n}")),
                tr(
                    bardo,
                    if aside {
                        Text::ScriptReviewRestore
                    } else {
                        Text::ScriptReviewDismiss
                    },
                ),
                kit::Rank::Quiet,
            )
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.dismiss(&turned, !aside, cx)),
            );
            let about = note.other.as_ref().map(|other| {
                div().text_body().child(SharedString::from(
                    bardo.text_with(Text::DossierReviewAgainst, &[("entry", other)]),
                ))
            });
            note_ruled(
                bardo,
                &Note {
                    kind: note.kind,
                    weight: note.weight,
                    what: &note.what,
                    why: &note.why,
                    mend: &note.mend,
                },
                about,
                turn,
                cx,
            )
            .into_any_element()
        };
        let mut notes: Vec<AnyElement> = said
            .open
            .iter()
            .enumerate()
            .map(|(n, note)| well(n, note, false))
            .collect();
        if !said.dismissed.is_empty() {
            let shown = self.dismissed == Some(id);
            let label = match said.dismissed.len() {
                1 => tr(bardo, Text::ScriptReviewDismissedOne),
                n => SharedString::from(
                    bardo.text_with(Text::ScriptReviewDismissed, &[("n", &n.to_string())]),
                ),
            };
            notes.push(fold(
                format!("dossier-notes-dismissed-{ix}"),
                label,
                shown,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.dismissed = (this.dismissed != Some(id)).then_some(id);
                    cx.notify();
                }),
            ));
            if shown {
                notes.extend(
                    said.dismissed
                        .iter()
                        .enumerate()
                        .map(|(n, note)| well(n, note, true)),
                );
            }
        }
        notes
    }

    /// Whether the review shows: opened, or its question or its refusal
    /// waits there.
    fn review_shown(&self) -> bool {
        self.review_open || self.review_ask.is_some() || self.review_refused.is_some()
    }

    /// Closes the review, which answers what waited there: nothing starts.
    /// What else the bar opens closes it too: under the review it would be
    /// out of a small window.
    fn close_review(&mut self) {
        self.review_open = false;
        self.review_ask = None;
        self.review_refused = None;
    }

    /// The button of the entries' AI review, in the bar, as the other
    /// stages have theirs (#899). None while no entry a research wrote is
    /// there to look at.
    fn review_button(
        &self,
        short: bool,
        page: &ScrollHandle,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let review = self.review()?;
        let (open, serious) = review.open_notes();
        let job = review.job.as_ref().map(|job| job.state());
        let working = job.is_some_and(|state| state.is_active());
        let shown = self.review_shown();
        let page = page.clone();
        let button = checks_button(
            self.bardo.read(cx),
            ChecksStand {
                open,
                serious,
                working,
                stopped: !working && (review.held.is_some() || job == Some(JobState::Failed)),
            },
            shown,
            short,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                if shown {
                    this.close_review();
                } else {
                    this.review_open = true;
                    this.asking_confirm_all = false;
                    to_top(&page);
                }
                cx.notify();
            }),
            cx,
        );
        // Closed, the button stands for the review a tour points at.
        Some(if shown {
            button
        } else {
            kit::anchor(TourAnchor::Control(Control::DossierReview), button).into_any_element()
        })
    }

    /// The AI review of the entries (#794), over their list while its
    /// button has it open: where it stands, what it reads and what asking
    /// for it costs. The notes stand on the rows.
    fn render_review(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.review_shown() {
            return None;
        }
        let review = self.review()?;
        let bardo = self.bardo.read(cx);
        let faint = |text: SharedString| {
            div()
                .text_caption()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        };
        let counted = |one: Text, many: Text, n: usize| match n {
            1 => tr(bardo, one),
            n => SharedString::from(bardo.text_with(many, &[("n", &n.to_string())])),
        };
        let working = review
            .job
            .as_ref()
            .is_some_and(|job| job.state().is_active());
        let unreadable = review.without_notes == review.entries;
        let status = match (review.flagged, review.read) {
            (_, 0) => None,
            // Dismissed is not the same as nothing found.
            (0, _) if review.said.values().any(|said| !said.dismissed.is_empty()) => Some(
                kit::chip(Tone::Neutral, tr(bardo, Text::ScriptReviewNoOpen), cx),
            ),
            (0, read) if read == review.entries => Some(kit::chip(
                Tone::Success,
                tr(bardo, Text::DossierReviewClean),
                cx,
            )),
            (0, _) => None,
            (n, _) => Some(kit::chip(
                if review.serious > 0 {
                    Tone::Warning
                } else {
                    Tone::Info
                },
                counted(Text::DossierReviewOpenOne, Text::DossierReviewOpen, n),
                cx,
            )),
        };
        let title = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(kit::section_heading(tr(bardo, Text::DossierReviewTitle)))
            .children(status)
            .when(review.serious > 0, |title| {
                title.child(faint(counted(
                    Text::DossierReviewSeriousOne,
                    Text::DossierReviewSerious,
                    review.serious,
                )))
            })
            .child(guide::info(
                bardo,
                "dossier-review-info",
                tr(bardo, Text::DossierReviewInfo),
                guide::refs::AI_REVIEWS_DOSSIER,
            ));
        // How far it got, when, and by whom.
        let progress = if review.read == 0 {
            (!unreadable).then(|| {
                counted(
                    Text::DossierReviewNotYetOne,
                    Text::DossierReviewNotYet,
                    review.entries,
                )
            })
        } else {
            let mut said = bardo.text_with(
                Text::DossierReviewSomeRead,
                &[
                    ("read", &review.read.to_string()),
                    ("n", &review.entries.to_string()),
                ],
            );
            if let Some((at, model)) = &review.latest {
                said = format!(
                    "{said} · {}",
                    bardo.text_with(
                        Text::ScriptReviewCheckedAt,
                        &[
                            ("when", &bardo.time_ago(*at)),
                            ("model", bardo_app::model_name(model)),
                        ],
                    )
                );
            }
            Some(SharedString::from(said))
        };
        let without = (review.without_notes > 0).then(|| {
            faint(if unreadable {
                tr(
                    bardo,
                    if review.read > 0 {
                        Text::DossierReviewNoNotesAgain
                    } else {
                        Text::DossierReviewNoNotesAll
                    },
                )
            } else {
                counted(
                    Text::DossierReviewNoNotesOne,
                    Text::DossierReviewNoNotes,
                    review.without_notes,
                )
            })
        });
        let act = review
            .estimate
            .as_ref()
            .filter(|_| !working)
            .map(|estimate| {
                let label = if review.read == 0 {
                    tr(bardo, Text::DossierReviewCheck)
                } else if !review.again {
                    SharedString::from(bardo.text_with(
                        Text::DossierReviewCheckNew,
                        &[("n", &review.to_read.to_string())],
                    ))
                } else {
                    tr(bardo, Text::DossierReviewCheckAgain)
                };
                v_flex()
                    .gap_1()
                    .child(
                        h_flex().child(
                            kit::paid(
                                "dossier-review",
                                label,
                                kit::Rank::Secondary,
                                check_price(bardo, estimate, self.checker.clone()),
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| this.check(BudgetConsent::Ask, cx),
                            )),
                        ),
                    )
                    .children(self.review_refused.map(|why| check_refusal(bardo, why, cx)))
                    .children(self.review_ask.as_ref().map(|estimate| {
                        budget_question(
                            "dossier-review-budget",
                            bardo,
                            estimate,
                            cx,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.check(BudgetConsent::Confirmed, cx)
                            }),
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.review_ask = None;
                                cx.notify();
                            }),
                        )
                    }))
            });
        let card = kit::card(cx)
            .debug_selector(|| "dossier-review-card".into())
            .p_4()
            .gap_2()
            .child(title)
            .when(!unreadable, |card| {
                card.child(faint(tr(bardo, Text::DossierReviewNotesOnly)))
            })
            .children(self.render_review_job(review, cx))
            .children(progress.map(|said| match &review.latest {
                Some((at, _)) => {
                    kit::dated("dossier-reviewed", faint(said), bardo, *at).into_any_element()
                }
                None => faint(said).into_any_element(),
            }))
            .children(without)
            .children(act);
        Some(kit::anchor(TourAnchor::Control(Control::DossierReview), card).into_any_element())
    }

    /// What became of the latest review of the entries: being made,
    /// stopped, or not started.
    fn render_review_job(&self, review: &DossierReview, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        if let Some(job) = &review.job
            && job.state().is_active()
        {
            return Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(
                        div()
                            .text_body()
                            .child(tr(bardo, Text::DossierReviewRunning)),
                    )
                    .into_any_element(),
            );
        }
        if let Some(held) = review.held {
            return Some(
                kit::notice(
                    Tone::Warning,
                    SharedString::from(format!(
                        "{} {}",
                        bardo.text(Text::DossierReviewHeldTitle),
                        bardo.text(Text::ReviewHeldWhy(held))
                    )),
                    cx,
                )
                .text_caption()
                .into_any_element(),
            );
        }
        let failure = review
            .job
            .as_ref()
            .filter(|job| job.state() == JobState::Failed)?
            .failure()?;
        Some(
            v_flex()
                .gap_1()
                .child(kit::notice(
                    Tone::Danger,
                    tr(bardo, Text::DossierReviewStopped),
                    cx,
                ))
                .child(kit::failure(
                    "dossier-review-failure",
                    tr(bardo, Text::JobFailureKindName(failure.kind)),
                    tr(bardo, Text::Details),
                    failure.detail.clone(),
                ))
                .into_any_element(),
        )
    }

    /// The filters over the list, in one row: the mark (while the video
    /// uses more than one) and the kind as selects, then the waiting ones
    /// only and those with AI notes as chips that are on or off.
    fn render_filters(&self, dossier: &Dossier, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let used = dossier.marks().marks();
        let mark = self.filter.mark;
        let mark_choices: Vec<Option<Mark>> = std::iter::once(None)
            .chain(used.iter().copied().map(Some))
            .collect();
        let mark_names: Vec<SharedString> = mark_choices
            .iter()
            .map(|choice| match choice {
                Some(mark) => tr(bardo, Text::DossierMarkName(*mark)),
                None => tr(bardo, Text::DossierFilterAllMarks),
            })
            .collect();
        let marks = kit::choice_select(
            "dossier-filter-mark",
            mark_names,
            mark_choices.iter().position(|choice| *choice == mark),
            false,
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(choice) = mark_choices.get(*picked) {
                    this.filter.mark = *choice;
                    cx.notify();
                }
            }),
        );
        let kind = self.filter.kind;
        let kind_choices: Vec<Option<EntryKind>> = std::iter::once(None)
            .chain(EntryKind::ALL.into_iter().map(Some))
            .collect();
        let kind_names: Vec<SharedString> = kind_choices
            .iter()
            .map(|choice| match choice {
                Some(kind) => tr(bardo, Text::DossierKindName(*kind)),
                None => tr(bardo, Text::DossierFilterAllKinds),
            })
            .collect();
        let kinds = kit::choice_select(
            "dossier-filter-kind",
            kind_names,
            kind_choices.iter().position(|choice| *choice == kind),
            false,
            cx.listener(move |this, picked: &usize, _, cx| {
                if let Some(choice) = kind_choices.get(*picked) {
                    this.filter.kind = *choice;
                    cx.notify();
                }
            }),
        );
        let waiting_only = self.filter.waiting_only;
        let waiting = kit::toggle_chip(
            "dossier-filter-waiting",
            tr(bardo, Text::DossierFilterWaiting),
            waiting_only,
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.filter.waiting_only = !this.filter.waiting_only;
            cx.notify();
        }));
        let with_notes = self.filter.with_notes;
        let noted = self
            .review()
            .is_some_and(|review| review.flagged > 0)
            .then(|| {
                kit::toggle_chip(
                    "dossier-filter-noted",
                    tr(bardo, Text::DossierReviewFilter),
                    with_notes,
                    cx,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.filter.with_notes = !this.filter.with_notes;
                    cx.notify();
                }))
            });
        h_flex()
            .debug_selector(|| "dossier-filters".into())
            .flex_wrap()
            .gap_2()
            .items_center()
            .when(used.len() > 1, |row| row.child(marks))
            .child(kinds)
            .child(waiting)
            .children(noted)
            .into_any_element()
    }

    /// The tabs. `short` leaves the count of what waits without its word.
    fn tabs(&self, waiting: usize, short: bool, page: &ScrollHandle, cx: &Context<Self>) -> Div {
        let bardo = self.bardo.read(cx);
        let entries = tr(bardo, Text::DossierTabEntries);
        let entries = match (waiting, short) {
            (0, _) => entries,
            (n, true) => SharedString::from(format!("{entries} ({n})")),
            (n, false) => SharedString::from(
                bardo.text_with(Text::DossierTabEntriesWaiting, &[("n", &n.to_string())]),
            ),
        };
        let page = page.clone();
        kit::segmented(
            "dossier-tabs",
            [
                tr(bardo, Text::DossierTabResearch),
                entries,
                tr(bardo, Text::DossierTabMedia),
            ],
            Some(match self.tab {
                DossierTab::Research => 0,
                DossierTab::Entries => 1,
                DossierTab::Media => 2,
            }),
            cx.listener(move |this, index: &usize, _, cx| {
                this.tab = match *index {
                    1 => DossierTab::Entries,
                    2 => DossierTab::Media,
                    _ => DossierTab::Research,
                };
                // What was done on the tab left is over.
                this.notice = None;
                this.leave_picked(cx);
                to_top(&page);
                cx.notify();
            }),
            cx,
        )
    }

    /// The stage's bar once the dossier is started (#969): its tabs and,
    /// over the entries, their AI review and what is done to the whole
    /// list. While entries wait, confirming them leads. `page` is the
    /// scroll the stage is in, under the bar.
    pub fn toolbar(&mut self, page: &ScrollHandle, cx: &mut Context<Self>) -> Option<Toolbar> {
        // The bar is drawn before the page: the tab a tour opens is read
        // here first.
        self.follow_the_guide(cx);
        let dossier = self.dossier()?;
        let waiting = dossier.waiting();
        let full = dossier.kept() >= bardo_app::bardo_domain::MAX_DOSSIER_ENTRIES;
        let tabs = |short: bool| {
            kit::anchor(
                TourAnchor::Control(Control::DossierTabs),
                self.tabs(waiting, short, page, cx),
            )
            .into_any_element()
        };
        let mut tools = Toolbar {
            controls: vec![tabs(false)],
            shorter: vec![(0, tabs(true))],
            ..Toolbar::default()
        };
        if self.tab != DossierTab::Entries {
            return Some(tools);
        }
        if let Some(review) = self.review_button(false, page, cx) {
            let short = self.review_button(true, page, cx);
            tools.shorter.extend(short.map(|short| (1, short)));
            tools.controls.push(review);
        }
        let bardo = self.bardo.read(cx);
        let (flagged, _) = self.waiting_with_notes(dossier);
        let numbers = (dossier.entries().iter())
            .filter(|entry| entry.state == EntryState::Suggested && entry.checks_numbers())
            .filter(|entry| !self.held_by_a_note(entry))
            .count();
        let ready = waiting.saturating_sub(flagged + numbers);
        let lead = EntriesLead::of(waiting, ready, self.form.is_some(), full);
        let confirm = (waiting > 0).then(|| {
            let page = page.clone();
            Action::on(
                "dossier-confirm-all",
                tr(bardo, Text::DossierConfirmAll),
                kit::lead_if(lead == Some(EntriesLead::ConfirmAll), kit::Lead::NextStep),
                // Asked again, it takes its question back.
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.asking_confirm_all = !this.asking_confirm_all;
                    this.close_review();
                    this.notice = None;
                    to_top(&page);
                    cx.notify();
                }),
            )
            .icon(IconName::Check)
            .anchor(TourAnchor::Control(Control::DossierConfirmAll))
        });
        let page = page.clone();
        let add = Action::on(
            "dossier-add",
            tr(bardo, Text::DossierAdd),
            kit::lead_if(lead == Some(EntriesLead::Add), kit::Lead::Create),
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.open_form(Form::Add, window, cx);
                this.asking_confirm_all = false;
                this.close_review();
                // The button goes off: the keyboard goes on in the form.
                this.name.update(cx, |name, cx| name.focus(window, cx));
                to_top(&page);
                this.name_shown = Some((Rc::new(Cell::new(true)), page.clone()));
            }),
        )
        .icon(IconName::Plus)
        .held(self.form.is_some())
        .disabled(full.then(|| tr(bardo, Text::DossierFull)))
        .anchor(TourAnchor::Control(Control::DossierAdd));
        // The one that leads stands last.
        tools.actions = if waiting > 0 {
            std::iter::once(add).chain(confirm).collect()
        } else {
            vec![add]
        };
        Some(tools)
    }

    /// Whether a serious note is open on `entry`: *Confirm all waiting*
    /// leaves it.
    fn held_by_a_note(&self, entry: &DossierEntry) -> bool {
        self.review()
            .and_then(|review| review.said.get(&entry.id))
            .is_some_and(|said| {
                (said.open.iter()).any(|note| note.weight == FindingWeight::Serious)
            })
    }

    /// Of the waiting entries with an open note: those a serious one holds
    /// back, and those that go with the rest.
    fn waiting_with_notes(&self, dossier: &Dossier) -> (usize, usize) {
        let (mut flagged, mut minor) = (0, 0);
        let Some(review) = self.review() else {
            return (0, 0);
        };
        for entry in dossier.entries() {
            let noted = (review.said.get(&entry.id)).is_some_and(|said| !said.open.is_empty());
            if entry.state != EntryState::Suggested || !noted {
                continue;
            }
            if self.held_by_a_note(entry) {
                flagged += 1;
            } else if !entry.checks_numbers() {
                minor += 1;
            }
        }
        (flagged, minor)
    }

    /// The Entries tab: the filters and the list, grouped by mark. What is
    /// done to the whole list is in the stage's bar.
    fn render_entries(&self, dossier: &Dossier, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // *Edit* opens its form where the entry is, while the filters
        // show it; a new entry's form, and any other, over the list.
        let in_place = match self.form {
            Some(Form::Edit(id)) => dossier
                .entry(id)
                .filter(|entry| self.shows(entry))
                .map(|entry| entry.id),
            _ => None,
        };
        let form = self
            .form
            .filter(|_| in_place.is_none())
            .map(|form| self.render_form(form, cx));
        let filters = (!dossier.entries().is_empty()).then(|| self.render_filters(dossier, cx));
        let shown: Vec<&DossierEntry> = dossier
            .ordered()
            .into_iter()
            .filter(|entry| self.shows(entry))
            .collect();
        let mut groups: Vec<AnyElement> = Vec::new();
        for mark in Mark::ALL {
            let in_group: Vec<(usize, &DossierEntry)> = shown
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, entry)| entry.mark == mark)
                .collect();
            if in_group.is_empty() {
                continue;
            }
            let rows: Vec<AnyElement> = in_group
                .iter()
                .map(|(ix, entry)| match self.form {
                    Some(form) if in_place == Some(entry.id) => self.render_form(form, cx),
                    _ => self.render_entry(*ix, entry, cx),
                })
                .collect();
            let bardo = self.bardo.read(cx);
            groups.push(
                v_flex()
                    .child(
                        div()
                            .pb_1()
                            .text_body()
                            .font_semibold()
                            .child(SharedString::from(bardo.text_with(
                                Text::DossierGroup(mark),
                                &[("n", &in_group.len().to_string())],
                            ))),
                    )
                    .children(rows)
                    .into_any_element(),
            );
        }
        let bardo = self.bardo.read(cx);
        let waiting = dossier.waiting();
        let (flagged, minor) = self.waiting_with_notes(dossier);
        let mut ask = bardo.text_with(Text::DossierConfirmAllAsk, &[("n", &waiting.to_string())]);
        if flagged > 0 {
            ask = format!(
                "{ask} {}",
                bardo.text_with(
                    Text::DossierConfirmAllAskFlagged,
                    &[("n", &flagged.to_string())],
                )
            );
        }
        if minor > 0 {
            let said = match minor {
                1 => bardo.text(Text::DossierConfirmAllAskMinorOne).into_owned(),
                n => bardo.text_with(Text::DossierConfirmAllAskMinor, &[("n", &n.to_string())]),
            };
            ask = format!("{ask} {said}");
        }
        let question = (waiting > 0 && self.asking_confirm_all).then(|| {
            v_flex()
                .debug_selector(|| "dossier-confirm-all-ask".into())
                .gap_2()
                .child(div().text_body().child(SharedString::from(ask)))
                .child(
                    kit::buttons()
                        .child(
                            kit::button(
                                "dossier-confirm-all-yes",
                                tr(bardo, Text::DossierConfirmAllYes),
                                kit::Lead::Decision,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.confirm_all(window, cx),
                            )),
                        )
                        .child(
                            kit::button(
                                "dossier-confirm-all-no",
                                tr(bardo, Text::DossierConfirmAllNo),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.asking_confirm_all = false;
                                    cx.notify();
                                },
                            )),
                        ),
                )
        });
        let empty = if dossier.entries().is_empty() {
            Some(muted(cx, tr(bardo, Text::DossierEntriesNone)).into_any_element())
        } else if shown.is_empty() {
            Some(muted(cx, tr(bardo, Text::DossierEntriesFiltered)).into_any_element())
        } else {
            None
        };
        let list = kit::card(cx)
            .debug_selector(|| "dossier-list".into())
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_2()
                    .items_center()
                    .child(kit::section_heading(SharedString::from(bardo.text_with(
                        Text::DossierEntriesTitle,
                        &[("n", &dossier.entries().len().to_string())],
                    ))))
                    .children(filters),
            )
            .children(question)
            .children(form)
            .children(empty)
            .children(groups);
        self.render_review(cx)
            .into_iter()
            .chain([
                kit::anchor(TourAnchor::Control(Control::DossierEntries), list).into_any_element(),
            ])
            .collect()
    }
}

/// What a new entry's form opens with.
fn no_entry(mark: Mark) -> EntryDraft {
    EntryDraft {
        mark,
        kind: EntryKind::Event,
        name: String::new(),
        when: String::new(),
        text: String::new(),
        address: String::new(),
    }
}

/// Why what was asked in a card did not start, in that card, found by
/// `name` in the tests.
fn refusal(name: &'static str, bardo: &Bardo, why: Text, cx: &App) -> AnyElement {
    div()
        .debug_selector(move || name.into())
        .child(check_refusal(bardo, why, cx))
        .into_any_element()
}

/// What the bar opens stands at the top of the page, which may be scrolled
/// away under it.
fn to_top(page: &ScrollHandle) {
    page.set_offset(Point::default());
}

fn muted(cx: &App, text: SharedString) -> gpui_kit::Div {
    div()
        .text_body()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl Render for DossierPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _writing = bardo_app::writing_with(self.writer.clone());
        self.follow_the_guide(cx);
        self.name_focused = kit::holds_focus(&self.name, window, cx);
        let bardo = self.bardo.read(cx);
        // The introduction is read once: on the page before a dossier
        // exists, and in the help menu ever after.
        let heading = kit::section_heading(tr(bardo, Text::StageName(Stage::Dossier)));
        let Some(view) = self.view.clone() else {
            let error = self
                .unavailable
                .map(|text| kit::said(Tone::Danger, text, bardo, cx));
            return v_flex()
                .gap_4()
                .child(heading)
                .children(error)
                .into_any_element();
        };
        let notice = self.render_notice(cx);
        let Some(dossier) = view.dossier.clone() else {
            let intro = muted(cx, tr(bardo, Text::DossierHint));
            let start = self.render_start(cx);
            return v_flex()
                .gap_4()
                .child(v_flex().gap_1().child(heading).child(intro))
                .children(notice)
                .child(start)
                .into_any_element();
        };
        let body = match self.tab {
            DossierTab::Research => self.render_topic(&view, &dossier, cx),
            DossierTab::Entries => self.render_entries(&dossier, cx),
            DossierTab::Media => vec![self.media.clone().into_any_element()],
        };
        v_flex()
            .gap_4()
            .children(notice)
            .children(body)
            .into_any_element()
    }
}

mod kept;
pub(crate) use kept::{is_sent, words_of};

#[cfg(test)]
mod bar_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use bardo_app::bardo_domain::EntryState;

    fn entry(mark: Mark, kind: EntryKind, state: EntryState) -> DossierEntry {
        let fields = EntryDraft {
            mark,
            kind,
            name: "Someone".into(),
            when: String::new(),
            text: "Said something".into(),
            address: String::new(),
        }
        .check()
        .unwrap();
        let mut entry = DossierEntry::typed(fields, std::time::SystemTime::now());
        entry.state = state;
        entry
    }

    #[test]
    fn the_filters_narrow_the_list_by_state_mark_and_kind() {
        let fact = entry(Mark::Fact, EntryKind::Person, EntryState::Suggested);
        let myth = entry(Mark::Myth, EntryKind::Place, EntryState::Confirmed);
        let all = Filter::default();
        assert!(all.shows(&fact, false) && all.shows(&myth, false));
        let waiting = Filter {
            waiting_only: true,
            ..Filter::default()
        };
        assert!(waiting.shows(&fact, false) && !waiting.shows(&myth, false));
        let myths = Filter {
            mark: Some(Mark::Myth),
            ..Filter::default()
        };
        assert!(!myths.shows(&fact, false) && myths.shows(&myth, false));
        let people = Filter {
            kind: Some(EntryKind::Person),
            ..Filter::default()
        };
        assert!(people.shows(&fact, false) && !people.shows(&myth, false));
        let noted = Filter {
            with_notes: true,
            ..Filter::default()
        };
        assert!(noted.shows(&fact, true) && !noted.shows(&fact, false));
    }
}
