//! The candidates on a dossier's Media tab (#440, laid out in #460): a
//! bar with the media terms as chips, *Search the banks* and *Review the
//! candidates* (#441) with what each costs and a line for what the last
//! run found, then the candidates as cards. A card shows its thumbnail,
//! one line for its bank, licence and kind, what the review wrote and
//! chips for its warnings alone; *Approve* and *Reject* stand at its
//! foot, with the reason in *Approve*'s place where it cannot be approved
//! and the rest under a menu. Rules and storage live in `bardo_app`; this
//! file maps them to the screen.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bardo_app::bardo_domain::{
    BankCode, BankFailure, CandidateId, CandidateState, FoundKind, LookProblem, MAX_MEDIA_TERMS,
    MediaTerm, UnseenThing, VideoProjectId, Warning, is_https, on_a_network,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, Download, GuidePlace, MediaPool, MediaPoolError,
    MediaReviewError, MediaReviewPlan, PoolItem, SettingsTab, SpendEstimate, Standing, Text,
    TourAnchor, UnseenList,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::InputState;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, Entity, EventEmitter, Image, ImageFormat, ObjectFit,
    SharedString, Task, Window, div, img,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::Tipped as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, crossing_notes};

/// How often the panel looks for a search or a download that moved.
const POLL_EVERY: Duration = Duration::from_millis(400);

/// The narrowest a candidate's card gets; its thumbnail is 3:2 across it.
const CARD_MIN: f32 = 280.0;

/// The widest a card grows to fill its row: where two fit, two show.
const CARD_MAX: f32 = 2.0 * CARD_MIN;

/// Empty slots after a grid's last card: enough for its widest rows.
const GRID_FILL: usize = 6;

/// The height of the open preview.
const PREVIEW_HEIGHT: f32 = 400.0;

/// The narrowest a field of the term form gets before the form wraps.
const FIELD_MIN: f32 = 200.0;

/// What the panel says after the last action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Done(Text),
    Error(Text),
}

/// A candidate's preview, while open.
enum Preview {
    Loading,
    Shown(Arc<Image>),
    Failed(BankFailure),
}

pub struct MediaPoolPanel {
    bardo: Entity<Bardo>,
    video: Option<VideoProjectId>,
    /// The dossier's media terms; `None` without a dossier.
    terms: Option<Vec<MediaTerm>>,
    /// A research run is writing to the dossier: terms wait.
    dossier_busy: bool,
    pool: Option<MediaPool>,
    /// The terms ticked for the next search, by position.
    ticked: BTreeSet<usize>,
    new_term: Entity<InputState>,
    new_shows: Entity<InputState>,
    editing: Option<usize>,
    /// The term being edited, as it was when its form opened.
    editing_was: String,
    /// The form a new term is typed in is open.
    adding: bool,
    edit_term: Entity<InputState>,
    edit_shows: Entity<InputState>,
    said: Option<Said>,
    show_rejected: bool,
    /// The waiting candidates the review warned of a watermark are shown.
    show_watermarked: bool,
    /// What *Review the candidates* would read and cost now.
    review_plan: Option<MediaReviewPlan>,
    /// A review past a budget, waiting for the user to confirm it.
    review_ask: Option<SpendEstimate>,
    /// The candidate whose look line is being edited.
    editing_look: Option<CandidateId>,
    look_input: Entity<InputState>,
    preview: Option<(CandidateId, Preview)>,
    _preview_task: Option<Task<()>>,
    /// What a run ahead approved and nobody looked at.
    unseen: UnseenList,
    /// The card the unseen list led to.
    picked: Option<kit::Picked<CandidateId>>,
    /// Missing thumbnails being fetched, and what stops it.
    fetching: Option<(Task<()>, Arc<AtomicBool>)>,
    /// Thumbnails were fetched again since the pool last changed.
    fetched: bool,
    revision: u64,
    _poll: Task<()>,
}

/// The user decided on a candidate a run ahead had approved: it is no
/// longer unseen (#512).
pub struct UnseenDecided;

impl EventEmitter<UnseenDecided> for MediaPoolPanel {}

impl MediaPoolPanel {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (term_hint, shows_hint, look_hint) = {
            let bardo = bardo.read(cx);
            (
                tr(bardo, Text::PoolTermPlaceholder),
                tr(bardo, Text::PoolShowsPlaceholder),
                tr(bardo, Text::ReviewLookPlaceholder),
            )
        };
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            bardo,
            video: None,
            terms: None,
            dossier_busy: false,
            pool: None,
            ticked: BTreeSet::new(),
            new_term: cx.new(|cx| InputState::new(window, cx).placeholder(term_hint.clone())),
            new_shows: cx.new(|cx| InputState::new(window, cx).placeholder(shows_hint.clone())),
            editing: None,
            editing_was: String::new(),
            adding: false,
            edit_term: cx.new(|cx| InputState::new(window, cx).placeholder(term_hint)),
            edit_shows: cx.new(|cx| InputState::new(window, cx).placeholder(shows_hint)),
            said: None,
            show_rejected: false,
            show_watermarked: false,
            review_plan: None,
            review_ask: None,
            editing_look: None,
            look_input: cx.new(|cx| InputState::new(window, cx).placeholder(look_hint)),
            preview: None,
            _preview_task: None,
            unseen: UnseenList::default(),
            picked: None,
            fetching: None,
            fetched: false,
            revision: 0,
            _poll: poll,
        }
    }

    /// Shows the terms and the pool of `video` as they are stored now.
    /// Another video starts with nothing said, ticked or open.
    pub fn show(
        &mut self,
        video: Option<VideoProjectId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.video != video {
            self.video = video;
            self.said = None;
            self.ticked.clear();
            self.editing = None;
            self.adding = false;
            self.show_rejected = false;
            self.show_watermarked = false;
            self.review_ask = None;
            self.editing_look = None;
            self.preview = None;
            self._preview_task = None;
            if let Some((_, stop)) = self.fetching.take() {
                stop.store(true, Ordering::Relaxed);
            }
            self.fetched = false;
            for input in [&self.new_term, &self.new_shows] {
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        self.reload(cx);
    }

    /// Draws one card as chosen and scrolls to it; `None`: no longer.
    pub fn pick(&mut self, picked: Option<kit::Picked<CandidateId>>, cx: &mut Context<Self>) {
        self.picked = picked;
        cx.notify();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let Some(video) = self.video else {
            self.terms = None;
            self.pool = None;
            cx.notify();
            return;
        };
        match bardo.dossier_view(video) {
            Ok(view) => {
                self.dossier_busy = view.busy;
                self.terms = view
                    .dossier
                    .as_ref()
                    .map(|dossier| dossier.media_terms().to_vec());
            }
            Err(_) => self.terms = None,
        }
        let count = self.terms.as_ref().map_or(0, Vec::len);
        self.ticked.retain(|at| *at < count);
        // A research run may have rewritten the terms under an open form:
        // it closes rather than save over, or remove, another term.
        if let Some(at) = self.editing {
            let same = self
                .terms
                .as_ref()
                .and_then(|terms| terms.get(at))
                .is_some_and(|term| term.term == self.editing_was);
            if !same {
                self.editing = None;
            }
        }
        self.unseen = bardo.unseen_list(video).unwrap_or_default();
        match bardo.media_pool(video) {
            Ok(pool) => self.pool = Some(pool),
            Err(error) => {
                self.pool = None;
                self.said = Some(Said::Error(error.message()));
            }
        }
        let plan = bardo.media_review_plan(video).ok().flatten();
        // A question past a budget holds only for the run it priced.
        let reviewing = self
            .pool
            .as_ref()
            .is_some_and(|pool| pool.reviewing.is_some());
        if reviewing || plan != self.review_plan {
            self.review_ask = None;
        }
        self.review_plan = plan;
        self.revision = bardo.jobs_revision();
        self.fetch_thumbnails(cx);
        cx.notify();
    }

    /// Reads the pool again when a job moved.
    fn poll(&mut self, cx: &mut Context<Self>) {
        if self.video.is_none() {
            return;
        }
        let revision = self.bardo.read(cx).jobs_revision();
        if revision != self.revision {
            let searching = self
                .pool
                .as_ref()
                .is_some_and(|pool| pool.searching.is_some());
            self.reload(cx);
            // A search that ended may have left thumbnails to fetch again.
            if searching
                && self
                    .pool
                    .as_ref()
                    .is_some_and(|pool| pool.searching.is_none())
            {
                self.fetched = false;
                self.fetch_thumbnails(cx);
            }
        }
    }

    /// Fetches the thumbnails the cache no longer keeps, once per showing,
    /// off the UI thread.
    fn fetch_thumbnails(&mut self, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        let wanted = self
            .pool
            .as_ref()
            .is_some_and(|pool| pool.missing_thumbnails > 0 && pool.searching.is_none());
        if !wanted || self.fetched || self.fetching.is_some() {
            return;
        }
        let Ok(Some(fetch)) = self.bardo.read(cx).thumbnail_fetch(video) else {
            return;
        };
        self.fetched = true;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move { fetch.run(&stopping) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.fetching = None;
                this.reload(cx);
            });
        });
        self.fetching = Some((task, stop));
    }

    fn term_text(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }

    fn add_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        let term = Self::term_text(&self.new_term, cx);
        let shows = Self::term_text(&self.new_shows, cx);
        match self
            .bardo
            .read(cx)
            .add_dossier_media_term(video, &term, &shows)
        {
            Ok(_) => {
                self.said = None;
                for input in [&self.new_term, &self.new_shows] {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
            }
            Err(error) => {
                self.said = Some(Said::Error(
                    error.message().unwrap_or(Text::DossierNotSaved),
                ))
            }
        }
        self.reload(cx);
    }

    fn edit_term(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(term) = self.terms.as_ref().and_then(|terms| terms.get(at)).cloned() else {
            return;
        };
        self.editing = Some(at);
        self.editing_was = term.term.clone();
        self.adding = false;
        self.edit_term
            .update(cx, |input, cx| input.set_value(term.term, window, cx));
        self.edit_shows
            .update(cx, |input, cx| input.set_value(term.shows, window, cx));
        cx.notify();
    }

    fn save_term(&mut self, cx: &mut Context<Self>) {
        let (Some(video), Some(at)) = (self.video, self.editing) else {
            return;
        };
        let term = Self::term_text(&self.edit_term, cx);
        let shows = Self::term_text(&self.edit_shows, cx);
        match self
            .bardo
            .read(cx)
            .edit_dossier_media_term(video, at, &term, &shows)
        {
            Ok(_) => {
                self.editing = None;
                self.said = None;
            }
            Err(error) => {
                self.said = Some(Said::Error(
                    error.message().unwrap_or(Text::DossierNotSaved),
                ))
            }
        }
        self.reload(cx);
    }

    fn remove_term(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        match self.bardo.read(cx).remove_dossier_media_term(video, at) {
            Ok(_) => {
                self.editing = None;
                // The ticks after it move up with their terms.
                self.ticked = self
                    .ticked
                    .iter()
                    .filter(|ticked| **ticked != at)
                    .map(|ticked| if *ticked > at { ticked - 1 } else { *ticked })
                    .collect();
            }
            Err(error) => {
                self.said = Some(Said::Error(
                    error.message().unwrap_or(Text::DossierNotSaved),
                ))
            }
        }
        self.reload(cx);
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        let terms: Vec<usize> = self.ticked.iter().copied().collect();
        self.said = match self.bardo.read(cx).search_media_banks(video, &terms) {
            Ok(_) => None,
            Err(error) => Some(Said::Error(error.message())),
        };
        self.fetched = false;
        self.reload(cx);
    }

    /// Reads the pool again after the user decided on `candidate`.
    fn decided(&mut self, candidate: CandidateId, cx: &mut Context<Self>) {
        let was_unseen = self.unseen.is_unseen(UnseenThing::found(candidate));
        self.reload(cx);
        if was_unseen && !self.unseen.is_unseen(UnseenThing::found(candidate)) {
            cx.emit(UnseenDecided);
        }
    }

    fn approve(&mut self, candidate: CandidateId, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        self.said = match self.bardo.read(cx).approve_candidate(video, candidate) {
            Ok(_) => Some(Said::Done(Text::PoolApproved)),
            Err(error) => Some(Said::Error(error.message())),
        };
        self.decided(candidate, cx);
    }

    /// *Mark seen*, on one a run ahead approved.
    fn mark_seen(&mut self, candidate: CandidateId, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        let seen = [UnseenThing::found(candidate)];
        if let Err(error) = self.bardo.read(cx).mark_seen(video, &seen) {
            self.said = Some(Said::Error(MediaPoolError::from(error).message()));
        }
        self.decided(candidate, cx);
    }

    fn download(&mut self, candidate: CandidateId, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        self.said = match self.bardo.read(cx).download_candidate(video, candidate) {
            Ok(_) => None,
            Err(error) => Some(Said::Error(error.message())),
        };
        self.reload(cx);
    }

    fn reject(&mut self, candidate: CandidateId, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        self.said = match self.bardo.read(cx).reject_candidate(video, candidate) {
            Ok(()) => Some(Said::Done(Text::PoolRejected)),
            Err(error) => Some(Said::Error(error.message())),
        };
        if self
            .preview
            .as_ref()
            .is_some_and(|(open, _)| *open == candidate)
        {
            self.preview = None;
        }
        self.decided(candidate, cx);
    }

    /// Starts *Review the candidates*; past a budget it asks first.
    fn review(&mut self, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        self.review_ask = None;
        self.said = match self.bardo.read(cx).review_candidates(video, consent) {
            Ok(_) => None,
            Err(MediaReviewError::OverBudget(estimate)) => {
                self.review_ask = Some(estimate);
                None
            }
            Err(error) => error.message().map(Said::Error),
        };
        self.reload(cx);
    }

    fn edit_look(&mut self, candidate: CandidateId, window: &mut Window, cx: &mut Context<Self>) {
        let look = self
            .pool
            .as_ref()
            .and_then(|pool| pool.item(candidate))
            .and_then(|item| item.candidate.review.as_ref())
            .map(|review| review.look.clone())
            .unwrap_or_default();
        self.editing_look = Some(candidate);
        self.look_input
            .update(cx, |input, cx| input.set_value(look, window, cx));
        cx.notify();
    }

    fn save_look(&mut self, cx: &mut Context<Self>) {
        let (Some(video), Some(candidate)) = (self.video, self.editing_look) else {
            return;
        };
        let look = Self::term_text(&self.look_input, cx);
        self.said = match self.bardo.read(cx).edit_look_line(video, candidate, &look) {
            Ok(()) => {
                self.editing_look = None;
                Some(Said::Done(Text::ReviewLookSaved))
            }
            Err(error) => Some(Said::Error(error.message())),
        };
        self.decided(candidate, cx);
    }

    /// Fetches `candidate`'s preview off the UI thread; nothing is kept.
    fn open_preview(&mut self, candidate: CandidateId, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        let Ok(Some(preview)) = self.bardo.read(cx).candidate_preview(video, candidate) else {
            return;
        };
        self.preview = Some((candidate, Preview::Loading));
        self._preview_task = Some(cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { preview.run() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .preview
                    .as_ref()
                    .is_some_and(|(open, _)| *open == candidate)
                {
                    let shown = match fetched {
                        Ok(jpeg) => {
                            Preview::Shown(Arc::new(Image::from_bytes(ImageFormat::Jpeg, jpeg)))
                        }
                        Err(why) => Preview::Failed(why),
                    };
                    this.preview = Some((candidate, shown));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn render_said(&self, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        self.said.map(|said| {
            // A missing key is the one of who writes for this video.
            let _writing = self.video.map(|video| bardo.writing_for(video));
            match said {
                Said::Done(text) => kit::notice(Tone::Success, tr(bardo, text), cx),
                Said::Error(text) => kit::notice(Tone::Danger, tr(bardo, text), cx),
            }
            .into_any_element()
        })
    }

    /// A line of small muted text.
    fn small(text: impl Into<SharedString>, cx: &App) -> Div {
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(text.into())
    }

    /// The media terms as chips: tick one to search only the ticked ones,
    /// select its name to edit or remove it; *Add term* opens the form.
    fn render_terms(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        // What the terms are is a sentence of the stage's help.
        let label = div()
            .flex_none()
            .text_body()
            .font_semibold()
            .child(tr(bardo, Text::PoolTermsTitle));
        let row = h_flex().flex_wrap().gap_x_2().gap_y_1().items_center();
        let Some(terms) = self.terms.as_ref() else {
            return row
                .child(label)
                .child(Self::small(tr(bardo, Text::PoolTermsNoDossier), cx))
                .into_any_element();
        };
        let busy = self.dossier_busy;
        let edit = tr(bardo, Text::DossierEdit);
        let chips = terms.iter().enumerate().map(|(at, term)| {
            // What it should show reads on the chip's name.
            let hint = if term.shows.is_empty() {
                edit.clone()
            } else {
                SharedString::from(term.shows.clone())
            };
            // A chip never runs past its row: a long term is clipped at
            // the chip's edge, and its form shows it whole.
            h_flex()
                .flex_none()
                .max_w_full()
                .overflow_hidden()
                .items_center()
                .pl(kit::scaled(6.))
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .child(
                    kit::checkbox_alone(("pool-term-tick", at), self.ticked.contains(&at))
                        .accessibility_label(term.term.clone())
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            if *checked {
                                this.ticked.insert(at);
                            } else {
                                this.ticked.remove(&at);
                            }
                            cx.notify();
                        })),
                )
                .child(
                    kit::button(("pool-term-edit", at), term.term.clone(), kit::Rank::Quiet)
                        .selected(self.editing == Some(at))
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.edit_term(at, window, cx)
                        }))
                        .tip(hint),
                )
        });
        row.child(label)
            .when(terms.is_empty(), |row| {
                row.child(Self::small(tr(bardo, Text::PoolTermsNone), cx))
            })
            .children(chips)
            .child(
                kit::button_with_icon(
                    "pool-term-add",
                    IconName::Plus,
                    tr(bardo, Text::PoolTermAdd),
                    kit::Rank::Secondary,
                )
                .selected(self.adding)
                .disabled(busy || terms.len() >= MAX_MEDIA_TERMS)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.adding = !this.adding;
                    this.editing = None;
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    /// The form a term is added or edited in, under the chips: the term,
    /// what it should show, and for a term that exists, *Remove*.
    fn render_term_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.terms.as_ref()?;
        let bardo = self.bardo.read(cx);
        let busy = self.dossier_busy;
        let full = self
            .terms
            .as_ref()
            .is_some_and(|terms| terms.len() >= MAX_MEDIA_TERMS);
        let (term, shows, save, editing) = match self.editing {
            Some(at) => (&self.edit_term, &self.edit_shows, Text::PoolSave, Some(at)),
            None if self.adding => (&self.new_term, &self.new_shows, Text::PoolTermAdd, None),
            None => return None,
        };
        let field = |input: &Entity<InputState>| {
            div()
                .flex_1()
                .min_w(kit::scaled(FIELD_MIN))
                .child(kit::input(input).disabled(busy))
        };
        Some(
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(field(term))
                .child(field(shows))
                .child(
                    kit::button(
                        "pool-term-save",
                        tr(bardo, save),
                        kit::lead_if(!(busy || (editing.is_none() && full)), kit::Lead::Decision),
                    )
                    .disabled(busy || (editing.is_none() && full))
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            if editing.is_some() {
                                this.save_term(cx)
                            } else {
                                this.add_term(window, cx)
                            }
                        },
                    )),
                )
                .children(editing.map(|at| {
                    kit::button(
                        "pool-term-remove",
                        tr(bardo, Text::PoolTermRemove),
                        kit::Rank::Quiet,
                    )
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.remove_term(at, cx)),
                    )
                }))
                .child(
                    kit::button(
                        "pool-term-cancel",
                        tr(bardo, Text::DossierCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.editing = None;
                        this.adding = false;
                        cx.notify();
                    })),
                )
                .into_any_element(),
        )
    }

    /// Whether *Review the candidates* is the tab's next step: there is
    /// something to review and no run is on.
    fn review_leads(&self) -> bool {
        self.review_plan.is_some()
            && self
                .pool
                .as_ref()
                .is_none_or(|pool| pool.reviewing.is_none())
    }

    /// *Search the banks* with what it costs beside it, or, with no bank
    /// switched on, where to switch one on. How the search works is a
    /// sentence of the stage's help: the search is free.
    fn render_search(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let pool = self.pool.as_ref();
        let banks: Vec<String> = pool
            .map(|pool| {
                pool.banks_on
                    .iter()
                    .map(|bank| bardo.bank_name(*bank))
                    .collect()
            })
            .unwrap_or_default();
        let group = h_flex().flex_wrap().gap(kit::scaled(6.)).items_center();
        if banks.is_empty() {
            return group
                .child(kit::notice(
                    Tone::Warning,
                    tr(bardo, Text::PoolNoBanksOn),
                    cx,
                ))
                .child(
                    kit::button(
                        "pool-open-banks",
                        tr(bardo, Text::PoolOpenBanks),
                        kit::Rank::Secondary,
                    )
                    .on_click(|_, window, cx| {
                        guide::go(GuidePlace::Settings(SettingsTab::MediaBanks), window, cx)
                    }),
                )
                .into_any_element();
        }
        let has_terms = self.terms.as_ref().is_some_and(|terms| !terms.is_empty());
        let searching = pool.is_some_and(|pool| pool.searching.is_some());
        let label = match self.ticked.len() {
            0 => bardo.text(Text::PoolSearch).into_owned(),
            1 => bardo.text(Text::PoolSearchTickedOne).into_owned(),
            count => bardo.text_with(Text::PoolSearchTicked, &[("count", &count.to_string())]),
        };
        // Searching leads until there are candidates to review.
        let button = kit::button(
            "pool-search",
            label,
            kit::lead_if(!self.review_leads(), kit::Lead::NextStep),
        )
        .loading(searching)
        .disabled(!has_terms || searching)
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.search(cx)))
        .tip(bardo.text_with(Text::PoolBanksOn, &[("banks", &banks.join(", "))]));
        group
            .child(button)
            .child(kit::chip(Tone::Success, tr(bardo, Text::PoolFree), cx))
            .into_any_element()
    }

    /// *Review the candidates* with how many it reads on the button and
    /// what the run costs at most beside it.
    fn render_review(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let plan = self.review_plan.as_ref();
        let reviewing = self
            .pool
            .as_ref()
            .is_some_and(|pool| pool.reviewing.is_some());
        let label = match plan.map_or(0, |plan| plan.candidates) {
            1 => bardo.text(Text::ReviewRunOne).into_owned(),
            0 => bardo.text(Text::ReviewTitle).into_owned(),
            count => bardo.text_with(Text::ReviewRun, &[("count", &count.to_string())]),
        };
        // Reviewing leads once there are candidates.
        let button = kit::button(
            "pool-review",
            label,
            kit::lead_if(self.review_leads(), kit::Lead::NextStep),
        )
        .loading(reviewing)
        .disabled(plan.is_none() || reviewing || self.review_ask.is_some())
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.review(BudgetConsent::Ask, cx)));
        // The most the run can cost, in the button's own row: the button
        // says what it is the cost of.
        let cost = plan
            .filter(|_| !reviewing)
            .and_then(|plan| plan.estimate.ceiling_line(Text::EstimateCost, None))
            .map(|line| bardo.cost_line_text(&line.bare()));
        h_flex()
            .flex_wrap()
            .gap(kit::scaled(6.))
            .items_center()
            .child(button)
            .children(cost.map(|cost| Self::small(cost, cx)))
            // The review spends money: its ⓘ stays.
            .child(guide::info(
                bardo,
                "pool-review-info",
                tr(bardo, Text::ReviewHint),
                guide::refs::DOSSIER_MEDIA_REVIEW,
            ))
            .into_any_element()
    }

    /// What the search and the review say of themselves, a line each: how
    /// far a run got, what the last search found and left out, the banks
    /// that failed, what a later review still has to read, and the
    /// budget a review would be the first to pass.
    fn render_status(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let Some(pool) = self.pool.as_ref() else {
            return Vec::new();
        };
        let running = |text: Text, percent: u8| {
            h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(Self::small(
                    bardo.text_with(text, &[("percent", &percent.to_string())]),
                    cx,
                ))
                .into_any_element()
        };
        let mut lines: Vec<AnyElement> = Vec::new();
        if let Some(progress) = pool.searching {
            lines.push(running(Text::PoolSearchingNow, progress.percent()));
        }
        if let Some(progress) = pool.reviewing {
            lines.push(running(Text::ReviewRunningNow, progress.percent()));
        }
        let tally = &pool.tally;
        if tally.finished_at.is_some() {
            let added = if tally.added == 1 {
                bardo.text(Text::PoolTallyAddedOne).into_owned()
            } else {
                bardo.text_with(Text::PoolTallyAdded, &[("count", &tally.added.to_string())])
            };
            let left = &tally.left_out;
            let reasons: Vec<SharedString> = [
                (left.licence, Text::PoolLeftLicence),
                (left.networks, Text::PoolLeftNetworks),
                (left.hosts, Text::PoolLeftHosts),
                (left.known, Text::PoolLeftKnown),
            ]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, text)| {
                SharedString::from(bardo.text_with(text, &[("count", &count.to_string())]))
            })
            .collect();
            let left_out = (left.total() > 0).then(|| {
                let label = if left.total() == 1 {
                    bardo.text(Text::PoolLeftOutOne).into_owned()
                } else {
                    bardo.text_with(Text::PoolLeftOut, &[("count", &left.total().to_string())])
                };
                kit::details("pool-left-out", label.into(), reasons)
            });
            lines.push(
                h_flex()
                    .flex_wrap()
                    .gap_x_1()
                    .items_center()
                    .child(Self::small(added, cx))
                    .children(left_out)
                    .into_any_element(),
            );
        }
        lines.extend(tally.failed.iter().map(|(bank, why)| {
            kit::notice(
                Tone::Warning,
                bardo.text_with(
                    Text::PoolBankFailed(*why),
                    &[("bank", &bardo.bank_name(*bank))],
                ),
                cx,
            )
            .text_caption()
            .into_any_element()
        }));
        let plan = self.review_plan.as_ref();
        if let Some(plan) = plan.filter(|plan| plan.left > 0) {
            lines.push(
                Self::small(
                    if plan.left == 1 {
                        bardo.text(Text::ReviewLeftOne).into_owned()
                    } else {
                        bardo.text_with(Text::ReviewLeft, &[("count", &plan.left.to_string())])
                    },
                    cx,
                )
                .into_any_element(),
            );
        }
        // A budget the review would pass for the first time;
        // the budgets already past 80% are in the video's header.
        if let Some(line) = plan
            .filter(|_| pool.reviewing.is_none())
            .and_then(|plan| plan.estimate.ceiling_line(Text::EstimateCost, None))
        {
            lines.extend(crossing_notes(bardo, &line, cx));
        }
        let any_reviewed = pool
            .shown
            .iter()
            .chain(&pool.watermarked)
            .any(|item| item.candidate.review.is_some());
        if plan.is_none() && pool.reviewing.is_none() && any_reviewed {
            lines.push(Self::small(tr(bardo, Text::ReviewAllDone), cx).into_any_element());
        }
        lines
    }

    /// What the review wrote of a candidate: its fit out of 100 on a bar
    /// and why, what it shows, the entries it illustrates and its look
    /// line, with the form the look line is edited in.
    fn render_reviewed(&self, item: &PoolItem, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = item.candidate.review.as_ref()?;
        let bardo = self.bardo.read(cx);
        let id = item.candidate.id;
        let ix = id.as_uuid().as_u128() as usize;
        let fit_tone = match review.fit {
            70.. => Tone::Success,
            40.. => Tone::Info,
            _ => Tone::Warning,
        };
        let fit = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_none()
                    .text_caption()
                    .font_semibold()
                    .text_color(fit_tone.ink(cx))
                    .child(bardo.text_with(Text::ReviewFit, &[("fit", &review.fit.to_string())])),
            )
            .child(div().flex_1().child(kit::progress(
                ("pool-fit", ix),
                f32::from(review.fit),
                Some(fit_tone),
                cx,
            )));
        let look: AnyElement = if self.editing_look == Some(id) {
            v_flex()
                .gap_1()
                .child(kit::input(&self.look_input))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            kit::button(
                                ("pool-look-save", ix),
                                tr(bardo, Text::PoolSave),
                                kit::Lead::Decision,
                            )
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.save_look(cx)),
                            ),
                        )
                        .child(
                            kit::button(
                                ("pool-look-cancel", ix),
                                tr(bardo, Text::DossierCancel),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.editing_look = None;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .into_any_element()
        } else {
            v_flex()
                .gap(kit::scaled(2.))
                .when(!review.look.is_empty(), |column| {
                    column.child(Self::small(
                        bardo.text_with(Text::ReviewLook, &[("look", &review.look)]),
                        cx,
                    ))
                })
                .children(item.look_problem.as_ref().map(|problem| {
                    let text = match problem {
                        LookProblem::FloorName(name) => {
                            bardo.text_with(Text::ReviewLookFloor, &[("name", name)])
                        }
                        LookProblem::RealPerson(person) => {
                            bardo.text_with(Text::ReviewLookPerson, &[("person", person)])
                        }
                    };
                    kit::notice(Tone::Warning, text, cx).text_caption()
                }))
                .into_any_element()
        };
        Some(
            v_flex()
                .gap_1()
                .child(fit)
                .when(!review.reason.is_empty(), |column| {
                    column.child(Self::small(review.reason.clone(), cx))
                })
                .child(Self::small(
                    format!(
                        "{} · {}",
                        bardo.text_with(
                            Text::ReviewedAt,
                            &[("when", &bardo.time_ago(review.reviewed_at))],
                        ),
                        bardo_app::model_name(&review.model)
                    ),
                    cx,
                ))
                .when(!review.summary.is_empty(), |column| {
                    column.child(div().text_caption().child(review.summary.clone()))
                })
                .when(!item.illustrates.is_empty(), |column| {
                    column.child(Self::small(
                        bardo.text_with(
                            Text::ReviewIllustrates,
                            &[("names", &item.illustrates.join(", "))],
                        ),
                        cx,
                    ))
                })
                .child(look)
                .into_any_element(),
        )
    }

    /// A card's foot: *Approve*, or what stands there instead (why it
    /// cannot be approved, or where its file is), *Reject*, and the rest
    /// under the menu.
    fn render_actions(&self, item: &PoolItem, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let candidate = &item.candidate;
        let id = candidate.id;
        let ix = id.as_uuid().as_u128() as usize;
        // A reason is a sentence: it takes the line above the buttons,
        // where it never squeezes them or is cut.
        let mut reason = None;
        let lead: Option<AnyElement> = match item.standing() {
            Standing::Approve => Some(
                kit::button(
                    ("pool-approve", ix),
                    tr(bardo, Text::PoolApprove),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.approve(id, cx)))
                .into_any_element(),
            ),
            Standing::Blocked(why) => {
                let tone = if why == Text::PoolWaitsReview {
                    Tone::Neutral
                } else {
                    Tone::Warning
                };
                reason = Some(kit::notice(tone, tr(bardo, why), cx).text_caption());
                None
            }
            Standing::File(Download::Running) => Some(
                h_flex()
                    .gap(kit::scaled(6.))
                    .items_center()
                    .child(Spinner::new().small())
                    .child(Self::small(tr(bardo, Text::PoolDownloadingNow), cx))
                    .into_any_element(),
            ),
            Standing::File(download) => {
                let (tone, text) = match download {
                    Download::Done => (Tone::Success, Text::PoolInProject),
                    Download::Failed => (Tone::Danger, Text::PoolDownloadFailed),
                    _ => (Tone::Info, Text::PoolApprovedState),
                };
                Some(
                    kit::notice(tone, tr(bardo, text), cx)
                        .text_caption()
                        .into_any_element(),
                )
            }
        };
        // A rejected candidate says so above *Approve*, which brings it back.
        let rejected = (candidate.state == CandidateState::Rejected).then(|| {
            kit::notice(Tone::Neutral, tr(bardo, Text::PoolRejectedState), cx).text_caption()
        });
        let panel = cx.entity();
        let page = candidate.page.clone();
        // A page only opens over https: a package may carry any text.
        let has_page = is_https(&page) && !on_a_network(&page);
        let reviewed = candidate.review.is_some();
        // One look line is edited at a time.
        let look_busy = self.editing_look.is_some();
        let (preview, open_page, edit_look, mark_seen) = (
            tr(bardo, Text::PoolPreview),
            tr(bardo, Text::PoolOpenPage),
            tr(bardo, Text::ReviewLookEdit),
            tr(bardo, Text::UnseenMark),
        );
        let unseen = self.unseen.is_unseen(UnseenThing::found(id));
        let more = kit::icon_button(
            ("pool-more", ix),
            IconName::Ellipsis,
            tr(bardo, Text::VideoMoreActions),
            kit::Rank::Quiet,
        )
        .opening(move |menu, _, _| {
            let (previewing, editing, seeing) = (panel.clone(), panel.clone(), panel.clone());
            let mut menu = menu.item(kit::menu_item(preview.clone()).on_click(move |_, _, cx| {
                previewing.update(cx, |this, cx| this.open_preview(id, cx));
            }));
            if has_page {
                let page = page.clone();
                menu = menu.item(
                    kit::menu_item(open_page.clone()).on_click(move |_, _, cx| cx.open_url(&page)),
                );
            }
            if reviewed {
                menu = menu.item(
                    kit::menu_item(edit_look.clone())
                        .disabled(look_busy)
                        .on_click(move |_, window, cx| {
                            editing.update(cx, |this, cx| this.edit_look(id, window, cx));
                        }),
                );
            }
            if unseen {
                menu = menu.item(kit::menu_item(mark_seen.clone()).on_click(move |_, _, cx| {
                    seeing.update(cx, |this, cx| this.mark_seen(id, cx));
                }));
            }
            menu
        });
        let row = h_flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .children(lead)
            .when(item.retryable(), |row| {
                row.child(
                    kit::button(
                        ("pool-download", ix),
                        tr(bardo, Text::PoolDownloadAgain),
                        kit::Rank::Secondary,
                    )
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.download(id, cx)),
                    ),
                )
            })
            .when(item.rejectable(), |row| {
                row.child(
                    kit::button(
                        ("pool-reject", ix),
                        tr(bardo, Text::PoolReject),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.reject(id, cx))),
                )
            })
            .child(div().flex_1())
            .child(more);
        v_flex()
            .gap_1()
            .children(rejected)
            .children(reason)
            .child(row)
            .into_any_element()
    }

    /// One candidate's card: its thumbnail; its title and author; one line
    /// for its bank, licence and kind; what the review wrote; chips for
    /// its warnings alone; and its foot, level with its neighbours'.
    fn render_candidate(&self, item: &PoolItem, cx: &mut Context<Self>) -> AnyElement {
        let reviewed = self.render_reviewed(item, cx);
        let actions = self.render_actions(item, cx);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let candidate = &item.candidate;
        let picture = div()
            .w_full()
            .aspect_ratio(3.0 / 2.0)
            .rounded_md()
            .overflow_hidden()
            .bg(theme.muted)
            .flex()
            .items_center()
            .justify_center()
            .child(match &item.thumbnail {
                Some(path) => img(path.clone())
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => Self::small(tr(bardo, Text::PoolNoThumbnail), cx).into_any_element(),
            });
        let kind = match (candidate.kind, candidate.seconds) {
            (FoundKind::Footage, Some(seconds)) => {
                bardo.text_with(Text::PoolFootageLength, &[("length", &clock(seconds))])
            }
            (FoundKind::Footage, None) => bardo.text(Text::DeclaredKindFootage).into_owned(),
            (FoundKind::Picture, _) => bardo.text(Text::DeclaredKindPicture).into_owned(),
        };
        let source = format!(
            "{} · {} · {kind}",
            bardo.bank_name(candidate.bank),
            bardo.text(Text::LicenceName(candidate.licence)),
        );
        let unseen = self.unseen.is_unseen(UnseenThing::found(candidate.id));
        let reveal = self
            .picked
            .as_ref()
            .and_then(|picked| picked.reveal(&candidate.id));
        let chosen = kit::RowLook::on_screen(reveal.is_some(), false, cx);
        // The bank's restrictions have a line of their own.
        let warnings: Vec<AnyElement> = candidate
            .warnings()
            .into_iter()
            .filter(|warning| *warning != Warning::Restriction)
            .map(|warning| {
                kit::chip(Tone::Warning, tr(bardo, Text::WarningName(warning)), cx)
                    .into_any_element()
            })
            .collect();
        v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(chosen.edge.unwrap_or(theme.border))
            .when_some(chosen.ground, |card, ground| card.bg(ground))
            .child(picture)
            .child(
                v_flex()
                    .gap(kit::scaled(2.))
                    .child(
                        h_flex()
                            .gap_1()
                            .children(chosen.marked.then(|| kit::chosen_mark(cx)))
                            .child(div().text_body().font_semibold().min_w_0().child(
                                if candidate.title.is_empty() {
                                    bardo.text(Text::PoolUntitled).into_owned()
                                } else {
                                    candidate.title.clone()
                                },
                            )),
                    )
                    .when(!candidate.author.is_empty(), |column| {
                        column.child(Self::small(
                            bardo.text_with(Text::PoolBy, &[("author", &candidate.author)]),
                            cx,
                        ))
                    })
                    .child(Self::small(source, cx)),
            )
            .when(unseen || !warnings.is_empty(), |card| {
                card.child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .when(unseen, |row| {
                            row.child(kit::chip(Tone::Info, tr(bardo, Text::UnseenLabel), cx))
                        })
                        .children(warnings),
                )
            })
            .when(!candidate.restrictions.is_empty(), |card| {
                card.child(Self::small(
                    bardo.text_with(
                        Text::PoolRestrictions,
                        &[("restrictions", &candidate.restrictions.join("; "))],
                    ),
                    cx,
                ))
            })
            .children(reviewed)
            // The foot sits at the card's bottom, whatever stands above.
            .child(div().flex_1())
            .child(actions)
            // Over the card, so it lets every click through.
            .children(reveal)
            .into_any_element()
    }

    /// The open preview, above the candidates.
    fn render_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, preview) = self.preview.as_ref()?;
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let item = self.pool.as_ref().and_then(|pool| pool.item(*open))?;
        let body: AnyElement = match preview {
            Preview::Loading => h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_body()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::PoolPreviewLoading)),
                )
                .into_any_element(),
            Preview::Shown(image) => div()
                .w_full()
                .h(kit::fixed(PREVIEW_HEIGHT))
                .rounded_md()
                .overflow_hidden()
                .bg(theme.muted)
                .child(
                    img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element(),
            Preview::Failed(why) => kit::notice(
                Tone::Warning,
                match why {
                    // The key and the limit read the same as for a search.
                    BankFailure::NoKey | BankFailure::KeyRefused | BankFailure::Limit => bardo
                        .text_with(
                            Text::PoolBankFailed(*why),
                            &[("bank", &bardo.bank_name(item.candidate.bank))],
                        ),
                    BankFailure::Unreachable | BankFailure::Answer => bardo.text_with(
                        Text::PoolPreviewFailed,
                        &[("bank", &bardo.bank_name(item.candidate.bank))],
                    ),
                },
                cx,
            )
            .into_any_element(),
        };
        Some(
            kit::well(cx)
                .p_3()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .child(div().flex_1().min_w_0().child(kit::section_heading(
                            if item.candidate.title.is_empty() {
                                tr(bardo, Text::PoolUntitled)
                            } else {
                                SharedString::from(item.candidate.title.clone())
                            },
                        )))
                        .child(
                            kit::button(
                                "pool-preview-close",
                                tr(bardo, Text::PoolPreviewClose),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.preview = None;
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(body)
                .when(item.candidate.kind == FoundKind::Footage, |well| {
                    well.child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::PoolPreviewStill)),
                    )
                })
                .into_any_element(),
        )
    }

    /// A card's place in its row: it grows from [`CARD_MIN`] to fill the
    /// row with its neighbours.
    fn card_slot() -> Div {
        div()
            .flex_1()
            .flex_basis(kit::scaled(CARD_MIN))
            .min_w(kit::scaled(CARD_MIN))
            .max_w(kit::scaled(CARD_MAX))
    }

    /// A grid of candidate cards: a row's cards are as tall as its
    /// tallest, so the grid has no holes, and empty slots after the last
    /// card keep a short last row's cards as wide as the rows above.
    fn grid(cards: Vec<AnyElement>) -> Div {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_x_3()
            .children(
                cards
                    .into_iter()
                    .map(|card| Self::card_slot().flex().pb_3().child(card)),
            )
            .children((0..GRID_FILL).map(|_| Self::card_slot()))
    }

    /// The candidates, the hidden and rejected ones on request, and under
    /// them the banks' own credit where their results appear.
    fn render_pool(&self, cx: &mut Context<Self>) -> AnyElement {
        let pool = self.pool.clone().unwrap_or_default();
        let cards = |items: &[PoolItem], cx: &mut Context<Self>| -> Vec<AnyElement> {
            items
                .iter()
                .map(|item| self.render_candidate(item, cx))
                .collect()
        };
        let shown = cards(&pool.shown, cx);
        let watermarked = if self.show_watermarked {
            cards(&pool.watermarked, cx)
        } else {
            Vec::new()
        };
        let rejected = if self.show_rejected {
            cards(&pool.rejected, cx)
        } else {
            Vec::new()
        };
        let preview = self.render_preview(cx);
        let bardo = self.bardo.read(cx);
        // Pexels and Pixabay ask to be named, with a link, where their
        // results appear.
        let credits: Vec<AnyElement> = [BankCode::Pexels, BankCode::Pixabay]
            .into_iter()
            .filter(|bank| pool.shows(*bank))
            .map(|bank| {
                let home = bank.home();
                let text = if bank == BankCode::Pexels {
                    Text::PoolCreditPexels
                } else {
                    Text::PoolCreditPixabay
                };
                kit::link(
                    ("pool-bank-credit", usize::from(bank == BankCode::Pixabay)),
                    tr(bardo, text),
                )
                .on_click(move |_, _, cx| cx.open_url(home))
                .into_any_element()
            })
            .collect();
        let rejected_count = pool.rejected.len();
        let watermarked_count = pool.watermarked.len();
        let toggle = |id: &'static str, label: String| kit::button(id, label, kit::Rank::Quiet);
        v_flex()
            .gap_3()
            .when(pool.shown.is_empty(), |column| {
                column.child(Self::small(tr(bardo, Text::PoolNone), cx))
            })
            .when(pool.hidden > 0, |column| {
                column.child(Self::small(
                    if pool.hidden == 1 {
                        bardo.text(Text::PoolHiddenOne).into_owned()
                    } else {
                        bardo.text_with(Text::PoolHidden, &[("count", &pool.hidden.to_string())])
                    },
                    cx,
                ))
            })
            .children(preview)
            .when(!shown.is_empty(), |column| column.child(Self::grid(shown)))
            .when(watermarked_count > 0, |column| {
                column.child(
                    h_flex().child(kit::line_start(
                        toggle(
                            "pool-show-watermarked",
                            if self.show_watermarked {
                                bardo.text(Text::PoolHideWatermarked).into_owned()
                            } else if watermarked_count == 1 {
                                bardo.text(Text::PoolShowWatermarkedOne).into_owned()
                            } else {
                                bardo.text_with(
                                    Text::PoolShowWatermarked,
                                    &[("count", &watermarked_count.to_string())],
                                )
                            },
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.show_watermarked = !this.show_watermarked;
                                this.editing_look = None;
                                cx.notify();
                            },
                        )),
                    )),
                )
            })
            .when(!watermarked.is_empty(), |column| {
                column.child(Self::grid(watermarked))
            })
            .when(rejected_count > 0, |column| {
                column.child(
                    h_flex().child(kit::line_start(
                        toggle(
                            "pool-show-rejected",
                            if self.show_rejected {
                                bardo.text(Text::PoolHideRejected).into_owned()
                            } else {
                                bardo.text_with(
                                    Text::PoolShowRejected,
                                    &[("count", &rejected_count.to_string())],
                                )
                            },
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.show_rejected = !this.show_rejected;
                                this.editing_look = None;
                                cx.notify();
                            },
                        )),
                    )),
                )
            })
            .when(!rejected.is_empty(), |column| {
                column.child(Self::grid(rejected))
            })
            .when(!credits.is_empty(), |column| {
                column.child(h_flex().flex_wrap().gap_x_3().children(credits))
            })
            .into_any_element()
    }
}

/// `m:ss` of a footage's length.
fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Render for MediaPoolPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let said = self.render_said(cx);
        let terms = self.render_terms(cx);
        let term_form = self.render_term_form(cx);
        let search = self.render_search(cx);
        let review = self.render_review(cx);
        let status = self.render_status(cx);
        let pool = self.render_pool(cx);
        let bardo = self.bardo.read(cx);
        let ask = self.review_ask.as_ref().map(|estimate| {
            budget_question(
                "pool-review-budget",
                bardo,
                estimate,
                cx,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.review(BudgetConsent::Confirmed, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.review_ask = None;
                    cx.notify();
                }),
            )
        });
        let count = self.pool.as_ref().map_or(0, |pool| pool.shown.len());
        // The bar the candidates are found and reviewed from: the terms,
        // then the two runs with their cost, then a line each for what
        // they say.
        let bar = v_flex()
            .gap_2()
            .pb_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(kit::anchor(
                TourAnchor::Control(Control::DossierMediaTerms),
                terms,
            ))
            .children(term_form)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_2()
                    .items_center()
                    .child(kit::anchor(
                        TourAnchor::Control(Control::DossierBankSearch),
                        search,
                    ))
                    .child(kit::anchor(
                        TourAnchor::Control(Control::DossierMediaReview),
                        review,
                    )),
            )
            .children(ask)
            .children(status);
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                kit::section_heading(tr(bardo, Text::PoolCandidatesTitle))
                    .when(count > 0, |heading| {
                        heading.child(Self::small(count.to_string(), cx))
                    }),
            )
            .children(said)
            .child(bar)
            .child(kit::anchor(TourAnchor::Control(Control::DossierPool), pool))
    }
}
