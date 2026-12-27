//! Posting a batch (#712): *Schedule…* over the videos made, the calendar
//! with its list, and the one review of every post. What goes, when, and
//! what holds a post back lives in `bardo_app`.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use bardo_app::bardo_domain::{
    CalendarProblem, JobState, MOST_POSTS_A_DAY, Network, Placement, PostingOrder, SourceVideoId,
    Stage, VideoProjectId,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, Destination, ExportError, GuidePlace, MadePost, NetworkLimit,
    PlannedHighlight, PostBlock, PostReview, PostTextsBatch, PostingChecks, PostingChoices,
    PostingDraft, PostingFound, PostingOffer, PostingReview, PostingTally, SettingsTab,
    SpendEstimate, Text, TourAnchor, UploadBlock, UploadReviewError, UploadState, planned_posts,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    Disableable as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, SharedString, Subscription, Task, Window, div,
};

use super::HighlightsScreen;
use super::transcript::SourceTab;
use crate::batches::BatchesMoved;
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::metrics::{upload_label, upload_tone};
use crate::overview::OpenVideo;
use crate::parts::{Form, FormField, FormGroup, FormHeading};
use crate::projects::{credits_line, open_notes, synthetic_reasons};
use crate::shell::tr;
use crate::spend::{budget_question, check_price, check_refusal, review_cost, usual_price};

/// How wide a field for a time of day is, and one for a date.
const TIME_FIELD: f32 = 116.;
const DATE_FIELD: f32 = 120.;
/// How long posts are read or started for before the window has a turn, and
/// how long that turn is.
const STRETCH: Duration = Duration::from_millis(40);
const BREATH: Duration = Duration::from_millis(4);

/// Where the user is, from the calendar to the last post.
enum Step {
    /// Laying it out.
    List,
    /// The files and the limits are being read.
    Checking,
    Review(Box<PostingReview>),
}

/// What came of a batch the user confirmed.
struct Went {
    /// Those that started; how each stands is read as it is said.
    posts: Vec<(VideoProjectId, Network)>,
    /// How many the review left out.
    left_out: usize,
    refused: Vec<SharedString>,
}

/// The highlight whose day and time are being typed.
struct Changing {
    video: VideoProjectId,
    problem: Option<Text>,
}

pub(super) struct Posting {
    source: Option<SourceVideoId>,
    /// What there is to post: `None` under *No project*.
    offer: Option<PostingOffer>,
    /// Why what there is to post could not be read.
    unread: Option<Text>,
    /// Where the posts of each video made are.
    made: HashMap<VideoProjectId, Vec<MadePost>>,
    draft: Option<PostingDraft>,
    planned: Result<Vec<PlannedHighlight>, CalendarProblem>,
    /// How the post texts of the videos listed stand with their AI review
    /// (#796); read while the list is on show.
    texts: Option<PostTextsBatch>,
    /// The videos `texts` is of.
    texts_of: Vec<VideoProjectId>,
    /// Reviewing them waits for the user's word on its cost.
    texts_ask: Option<SpendEstimate>,
    /// Why that did not start, said under its button.
    texts_refused: Option<Text>,
    step: Step,
    choices: PostingChoices,
    /// The posts of the review shown whole.
    shown: HashSet<(VideoProjectId, Network)>,
    asks: bool,
    reveal_ask: Rc<Cell<bool>>,
    first_day: Entity<InputState>,
    times: Vec<Entity<InputState>>,
    changing: Option<Changing>,
    new_day: Entity<InputState>,
    new_time: Entity<InputState>,
    /// The fields show something else than the draft.
    stale: bool,
    /// What came of the last batch of each source, until the user saw it
    /// and left, or confirmed another.
    went: HashMap<SourceVideoId, Went>,
    /// Reading for the review; dropped when the user leaves it.
    checks: Option<Task<()>>,
    /// The posts being started, whatever the screen shows: which one, of
    /// how many, and of which source.
    starting: Option<(usize, usize, SourceVideoId)>,
    _changes: Vec<Subscription>,
}

impl Posting {
    pub(super) fn new(window: &mut Window, cx: &mut Context<HighlightsScreen>) -> Self {
        let mut input = || cx.new(|cx| InputState::new(window, cx));
        let (first_day, new_day, new_time) = (input(), input(), input());
        let times: Vec<_> = (0..MOST_POSTS_A_DAY).map(|_| input()).collect();
        let mut changes = vec![cx.subscribe(&first_day, |this, field, event, cx| {
            if let InputEvent::Change = event {
                let typed = field.read(cx).value().to_string();
                this.change_posting(|draft| draft.first_day = typed, cx);
            }
        })];
        for (ix, field) in times.iter().enumerate() {
            changes.push(cx.subscribe(field, move |this, field, event, cx| {
                if let InputEvent::Change = event {
                    let typed = field.read(cx).value().to_string();
                    this.change_posting(
                        |draft| {
                            if let Some(time) = draft.times.get_mut(ix) {
                                *time = typed;
                            }
                        },
                        cx,
                    );
                }
            }));
        }
        for field in [&new_day, &new_time] {
            changes.push(cx.subscribe(field, |this, _, event, cx| match event {
                InputEvent::PressEnter { .. } => this.apply_time(cx),
                InputEvent::Change => {
                    if let Some(changing) = this.posting.changing.as_mut()
                        && changing.problem.take().is_some()
                    {
                        cx.notify();
                    }
                }
                _ => {}
            }));
        }
        Self {
            source: None,
            offer: None,
            unread: None,
            made: HashMap::new(),
            draft: None,
            planned: Ok(Vec::new()),
            texts: None,
            texts_of: Vec::new(),
            texts_ask: None,
            texts_refused: None,
            step: Step::List,
            choices: PostingChoices::default(),
            shown: HashSet::new(),
            asks: false,
            reveal_ask: Rc::default(),
            first_day,
            times,
            changing: None,
            new_day,
            new_time,
            stale: false,
            went: HashMap::new(),
            checks: None,
            starting: None,
            _changes: changes,
        }
    }

    fn is_open(&self) -> bool {
        self.draft.is_some()
    }

    fn is_starting(&self) -> bool {
        self.starting.is_some()
    }

    /// The posts left out before anything is read: none of the accounts
    /// picked goes.
    fn posts(&self) -> usize {
        self.planned
            .as_ref()
            .map_or(0, |planned| planned.iter().map(|p| p.networks.len()).sum())
    }
}

impl HighlightsScreen {
    /// Another source is open, or none. Posts being started go on.
    pub(super) fn show_posting(&mut self, source: Option<SourceVideoId>) {
        let posting = &mut self.posting;
        if let Some(left) = posting.source.filter(|left| source != Some(*left)) {
            posting.went.remove(&left);
        }
        posting.source = source;
        posting.offer = None;
        posting.unread = None;
        posting.made.clear();
        self.leave_posting();
    }

    fn leave_posting(&mut self) {
        let posting = &mut self.posting;
        posting.draft = None;
        posting.step = Step::List;
        posting.checks = None;
        posting.changing = None;
        posting.shown.clear();
        posting.asks = false;
        posting.texts = None;
        posting.texts_of.clear();
        posting.texts_ask = None;
        posting.texts_refused = None;
        posting.choices = PostingChoices::default();
    }

    /// Asks again for what there is to post, and where the posts are.
    pub(super) fn load_posting(&mut self, videos: &[VideoProjectId], cx: &mut Context<Self>) {
        let Some(source) = self.posting.source else {
            return;
        };
        let bardo = self.bardo.read(cx);
        match bardo.posting_offer(source) {
            Ok(offer) => {
                self.posting.offer = offer;
                self.posting.unread = None;
            }
            Err(error) => {
                tracing::warn!("what there is to post was not read: {error}");
                self.posting.unread = Some(error.message());
            }
        }
        match bardo.made_posts(videos) {
            Ok(made) => self.posting.made = made,
            Err(error) => tracing::warn!("the posts of a source were not read: {error}"),
        }
        // The review keeps what the user is reading: each post is read
        // again as it starts.
        if let (Some(draft), Some(offer), Step::List) = (
            self.posting.draft.as_mut(),
            self.posting.offer.as_ref(),
            &self.posting.step,
        ) {
            draft.refresh(offer.clone());
            self.plan_posting(cx);
            self.read_texts(true, cx);
        }
    }

    fn plan_posting(&mut self, cx: &App) {
        if let Some(draft) = &self.posting.draft {
            self.posting.planned = self.bardo.read(cx).planned_highlights(draft);
        }
        self.read_texts(false, cx);
    }

    /// Reads how the post texts of the videos listed stand with their AI
    /// review (#796): when the list has others, or `again`.
    pub(super) fn read_texts(&mut self, again: bool, cx: &App) {
        let posting = &mut self.posting;
        let (true, Step::List, Ok(planned)) =
            (posting.draft.is_some(), &posting.step, &posting.planned)
        else {
            return;
        };
        let mut videos: Vec<_> = planned.iter().map(|highlight| highlight.project).collect();
        // The order is that of the calendar, which may change as it is typed.
        videos.sort_by_key(|video| video.to_string());
        if videos != posting.texts_of {
            // A price asked about was that of other videos.
            posting.texts_ask = None;
            posting.texts_refused = None;
        } else if !again {
            return;
        }
        posting.texts = match self.bardo.read(cx).post_texts_batch(&videos) {
            Ok(texts) => Some(texts),
            Err(error) => {
                tracing::warn!("how the post texts stand was not read: {error}");
                None
            }
        };
        posting.texts_of = videos;
    }

    fn check_texts(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let videos = self.posting.texts_of.clone();
        let started = self
            .bardo
            .read(cx)
            .review_post_texts_batch(&videos, consent);
        self.posting.texts_ask = None;
        self.posting.texts_refused = None;
        match started {
            Ok(_) => {}
            Err(ExportError::OverBudget(estimate)) => self.posting.texts_ask = Some(estimate),
            Err(error) => {
                tracing::info!("the post texts are not reviewed: {error}");
                self.posting.texts_refused = Some(error.message());
            }
        }
        self.read_texts(true, cx);
        cx.notify();
    }

    fn change_posting(&mut self, change: impl FnOnce(&mut PostingDraft), cx: &mut Context<Self>) {
        // What is being read for the review stays as it was asked.
        if !matches!(self.posting.step, Step::List) {
            return;
        }
        let Some(draft) = self.posting.draft.as_mut() else {
            return;
        };
        let before = draft.clone();
        change(draft);
        if *draft == before {
            return;
        }
        self.plan_posting(cx);
        cx.notify();
    }

    fn open_posting(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self.posting.offer.clone() else {
            return;
        };
        self.keep_words(cx);
        self.finding.stop_asking();
        self.close_batch(cx);
        // Posting takes the whole tab, the player's foot included.
        self.leave_results();
        self.stop_playing(cx);
        self.leave_posting();
        self.posting.draft = Some(self.bardo.read(cx).posting_draft(offer));
        self.posting.stale = true;
        self.plan_posting(cx);
        self.form_scroll.set_offset(Default::default());
        cx.notify();
    }

    pub(super) fn close_posting(&mut self, cx: &mut Context<Self>) {
        if self.posting.is_open() {
            self.leave_posting();
            self.form_scroll.set_offset(Default::default());
            cx.notify();
        }
    }

    /// The fields show the draft: after it opened, or its number of posts
    /// a day changed.
    fn fill_posting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.posting.stale) {
            return;
        }
        let Some(draft) = &self.posting.draft else {
            return;
        };
        let mut texts = vec![(self.posting.first_day.clone(), draft.first_day.clone())];
        texts.extend(
            self.posting
                .times
                .iter()
                .cloned()
                .zip(draft.times.iter().cloned()),
        );
        for (field, text) in texts {
            field.update(cx, |field, cx| field.set_value(text, window, cx));
        }
    }

    // One highlight.

    fn change_time(
        &mut self,
        highlight: &PlannedHighlight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if (self.posting.changing.as_ref())
            .is_some_and(|changing| changing.video == highlight.project)
        {
            self.posting.changing = None;
            cx.notify();
            return;
        }
        // The box of another one may hold a time not applied yet.
        if self.posting.changing.is_some() {
            self.apply_time(cx);
            if self.posting.changing.is_some() {
                return;
            }
        }
        let (day, time) = self.bardo.read(cx).publish_time_fields(highlight.at);
        self.posting
            .new_day
            .update(cx, |field, cx| field.set_value(day, window, cx));
        self.posting
            .new_time
            .update(cx, |field, cx| field.set_value(time, window, cx));
        self.posting.changing = Some(Changing {
            video: highlight.project,
            problem: None,
        });
        cx.notify();
    }

    fn apply_time(&mut self, cx: &mut Context<Self>) {
        let Some(video) = self.posting.changing.as_ref().map(|c| c.video) else {
            return;
        };
        let day = self.posting.new_day.read(cx).value();
        let time = self.posting.new_time.read(cx).value();
        // Nothing was typed over the calendar's: it stays the calendar's.
        let same = self.posting.planned.as_ref().is_ok_and(|planned| {
            planned.iter().any(|highlight| {
                highlight.project == video
                    && (!highlight.is_timed()
                        || self.bardo.read(cx).publish_time_fields(highlight.at)
                            == (day.to_string(), time.to_string()))
            })
        });
        if same {
            self.posting.changing = None;
            cx.notify();
            return;
        }
        match self.bardo.read(cx).coming_time(&day, &time) {
            Ok(at) => {
                self.posting.changing = None;
                self.change_posting(|draft| draft.set_time(video, at), cx);
            }
            Err(problem) => {
                if let Some(changing) = self.posting.changing.as_mut() {
                    changing.problem = Some(Text::ScheduleProblem(problem));
                }
            }
        }
        cx.notify();
    }

    // The review.

    /// Reads every post for the review: what takes time on another thread,
    /// then one post at a time, so the window goes on drawing.
    fn review_posting(&mut self, cx: &mut Context<Self>) {
        // A time typed and not applied is the one meant: it is taken, or
        // the review waits for it to be put right.
        if self.posting.changing.is_some() {
            self.apply_time(cx);
            if self.posting.changing.is_some() {
                return;
            }
        }
        // The list may have stood open past some of its times.
        self.plan_posting(cx);
        let Ok(planned) = &self.posting.planned else {
            return;
        };
        let posts = planned_posts(planned);
        self.posting.step = Step::Checking;
        self.posting.checks = Some(cx.spawn(async move |this, cx| {
            let mut checks = PostingChecks::default();
            let mut videos = posts.chunk_by(|a, b| a.project == b.project).peekable();
            while videos.peek().is_some() {
                let read = this.update(cx, |this, cx| {
                    let bardo = this.bardo.read(cx);
                    let began = Instant::now();
                    while began.elapsed() < STRETCH
                        && let Some(video) = videos.next()
                    {
                        checks.join(bardo.posting_checks(video));
                    }
                });
                if read.is_err() {
                    return;
                }
                cx.background_executor().timer(BREATH).await;
            }
            let found = cx
                .background_executor()
                .spawn(async move { checks.run() })
                .await;
            let kept = this.update(cx, |this, cx| {
                this.bardo.read(cx).posting_checked(&found);
            });
            if kept.is_err() {
                return;
            }
            let mut reviews = Vec::with_capacity(posts.len());
            let mut videos = posts.chunk_by(|a, b| a.project == b.project).peekable();
            while videos.peek().is_some() {
                let read = this.update(cx, |this, cx| {
                    let bardo = this.bardo.read(cx);
                    let began = Instant::now();
                    while began.elapsed() < STRETCH
                        && let Some(video) = videos.next()
                    {
                        reviews.extend(bardo.review_posts(video.to_vec()));
                    }
                });
                if read.is_err() {
                    return;
                }
                cx.background_executor().timer(BREATH).await;
            }
            let _ = this.update(cx, |this, cx| this.reviewed(reviews, &found, cx));
        }));
        cx.notify();
    }

    fn reviewed(&mut self, posts: Vec<PostReview>, found: &PostingFound, cx: &mut Context<Self>) {
        self.posting.step = match self.bardo.read(cx).posting_review(posts, found) {
            Ok(review) => Step::Review(Box::new(review)),
            Err(error) => {
                tracing::warn!("a batch of posts was not reviewed: {error}");
                self.finding.say(error.message());
                Step::List
            }
        };
        self.form_scroll.set_offset(Default::default());
        cx.notify();
    }

    fn back_to_posting_list(&mut self, cx: &mut Context<Self>) {
        self.posting.step = Step::List;
        self.posting.checks = None;
        self.posting.asks = false;
        self.posting.shown.clear();
        self.load_batch(cx);
        self.form_scroll.set_offset(Default::default());
        cx.notify();
    }

    /// The one confirmation: starts every post under *What goes*, one at a
    /// time. One that is refused is named and the rest go on.
    fn confirm_posting(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(source) = self.posting.source else {
            return;
        };
        let Step::Review(review) = &self.posting.step else {
            return;
        };
        if self.posting.is_starting() || review.posts.is_empty() {
            return;
        }
        if review.asks() && consent != BudgetConsent::Confirmed {
            self.posting.asks = true;
            self.posting.reveal_ask.set(true);
            cx.notify();
            return;
        }
        let choices = PostingChoices {
            budget: consent,
            ..self.posting.choices
        };
        let posts = review.posts.clone();
        let left_out = review.left_out.len();
        let count = posts.len();
        self.leave_posting();
        self.posting.went.remove(&source);
        self.posting.starting = Some((0, count, source));
        self.form_scroll.set_offset(Default::default());
        // Not kept by the form: leaving the screen does not cut it short.
        cx.spawn(async move |this, cx| {
            let mut went = Vec::new();
            let mut refused = Vec::new();
            let mut left = posts.iter().enumerate().peekable();
            while let Some((ix, _)) = left.peek() {
                let ix = *ix;
                let started = this.update(cx, |this, cx| {
                    this.posting.starting = Some((ix + 1, count, source));
                    cx.notify();
                    let bardo = this.bardo.read(cx);
                    let began = Instant::now();
                    while began.elapsed() < STRETCH
                        && let Some((_, post)) = left.next()
                    {
                        match bardo.start_post(post, choices) {
                            Ok(_) => went.push((post.post.project, post.post.network)),
                            Err(error) => refused.push(refusal(bardo, post, &error)),
                        }
                    }
                });
                if started.is_err() {
                    return;
                }
                cx.background_executor().timer(BREATH).await;
            }
            let _ = this.update(cx, |this, cx| {
                this.posting.starting = None;
                // Another source may be open by now: this one keeps it.
                this.posting.went.insert(
                    source,
                    Went {
                        posts: went,
                        left_out,
                        refused,
                    },
                );
                cx.emit(BatchesMoved);
                this.load_batch(cx);
            });
        })
        .detach();
        cx.notify();
    }

    // Drawing.

    /// *Schedule…*, or why it is not there. Nothing while no video is
    /// finished.
    pub(super) fn posting_way(&self, leads: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.posting.is_starting() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let note = |text: Text| kit::field_note(tr(bardo, text), cx).into_any_element();
        if let Some(why) = self.posting.unread {
            return Some(kit::field_error(tr(bardo, why), cx).into_any_element());
        }
        let Some(offer) = &self.posting.offer else {
            return Some(note(Text::PostingNoProject));
        };
        if offer.accounts.is_empty() {
            return Some(
                v_flex()
                    .gap_1()
                    .items_start()
                    .child(note(Text::PostingNoAccounts))
                    .child(open_accounts("posting-accounts", bardo))
                    .into_any_element(),
            );
        }
        if offer.videos.is_empty() {
            return (offer.posted > 0 && offer.not_ready == 0).then(|| note(Text::PostingAllWent));
        }
        let button = kit::button(
            "schedule-posts",
            tr(bardo, Text::PostingButton),
            kit::lead_if(leads, kit::Lead::NextStep),
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_posting(cx)));
        Some(kit::anchor(TourAnchor::Control(Control::SourcePosting), button).into_any_element())
    }

    /// How the posts just confirmed are going, over the videos made.
    pub(super) fn posting_said(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        if let Some((number, count, _)) = self.posting.starting {
            let says = bardo.text_with(
                Text::PostingWorking,
                &[
                    ("number", &number.to_string()),
                    ("count", &count.to_string()),
                ],
            );
            return Some(working(says.into()).into_any_element());
        }
        let made = &self.posting.made;
        let zone = (made.values().flatten())
            .any(|post| post.state.as_ref().and_then(time_of).is_some())
            .then(|| times_zone(bardo, cx));
        let went = (self.posting.source).and_then(|source| self.posting.went.get(&source));
        if went.is_none() && zone.is_none() {
            return None;
        }
        let said = went.map(|went| {
            let states = went.posts.iter().filter_map(|(video, network)| {
                let posts = made.get(video)?;
                let post = posts.iter().find(|post| post.network == *network)?;
                post.state.as_ref()
            });
            let tally = PostingTally::of(states);
            if went.posts.is_empty() && went.refused.is_empty() {
                return kit::notice(Tone::Neutral, tr(bardo, Text::PostingNoneWent), cx);
            }
            let tone = match tally {
                PostingTally { needs_you: 1.., .. } => Tone::Warning,
                PostingTally { coming: 1.., .. } => Tone::Info,
                _ => Tone::Success,
            };
            let says = bardo.posting_tally_text(tally, went.left_out);
            v_flex()
                .gap_2()
                .children((!says.is_empty()).then(|| kit::notice(tone, says, cx)))
                .children(
                    went.refused
                        .iter()
                        .map(|why| kit::notice(Tone::Warning, why.clone(), cx)),
                )
        });
        Some(
            v_flex()
                .gap_2()
                .children(said)
                .children(zone)
                .into_any_element(),
        )
    }

    /// Where the posts of a video made are, a line for each network.
    pub(super) fn made_posts(&self, video: VideoProjectId, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let posts = self
            .posting
            .made
            .get(&video)
            .filter(|posts| !posts.is_empty())?;
        let lines = posts.iter().map(|post| {
            let network = bardo.text(Text::NetworkName(post.network));
            let state = match &post.state {
                Some(state) => upload_label(bardo, state),
                None => tr(bardo, Text::PostingLinked),
            };
            let when = post.state.as_ref().and_then(time_of);
            let says = match when {
                Some(at) => bardo.text_with(
                    Text::PostingWhenOn,
                    &[
                        ("network", &network),
                        ("state", &state),
                        ("when", &bardo.short_time_text(at)),
                    ],
                ),
                None => bardo.text_with(
                    Text::PostingOnNetwork,
                    &[("network", &network), ("state", &state)],
                ),
            };
            let tone = post.state.as_ref().map_or(Tone::Success, upload_tone);
            let why = match &post.state {
                Some(UploadState::Failed { failure, .. }) => {
                    Some(bardo.upload_failure_text(failure, post.network))
                }
                _ => None,
            };
            h_flex()
                .gap_1()
                .items_start()
                .child(
                    Icon::new(tone.icon())
                        .flex_none()
                        .mt(kit::scaled(2.))
                        .size(kit::scaled(12.))
                        .text_color(tone.ink(cx)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(match tone {
                            Tone::Danger => kit::field_error(says, cx),
                            _ => kit::field_note(says, cx),
                        })
                        .children(why.map(|why| kit::field_note(why, cx))),
                )
        });
        Some(v_flex().gap_1().children(lines).into_any_element())
    }

    /// The calendar and its list, or the review, in the tab's place while
    /// it is open.
    pub(super) fn posting_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Form, Vec<AnyElement>)> {
        if !self.posting.is_open() || self.tab != SourceTab::Highlights {
            return None;
        }
        self.fill_posting(window, cx);
        Some(match &self.posting.step {
            Step::List | Step::Checking => (self.calendar_form(cx), self.posting_list(cx)),
            Step::Review(review) => (self.review_form(review, cx), self.review_body(review, cx)),
        })
    }

    fn calendar_form(&self, cx: &mut Context<Self>) -> Form {
        let bardo = self.bardo.read(cx);
        let draft = self.posting.draft.as_ref().expect("open");
        let checking = matches!(self.posting.step, Step::Checking);
        let accounts = v_flex()
            .gap_1()
            .children(draft.offer.accounts.iter().map(|account| {
                let network = account.network;
                let name = bardo.text(Text::NetworkName(network));
                let handle = account.handle.trim_start_matches('@');
                let tick = kit::checkbox(
                    ("posting-account", network as usize),
                    name.into_owned(),
                    draft.posts_to(network),
                )
                .disabled(account.block.is_some() || checking)
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    let on = *on;
                    this.change_posting(|draft| draft.set_account(network, on), cx);
                }));
                let why = account.block.map(|block| {
                    v_flex()
                        .items_start()
                        .child(kit::field_note(tr(bardo, Text::PostingBlock(block)), cx))
                        .child(if block == PostBlock::Privacy {
                            open_privacy(bardo).into_any_element()
                        } else {
                            open_accounts(("posting-connect", network as usize), bardo)
                        })
                });
                v_flex()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_x_2()
                            .items_center()
                            .child(tick)
                            .child(kit::field_note(format!("@{handle}"), cx)),
                    )
                    .children(why)
            }));
        let timed = draft.is_timed();
        let problem = self.posting.planned.as_ref().err().copied();
        let says = |problem: CalendarProblem| {
            Some(SharedString::from(bardo.calendar_problem_text(problem)))
        };
        let a_day = kit::segmented(
            "posting-a-day",
            (1..=MOST_POSTS_A_DAY).map(|count| SharedString::from(count.to_string())),
            draft.times.len().checked_sub(1),
            cx.listener(|this, picked: &usize, _, cx| {
                let times = this.bardo.read(cx).posting_times(*picked + 1);
                this.posting.stale = true;
                this.change_posting(|draft| draft.times = times, cx);
            }),
            cx,
        );
        let times = h_flex().flex_wrap().gap_2().children(
            self.posting.times[..draft.times.len().min(MOST_POSTS_A_DAY)]
                .iter()
                .map(|field| {
                    div()
                        .w(kit::scaled(TIME_FIELD))
                        .child(kit::input(field).disabled(checking))
                }),
        );
        let zone = bardo.text_with(Text::PostingTimesZone, &[("zone", &bardo.time_zone_text())]);
        let order = kit::segmented(
            "posting-order",
            PostingOrder::ALL.map(|order| tr(bardo, Text::PostingOrderName(order))),
            PostingOrder::ALL
                .into_iter()
                .position(|order| order == draft.order),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(order) = PostingOrder::ALL.get(*picked).copied() {
                    this.change_posting(|draft| draft.order = order, cx);
                }
            }),
            cx,
        );
        let mut group = FormGroup::unnamed()
            .field(FormField::new(tr(bardo, Text::PostingAccounts), accounts).wide());
        if timed {
            group = group
                .field(FormField::new(tr(bardo, Text::PostingADay), a_day))
                .field(
                    FormField::new(
                        tr(bardo, Text::PostingFirstDay),
                        div()
                            .w(kit::scaled(DATE_FIELD))
                            .child(kit::input(&self.posting.first_day).disabled(checking)),
                    )
                    .error(
                        problem
                            .filter(|p| matches!(p, CalendarProblem::FirstDay(_)))
                            .and_then(says),
                    ),
                )
                .field(
                    FormField::new(tr(bardo, Text::PostingTimes), times)
                        .error(
                            problem
                                .filter(|p| !matches!(p, CalendarProblem::FirstDay(_)))
                                .and_then(says),
                        )
                        .after([kit::field_note(zone, cx)])
                        .wide(),
                );
        }
        group = group.field(FormField::new(tr(bardo, Text::PostingOrderLabel), order));
        if draft.posts_to(Network::TikTok) {
            group = group.body(kit::field_note(tr(bardo, Text::PostingDraftsOnly), cx));
        }
        let mut heading = FormHeading::new(tr(bardo, Text::PostingTitle));
        heading.marks.push(
            guide::info(
                bardo,
                "posting-info",
                tr(bardo, Text::PostingHint),
                guide::refs::HIGHLIGHTS_POSTING,
            )
            .into_any_element(),
        );
        Form {
            heading: Some(heading),
            notices: Vec::new(),
            groups: vec![group.anchor(TourAnchor::Control(Control::SourcePosting))],
        }
    }

    /// The highlights under the days they go on, and the way to the review.
    fn posting_list(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let draft = self.posting.draft.as_ref().expect("open");
        let checking = matches!(self.posting.step, Step::Checking);
        let rows: Vec<AnyElement> = (self.posting.planned.iter().flatten().enumerate())
            .map(|(ix, highlight)| self.posting_row(ix, highlight, draft, checking, cx))
            .collect();
        let texts_check = self.texts_check(cx);
        let bardo = self.bardo.read(cx);
        let mut list = v_flex().gap_2();
        let mut posts = 0;
        let mut count = 0;
        if let Ok(planned) = &self.posting.planned {
            count = planned.len();
            posts = self.posting.posts();
            let mut day: Option<String> = None;
            for (highlight, row) in planned.iter().zip(rows) {
                let this_day = bardo.day_text(highlight.at);
                if draft.is_timed() && day.as_ref() != Some(&this_day) {
                    list = list.child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .child(SharedString::from(this_day.clone())),
                    );
                    day = Some(this_day);
                }
                list = list.child(row);
            }
        }
        let total = bardo.text_with(
            if count == 1 {
                Text::PostingListOne
            } else {
                Text::PostingListMany
            },
            &[("count", &count.to_string()), ("posts", &posts.to_string())],
        );
        let counted = |text: Text, count: usize| {
            (count > 0).then(|| {
                kit::field_note(bardo.text_with(text, &[("count", &count.to_string())]), cx)
            })
        };
        let removed = counted(Text::PostingRemoved, draft.removed()).map(|note| {
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(note.flex_none())
                .child(
                    kit::link("posting-restore", tr(bardo, Text::PostingRestore)).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.change_posting(PostingDraft::restore, cx)
                        }),
                    ),
                )
        });
        let ready = posts > 0 && !checking;
        let review = kit::button(
            "review-posts",
            tr(bardo, Text::PostingReview),
            kit::lead_if(ready, kit::Lead::Decision),
        )
        .disabled(!ready)
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.review_posting(cx)));
        let close = kit::button(
            "close-posting",
            tr(bardo, Text::SourceCancel),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_posting(cx)));
        vec![
            v_flex()
                .gap_3()
                .child(list)
                .child(
                    v_flex()
                        .gap_1()
                        .child(kit::field_note(total, cx))
                        .children(removed)
                        .children(counted(Text::PostingNotReady, draft.offer.not_ready))
                        .children(counted(Text::PostingWent, draft.offer.posted)),
                )
                .children(texts_check)
                .children(checking.then(|| working(tr(bardo, Text::PostingChecking))))
                .child(h_flex().flex_wrap().gap_2().child(review).child(close))
                .into_any_element(),
        ]
    }

    /// The AI review of the texts of every video listed, in one job: what
    /// it costs, how it goes, and that nothing here waits for it. Nothing
    /// while none has texts.
    fn texts_check(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let texts = self.posting.texts.as_ref()?;
        let bardo = self.bardo.read(cx);
        if texts
            .job
            .as_ref()
            .is_some_and(|job| job.state().is_active())
        {
            return Some(working(tr(bardo, Text::PostReviewRunning)).into_any_element());
        }
        let count = texts.to_review.len();
        if count == 0 {
            return (!texts.open.is_empty()).then(|| {
                kit::field_note(tr(bardo, Text::PostReviewBatchCurrent), cx).into_any_element()
            });
        }
        let stopped = texts
            .job
            .as_ref()
            .filter(|job| job.state() == JobState::Failed)
            .and_then(|job| job.failure())
            .map(|failure| {
                v_flex()
                    .gap_1()
                    .child(kit::notice(
                        Tone::Danger,
                        tr(bardo, Text::PostReviewBatchStopped),
                        cx,
                    ))
                    .child(kit::failure(
                        "posting-texts-failure",
                        tr(bardo, Text::JobFailureKindName(failure.kind)),
                        tr(bardo, Text::Details),
                        failure.detail.clone(),
                    ))
            });
        let label = if count == 1 {
            Text::PostReviewBatchOne
        } else {
            Text::PostReviewBatch
        };
        let checkers = Some(texts.checkers.join(", ")).filter(|names| !names.is_empty());
        let button = kit::paid(
            "check-posting-texts",
            SharedString::from(bardo.text_with(label, &[("n", &count.to_string())])),
            kit::Rank::Secondary,
            check_price(bardo, &texts.estimate, checkers),
        )
        .on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| this.check_texts(BudgetConsent::Ask, cx)),
        );
        let ask = self.posting.texts_ask.as_ref().map(|estimate| {
            budget_question(
                "posting-texts-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.check_texts(BudgetConsent::Confirmed, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.posting.texts_ask = None;
                    cx.notify();
                }),
            )
        });
        Some(
            v_flex()
                .gap_1()
                .children(stopped)
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(button)
                        .child(guide::info(
                            bardo,
                            "posting-texts-info",
                            tr(bardo, Text::PostReviewInfo),
                            guide::refs::AI_REVIEWS_POST_TEXTS,
                        )),
                )
                .child(kit::field_note(tr(bardo, Text::PostReviewBatchReads), cx))
                .children(
                    self.posting
                        .texts_refused
                        .map(|why| check_refusal(bardo, why, cx)),
                )
                .children(ask)
                .into_any_element(),
        )
    }

    /// The notes open on one video's texts, a way to its Publish stage.
    fn texts_notes(&self, video: VideoProjectId, cx: &Context<Self>) -> Option<AnyElement> {
        let open = *self.posting.texts.as_ref()?.open.get(&video)?;
        let bardo = self.bardo.read(cx);
        let said = match open {
            0 => return None,
            1 => tr(bardo, Text::PostReviewBatchOpenOne),
            n => bardo
                .text_with(Text::PostReviewBatchOpen, &[("n", &n.to_string())])
                .into(),
        };
        Some(
            kit::link(SharedString::from(format!("texts-notes-{video}")), said)
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(OpenVideo {
                        video,
                        stage: Some(Stage::Publish),
                    })
                }))
                .into_any_element(),
        )
    }

    fn posting_row(
        &self,
        ix: usize,
        highlight: &PlannedHighlight,
        draft: &PostingDraft,
        checking: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let video = highlight.project;
        let named =
            |text: Text| SharedString::from(bardo.text_with(text, &[("title", &highlight.title)]));
        let changing = self
            .posting
            .changing
            .as_ref()
            .filter(|changing| changing.video == video);
        let when = highlight
            .is_timed()
            .then(|| bardo.publish_time_fields(highlight.at).1);
        let accounts = if highlight.networks.is_empty() {
            kit::chip(Tone::Warning, tr(bardo, Text::PostingNoAccount), cx).into_any_element()
        } else {
            let names: Vec<_> = (highlight.networks.iter())
                .map(|network| bardo.text(Text::NetworkName(*network)))
                .collect();
            kit::field_note(names.join(", "), cx).into_any_element()
        };
        let change = kit::icon_button(
            ("change-post", ix),
            Lucide::Pencil,
            named(Text::PostingChange),
            kit::Rank::Quiet,
        )
        .disabled(checking)
        .with_button(|button| gpui_kit::component::Selectable::selected(button, changing.is_some()))
        .on_click({
            let highlight = highlight.clone();
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.change_time(&highlight, window, cx)
            })
        });
        let remove = kit::icon_button(
            ("remove-post", ix),
            IconName::Close,
            named(Text::PostingRemove),
            kit::Rank::Quiet,
        )
        .disabled(checking)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.posting.changing = None;
            this.change_posting(|draft| draft.remove(video), cx)
        }));
        let by_hand = highlight
            .by_hand
            .then(|| kit::chip(Tone::Info, tr(bardo, Text::PostingByHand), cx));
        kit::card(cx)
            .p_2()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_body()
                                    .font_semibold()
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .child(SharedString::from(match when {
                                        Some(when) => format!("{when} · {}", highlight.title),
                                        None => highlight.title.clone(),
                                    })),
                            )
                            .child(
                                h_flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .items_center()
                                    .child(accounts)
                                    .children(by_hand)
                                    .children(self.texts_notes(video, cx)),
                            ),
                    )
                    .child(h_flex().flex_none().child(change).child(remove)),
            )
            .children(changing.map(|changing| self.posting_change(highlight, draft, changing, cx)))
            .into_any_element()
    }

    /// The day, the time and the accounts of one highlight, in its row.
    fn posting_change(
        &self,
        highlight: &PlannedHighlight,
        draft: &PostingDraft,
        changing: &Changing,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let video = highlight.project;
        let open = draft
            .offer
            .videos
            .iter()
            .find(|offered| offered.project == video)
            .map(|offered| offered.open.as_slice())
            .unwrap_or_default();
        let accounts = draft
            .offer
            .accounts
            .iter()
            .filter(|account| account.block.is_none() && open.contains(&account.network))
            .map(|account| {
                let network = account.network;
                h_flex().child(
                    kit::checkbox(
                        ("post-on", network as usize),
                        tr(bardo, Text::NetworkName(network)),
                        highlight.networks.contains(&network),
                    )
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        let on = *on;
                        this.change_posting(|draft| draft.tick(video, network, on), cx);
                    })),
                )
            })
            .collect::<Vec<_>>();
        let times = highlight.is_timed().then(|| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .font_semibold()
                        .child(tr(bardo, Text::PostingNewTime)),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .w(kit::scaled(DATE_FIELD))
                                .child(kit::input(&self.posting.new_day)),
                        )
                        .child(
                            div()
                                .w(kit::scaled(TIME_FIELD))
                                .child(kit::input(&self.posting.new_time)),
                        )
                        .child(
                            kit::button(
                                "apply-time",
                                tr(bardo, Text::PostingApply),
                                kit::Rank::Secondary,
                            )
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.apply_time(cx)),
                            ),
                        ),
                )
                .children(
                    changing
                        .problem
                        .map(|problem| kit::field_error(tr(bardo, problem), cx)),
                )
                .children(highlight.by_hand.then(|| {
                    h_flex().child(
                        kit::link("clear-time", tr(bardo, Text::PostingBackToCalendar)).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.posting.changing = None;
                                this.change_posting(|draft| draft.clear_time(video), cx)
                            }),
                        ),
                    )
                }))
        });
        v_flex()
            .gap_2()
            .children(times)
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .child(tr(bardo, Text::PostingAccounts)),
                    )
                    .children(accounts),
            )
            .into_any_element()
    }

    /// The head of the review: the limits, who was not watched, and what
    /// is picked once for all of them.
    fn review_form(&self, review: &PostingReview, cx: &mut Context<Self>) -> Form {
        let bardo = self.bardo.read(cx);
        let mut form = Form {
            heading: Some(FormHeading::new(tr(bardo, Text::PostingReviewTitle))),
            notices: vec![
                kit::notice(Tone::Info, tr(bardo, Text::PostingReviewHint), cx).into_any_element(),
            ],
            groups: Vec::new(),
        };
        if review
            .posts
            .iter()
            .any(|post| post.post.at.or(post.goes).is_some())
        {
            form.notices.push(times_zone(bardo, cx).into_any_element());
        }
        if !review.unwatched.is_empty() {
            let says = bardo.text_with(
                Text::PostingUnwatched,
                &[("titles", &review.unwatched.join(", "))],
            );
            form.notices
                .push(kit::notice(Tone::Warning, says, cx).into_any_element());
        }
        if !review.limits.is_empty() {
            let lines = review.limits.iter().map(|limit| {
                let tight = matches!(
                    limit,
                    NetworkLimit::YouTube { later: 1.., .. }
                        | NetworkLimit::Instagram { left_out: 1.., .. }
                        | NetworkLimit::TikTok { later: 1.., .. }
                );
                let says = bardo.network_limit_text(limit);
                if tight {
                    kit::notice(Tone::Warning, says, cx)
                } else {
                    kit::field_note(says, cx)
                }
            });
            form.groups
                .push(FormGroup::new(tr(bardo, Text::PostingLimits)).bodies(lines));
        }
        let mut group = FormGroup::new(tr(bardo, Text::PostingForAll));
        let choices = self.posting.choices;
        let mut any = false;
        if review
            .posts
            .iter()
            .any(|post| post.post.network.asks_made_for_kids())
        {
            any = true;
            group = group.field(
                FormField::unlabeled(
                    kit::checkbox(
                        "posting-kids",
                        tr(bardo, Text::UploadMadeForKids),
                        choices.made_for_kids,
                    )
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.posting.choices.made_for_kids = *on;
                        cx.notify();
                    })),
                )
                .after([kit::field_note(tr(bardo, Text::UploadMadeForKidsHint), cx)])
                .wide(),
            );
        }
        if review.goes_to(Network::InstagramReels) {
            any = true;
            group = group.field(
                FormField::unlabeled(
                    kit::checkbox(
                        "posting-feed",
                        tr(bardo, Text::UploadShareToFeed),
                        choices.share_to_feed,
                    )
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.posting.choices.share_to_feed = *on;
                        cx.notify();
                    })),
                )
                .wide(),
            );
        }
        if review.needs_bardo() {
            any = true;
            let names: Vec<String> = [Network::InstagramReels, Network::X]
                .into_iter()
                .filter(|network| review.goes_to(*network))
                .map(|network| bardo.text(Text::NetworkName(network)).into_owned())
                .collect();
            let says = bardo.text_with(
                if bardo.background_agent_on() {
                    Text::PostingBardoPostsAgent
                } else {
                    Text::PostingBardoPosts
                },
                &[("networks", &names.join(", "))],
            );
            group = group.body(kit::notice(Tone::Info, says, cx));
        }
        if let Some(cost) = review
            .cost
            .as_ref()
            .and_then(|cost| review_cost(bardo, cost, Text::PostingCost, cx))
        {
            any = true;
            group = group.body(cost);
            if review.cost_scheduled > 0 {
                let count = review.cost_scheduled.to_string();
                let says = bardo.text_with(Text::PostingCostScheduled, &[("count", &count)]);
                group = group.body(kit::field_note(says, cx));
            }
        }
        if any {
            form.groups.push(group);
        }
        form
    }

    fn review_body(&self, review: &PostingReview, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let posts: Vec<AnyElement> = review
            .posts
            .iter()
            .enumerate()
            .map(|(ix, post)| self.posting_post(ix, post, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let heading = |text: Text, count: usize| {
            h_flex()
                .gap_2()
                .items_center()
                .child(kit::section_heading(tr(bardo, text)))
                .child(kit::field_note(count.to_string(), cx).flex_none())
        };
        let mut body = Vec::new();
        if !review.left_out.is_empty() {
            body.push(
                v_flex()
                    .gap_2()
                    .child(heading(Text::PostingLeftOut, review.left_out.len()))
                    .children(review.left_out.iter().map(|post| self.left_out(post, cx)))
                    .into_any_element(),
            );
        }
        if review.posts.is_empty() {
            body.push(
                kit::notice(Tone::Neutral, tr(bardo, Text::PostingNothing), cx).into_any_element(),
            );
        } else {
            body.push(
                v_flex()
                    .gap_2()
                    .child(heading(Text::PostingGoing, review.posts.len()))
                    .children(posts)
                    .into_any_element(),
            );
        }
        let count = review.posts.len();
        let asks = self.posting.asks;
        let ask = review.cost.as_ref().filter(|_| asks).map(|estimate| {
            div()
                .relative()
                .child(budget_question(
                    "posting-budget",
                    bardo,
                    estimate,
                    cx,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.confirm_posting(BudgetConsent::Confirmed, cx)
                    }),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.posting.asks = false;
                        cx.notify();
                    }),
                ))
                .child(kit::reveal_once(
                    Rc::clone(&self.posting.reveal_ask),
                    Some(&self.form_scroll),
                ))
        });
        let ready = count > 0 && !asks && !self.posting.is_starting();
        let confirm = (count > 0).then(|| {
            kit::paid(
                "confirm-posts",
                if count == 1 {
                    tr(bardo, Text::PostingConfirmOne)
                } else {
                    bardo
                        .text_with(Text::PostingConfirmMany, &[("count", &count.to_string())])
                        .into()
                },
                kit::lead_if(ready, kit::Lead::Decision),
                review
                    .cost
                    .as_ref()
                    .and_then(|cost| usual_price(bardo, cost)),
            )
            .disabled(!ready)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.confirm_posting(BudgetConsent::Ask, cx)
            }))
        });
        let back = kit::button(
            "back-to-posts",
            tr(bardo, Text::PostingBack),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.back_to_posting_list(cx)));
        body.push(
            v_flex()
                .gap_3()
                .children((count > 0).then(|| self.totals(review, cx)))
                .children(
                    (count > 0).then(|| {
                        kit::notice(Tone::Warning, tr(bardo, Text::PostingIrreversible), cx)
                    }),
                )
                .children(ask)
                .child(h_flex().flex_wrap().gap_2().children(confirm).child(back))
                .into_any_element(),
        );
        body
    }

    /// How many posts each account gets, and from when to when.
    fn totals(&self, review: &PostingReview, cx: &App) -> gpui_kit::Div {
        let bardo = self.bardo.read(cx);
        let lines = Network::ALL.into_iter().filter_map(|network| {
            let posts = (review.posts.iter()).filter(|post| post.post.network == network);
            let count = posts.clone().count();
            let account = account_name(bardo, posts.clone().next()?);
            let times = posts.filter_map(|post| post.post.at);
            let (first, last) = (times.clone().min(), times.max());
            let time = |at: Option<_>| at.map(|at| bardo.short_time_text(at)).unwrap_or_default();
            Some(bardo.text_with(
                match count {
                    _ if first.is_none() => Text::PostingTotalDrafts,
                    1 => Text::PostingTotalOne,
                    _ => Text::PostingTotal,
                },
                &[
                    ("account", &account),
                    ("count", &count.to_string()),
                    ("first", &time(first)),
                    ("last", &time(last)),
                ],
            ))
        });
        v_flex()
            .gap_1()
            .children(lines.map(|says| div().text_body().child(SharedString::from(says))))
    }

    /// The name of a post: its video's title and the account it goes to.
    fn post_head(&self, post: &PostReview, cx: &App) -> gpui_kit::Div {
        let bardo = self.bardo.read(cx);
        v_flex()
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(SharedString::from(post.post.title.clone())),
            )
            .child(kit::field_note(account_name(bardo, post), cx))
    }

    /// A post that does not go, and why.
    fn left_out(&self, post: &PostReview, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let review = post.review.as_ref();
        let network = post.post.network;
        let (text, details): (Text, Vec<String>) = match post.block {
            Some(PostBlock::Upload(UploadBlock::Specs)) => (
                Text::PostingSpecs,
                review
                    .map(|review| {
                        let specs = review.spec_problems.iter();
                        specs.map(|problem| bardo.spec_text(problem)).collect()
                    })
                    .unwrap_or_default(),
            ),
            Some(PostBlock::Upload(UploadBlock::Problems)) => (
                Text::PostingProblems,
                review
                    .map(|review| {
                        let problems = review.problems.iter();
                        problems
                            .map(|problem| bardo.metadata_problem_text(*problem, network))
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            Some(block) => (Text::PostingBlock(block), Vec::new()),
            None => (Text::PostingBlock(PostBlock::Unreadable), Vec::new()),
        };
        kit::card(cx)
            .p_2()
            .gap_1()
            .child(self.post_head(post, cx))
            .child(kit::notice(Tone::Warning, tr(bardo, text), cx))
            .children(details.into_iter().map(|text| kit::field_note(text, cx)))
            .into_any_element()
    }

    /// A post that goes, with what the review of a single upload shows.
    fn posting_post(&self, ix: usize, post: &PostReview, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let Some(review) = &post.review else {
            return div().into_any_element();
        };
        let network = post.post.network;
        let key = (post.post.project, network);
        let whole = self.posting.shown.contains(&key);
        let when = |text: Text| {
            let time = |at: Option<_>| at.map(|at| bardo.short_time_text(at)).unwrap_or_default();
            // A draft has one moment: when it goes.
            let (when, goes) = (time(post.post.at.or(post.goes)), time(post.goes));
            bardo.text_with(text, &[("when", &when), ("goes", &goes)])
        };
        let when = when(match (network.uploads_drafts(), post.goes) {
            (true, None) => Text::PostingDraftNow,
            (true, Some(_)) => Text::PostingDraftLater,
            (false, _) if network.schedules_in_app() => Text::PostingAtBardo,
            (false, None) => Text::PostingAtYouTube,
            (false, Some(_)) => Text::PostingAtYouTubeLater,
        });
        let caption = |text: SharedString| div().text_caption().font_semibold().child(text);
        let row = |name: Text, value: String| {
            v_flex()
                .gap_1()
                .child(caption(tr(bardo, name)))
                .child(div().text_body().child(SharedString::from(value)))
        };
        let written = review.post.as_ref();
        let title = written.and_then(|written| written.title.clone());
        let text = written.and_then(|written| written.text.clone());
        let words = text.map(|text| {
            let well = kit::well(cx).text_caption();
            if whole {
                well.child(SharedString::from(text))
            } else {
                well.child(
                    div()
                        .line_clamp(3)
                        .text_ellipsis()
                        .child(SharedString::from(text)),
                )
            }
        });
        let file = review.render.as_ref().map(|render| {
            let (width, height) = render.preset.dimensions();
            row(
                Text::UploadFieldFile,
                format!(
                    "{} · {width}×{height} · {} · {}",
                    render.file,
                    bardo.clock(render.duration.as_secs()),
                    bardo.render_file_line(render)
                ),
            )
        });
        let tags = written
            .filter(|written| !written.tags.is_empty() && network == Network::YouTube)
            .map(|written| row(Text::MetadataFieldTags, written.tags.join(", ")));
        let credits = (review.placement != Placement::None)
            .then(|| credits_line(bardo, review))
            .flatten()
            .map(|says| row(Text::CreditsTitle, says.to_string()));
        let label = if review.is_reel() {
            Text::UploadAiLabel
        } else if review.is_post() {
            Text::UploadPostAiLabel
        } else if review.is_draft() {
            Text::UploadDraftAiLabel
        } else {
            Text::UploadSynthetic
        };
        let synthetic = kit::checkbox(("post-synthetic", ix), tr(bardo, label), post.synthetic)
            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                if let Step::Review(review) = &mut this.posting.step
                    && let Some(post) = review.posts.get_mut(ix)
                {
                    post.synthetic = *on;
                }
                cx.notify();
            }));
        let more = kit::link(
            ("show-post", ix),
            tr(
                bardo,
                if whole {
                    Text::PostingHidePost
                } else {
                    Text::PostingShowPost
                },
            ),
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if !this.posting.shown.remove(&key) {
                this.posting.shown.insert(key);
            }
            cx.notify();
        }));
        kit::card(cx)
            .p_2()
            .gap_2()
            .child(self.post_head(post, cx))
            .child(div().text_body().child(SharedString::from(when)))
            .children(
                review
                    .replaces
                    .is_some()
                    .then(|| kit::field_note(tr(bardo, Text::PostingAgain), cx)),
            )
            .children(title.map(|title| row(Text::MetadataFieldTitle, title)))
            .children(words)
            .children(
                open_notes(bardo, review.open_notes)
                    .map(|said| kit::notice(Tone::Info, said, cx).text_caption()),
            )
            .when(whole, |card| {
                card.children(tags).children(credits).children(file)
            })
            .child(
                v_flex()
                    .gap_1()
                    .child(h_flex().child(synthetic.min_w_0()))
                    .children(
                        review
                            .voice_disclosure
                            .then(|| kit::field_note(tr(bardo, Text::UploadSyntheticOn), cx)),
                    )
                    .children(
                        synthetic_reasons(bardo, &review.synthetic_reasons)
                            .map(|notice| kit::standing(notice, cx)),
                    ),
            )
            .child(h_flex().child(more))
            .into_any_element()
    }
}

/// A post that did not start, and why.
fn refusal(bardo: &Bardo, post: &PostReview, error: &UploadReviewError) -> SharedString {
    tracing::info!("a post of a batch did not start: {error}");
    let network = bardo.text(Text::NetworkName(post.post.network));
    let reason = bardo.text(error.message());
    bardo
        .text_with(
            Text::PostingRefused,
            &[
                ("title", &post.post.title),
                ("network", &network),
                ("reason", &reason),
            ],
        )
        .into()
}

/// The account a post goes to: its network and handle.
fn account_name(bardo: &Bardo, post: &PostReview) -> String {
    let network = bardo.text(Text::NetworkName(post.post.network));
    match &post.review {
        Some(review) => format!("{network} · @{}", review.handle.trim_start_matches('@')),
        None => network.into_owned(),
    }
}

/// Whose clock the times around it are in.
fn times_zone(bardo: &Bardo, cx: &App) -> gpui_kit::Div {
    let zone = bardo.time_zone_text();
    kit::field_note(
        bardo.text_with(Text::PostingTimesIn, &[("zone", &zone)]),
        cx,
    )
}

/// When a post not made yet goes, or was to go.
fn time_of(state: &UploadState) -> Option<SystemTime> {
    match state {
        UploadState::Scheduled(at) | UploadState::Due(at) | UploadState::Missed(at) => Some(*at),
        UploadState::OverLimit { until, .. } => Some(*until),
        _ => None,
    }
}

/// Something is under way.
fn working(says: SharedString) -> gpui_kit::Div {
    h_flex()
        .gap_2()
        .items_center()
        .child(Spinner::new().small())
        .child(div().flex_1().min_w_0().text_body().child(says))
}

/// To the Accounts screen, where what keeps an account from being posted to
/// is seen to.
pub(crate) fn open_accounts(id: impl Into<gpui_kit::ElementId>, bardo: &Bardo) -> AnyElement {
    kit::link(id, tr(bardo, Text::PostingOpenAccounts))
        .on_click(|_, window, cx| guide::go(GuidePlace::Screen(Destination::Accounts), window, cx))
        .into_any_element()
}

/// To Bardo's privacy policy, which uploads to YouTube wait for.
pub(crate) fn open_privacy(bardo: &Bardo) -> impl IntoElement {
    kit::link("posting-privacy", tr(bardo, Text::PostingOpenPrivacy))
        .on_click(|_, window, cx| guide::go(GuidePlace::Settings(SettingsTab::About), window, cx))
}
