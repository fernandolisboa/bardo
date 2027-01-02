//! The reference videos of a learned style (#384), below its sections on
//! the Styles screen: *Add reference videos* (files and YouTube links
//! (#386), each with a label and where its excerpt starts, one
//! confirmation for the files and what the analyses and the writing can
//! cost at most), each video's state, and its analysis, measures or
//! estimates and moments. While a new style is written the same
//! form creates it and learns it in one step (#385). The rules, the
//! estimate and the learning job live in `bardo_app`; this file maps the
//! form to `ReferenceVideoDraft`s and a `LearningView` to the screen.

use std::path::PathBuf;
use std::time::Duration;

use bardo_app::bardo_domain::{
    Excerpt, JobId, JobState, LearnedStyleId, ProjectId, ReferenceInput, ReferenceVideoDraft,
    ReferenceVideoId, StyleSection, YouTubeVideo,
};
use bardo_app::{
    Bardo, BoardView, BudgetConsent, Control, LearnBlock, LearnForm, LearningError, LearningTarget,
    LearningView, ReferenceVideoState, ReferenceVideoView, SpendEstimate, StyleShown, Text,
    ToAnalyse, TourAnchor, excerpt_start,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, ObjectFit, PathPromptOptions, ScrollHandle,
    SharedString, Subscription, Task, Window, div, img, rems,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, FormField, FormGroup};
use crate::shell::tr;
use crate::spend::{budget_question, ceiling_price};

/// How often a learning in progress is checked.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// What the section says after the last action.
enum Notice {
    Done(Text),
    Error(Text),
}

/// A start past the budget, waiting for the user's answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    /// Add the files of the form and learn from them.
    Add,
    /// Create the new style and learn it from the files of the form.
    New,
    /// Analyse the videos that have no analysis.
    Waiting,
    /// Write the style again from its analyses (#388).
    Again,
}

/// What the section asks of the Styles screen.
pub enum ReferenceEvent {
    /// Create the style on the form and learn it from `videos`.
    CreateAndLearn {
        videos: Vec<ReferenceVideoDraft>,
        consent: BudgetConsent,
    },
    /// A learning of the shown style ended: what it wrote is read again.
    Learned,
}

impl EventEmitter<ReferenceEvent> for ReferenceSection {}

/// One chosen file or added link of *Add reference videos*.
struct Entry {
    input: ReferenceInput,
    label: Entity<InputState>,
    start: Entity<InputState>,
    /// The file's length, read once when it was chosen, or why it cannot
    /// be used: a start typed anew is planned from it. Zero for a link,
    /// whose length is not known.
    length: Result<Duration, Text>,
    /// What the typed start would analyse, or why not.
    excerpt: Result<Excerpt, Text>,
    /// *Make a board*, off unless ticked (#389).
    board: bool,
    _subscription: Subscription,
}

/// *Add reference videos*, open: one or more files and links, each with
/// its label and start, one confirmation for the files and what the
/// whole run can cost.
#[derive(Default)]
struct AddForm {
    entries: Vec<Entry>,
    confirmed: bool,
    /// Why the address typed last was not added.
    link_error: Option<Text>,
    /// What analysing the files and writing the style can cost at most,
    /// or why it cannot be told; `None` with no file.
    estimate: Option<Result<SpendEstimate, Text>>,
}

/// A learning as the section compares it from one look to the next.
type Seen = Option<(JobId, JobState, u16, bool)>;

pub struct ReferenceSection {
    bardo: Entity<Bardo>,
    scroll: ScrollHandle,
    /// The Styles screen's name field: a new style needs a name before
    /// *Create and learn* is on.
    name: Entity<InputState>,
    style: Option<LearnedStyleId>,
    /// While a new style is written: where it would be saved, so its
    /// files can be chosen and their run estimated before it exists.
    /// `None` when a new style cannot be learned here.
    new_for: Option<Option<ProjectId>>,
    view: Option<LearningView>,
    load_failed: bool,
    add: Option<AddForm>,
    /// The reference video whose analysis shows, with its label to edit.
    open: Option<ReferenceVideoId>,
    label: Entity<InputState>,
    /// The YouTube address being typed on *Add reference videos*.
    pub link: Entity<InputState>,
    ask: Option<(Run, SpendEstimate)>,
    notice: Option<Notice>,
    seen: Seen,
    revision: u64,
    pick: Option<Task<()>>,
    _poll: Task<()>,
    _typed: [Subscription; 2],
}

impl ReferenceSection {
    pub fn new(
        bardo: Entity<Bardo>,
        scroll: ScrollHandle,
        name: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let label = cx.new(|cx| InputState::new(window, cx));
        let link = cx
            .new(|cx| InputState::new(window, cx).placeholder("https://www.youtube.com/watch?v=…"));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let revision = bardo.read(cx).jobs_revision();
        // The start button follows the name as it is typed.
        let named = cx.subscribe(&name, |this: &mut Self, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                // What was refused was the name before this one.
                if matches!(
                    this.notice,
                    Some(Notice::Error(Text::LearnedStyleNameTaken))
                ) {
                    this.notice = None;
                }
                cx.notify();
            }
        });
        let linked = cx.subscribe(&link, |this, _, event, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(form) = &mut this.add
                && form.link_error.take().is_some()
            {
                cx.notify();
            }
        });
        Self {
            bardo,
            scroll,
            name,
            style: None,
            new_for: None,
            view: None,
            load_failed: false,
            add: None,
            open: None,
            label,
            link,
            ask: None,
            notice: None,
            seen: None,
            revision,
            pick: None,
            _poll: poll,
            _typed: [named, linked],
        }
    }

    /// How many videos the form to add holds, not yet sent anywhere.
    pub fn picked(&self) -> usize {
        self.add.as_ref().map_or(0, |form| form.entries.len())
    }

    /// Shows the reference videos of `style` as they are stored; `None`
    /// while a new style is being written.
    pub fn show(&mut self, style: Option<LearnedStyleId>, cx: &mut Context<Self>) {
        if self.style != style {
            self.style = style;
            self.add = None;
            self.open = None;
            self.ask = None;
            self.notice = None;
            self.pick = None;
        }
        if style.is_some() {
            self.new_for = None;
        }
        self.load(cx);
        cx.notify();
    }

    /// While a new style is written: its files can be chosen, to create
    /// it and learn it in one step, when it would be saved in `owner`.
    /// `None` when a new style cannot be learned here.
    /// `fresh` starts the form anew, as a new style is begun.
    pub fn show_new(
        &mut self,
        owner: Option<Option<ProjectId>>,
        fresh: bool,
        cx: &mut Context<Self>,
    ) {
        let changed = fresh || self.style.is_some() || self.new_for != owner;
        self.show(None, cx);
        self.new_for = owner;
        if changed {
            self.add = owner.map(|_| AddForm::default());
            self.ask = None;
            self.notice = None;
            self.pick = None;
        }
        cx.notify();
    }

    /// The new style was created and its learning started: it shows as
    /// any style does, with what happens next.
    pub fn learning_started(&mut self, style: LearnedStyleId, cx: &mut Context<Self>) {
        self.show(Some(style), cx);
        self.notice = Some(Notice::Done(Text::ReferenceVideoLearningStarted));
        cx.notify();
    }

    /// Creating the new style would pass a budget: asked here, where its
    /// files are.
    pub fn ask_new(&mut self, estimate: SpendEstimate, cx: &mut Context<Self>) {
        self.ask = Some((Run::New, estimate));
        cx.notify();
    }

    /// The new style could not be created and learned.
    pub fn new_failed(&mut self, error: LearningError, cx: &mut Context<Self>) {
        self.fail(error);
        cx.notify();
    }

    fn load(&mut self, cx: &App) {
        let bardo = self.bardo.read(cx);
        match self.style.map(|style| bardo.style_learning(style)) {
            Some(Ok(view)) => {
                self.seen = Self::look(&view);
                self.view = Some(view);
                self.load_failed = false;
            }
            Some(Err(_)) => {
                self.view = None;
                self.seen = None;
                self.load_failed = true;
            }
            None => {
                self.view = None;
                self.seen = None;
                self.load_failed = false;
            }
        }
        if let Some(open) = self.open
            && !self
                .view
                .as_ref()
                .is_some_and(|view| view.videos.iter().any(|shown| shown.video.id == open))
        {
            self.open = None;
        }
    }

    fn look(view: &LearningView) -> Seen {
        view.job
            .as_ref()
            .map(|job| (job.id(), job.state(), job.progress().permille(), view.busy))
    }

    /// Reloads when the style's learning moved.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let Some(style) = self.style else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let revision = bardo.jobs_revision();
        let busy = self.view.as_ref().is_some_and(|view| view.busy);
        if revision == self.revision && !busy {
            return;
        }
        self.revision = revision;
        let seen = bardo
            .style_learning(style)
            .ok()
            .and_then(|view| Self::look(&view));
        if seen != self.seen {
            // What the last action said is over once the learning moves.
            if matches!(self.notice, Some(Notice::Done(_))) {
                self.notice = None;
            }
            self.load(cx);
            if seen.is_some_and(|(_, state, _, busy)| !busy && !state.is_active()) {
                cx.emit(ReferenceEvent::Learned);
            }
            cx.notify();
        }
    }

    fn fail(&mut self, error: LearningError) {
        self.notice = Some(Notice::Error(error.message()));
    }

    fn open_add(&mut self, cx: &mut Context<Self>) {
        self.add = Some(AddForm::default());
        self.ask = None;
        self.notice = None;
        cx.notify();
    }

    /// What the run would learn from, for the style or the new one.
    fn target(&self) -> Option<LearningTarget> {
        match (self.style, self.new_for) {
            (Some(style), _) => Some(LearningTarget::Style(style)),
            (None, Some(owner)) => Some(LearningTarget::New(owner)),
            (None, None) => None,
        }
    }

    /// Reads again what each file's start would analyse and what the run
    /// can cost.
    fn replan(&mut self, cx: &mut Context<Self>) {
        self.ask = None;
        let target = self.target();
        let bardo = self.bardo.read(cx);
        let Some(form) = &mut self.add else {
            return;
        };
        for entry in &mut form.entries {
            let typed = entry.start.read(cx).value();
            let link = matches!(entry.input, ReferenceInput::Link(_));
            entry.excerpt = entry.length.and_then(|length| {
                let start = excerpt_start(&typed).ok_or(Text::ReferenceVideoStartInvalid)?;
                if link {
                    return Ok(bardo.link_excerpt(start));
                }
                bardo
                    .excerpt_of(length, start)
                    .map_err(|error| error.message())
            });
        }
        let lengths: Result<Vec<ToAnalyse>, Text> = form
            .entries
            .iter()
            .map(|entry| {
                let link = matches!(entry.input, ReferenceInput::Link(_));
                entry.excerpt.map(|excerpt| ToAnalyse {
                    length: excerpt.length,
                    link,
                })
            })
            .collect();
        form.estimate = match (target, lengths) {
            _ if form.entries.is_empty() => None,
            (None, _) => None,
            (Some(_), Err(error)) => Some(Err(error)),
            (Some(target), Ok(lengths)) => Some(
                bardo
                    .learning_estimate(target, &lengths)
                    .map_err(|error| error.message()),
            ),
        };
        cx.notify();
    }

    fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr(bardo, Text::ReferenceVideoChooseFiles)),
        });
        self.pick = Some(cx.spawn_in(window, async move |this, cx| {
            let picked = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.pick = None;
                match picked {
                    Ok(Ok(Some(paths))) => this.add_files(paths, window, cx),
                    Ok(Err(_)) => this.notice = Some(Notice::Error(Text::FileDialogFailed)),
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            });
        }));
    }

    /// Adds the chosen files to the form, each once, with its length read
    /// once.
    fn add_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.add else {
            return;
        };
        for path in paths {
            let input = ReferenceInput::File(path);
            if form.entries.iter().any(|entry| entry.input == input) {
                continue;
            }
            let ReferenceInput::File(path) = &input else {
                continue;
            };
            let length = self
                .bardo
                .read(cx)
                .reference_video_length(path)
                .map_err(|error| error.message());
            let entry = Self::entry(input, length, window, cx);
            form.entries.push(entry);
        }
        self.notice = None;
        self.replan(cx);
    }

    /// A new entry of the form, its start planned again as it is typed.
    fn entry(
        input: ReferenceInput,
        length: Result<Duration, Text>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entry {
        let label = cx.new(|cx| InputState::new(window, cx));
        let start = cx.new(|cx| InputState::new(window, cx).placeholder("0:00"));
        let subscription = cx.subscribe(&start, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.replan(cx);
            }
        });
        Entry {
            input,
            label,
            start,
            length,
            excerpt: Err(Text::ReferenceVideoNoFile),
            board: false,
            _subscription: subscription,
        }
    }

    /// Adds the YouTube address typed to the form, each video once: one of
    /// the addresses Bardo reads, kept as its video and shown rebuilt.
    fn add_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.link.read(cx).value().to_string();
        let Some(form) = &mut self.add else {
            return;
        };
        let added = match YouTubeVideo::parse(&typed) {
            None => Err(Text::ReferenceVideoNotYouTube),
            Some(video) => {
                // Once per style: neither twice on the form nor again
                // beside the style's own.
                let held = self.view.as_ref().is_some_and(|view| {
                    view.videos
                        .iter()
                        .any(|shown| shown.video.link.as_ref() == Some(&video))
                });
                let input = ReferenceInput::Link(video);
                if held || form.entries.iter().any(|entry| entry.input == input) {
                    Err(Text::ReferenceVideoLinkTwice)
                } else {
                    Ok(input)
                }
            }
        };
        match added {
            Ok(input) => {
                let entry = Self::entry(input, Ok(Duration::ZERO), window, cx);
                if let Some(form) = &mut self.add {
                    form.entries.push(entry);
                    form.link_error = None;
                }
                self.link
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.notice = None;
                self.replan(cx);
            }
            Err(text) => {
                form.link_error = Some(text);
                cx.notify();
            }
        }
    }

    fn leave_out(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.add
            && ix < form.entries.len()
        {
            form.entries.remove(ix);
        }
        self.replan(cx);
    }

    /// The form's files as the run takes them, or what to fix first.
    fn drafts(&self, cx: &App) -> Result<Vec<ReferenceVideoDraft>, Text> {
        let form = self.add.as_ref().ok_or(Text::ReferenceVideoNoFile)?;
        if form.entries.is_empty() {
            return Err(Text::ReferenceVideoNoFile);
        }
        form.entries
            .iter()
            .map(|entry| {
                entry.length?;
                let start = excerpt_start(&entry.start.read(cx).value())
                    .ok_or(Text::ReferenceVideoStartInvalid)?;
                Ok(ReferenceVideoDraft {
                    input: entry.input.clone(),
                    label: entry.label.read(cx).value().to_string(),
                    start,
                    confirmed: form.confirmed,
                    board: entry.board,
                })
            })
            .collect()
    }

    /// Adds the form's files and starts learning from them; past the
    /// budget, asks first unless `consent` says the user already agreed.
    /// For a new style, asks the Styles screen to create it first.
    fn add(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.ask = None;
        self.notice = None;
        let drafts = match self.drafts(cx) {
            Ok(drafts) => drafts,
            Err(text) => {
                self.notice = Some(Notice::Error(text));
                cx.notify();
                return;
            }
        };
        let Some(style) = self.style else {
            if self.new_for.is_some() {
                cx.emit(ReferenceEvent::CreateAndLearn {
                    videos: drafts,
                    consent,
                });
            }
            cx.notify();
            return;
        };
        let added = self
            .bardo
            .read(cx)
            .add_reference_videos(style, &drafts, consent);
        match added {
            Ok(_) => {
                self.add = None;
                self.load(cx);
                self.notice = Some(Notice::Done(Text::ReferenceVideoAdded));
            }
            Err(LearningError::OverBudget(estimate)) => self.ask = Some((Run::Add, estimate)),
            Err(error) => self.fail(error),
        }
        cx.notify();
    }

    /// Analyses the videos that have no analysis yet.
    fn analyse(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(style) = self.style else {
            return;
        };
        self.ask = None;
        self.notice = None;
        match self.bardo.read(cx).analyse_reference_videos(style, consent) {
            Ok(_) => {
                self.load(cx);
                self.notice = Some(Notice::Done(Text::ReferenceVideoStarted));
            }
            Err(LearningError::OverBudget(estimate)) => self.ask = Some((Run::Waiting, estimate)),
            Err(error) => self.fail(error),
        }
        cx.notify();
    }

    /// Writes the style again from every analysis it holds (#388).
    fn write_again(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(style) = self.style else {
            return;
        };
        self.ask = None;
        self.notice = None;
        match self.bardo.read(cx).write_style_again(style, consent) {
            Ok(_) => {
                self.load(cx);
                self.notice = Some(Notice::Done(Text::StyleWriteAgainStarted));
            }
            Err(LearningError::OverBudget(estimate)) => self.ask = Some((Run::Again, estimate)),
            Err(error) => self.fail(error),
        }
        cx.notify();
    }

    fn toggle(&mut self, id: ReferenceVideoId, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == Some(id) {
            self.open = None;
        } else {
            let label = self
                .view
                .iter()
                .flat_map(|view| &view.videos)
                .find(|shown| shown.video.id == id)
                .map(|shown| shown.video.label().to_owned())
                .unwrap_or_default();
            self.label
                .update(cx, |input, cx| input.set_value(label, window, cx));
            self.open = Some(id);
        }
        self.notice = None;
        cx.notify();
    }

    fn save_label(&mut self, id: ReferenceVideoId, cx: &mut Context<Self>) {
        let label = self.label.read(cx).value().to_string();
        match self.bardo.read(cx).label_reference_video(id, &label) {
            Ok(_) => {
                self.load(cx);
                self.notice = Some(Notice::Done(Text::ReferenceVideoLabelSaved));
            }
            Err(error) => self.fail(error),
        }
        cx.notify();
    }

    fn remove(&mut self, id: ReferenceVideoId, cx: &mut Context<Self>) {
        match self.bardo.read(cx).remove_reference_video(id) {
            Ok(()) => {
                self.load(cx);
                self.notice = Some(Notice::Done(Text::ReferenceVideoRemoved));
            }
            Err(error) => self.fail(error),
        }
        cx.notify();
    }

    /// `shown` with what the open reference video shows: the screen's
    /// help explains its measures or estimates and its board while they
    /// are in sight (#554).
    pub fn explained(&self, shown: StyleShown) -> StyleShown {
        let open = self
            .view
            .iter()
            .flat_map(|view| &view.videos)
            .find(|shown| self.open == Some(shown.video.id));
        match open {
            Some(open) => {
                let analysed = open.video.analysed.as_ref();
                shown.with_video(
                    open.video.measures.is_some(),
                    analysed.is_some_and(|analysed| analysed.analysis.estimated().is_some()),
                    analysed.is_some(),
                    &open.board,
                )
            }
            None => shown,
        }
    }

    fn muted(text: impl Into<SharedString>, cx: &App) -> AnyElement {
        div()
            .text_body()
            .text_color(cx.theme().muted_foreground)
            .child(text.into())
            .into_any_element()
    }

    fn small(text: impl Into<SharedString>, cx: &App) -> AnyElement {
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(text.into())
            .into_any_element()
    }

    fn clock(bardo: &Bardo, at: Duration) -> String {
        bardo.clock(at.as_secs())
    }

    /// A number of tenths as the user reads decimals, e.g. `12,5`.
    fn tenths(bardo: &Bardo, tenths: i64) -> String {
        let sign = if tenths < 0 { "-" } else { "" };
        let tenths = tenths.unsigned_abs();
        bardo.localized_decimal(&format!("{sign}{}.{}", tenths / 10, tenths % 10))
    }

    fn state_chip(bardo: &Bardo, state: ReferenceVideoState, cx: &App) -> AnyElement {
        let (tone, text) = match state {
            ReferenceVideoState::Analysing => (Tone::Info, Text::ReferenceVideoAnalysing),
            ReferenceVideoState::Analysed => (Tone::Success, Text::ReferenceVideoAnalysed),
            ReferenceVideoState::Failed(_) => (Tone::Danger, Text::ReferenceVideoFailed),
            ReferenceVideoState::NotAnalysed => (Tone::Neutral, Text::ReferenceVideoNotAnalysed),
        };
        kit::chip(tone, tr(bardo, text), cx).into_any_element()
    }

    /// What an analysed video taught: measures, the six observations, its
    /// subject, the moments and the names it met.
    fn render_analysis(&self, shown: &ReferenceVideoView, cx: &App) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let video = &shown.video;
        let mut parts: Vec<AnyElement> = Vec::new();
        if let Some(measures) = &video.measures {
            let mut lines = vec![Self::muted(
                bardo.text_with(
                    Text::ReferenceVideoShots,
                    &[
                        (
                            "rate",
                            &Self::tenths(bardo, measures.shots_per_minute_tenths().into()),
                        ),
                        (
                            "average",
                            &Self::tenths(bardo, (measures.average_shot.as_millis() / 100) as i64),
                        ),
                        (
                            "median",
                            &Self::tenths(bardo, (measures.median_shot.as_millis() / 100) as i64),
                        ),
                    ],
                ),
                cx,
            )];
            lines.push(Self::muted(
                match measures.loudness_tenths {
                    Some(tenths) => bardo.text_with(
                        Text::ReferenceVideoLoudness,
                        &[("lufs", &Self::tenths(bardo, tenths.into()))],
                    ),
                    None => bardo.text(Text::ReferenceVideoNoSound).into_owned(),
                },
                cx,
            ));
            if let Some(share) = video
                .analysed
                .as_ref()
                .and_then(|analysed| analysed.analysis.music_share())
            {
                lines.push(Self::muted(
                    bardo.text_with(
                        Text::ReferenceVideoMusicShare,
                        &[("percent", &share.to_string())],
                    ),
                    cx,
                ));
            }
            parts.push(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex().gap_1().items_center().child(
                            div()
                                .text_body()
                                .font_semibold()
                                .child(tr(bardo, Text::ReferenceVideoMeasuresTitle)),
                        ),
                    )
                    .children(lines)
                    .into_any_element(),
            );
        }
        // A link is not measured: the analysis model's estimates stand in,
        // shown as estimates.
        let estimated = video
            .analysed
            .as_ref()
            .and_then(|analysed| analysed.analysis.estimated());
        if video.measures.is_none()
            && let Some(estimated) = estimated
        {
            let mut lines = vec![Self::muted(
                bardo.text_with(
                    Text::ReferenceVideoEstimatedShots,
                    &[
                        (
                            "rate",
                            &Self::tenths(bardo, estimated.shots_per_minute_tenths.into()),
                        ),
                        (
                            "average",
                            &Self::tenths(bardo, (estimated.average_shot.as_millis() / 100) as i64),
                        ),
                    ],
                ),
                cx,
            )];
            if let Some(share) = video
                .analysed
                .as_ref()
                .and_then(|analysed| analysed.analysis.music_share())
            {
                lines.push(Self::muted(
                    bardo.text_with(
                        Text::ReferenceVideoMusicShare,
                        &[("percent", &share.to_string())],
                    ),
                    cx,
                ));
            }
            parts.push(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex().gap_1().items_center().child(
                            div()
                                .text_body()
                                .font_semibold()
                                .child(tr(bardo, Text::ReferenceVideoEstimatesTitle)),
                        ),
                    )
                    .children(lines)
                    .into_any_element(),
            );
        }
        let board = self.render_board(&shown.board, cx);
        let Some(analysed) = &video.analysed else {
            parts.extend(board);
            return parts;
        };
        let analysis = &analysed.analysis;
        let said = |title: SharedString, text: &str| {
            v_flex()
                .gap(kit::scaled(2.))
                .child(div().text_body().font_semibold().child(title))
                .child(if text.is_empty() {
                    Self::muted(tr(bardo, Text::ReferenceVideoNothingObserved), cx)
                } else {
                    div()
                        .text_body()
                        .child(SharedString::from(text.to_owned()))
                        .into_any_element()
                })
        };
        let mut body = v_flex()
            .gap_3()
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(tr(bardo, Text::ReferenceVideoAnalysisTitle)),
            )
            .child(Self::small(
                bardo.text_with(
                    Text::ReferenceVideoAnalysedAt,
                    &[
                        ("date", &bardo.analysis_time_text(analysed.at)),
                        ("model", &analysed.model),
                    ],
                ),
                cx,
            ));
        if !analysis.subject().is_empty() {
            body = body.child(said(
                tr(bardo, Text::ReferenceVideoSubject),
                analysis.subject(),
            ));
        }
        body = body.children(StyleSection::ALL.into_iter().map(|section| {
            said(
                tr(bardo, Text::StyleSectionName(section)),
                analysis.observation(section),
            )
        }));
        // A moments board (#389) is the moments themselves, each with the
        // address its browser opens on the user's click.
        let links: &[bardo_app::MomentLink] = match &shown.board {
            BoardView::Moments(links) => links,
            _ => &[],
        };
        let moments: Vec<AnyElement> = analysis
            .moments()
            .iter()
            .enumerate()
            .map(|(ix, moment)| {
                let line = div()
                    .flex_1()
                    .min_w_0()
                    .text_body()
                    .child(SharedString::from(bardo.text_with(
                        Text::ReferenceVideoMoment,
                        &[
                            ("at", &Self::clock(bardo, moment.at)),
                            ("shows", &moment.shows),
                        ],
                    )));
                match links.iter().find(|link| link.at == moment.at) {
                    Some(link) => {
                        let address = link.address.clone();
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(line)
                            .child(
                                kit::button(
                                    ("reference-board-watch", ix),
                                    tr(bardo, Text::ReferenceVideoBoardWatch),
                                    kit::Rank::Quiet,
                                )
                                .on_click(move |_, _, cx| cx.open_url(&address)),
                            )
                            .into_any_element()
                    }
                    None => line.into_any_element(),
                }
            })
            .collect();
        let moments_title = div()
            .text_body()
            .font_semibold()
            .child(tr(bardo, Text::ReferenceVideoMomentsTitle));
        body = body.child(v_flex().gap(kit::scaled(2.)).child(moments_title).children(
            if moments.is_empty() {
                vec![Self::muted(tr(bardo, Text::ReferenceVideoMomentsNone), cx)]
            } else {
                moments
            },
        ));
        if !analysis.names().is_empty() {
            body = body.child(
                v_flex()
                    .gap(kit::scaled(2.))
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::ReferenceVideoNames)),
                    )
                    .child(
                        div()
                            .text_body()
                            .child(SharedString::from(analysis.names().join(", "))),
                    )
                    .child(Self::small(tr(bardo, Text::ReferenceVideoNamesHint), cx)),
            );
        }
        parts.push(body.into_any_element());
        parts.extend(board);
        parts
    }

    /// A reference video's frame board (#389): its stills, or what keeps
    /// it from showing. `None` when *Make a board* was not ticked, and for
    /// a link, whose moments board is its moments.
    fn render_board(&self, board: &BoardView, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let content: Vec<AnyElement> = match board {
            BoardView::NotAsked => return None,
            BoardView::Waiting => {
                vec![Self::muted(tr(bardo, Text::ReferenceVideoBoardWaiting), cx)]
            }
            BoardView::NoStills => vec![Self::muted(
                tr(bardo, Text::ReferenceVideoBoardNoStills),
                cx,
            )],
            BoardView::LeftBehind => {
                vec![Self::muted(
                    tr(bardo, Text::ReferenceVideoBoardLeftBehind),
                    cx,
                )]
            }
            BoardView::Frames(stills) => vec![
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .children(stills.iter().map(|still| {
                        v_flex()
                            .gap(kit::scaled(2.))
                            .w(rems(10.))
                            .child(
                                div()
                                    .w_full()
                                    .aspect_ratio(16.0 / 9.0)
                                    .rounded_md()
                                    .overflow_hidden()
                                    .bg(theme.muted)
                                    .child({
                                        // A still gone from the folder, as
                                        // after a backup kept without media.
                                        let missing: SharedString =
                                            tr(bardo, Text::ReferenceVideoBoardStillMissing);
                                        let color = theme.muted_foreground;
                                        img(still.path.clone())
                                            .size_full()
                                            .object_fit(ObjectFit::Contain)
                                            .with_fallback(move || {
                                                div()
                                                    .size_full()
                                                    .p_1()
                                                    .text_caption()
                                                    .text_color(color)
                                                    .child(missing.clone())
                                                    .into_any_element()
                                            })
                                    }),
                            )
                            .child(Self::small(
                                bardo.text_with(
                                    Text::ReferenceVideoBoardStill,
                                    &[("at", &Self::clock(bardo, still.at))],
                                ),
                                cx,
                            ))
                    }))
                    .into_any_element(),
            ],
            // Shown with the moments themselves.
            BoardView::Moments(_) => return None,
        };
        Some(
            v_flex()
                .gap_1()
                .child(
                    h_flex().gap_1().items_center().child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::ReferenceVideoBoardTitle)),
                    ),
                )
                .children(content)
                .into_any_element(),
        )
    }

    fn render_video(
        &self,
        ix: usize,
        shown: &ReferenceVideoView,
        busy: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = shown.video.id;
        let open = self.open == Some(id);
        let on_label = kit::holds_focus(&self.label, window, cx);
        let details = open.then(|| self.render_analysis(shown, cx));
        let bardo = self.bardo.read(cx);
        let video = &shown.video;
        let name: SharedString = if video.label().is_empty() {
            bardo
                .text_with(
                    Text::ReferenceVideoNumbered,
                    &[("n", &shown.number.to_string())],
                )
                .into()
        } else {
            SharedString::from(video.label().to_owned())
        };
        let from = Self::clock(bardo, video.excerpt.start);
        let to = Self::clock(bardo, video.excerpt.start + video.excerpt.length);
        let excerpt = match &video.link {
            // The address rebuilt from the video's id.
            Some(link) => bardo.text_with(
                Text::ReferenceVideoLinkExcerpt,
                &[("address", &link.address()), ("from", &from), ("to", &to)],
            ),
            None => bardo.text_with(
                Text::ReferenceVideoExcerpt,
                &[
                    ("file", &video.file_name),
                    ("from", &from),
                    ("to", &to),
                    ("length", &Self::clock(bardo, video.length)),
                ],
            ),
        };
        let failure = match shown.state {
            ReferenceVideoState::Failed(kind) => {
                // The provider's own words, as they are: why a private
                // video could not be read.
                let reason = video.failure_reason.as_deref().map(|reason| {
                    bardo.text_with(
                        Text::ReferenceVideoFailureReason,
                        &[("reason", &bardo.redactor().redact(reason))],
                    )
                });
                Some(
                    v_flex()
                        .gap_1()
                        .child(
                            kit::notice(
                                Tone::Danger,
                                tr(bardo, Text::JobFailureKindName(kind)),
                                cx,
                            )
                            .text_caption(),
                        )
                        .children(reason.map(|reason| Self::small(reason, cx))),
                )
            }
            _ => None,
        };
        let edit = open.then(|| {
            v_flex()
                .gap_2()
                .child(kit::form_field(
                    FormField::new(
                        tr(bardo, Text::ReferenceVideoLabel),
                        kit::input(&self.label),
                    )
                    .hint(guide::hint(
                        bardo,
                        tr(bardo, Text::ReferenceVideoLabelHint),
                        guide::refs::STYLES_REFERENCE,
                        on_label,
                    )),
                    (ix, 0),
                    Some(&self.scroll),
                    cx,
                ))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            kit::button(
                                ("reference-save-label", ix),
                                tr(bardo, Text::ReferenceVideoSaveLabel),
                                kit::Rank::Secondary,
                            )
                            .disabled(busy)
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.save_label(id, cx),
                            )),
                        )
                        .child(
                            kit::button(
                                ("reference-remove", ix),
                                tr(bardo, Text::ReferenceVideoRemove),
                                kit::Rank::Quiet,
                            )
                            .disabled(busy)
                            .on_click(
                                cx.listener(move |this, _: &ClickEvent, _, cx| this.remove(id, cx)),
                            ),
                        ),
                )
                .child(Self::small(tr(bardo, Text::ReferenceVideoRemoveHint), cx))
        });
        kit::well(cx)
            .p_3()
            .gap_3()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        // Wide enough to read before the state wraps below
                        // it, as it does in a narrow window.
                        v_flex()
                            .flex_1()
                            .min_w(kit::scaled(180.))
                            .gap(kit::scaled(2.))
                            .child(div().text_body().font_semibold().child(name))
                            .child(Self::small(excerpt, cx)),
                    )
                    .child(Self::state_chip(bardo, shown.state, cx))
                    .child(
                        kit::button(
                            ("reference-toggle", ix),
                            tr(
                                bardo,
                                if open {
                                    Text::ReferenceVideoHide
                                } else {
                                    Text::ReferenceVideoShow
                                },
                            ),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| this.toggle(id, window, cx),
                        )),
                    ),
            )
            .children(failure)
            .children(edit)
            .children(details.into_iter().flatten())
            .into_any_element()
    }

    fn render_entry(
        &self,
        ix: usize,
        entry: &Entry,
        limit: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let file: SharedString = match &entry.input {
            ReferenceInput::File(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            // Shown rebuilt from the video's id, never as typed.
            ReferenceInput::Link(video) => video.address(),
        }
        .into();
        let link = matches!(entry.input, ReferenceInput::Link(_));
        let excerpt = match (&entry.length, &entry.excerpt) {
            (Err(error), _) | (Ok(_), Err(error)) => kit::said(Tone::Danger, *error, bardo, cx)
                .text_caption()
                .into_any_element(),
            (Ok(_), Ok(excerpt)) if link => Self::small(
                bardo.text_with(
                    Text::ReferenceVideoLinkPlan,
                    &[
                        ("from", &Self::clock(bardo, excerpt.start)),
                        ("to", &Self::clock(bardo, excerpt.start + excerpt.length)),
                    ],
                ),
                cx,
            ),
            (Ok(length), Ok(excerpt)) => Self::small(
                bardo.text_with(
                    Text::ReferenceVideoPlan,
                    &[
                        ("from", &Self::clock(bardo, excerpt.start)),
                        ("to", &Self::clock(bardo, excerpt.start + excerpt.length)),
                        ("length", &Self::clock(bardo, *length)),
                    ],
                ),
                cx,
            ),
        };
        let usable = entry.length.is_ok();
        kit::well(cx)
            .p_3()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_body()
                            .font_semibold()
                            .child(file),
                    )
                    .child(
                        kit::button(
                            ("reference-leave-out", ix),
                            tr(bardo, Text::ReferenceVideoLeaveOut),
                            kit::Rank::Quiet,
                        )
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.leave_out(ix, cx)),
                        ),
                    ),
            )
            .when(usable, |well| {
                well.child(
                    h_flex()
                        .flex_wrap()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w(kit::scaled(180.))
                                .child(kit::form_field(
                                    FormField::new(
                                        tr(bardo, Text::ReferenceVideoLabel),
                                        kit::input(&entry.label),
                                    ),
                                    (ix, 0),
                                    None,
                                    cx,
                                )),
                        )
                        .child(div().w(kit::scaled(140.)).child(kit::form_field(
                            FormField::new(
                                tr(bardo, Text::ReferenceVideoStart),
                                kit::input(&entry.start),
                            ),
                            (ix, 1),
                            None,
                            cx,
                        ))),
                )
                .child(Self::small(
                    bardo.text_with(
                        Text::counted(
                            limit,
                            Text::ReferenceVideoStartHintOne,
                            Text::ReferenceVideoStartHint,
                        ),
                        &[("minutes", &limit.to_string())],
                    ),
                    cx,
                ))
            })
            .child(excerpt)
            .when(usable, |well| {
                well.child(
                    h_flex().child(
                        kit::checkbox(
                            ("reference-board", ix),
                            tr(bardo, Text::ReferenceVideoMakeBoard),
                            entry.board,
                        )
                        .on_click(cx.listener(
                            move |this, checked: &bool, _, cx| {
                                if let Some(entry) =
                                    this.add.as_mut().and_then(|form| form.entries.get_mut(ix))
                                {
                                    entry.board = *checked;
                                }
                                cx.notify();
                            },
                        )),
                    ),
                )
            })
            .into_any_element()
    }

    fn render_add(
        &self,
        form: &AddForm,
        limit: u32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on_link = kit::holds_focus(&self.link, window, cx);
        let entries: Vec<AnyElement> = form
            .entries
            .iter()
            .enumerate()
            .map(|(ix, entry)| self.render_entry(ix, entry, limit, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let new = self.style.is_none();
        let (price, no_price) = match &form.estimate {
            Some(Ok(estimate)) => (ceiling_price(bardo, estimate, None), None),
            Some(Err(error)) => (None, Some(kit::said(Tone::Danger, *error, bardo, cx))),
            None => (None, None),
        };
        // *Make a board* shows on an entry that can be used.
        let boards = form.entries.iter().any(|entry| entry.length.is_ok());
        let files = form
            .entries
            .iter()
            .any(|entry| matches!(entry.input, ReferenceInput::File(_)));
        let links = form
            .entries
            .iter()
            .any(|entry| matches!(entry.input, ReferenceInput::Link(_)));
        // What keeps the run from starting, said beside its button; only
        // a file asks for the confirmation.
        let block = LearnBlock::of(&LearnForm {
            new_style: new,
            named: !self.name.read(cx).value().trim().is_empty(),
            videos: form.entries.len(),
            usable: form
                .entries
                .iter()
                .all(|entry| entry.length.is_ok() && entry.excerpt.is_ok()),
            priced: matches!(form.estimate, Some(Ok(_))),
            files,
            confirmed: form.confirmed,
            asked: self.ask.is_some(),
        });
        let (heading, hint, action) = if new {
            (
                Text::NewStyleLearnTitle,
                Text::ReferenceVideoNewHint,
                Text::ReferenceVideoCreateAndLearn,
            )
        } else {
            (
                Text::ReferenceVideoAdd,
                Text::ReferenceVideoAddHint,
                Text::ReferenceVideoStartAdd,
            )
        };
        // A new style's form sits in the card of its way in, which
        // already says what it is.
        let frame = if new {
            v_flex().gap_3()
        } else {
            kit::card(cx).p_4().gap_3().child(
                v_flex()
                    .gap_1()
                    .child(kit::section_heading(tr(bardo, heading)))
                    .child(Self::muted(tr(bardo, hint), cx)),
            )
        };
        frame
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::button(
                            "reference-choose-files",
                            tr(bardo, Text::ReferenceVideoChooseFiles),
                            kit::Rank::Secondary,
                        )
                        .disabled(self.pick.is_some())
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.choose_files(window, cx),
                        )),
                    )
                    .when(form.entries.is_empty(), |row| {
                        row.child(
                            div()
                                .min_w_0()
                                .text_body()
                                .text_color(theme.muted_foreground)
                                .child(tr(bardo, Text::ReferenceVideoNoFile)),
                        )
                    }),
            )
            .child(kit::form_field(
                FormField::new(
                    tr(bardo, Text::ReferenceVideoLink),
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w(kit::scaled(220.))
                                .child(kit::input(&self.link)),
                        )
                        .child(
                            kit::button(
                                "reference-add-link",
                                tr(bardo, Text::ReferenceVideoAddLink),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| this.add_link(window, cx),
                            )),
                        ),
                )
                .hint(guide::hint(
                    bardo,
                    tr(bardo, Text::ReferenceVideoLinkHint),
                    guide::refs::STYLES_REFERENCE_LINKS,
                    on_link,
                )),
                (usize::MAX, 0),
                None,
                cx,
            ))
            .children(
                form.link_error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx).text_caption()),
            )
            .children(entries)
            .when(!form.entries.is_empty(), |card| {
                card.child(Self::small(tr(bardo, Text::ReferenceVideoLabelHint), cx))
            })
            // What the mark beside each *Make a board* said, once.
            .when(boards, |card| {
                card.child(
                    v_flex()
                        .items_start()
                        .child(Self::small(
                            tr(bardo, Text::ReferenceVideoMakeBoardHint),
                            cx,
                        ))
                        .child(
                            kit::link("reference-board-more", tr(bardo, Text::GuideMoreInGuide))
                                .on_click(|_, window, cx| {
                                    guide::open_section(guide::refs::STYLES_BOARDS, window, cx)
                                }),
                        ),
                )
            })
            .children(no_price)
            .when(files || !links, |card| {
                // Files go where Settings › Video analysis says (#588).
                let sent = match bardo.video_analysis_provider() {
                    bardo_app::bardo_domain::VideoAnalysisProvider::Google => {
                        Text::ReferenceVideoSent
                    }
                    bardo_app::bardo_domain::VideoAnalysisProvider::OpenAi => {
                        Text::ReferenceVideoSentOpenAi
                    }
                };
                card.child(kit::said(Tone::Info, sent, bardo, cx))
            })
            .when(links, |card| {
                card.child(kit::notice(
                    Tone::Info,
                    tr(bardo, Text::ReferenceVideoLinkSent),
                    cx,
                ))
            })
            .when(files, |card| {
                card.child(
                    kit::checkbox(
                        "reference-confirm",
                        tr(bardo, Text::ReferenceVideoConfirmMany),
                        form.confirmed,
                    )
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        if let Some(form) = &mut this.add {
                            form.confirmed = *checked;
                        }
                        cx.notify();
                    })),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::paid(
                            "reference-start-add",
                            tr(bardo, action),
                            kit::lead_if(!block.is_some(), kit::Lead::Decision),
                            price,
                        )
                        .disabled(block.is_some())
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| this.add(BudgetConsent::Ask, cx),
                        )),
                    )
                    .when(!new, |row| {
                        row.child(
                            kit::button(
                                "reference-cancel-add",
                                tr(bardo, Text::ReferenceVideoCancelAdd),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.add = None;
                                    this.ask = None;
                                    this.pick = None;
                                    cx.notify();
                                },
                            )),
                        )
                    })
                    // A disabled start says what is missing (#461).
                    .children(block.map(|block| {
                        div()
                            .flex_1()
                            .min_w(kit::scaled(160.))
                            .child(Self::small(tr(bardo, block.reason()), cx))
                    })),
            )
            .into_any_element()
    }
}

impl Render for ReferenceSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window = &*window;
        let scroll = self.scroll.clone();
        let view = self.view.clone();
        let busy = view.as_ref().is_some_and(|view| view.busy);
        let videos: Vec<AnyElement> = view
            .iter()
            .flat_map(|view| view.videos.iter().enumerate())
            .map(|(ix, shown)| self.render_video(ix, shown, busy, window, cx))
            .collect();
        let limit = match &view {
            Some(view) => view.limit.minutes(),
            None => self.bardo.read(cx).analysis_limit().minutes(),
        };
        let add_form = match (&self.add, &view) {
            (Some(form), Some(_)) => Some(self.render_add(form, limit, window, cx)),
            (Some(form), None) if self.new_for.is_some() => {
                Some(self.render_add(form, limit, window, cx))
            }
            _ => None,
        };
        let ask = self.ask.as_ref().map(|(run, estimate)| {
            let run = *run;
            budget_question(
                "reference-budget",
                self.bardo.read(cx),
                estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, _, cx| match run {
                    Run::Add | Run::New => this.add(BudgetConsent::Confirmed, cx),
                    Run::Waiting => this.analyse(BudgetConsent::Confirmed, cx),
                    Run::Again => this.write_again(BudgetConsent::Confirmed, cx),
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.ask = None;
                    cx.notify();
                }),
            )
        });
        let bardo = self.bardo.read(cx);
        let notice = self.notice.as_ref().map(|notice| match notice {
            Notice::Done(text) => kit::said(Tone::Success, *text, bardo, cx),
            Notice::Error(text) => kit::said(Tone::Danger, *text, bardo, cx),
        });
        // The tab (or, for a new style, the group of its way in) names
        // what this is: a saved style's list is a group of the style's
        // form, with what it holds as its note.
        let saved = view.is_some();
        let lead = tr(bardo, Text::ReferenceVideosLead);
        let mut card = v_flex().min_w_0().gap_3();
        card = match &view {
            None if self.load_failed => card.child(kit::notice(
                Tone::Danger,
                tr(bardo, Text::StylesNotLoaded),
                cx,
            )),
            None if self.new_for.is_some() => card.children(add_form).children(ask),
            None => card.child(Self::muted(tr(bardo, Text::ReferenceVideoCreateFirst), cx)),
            Some(view) if view.linked => {
                card.child(Self::muted(tr(bardo, Text::ReferenceVideosLinked), cx))
            }
            Some(view) => {
                let waiting = view.waiting.as_ref().filter(|_| !busy).map(|estimate| {
                    v_flex().gap_1().child(
                        h_flex().child(
                            kit::paid(
                                "reference-analyse-waiting",
                                tr(bardo, Text::ReferenceVideoAnalyseWaiting),
                                kit::Rank::Secondary,
                                ceiling_price(bardo, estimate, None),
                            )
                            .disabled(self.ask.is_some())
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| this.analyse(BudgetConsent::Ask, cx),
                            )),
                        ),
                    )
                });
                // Offered once the style has an analysis (#388).
                let rewrite = view.rewrite.as_ref().filter(|_| !busy).map(|estimate| {
                    v_flex().gap_1().child(
                        kit::paid(
                            "style-write-again",
                            tr(bardo, Text::StyleWriteAgain),
                            kit::Rank::Secondary,
                            ceiling_price(bardo, estimate, None),
                        )
                        .disabled(self.ask.is_some())
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.write_again(BudgetConsent::Ask, cx)
                        }))
                        .mark(guide::info(
                            bardo,
                            "style-write-again-info",
                            tr(bardo, Text::StyleWriteAgainHint),
                            guide::refs::STYLES_WRITE_AGAIN,
                        )),
                    )
                });
                let add = self.add.is_none().then(|| {
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex().child(
                                kit::button(
                                    "add-reference-video",
                                    tr(bardo, Text::ReferenceVideoAdd),
                                    kit::lead_if(!(!view.can_add || busy), kit::Lead::Create),
                                )
                                .disabled(!view.can_add || busy)
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.open_add(cx)),
                                ),
                            ),
                        )
                        .children(
                            (!view.can_add)
                                .then(|| Self::small(tr(bardo, Text::ReferenceVideosFull), cx)),
                        )
                });
                card.children(
                    view.videos
                        .is_empty()
                        .then(|| Self::muted(tr(bardo, Text::ReferenceVideosEmpty), cx)),
                )
                .children(videos)
                .children(
                    busy.then(|| {
                        kit::notice(Tone::Info, tr(bardo, Text::ReferenceVideoBusyNote), cx)
                    }),
                )
                .children(waiting)
                .children(rewrite)
                .children(add)
                .children(add_form)
                .children(ask)
            }
        };
        let card = card.children(notice);
        let drawn = if saved {
            kit::form_group(
                FormGroup::unnamed()
                    .note(FieldHint::always(lead))
                    .body(card),
                0,
                1,
                Some(&scroll),
                cx,
            )
        } else {
            card.into_any_element()
        };
        kit::anchor_in(
            TourAnchor::Control(Control::StyleReferenceVideos),
            drawn,
            Some(&scroll),
        )
    }
}

#[cfg(test)]
impl ReferenceSection {
    /// Refuses the address and the name typed.
    pub fn refuse(&mut self) {
        self.add.get_or_insert_default().link_error = Some(Text::ReferenceVideoLinkTwice);
        self.notice = Some(Notice::Error(Text::LearnedStyleNameTaken));
    }

    /// Whether the address and the name still say they were refused.
    pub fn refused(&self) -> (bool, bool) {
        (
            self.add
                .as_ref()
                .is_some_and(|form| form.link_error.is_some()),
            self.notice.is_some(),
        )
    }
}
