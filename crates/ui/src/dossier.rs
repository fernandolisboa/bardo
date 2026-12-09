//! The Dossier stage of a narrated or loose video (#435): what is known
//! about its topic before its script. A video without a dossier offers
//! *Start the dossier*; once started, the **Topic** tab holds the title,
//! the angle and the marks the video uses, and the **Entries** tab the
//! entries, typed, edited, confirmed, rejected and deleted by hand. Rules
//! and storage live in `bardo_app`; this file maps them to the screen.
//! The Topic tab also researches the topic on the web, in passes (#436):
//! the one paid action here, shown with the most it can cost and asked
//! about first past a budget; its open questions and its runs are listed
//! beside it. With *Fiction* ticked, the Topic tab also writes the story
//! bible (#437), paid the same way, and a confirmed fiction person or
//! place on the Entries tab can be saved to the World.

use std::time::Duration;

use bardo_app::bardo_domain::{
    Dossier, DossierEntry, DossierEntryId, EntryDraft, EntryFieldError, EntryKind, EntryOrigin,
    EntryState, JobId, JobState, MAX_DOSSIER_QUESTIONS, Mark, Marks, Money, ResearchDepth,
    ResearchLimits, VideoProjectId,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, DossierError, DossierRun, DossierView, SpendEstimate, Stage,
    Text, TourAnchor,
};
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, StyledExt as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, SharedString, Subscription, Task, Window,
    div,
};

use crate::dossier_media::DossierMediaPanel;
use crate::guide;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, estimate_note};

/// How often the panel looks at its research run while one is shown.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// What the panel last saw of the dossier's runs: each run's state and
/// progress, whether one is at work and whether one is still stopping. A
/// run retried from Jobs is an older one, so every run counts.
type Seen = (Vec<(JobId, JobState, u16)>, bool, Option<bool>);

fn seen(view: &DossierView) -> Seen {
    (
        view.runs
            .iter()
            .map(|run| (run.job.id(), run.job.state(), run.job.progress().permille()))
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
    Topic,
    Entries,
    Media,
}

/// What the panel says after the last action.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Notice {
    Done(Text),
    ConfirmedAll { confirmed: usize, skipped: usize },
    Error(Text),
}

/// What the entry form is doing, while open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Add,
    Edit(DossierEntryId),
}

/// Which entries the list shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Filter {
    waiting_only: bool,
    mark: Option<Mark>,
    kind: Option<EntryKind>,
}

impl Filter {
    fn shows(self, entry: &DossierEntry) -> bool {
        (!self.waiting_only || entry.state == EntryState::Suggested)
            && self.mark.is_none_or(|mark| entry.mark == mark)
            && self.kind.is_none_or(|kind| entry.kind == kind)
    }
}

pub struct DossierPanel {
    bardo: Entity<Bardo>,
    video: Option<VideoProjectId>,
    view: Option<DossierView>,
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
    form: Option<Form>,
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
    notice: Option<Notice>,
    /// The depth the next run goes to: the video's default until changed.
    depth: ResearchDepth,
    /// What the next run researches first, when typed.
    instruction: Entity<InputState>,
    /// What a run at `depth` costs at most, and usually costs.
    estimate: Option<(SpendEstimate, Option<Money>)>,
    /// A run past a budget, asking first.
    ask: Option<SpendEstimate>,
    /// What the story bible should be, when typed.
    wish: Entity<InputState>,
    /// What a story bible costs at most, and usually costs.
    bible_estimate: Option<(SpendEstimate, Option<Money>)>,
    /// A story bible past a budget, asking first.
    bible_ask: Option<SpendEstimate>,
    /// A question typed to add.
    new_question: Entity<InputState>,
    /// The question being edited, by position, and its text.
    editing_question: Option<usize>,
    question_edit: Entity<InputState>,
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
        // Typing clears what the last save was refused with.
        for input in [&name, &when, &address] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && !this.field_errors.is_empty() {
                    this.field_errors.clear();
                    cx.notify();
                }
            }));
        }
        subscriptions.push(cx.subscribe(&text, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && !this.field_errors.is_empty() {
                this.field_errors.clear();
                cx.notify();
            }
        }));
        Self {
            bardo,
            video: None,
            view: None,
            unavailable: None,
            tab: DossierTab::Topic,
            media,
            guided: None,
            start_marks: Marks::default(),
            filter: Filter::default(),
            form: None,
            form_mark: Mark::Fact,
            form_kind: EntryKind::Event,
            name,
            when,
            text,
            address,
            field_errors: Vec::new(),
            asking_delete: None,
            asking_confirm_all: false,
            notice: None,
            depth: ResearchDepth::default(),
            instruction,
            estimate: None,
            ask: None,
            wish,
            bible_estimate: None,
            bible_ask: None,
            new_question,
            editing_question: None,
            question_edit,
            seen: (Vec::new(), false, None),
            revision: 0,
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the Dossier stage of `video` as it is stored now. Returns
    /// whether the video has a dossier. Another video starts on its
    /// Topic tab with nothing said; the same one keeps its tab, its
    /// filters and an entry being typed.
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
        if other {
            let started = self.dossier().is_some_and(|d| !d.entries().is_empty());
            self.tab = if started {
                DossierTab::Entries
            } else {
                DossierTab::Topic
            };
            self.filter = Filter::default();
            self.notice = None;
            self.asking_delete = None;
            self.asking_confirm_all = false;
            self.ask = None;
            self.bible_ask = None;
            self.editing_question = None;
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
            Err(error) => self.notice = error.message().map(Notice::Error),
        }
        cx.notify();
    }

    /// Writes the story bible.
    fn write_bible(&mut self, consent: BudgetConsent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.bible_ask = None;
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
            Err(error) => self.notice = error.message().map(Notice::Error),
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

    fn add_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let text = self.new_question.read(cx).value().to_string();
        let added = self.bardo.read(cx).add_dossier_question(video, &text);
        if self
            .changed(added, |_| Notice::Done(Text::DossierSaved), window, cx)
            .is_some()
        {
            self.notice = None;
            self.new_question
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn edit_question(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.dossier().and_then(|d| d.questions().get(index)) else {
            return;
        };
        let text = question.text.clone();
        self.editing_question = Some(index);
        self.question_edit
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.notice = None;
        cx.notify();
    }

    fn save_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(video), Some(index)) = (self.video, self.editing_question) else {
            return;
        };
        let text = self.question_edit.read(cx).value().to_string();
        let edited = self
            .bardo
            .read(cx)
            .edit_dossier_question(video, index, &text);
        if self
            .changed(edited, |_| Notice::Done(Text::DossierSaved), window, cx)
            .is_some()
        {
            self.notice = None;
            self.editing_question = None;
        }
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
        self.editing_question = None;
        if self
            .changed(moved, |_| Notice::Done(Text::DossierSaved), window, cx)
            .is_some()
        {
            self.notice = None;
        }
    }

    fn remove_question(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let removed = self.bardo.read(cx).remove_dossier_question(video, index);
        self.editing_question = None;
        if self
            .changed(removed, |_| Notice::Done(Text::DossierSaved), window, cx)
            .is_some()
        {
            self.notice = None;
        }
    }

    fn dossier(&self) -> Option<&Dossier> {
        self.view.as_ref().and_then(|view| view.dossier.as_ref())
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

    /// A tour step or a pointer that lights a control of the Media tab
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
                // The Topic tab shows the run, or the budget question.
                self.tab = DossierTab::Topic;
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
                let mark = marks.marks().first().copied().unwrap_or(Mark::Fact);
                EntryDraft {
                    mark,
                    kind: EntryKind::Event,
                    name: String::new(),
                    when: String::new(),
                    text: String::new(),
                    address: String::new(),
                }
            }
            Form::Edit(id) => match self.dossier().and_then(|d| d.entry(id)) {
                Some(entry) => EntryDraft::of(entry),
                None => return,
            },
        };
        self.form = Some(form);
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
        let empty = EntryDraft {
            mark: Mark::Fact,
            kind: EntryKind::Event,
            name: String::new(),
            when: String::new(),
            text: String::new(),
            address: String::new(),
        };
        self.fill_inputs(&empty, window, cx);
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
            self.close_form(window, cx);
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
        if self.form == Some(Form::Edit(entry)) {
            self.close_form(window, cx);
        }
        let deleted = self.bardo.read(cx).delete_dossier_entry(video, entry);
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
            |(_, done)| Notice::ConfirmedAll {
                confirmed: done.confirmed,
                skipped: done.skipped,
            },
            window,
            cx,
        );
    }

    fn render_notice(&self, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        self.notice.as_ref().map(|notice| {
            match notice {
                Notice::Done(text) => kit::notice(Tone::Success, tr(bardo, *text), cx),
                Notice::ConfirmedAll { confirmed, skipped } => kit::notice(
                    if *skipped == 0 {
                        Tone::Success
                    } else {
                        Tone::Warning
                    },
                    SharedString::from(bardo.text_with(
                        if *skipped == 0 {
                            Text::DossierConfirmAllDoneAll
                        } else {
                            Text::DossierConfirmAllDone
                        },
                        &[
                            ("confirmed", &confirmed.to_string()),
                            ("skipped", &skipped.to_string()),
                        ],
                    )),
                    cx,
                ),
                Notice::Error(text) => kit::notice(Tone::Danger, tr(bardo, *text), cx),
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
                    .gap_0p5()
                    .child(
                        Checkbox::new((id, mark as usize))
                            .label(tr(bardo, Text::DossierMarkName(mark)))
                            .checked(marks.uses(mark))
                            .on_click(cx.listener(move |this, checked: &bool, window, cx| {
                                on_click(this, mark, *checked, window, cx)
                            })),
                    )
                    .child(
                        div()
                            .pl_6()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::DossierMarkHint(mark))),
                    )
            }))
            .when(marks.is_dramatized(), |boxes| {
                boxes.child(kit::status(
                    Tone::Info,
                    tr(bardo, Text::DossierDramatized),
                    cx,
                ))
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
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::DossierStartTitle)))
                    .child(guide::info(
                        bardo,
                        "dossier-start-info",
                        tr(bardo, Text::DossierStartHint),
                        guide::refs::DOSSIER_START,
                    )),
            )
            .child(muted(cx, tr(bardo, Text::DossierStartHint)))
            .child(boxes)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("dossier-start")
                            .primary()
                            .label(tr(bardo, Text::DossierStart))
                            .disabled(self.start_marks.is_empty())
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.start(false, window, cx)
                            })),
                    )
                    .when(researched(self.start_marks), |row| {
                        row.child(
                            Button::new("dossier-start-research")
                                .outline()
                                .label(tr(bardo, Text::DossierStartAndResearch))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.start(true, window, cx)
                                })),
                        )
                    }),
            );
        kit::anchor(TourAnchor::Control(Control::DossierStart), card).into_any_element()
    }

    /// The Topic tab: the title, the angle and the marks.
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
        let part = |name: Text, value: SharedString, faint: bool| {
            v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, name)),
                )
                .child(
                    div()
                        .text_sm()
                        .when(faint, |line| line.text_color(theme.muted_foreground))
                        .child(value),
                )
        };
        let angle = if view.angle.trim().is_empty() {
            (tr(bardo, Text::DossierTopicNoAngle), true)
        } else {
            (SharedString::from(view.angle.clone()), false)
        };
        let note = if view.project.is_loose() {
            Text::DossierTopicLooseNote
        } else {
            Text::DossierTopicThemeNote
        };
        let topic = kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::DossierTopicTitle)))
            .child(part(
                Text::DossierTopicName,
                SharedString::from(view.title.clone()),
                false,
            ))
            .child(part(Text::DossierTopicAngle, angle.0, angle.1))
            .child(muted(cx, tr(bardo, note)));
        let marks = kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::DossierMarksTitle)))
                    .child(guide::info(
                        bardo,
                        "dossier-marks-info",
                        tr(bardo, Text::DossierMarksHint),
                        guide::refs::DOSSIER_MARKS,
                    )),
            )
            .child(muted(cx, tr(bardo, Text::DossierMarksHint)))
            .child(boxes);
        let mut cards = vec![
            topic.into_any_element(),
            kit::anchor(TourAnchor::Control(Control::DossierMarks), marks).into_any_element(),
        ];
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
                .text_xs()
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
        // Each depth is a button of its own, so the row wraps on a narrow
        // window.
        let depths = h_flex()
            .flex_wrap()
            .gap_1()
            .children(ResearchDepth::ALL.into_iter().map(|depth| {
                Button::new(("dossier-depth", depth as usize))
                    .small()
                    .outline()
                    .label(tr(bardo, Text::DossierDepthName(depth)))
                    .selected(depth == self.depth)
                    .disabled(held)
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.set_depth(depth, cx)),
                    )
            }));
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
        let buttons = h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("dossier-research")
                    .small()
                    .primary()
                    .label(tr(
                        bardo,
                        if researched_before {
                            Text::DossierResearchAgain
                        } else {
                            Text::DossierResearch
                        },
                    ))
                    .loading(active)
                    .disabled(held)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.research(BudgetConsent::Ask, window, cx)
                    })),
            )
            .when(active && view.stopping.is_none(), |row| {
                row.child(
                    Button::new("dossier-research-stop")
                        .small()
                        .ghost()
                        .label(tr(bardo, Text::DossierResearchStop))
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
                Input::new(&self.instruction)
                    .small()
                    .disabled(held)
                    .into_any_element(),
                Some(hint(tr(bardo, Text::DossierInstructionHint)).into_any_element()),
            ))
            .children(ask)
            .child(buttons)
            .children(self.estimate.as_ref().and_then(|(estimate, _)| {
                estimate_note(bardo, estimate, Text::DossierResearchCost, cx)
            }))
            .children(
                self.estimate
                    .as_ref()
                    .and_then(|(_, usual)| *usual)
                    .map(|usual| {
                        hint(SharedString::from(bardo.text_with(
                            Text::DossierResearchUsual,
                            &[("amount", &bardo.money(usual))],
                        )))
                    }),
            )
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
                .text_xs()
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
                Button::new("dossier-bible")
                    .small()
                    .primary()
                    .label(tr(
                        bardo,
                        if written_before {
                            Text::DossierBibleWriteAgain
                        } else {
                            Text::DossierBibleWrite
                        },
                    ))
                    .loading(active)
                    .disabled(held)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.write_bible(BudgetConsent::Ask, window, cx)
                    })),
            )
            .when(active && view.stopping.is_none(), |row| {
                row.child(
                    Button::new("dossier-bible-stop")
                        .small()
                        .ghost()
                        .label(tr(bardo, Text::DossierResearchStop))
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
                Input::new(&self.wish)
                    .small()
                    .disabled(held)
                    .into_any_element(),
                Some(hint(tr(bardo, Text::DossierBibleWishHint)).into_any_element()),
            ))
            .children(ask)
            .child(buttons)
            .children(self.bible_estimate.as_ref().and_then(|(estimate, _)| {
                estimate_note(bardo, estimate, Text::DossierBibleCost, cx)
            }))
            .children(
                self.bible_estimate
                    .as_ref()
                    .and_then(|(_, usual)| *usual)
                    .map(|usual| {
                        hint(SharedString::from(bardo.text_with(
                            Text::DossierBibleUsual,
                            &[("amount", &bardo.money(usual))],
                        )))
                    }),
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
                        .text_sm()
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
            let editing = self.editing_question == Some(ix);
            let text: AnyElement = if editing {
                Input::new(&self.question_edit).small().into_any_element()
            } else {
                div()
                    .text_sm()
                    .when(question.done, |line| {
                        line.text_color(theme.muted_foreground)
                    })
                    .child(question.text.clone())
                    .into_any_element()
            };
            let act = |id: &'static str, label: Text| {
                Button::new((id, ix))
                    .xsmall()
                    .ghost()
                    .label(tr(bardo, label))
                    .disabled(busy)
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
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.editing_question = None;
                                    cx.notify();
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
                .child(
                    h_flex()
                        .gap_2()
                        .items_start()
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(format!("{}.", ix + 1)),
                        )
                        .child(div().flex_1().min_w_0().child(text))
                        .when(question.done, |row| {
                            row.child(kit::status(
                                Tone::Neutral,
                                tr(bardo, Text::DossierQuestionLookedUp),
                                cx,
                            ))
                        }),
                )
                .child(actions)
        });
        let full = questions.len() >= MAX_DOSSIER_QUESTIONS;
        let add = h_flex()
            .gap_2()
            .items_center()
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.new_question)
                        .small()
                        .disabled(busy || full),
                ),
            )
            .child(
                Button::new("dossier-question-add")
                    .small()
                    .outline()
                    .label(tr(bardo, Text::DossierQuestionAdd))
                    .disabled(busy || full)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.add_question(window, cx)
                    })),
            );
        let card = kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::DossierQuestionsTitle)))
                    .child(guide::info(
                        bardo,
                        "dossier-questions-info",
                        tr(bardo, Text::DossierQuestionsHint),
                        guide::refs::DOSSIER_QUESTIONS,
                    )),
            )
            .child(muted(cx, tr(bardo, Text::DossierQuestionsHint)))
            .when(busy, |card| {
                card.child(kit::status(Tone::Info, tr(bardo, Text::DossierBusy), cx))
            })
            .when(questions.is_empty(), |card| {
                card.child(muted(cx, tr(bardo, Text::DossierQuestionsNone)))
            })
            .child(v_flex().children(rows))
            .child(add);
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
                .gap_0p5()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .child(div().text_sm().child(parts.join(" · ")))
                .children(run.instruction.as_ref().map(|text| {
                    div()
                        .text_xs()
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
        };
        let card = kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::DossierRunsTitle)))
                    .child(guide::info(
                        bardo,
                        "dossier-runs-info",
                        tr(bardo, Text::DossierRunsTitle),
                        guide::refs::DOSSIER_RUNS,
                    )),
            )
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
                    .text_xs()
                    .text_color(theme.danger)
                    .child(tr(bardo, Text::DossierFieldError(field)))
                    .into_any_element()
            })
        };
        let hint = |text: Text| -> AnyElement {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, text))
                .into_any_element()
        };
        let below = |field: EntryFieldError, text: Text| -> Option<AnyElement> {
            Some(error(field).unwrap_or_else(|| hint(text)))
        };
        // A mark the video does not use yet is offered too: saving ticks
        // it on.
        let mark = ButtonGroup::new("dossier-form-mark")
            .small()
            .outline()
            .children(Mark::ALL.map(|mark| {
                Button::new(("dossier-form-mark-choice", mark as usize))
                    .label(tr(bardo, Text::DossierMarkName(mark)))
                    .selected(self.form_mark == mark)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(mark) = clicked.first().and_then(|&i| Mark::ALL.get(i)) {
                    this.form_mark = *mark;
                    cx.notify();
                }
            }));
        let kind = ButtonGroup::new("dossier-form-kind")
            .small()
            .outline()
            .children(EntryKind::ALL.map(|kind| {
                Button::new(("dossier-form-kind-choice", kind as usize))
                    .label(tr(bardo, Text::DossierKindName(kind)))
                    .selected(self.form_kind == kind)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(kind) = clicked.first().and_then(|&i| EntryKind::ALL.get(i)) {
                    this.form_kind = *kind;
                    this.field_errors.clear();
                    cx.notify();
                }
            }));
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
                well.child(kit::field(
                    tr(bardo, Text::DossierFieldName),
                    Some(guide::info(
                        bardo,
                        "dossier-real-people-info",
                        tr(bardo, Text::DossierRealPerson),
                        guide::refs::DOSSIER_REAL_PEOPLE,
                    )),
                    Input::new(&self.name).small().into_any_element(),
                    Some(name_error.unwrap_or_else(|| hint(Text::DossierFieldNameHint))),
                ))
            })
            .when(self.form_kind.has_when(), |well| {
                well.child(kit::field(
                    tr(bardo, Text::DossierFieldWhen),
                    None,
                    Input::new(&self.when).small().into_any_element(),
                    below(EntryFieldError::WhenTooLong, Text::DossierFieldWhenHint),
                ))
            })
            .child(kit::field(
                tr(bardo, Text::DossierFieldText),
                None,
                Textarea::new(&self.text).into_any_element(),
                Some(text_error.unwrap_or_else(|| hint(Text::DossierFieldTextHint))),
            ))
            .child(kit::field(
                tr(bardo, Text::DossierFieldAddress),
                None,
                Input::new(&self.address).small().into_any_element(),
                below(
                    EntryFieldError::AddressInvalid,
                    Text::DossierFieldAddressHint,
                ),
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("dossier-form-save")
                            .small()
                            .primary()
                            .label(tr(bardo, Text::DossierSave))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.save_form(window, cx)
                            })),
                    )
                    .child(
                        Button::new("dossier-form-cancel")
                            .small()
                            .ghost()
                            .label(tr(bardo, Text::DossierCancel))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.close_form(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    /// One entry: its kind, name and when, what it says, its marks, its
    /// sources and what can be done to it.
    fn render_entry(&self, ix: usize, entry: &DossierEntry, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let id = entry.id;
        let in_world = self
            .view
            .as_ref()
            .is_some_and(|view| view.in_world.contains(&id));
        let busy = self.view.as_ref().is_some_and(|view| view.busy);
        let project_world = self
            .view
            .as_ref()
            .is_some_and(|view| view.has_project_world);
        // A fiction person or place, confirmed and named, that is not in
        // the World yet and carries no real person's name.
        let saves = !busy
            && self
                .view
                .as_ref()
                .is_some_and(|view| view.saveable.contains(&id));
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
        let marks = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(kit::status(
                state_tone,
                tr(bardo, Text::DossierStateName(entry.state)),
                cx,
            ))
            .child(div().text_xs().text_color(theme.muted_foreground).child(tr(
                bardo,
                match entry.origin {
                    EntryOrigin::Typed => Text::DossierTyped,
                    EntryOrigin::Model => Text::DossierByModel,
                },
            )))
            .when(
                entry.state != EntryState::Rejected && entry.is_real_person(),
                |marks| {
                    marks.child(kit::status(
                        Tone::Info,
                        tr(bardo, Text::DossierRealPerson),
                        cx,
                    ))
                },
            )
            .when(
                entry.state == EntryState::Suggested && entry.checks_numbers(),
                |marks| {
                    marks.child(kit::status(
                        Tone::Warning,
                        tr(bardo, Text::DossierCheckNumbers),
                        cx,
                    ))
                },
            )
            .when(in_world, |marks| {
                marks.child(kit::status(
                    Tone::Neutral,
                    tr(bardo, Text::DossierInWorld),
                    cx,
                ))
            });
        let sources = if entry.sources.is_empty() {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::DossierNoSource))
                .into_any_element()
        } else {
            v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::DossierSources)),
                )
                .children(entry.sources.iter().enumerate().map(|(n, source)| {
                    let label = if source.title.trim().is_empty() {
                        source.address.clone()
                    } else {
                        source.title.clone()
                    };
                    let line = div().text_xs().truncate().child(SharedString::from(label));
                    if source.opens() {
                        let url = source.address.clone();
                        Button::new(SharedString::from(format!("dossier-source-{ix}-{n}")))
                            .xsmall()
                            .link()
                            .label(SharedString::from(url.clone()))
                            .on_click(move |_, _, cx| cx.open_url(&url))
                            .into_any_element()
                    } else {
                        line.into_any_element()
                    }
                }))
                .into_any_element()
        };
        let act = |name: &'static str, label: Text| {
            Button::new((name, ix)).small().label(tr(bardo, label))
        };
        let mut actions = h_flex().flex_wrap().gap_2();
        if self.asking_delete == Some(id) {
            actions = actions
                .child(div().text_sm().child(tr(bardo, Text::DossierDeleteAsk)))
                .child(
                    act("dossier-delete-yes", Text::DossierDeleteYes)
                        .danger()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.delete(id, window, cx)
                        })),
                )
                .child(
                    act("dossier-delete-no", Text::DossierDeleteNo)
                        .ghost()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.asking_delete = None;
                            cx.notify();
                        })),
                );
        } else {
            if entry.state != EntryState::Confirmed {
                actions = actions.child(
                    act("dossier-confirm", Text::DossierConfirm)
                        .outline()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.set_state(id, EntryState::Confirmed, window, cx)
                        })),
                );
            }
            if entry.state != EntryState::Rejected {
                actions =
                    actions.child(act("dossier-reject", Text::DossierReject).ghost().on_click(
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.set_state(id, EntryState::Rejected, window, cx)
                        }),
                    ));
            }
            actions =
                actions
                    .child(
                        act("dossier-edit", Text::DossierEdit)
                            .ghost()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.open_form(Form::Edit(id), window, cx)
                            })),
                    )
                    .child(act("dossier-delete", Text::DossierDelete).ghost().on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.asking_delete = Some(id);
                            this.notice = None;
                            cx.notify();
                        }),
                    ));
        }
        let world = saves.then(|| {
            h_flex()
                .gap_2()
                .flex_wrap()
                .items_center()
                .when(project_world, |row| {
                    row.child(
                        act("dossier-save-world", Text::DossierSaveWorldProject)
                            .outline()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.save_to_world(id, false, window, cx)
                            })),
                    )
                })
                .child(
                    act("dossier-save-library", Text::DossierSaveWorldGlobal)
                        .ghost()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.save_to_world(id, true, window, cx)
                        })),
                )
                .child(guide::info(
                    bardo,
                    ("dossier-save-world-info", ix),
                    tr(bardo, Text::DossierSaveWorldHint),
                    guide::refs::DOSSIER_WORLD,
                ))
        });
        kit::well(cx)
            .p_3()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_medium()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(heading)),
            )
            .child(
                div()
                    .text_sm()
                    .when(entry.state == EntryState::Rejected, |text| {
                        text.text_color(theme.muted_foreground).line_through()
                    })
                    .child(SharedString::from(entry.text.clone())),
            )
            .child(marks)
            .child(sources)
            .child(actions)
            .children(world)
            .into_any_element()
    }

    /// The filters over the list.
    fn render_filters(&self, dossier: &Dossier, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let used = dossier.marks().marks();
        let mut marks = TabBar::new("dossier-filter-mark")
            .segmented()
            .small()
            .selected_index(
                self.filter
                    .mark
                    .and_then(|mark| used.iter().position(|m| *m == mark))
                    .map_or(0, |ix| ix + 1),
            )
            .child(Tab::new().label(tr(bardo, Text::DossierFilterAllMarks)));
        for mark in &used {
            marks = marks.child(Tab::new().label(tr(bardo, Text::DossierMarkName(*mark))));
        }
        let marks = marks.on_click(cx.listener(move |this, index: &usize, _, cx| {
            let used = this
                .dossier()
                .map(|dossier| dossier.marks().marks())
                .unwrap_or_default();
            this.filter.mark = index.checked_sub(1).and_then(|ix| used.get(ix).copied());
            cx.notify();
        }));
        let kinds = ButtonGroup::new("dossier-filter-kind")
            .small()
            .outline()
            .child(
                Button::new("dossier-filter-kind-all")
                    .label(tr(bardo, Text::DossierFilterAllKinds))
                    .selected(self.filter.kind.is_none()),
            )
            .children(EntryKind::ALL.map(|kind| {
                Button::new(("dossier-filter-kind-choice", kind as usize))
                    .label(tr(bardo, Text::DossierKindName(kind)))
                    .selected(self.filter.kind == Some(kind))
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(&ix) = clicked.first() {
                    this.filter.kind = ix
                        .checked_sub(1)
                        .and_then(|ix| EntryKind::ALL.get(ix).copied());
                    cx.notify();
                }
            }));
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_3()
                    .items_center()
                    .when(used.len() > 1, |row| row.child(marks))
                    .child(
                        Checkbox::new("dossier-filter-waiting")
                            .label(tr(bardo, Text::DossierFilterWaiting))
                            .checked(self.filter.waiting_only)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.filter.waiting_only = *checked;
                                cx.notify();
                            })),
                    ),
            )
            .child(h_flex().flex_wrap().child(kinds))
            .into_any_element()
    }

    /// The Entries tab: adding one, confirming the waiting ones, the
    /// filters and the list, grouped by mark.
    fn render_entries(&self, dossier: &Dossier, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let form = self.form.map(|form| self.render_form(form, cx));
        let filters = (!dossier.entries().is_empty()).then(|| self.render_filters(dossier, cx));
        let shown: Vec<&DossierEntry> = dossier
            .ordered()
            .into_iter()
            .filter(|entry| self.filter.shows(entry))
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
                .map(|(ix, entry)| self.render_entry(*ix, entry, cx))
                .collect();
            let bardo = self.bardo.read(cx);
            groups.push(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .pt_1()
                            .text_sm()
                            .font_medium()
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
        let full = dossier.kept() >= bardo_app::bardo_domain::MAX_DOSSIER_ENTRIES;
        let add = Button::new("dossier-add")
            .small()
            .primary()
            .label(tr(bardo, Text::DossierAdd))
            .disabled(self.form.is_some() || full)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.open_form(Form::Add, window, cx)
            }));
        let confirm_all = (waiting > 0).then(|| {
            if self.asking_confirm_all {
                v_flex()
                    .gap_2()
                    .child(div().text_sm().child(SharedString::from(
                        bardo.text_with(Text::DossierConfirmAllAsk, &[("n", &waiting.to_string())]),
                    )))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("dossier-confirm-all-yes")
                                    .small()
                                    .primary()
                                    .label(tr(bardo, Text::DossierConfirmAllYes))
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.confirm_all(window, cx)
                                    })),
                            )
                            .child(
                                Button::new("dossier-confirm-all-no")
                                    .small()
                                    .ghost()
                                    .label(tr(bardo, Text::DossierConfirmAllNo))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.asking_confirm_all = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_any_element()
            } else {
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        Button::new("dossier-confirm-all")
                            .small()
                            .outline()
                            .label(tr(bardo, Text::DossierConfirmAll))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.asking_confirm_all = true;
                                this.notice = None;
                                cx.notify();
                            })),
                    )
                    .child(guide::info(
                        bardo,
                        "dossier-confirm-all-info",
                        tr(bardo, Text::DossierConfirmAllInfo),
                        guide::refs::DOSSIER_REVIEW,
                    ))
                    .into_any_element()
            }
        });
        let actions = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(kit::anchor(TourAnchor::Control(Control::DossierAdd), add))
            .children(confirm_all.map(|confirm| {
                kit::anchor(TourAnchor::Control(Control::DossierConfirmAll), confirm)
            }));
        let empty = if dossier.entries().is_empty() {
            Some(muted(cx, tr(bardo, Text::DossierEntriesNone)).into_any_element())
        } else if shown.is_empty() {
            Some(muted(cx, tr(bardo, Text::DossierEntriesFiltered)).into_any_element())
        } else {
            None
        };
        let list = kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(SharedString::from(bardo.text_with(
                        Text::DossierEntriesTitle,
                        &[("n", &dossier.entries().len().to_string())],
                    ))))
                    .child(guide::info(
                        bardo,
                        "dossier-entries-info",
                        tr(bardo, Text::DossierEntriesNone),
                        guide::refs::DOSSIER_ENTRIES,
                    )),
            )
            .child(actions)
            .children(form)
            .children(filters)
            .children(empty)
            .children(groups);
        vec![kit::anchor(TourAnchor::Control(Control::DossierEntries), list).into_any_element()]
    }
}

fn muted(cx: &App, text: SharedString) -> gpui_kit::Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl Render for DossierPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_the_guide(cx);
        let bardo = self.bardo.read(cx);
        let title = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(kit::section_heading(tr(
                        bardo,
                        Text::StageName(Stage::Dossier),
                    )))
                    .child(guide::info(
                        bardo,
                        "dossier-info",
                        tr(bardo, Text::DossierInfo),
                        guide::refs::DOSSIER_START,
                    )),
            )
            .child(muted(cx, tr(bardo, Text::DossierHint)));
        let Some(view) = self.view.clone() else {
            let error = self
                .unavailable
                .map(|text| kit::notice(Tone::Danger, tr(bardo, text), cx));
            return v_flex()
                .gap_4()
                .child(title)
                .children(error)
                .into_any_element();
        };
        let notice = self.render_notice(cx);
        let Some(dossier) = view.dossier.clone() else {
            let start = self.render_start(cx);
            return v_flex()
                .gap_4()
                .child(title)
                .children(notice)
                .child(start)
                .into_any_element();
        };
        let bardo = self.bardo.read(cx);
        let waiting = dossier.waiting();
        let entries_label = if waiting > 0 {
            SharedString::from(bardo.text_with(
                Text::DossierTabEntriesWaiting,
                &[("n", &waiting.to_string())],
            ))
        } else {
            tr(bardo, Text::DossierTabEntries)
        };
        let tabs = kit::anchor(
            TourAnchor::Control(Control::DossierTabs),
            TabBar::new("dossier-tabs")
                .segmented()
                .small()
                .selected_index(match self.tab {
                    DossierTab::Topic => 0,
                    DossierTab::Entries => 1,
                    DossierTab::Media => 2,
                })
                .child(Tab::new().label(tr(bardo, Text::DossierTabTopic)))
                .child(Tab::new().label(entries_label))
                .child(Tab::new().label(tr(bardo, Text::DossierTabMedia)))
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    this.tab = match *index {
                        1 => DossierTab::Entries,
                        2 => DossierTab::Media,
                        _ => DossierTab::Topic,
                    };
                    cx.notify();
                })),
        );
        let body = match self.tab {
            DossierTab::Topic => self.render_topic(&view, &dossier, cx),
            DossierTab::Entries => self.render_entries(&dossier, cx),
            DossierTab::Media => vec![self.media.clone().into_any_element()],
        };
        v_flex()
            .gap_4()
            .child(title)
            .child(h_flex().child(tabs))
            .children(notice)
            .children(body)
            .into_any_element()
    }
}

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
        assert!(all.shows(&fact) && all.shows(&myth));
        let waiting = Filter {
            waiting_only: true,
            ..Filter::default()
        };
        assert!(waiting.shows(&fact) && !waiting.shows(&myth));
        let myths = Filter {
            mark: Some(Mark::Myth),
            ..Filter::default()
        };
        assert!(!myths.shows(&fact) && myths.shows(&myth));
        let people = Filter {
            kind: Some(EntryKind::Person),
            ..Filter::default()
        };
        assert!(people.shows(&fact) && !people.shows(&myth));
    }
}
