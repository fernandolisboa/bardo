//! The media terms and the media pool on a dossier's Media tab (#440):
//! the terms the banks are searched with, *Search the banks* with what the
//! last search found and left out, and the candidates, each with its
//! thumbnail, bank and licence, to approve, reject, preview or open; and
//! *Review the candidates* (#441), whose summary, fit, warnings and look
//! line each reviewed candidate then shows, with the look line editable.
//! Rules and storage live in `bardo_app`; this file maps them to the
//! screen.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bardo_app::bardo_domain::{
    BankCode, BankFailure, CandidateId, CandidateState, FoundKind, LookProblem, MAX_MEDIA_TERMS,
    MediaTerm, PoolError, VideoProjectId, Warning, is_https, on_a_network,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, Download, GuidePlace, MediaPool, MediaReviewError,
    MediaReviewPlan, PoolItem, SettingsTab, SpendEstimate, Text, TourAnchor,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, Image, ImageFormat, ObjectFit, SharedString, Task, Window,
    div, img, px,
};

use crate::guide;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, estimate_note};

/// How often the panel looks for a search or a download that moved.
const POLL_EVERY: Duration = Duration::from_millis(400);

/// A candidate's tile width; its thumbnail is 3:2 inside it.
const TILE_WIDTH: f32 = 200.0;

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
    /// Missing thumbnails being fetched, and what stops it.
    fetching: Option<(Task<()>, Arc<AtomicBool>)>,
    /// Thumbnails were fetched again since the pool last changed.
    fetched: bool,
    revision: u64,
    _poll: Task<()>,
}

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

    fn approve(&mut self, candidate: CandidateId, cx: &mut Context<Self>) {
        let Some(video) = self.video else { return };
        self.said = match self.bardo.read(cx).approve_candidate(video, candidate) {
            Ok(_) => Some(Said::Done(Text::PoolApproved)),
            Err(error) => Some(Said::Error(error.message())),
        };
        self.reload(cx);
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
        self.reload(cx);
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
        self.reload(cx);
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
            match said {
                Said::Done(text) => kit::notice(Tone::Success, tr(bardo, text), cx),
                Said::Error(text) => kit::notice(Tone::Danger, tr(bardo, text), cx),
            }
            .into_any_element()
        })
    }

    /// The media terms, each tickable for the next search, editable and
    /// removable, and a row to add one.
    fn render_terms(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let muted = |text: Text| {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, text))
        };
        let heading = h_flex()
            .gap_1()
            .items_center()
            .child(kit::section_heading(tr(bardo, Text::PoolTermsTitle)))
            .child(guide::info(
                bardo,
                "pool-terms-info",
                tr(bardo, Text::PoolTermsHint),
                guide::refs::DOSSIER_MEDIA_TERMS,
            ));
        let card = kit::card(cx).p_4().gap_3().child(heading);
        let Some(terms) = self.terms.as_ref() else {
            return card
                .child(muted(Text::PoolTermsNoDossier))
                .into_any_element();
        };
        let busy = self.dossier_busy;
        let rows = terms.iter().enumerate().map(|(at, term)| {
            let editing = self.editing == Some(at);
            let act = |id: &'static str, label: Text| {
                Button::new((id, at))
                    .xsmall()
                    .ghost()
                    .label(tr(bardo, label))
                    .disabled(busy)
            };
            let body: AnyElement =
                if editing {
                    v_flex()
                        .gap_1()
                        .child(Input::new(&self.edit_term).small())
                        .child(Input::new(&self.edit_shows).small())
                        .child(
                            h_flex()
                                .gap_1()
                                .child(act("pool-term-save", Text::DossierSave).on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.save_term(cx)),
                                ))
                                .child(
                                    act("pool-term-cancel", Text::DossierCancel)
                                        .disabled(false)
                                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.editing = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .into_any_element()
                } else {
                    v_flex()
                        .gap_0p5()
                        .child(
                            Checkbox::new(("pool-term-tick", at))
                                .label(term.term.clone())
                                .checked(self.ticked.contains(&at))
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    if *checked {
                                        this.ticked.insert(at);
                                    } else {
                                        this.ticked.remove(&at);
                                    }
                                    cx.notify();
                                })),
                        )
                        .when(!term.shows.is_empty(), |column| {
                            column.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(term.shows.clone()),
                            )
                        })
                        .child(
                            h_flex()
                                .gap_1()
                                .child(act("pool-term-edit", Text::DossierEdit).on_click(
                                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                                        this.edit_term(at, window, cx)
                                    }),
                                ))
                                .child(act("pool-term-remove", Text::PoolTermRemove).on_click(
                                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.remove_term(at, cx)
                                    }),
                                )),
                        )
                        .into_any_element()
                };
            div()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .child(body)
        });
        let add = v_flex()
            .gap_1()
            .child(Input::new(&self.new_term).small().disabled(busy))
            .child(Input::new(&self.new_shows).small().disabled(busy))
            .child(
                h_flex().child(
                    Button::new("pool-term-add")
                        .small()
                        .outline()
                        .label(tr(bardo, Text::PoolTermAdd))
                        .disabled(busy || terms.len() >= MAX_MEDIA_TERMS)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.add_term(window, cx)
                        })),
                ),
            );
        card.child(muted(Text::PoolTermsHint))
            .when(terms.is_empty(), |card| {
                card.child(muted(Text::PoolTermsNone))
            })
            .child(v_flex().children(rows))
            .child(add)
            .into_any_element()
    }

    /// *Search the banks*, the banks it searches, and what the last search
    /// found and left out.
    fn render_search(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let small = |text: String| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let pool = self.pool.clone().unwrap_or_default();
        let has_terms = self.terms.as_ref().is_some_and(|terms| !terms.is_empty());
        let label = if self.ticked.is_empty() {
            bardo.text(Text::PoolSearch).into_owned()
        } else if self.ticked.len() == 1 {
            bardo.text(Text::PoolSearchTickedOne).into_owned()
        } else {
            bardo.text_with(
                Text::PoolSearchTicked,
                &[("count", &self.ticked.len().to_string())],
            )
        };
        let banks: Vec<&str> = pool.banks_on.iter().map(|bank| bank.name()).collect();
        let tally = &pool.tally;
        let mut lines: Vec<String> = Vec::new();
        if tally.finished_at.is_some() {
            lines.push(if tally.added == 1 {
                bardo.text(Text::PoolTallyAddedOne).into_owned()
            } else {
                bardo.text_with(Text::PoolTallyAdded, &[("count", &tally.added.to_string())])
            });
            for (count, text) in [
                (tally.left_out.licence, Text::PoolLeftLicence),
                (tally.left_out.networks, Text::PoolLeftNetworks),
                (tally.left_out.hosts, Text::PoolLeftHosts),
                (tally.left_out.known, Text::PoolLeftKnown),
            ] {
                if count > 0 {
                    lines.push(bardo.text_with(text, &[("count", &count.to_string())]));
                }
            }
        }
        let failures: Vec<AnyElement> = tally
            .failed
            .iter()
            .map(|(bank, why)| {
                kit::notice(
                    Tone::Warning,
                    bardo.text_with(Text::PoolBankFailed(*why), &[("bank", bank.name())]),
                    cx,
                )
                .into_any_element()
            })
            .collect();
        let searching = pool.searching.map(|progress| {
            h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(small(bardo.text_with(
                    Text::PoolSearchingNow,
                    &[("percent", &progress.percent().to_string())],
                )))
        });
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::PoolTitle)))
                    .child(guide::info(
                        bardo,
                        "pool-info",
                        tr(bardo, Text::PoolHint),
                        guide::refs::DOSSIER_MEDIA_POOL,
                    )),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::PoolHint)),
            )
            .child(if banks.is_empty() {
                v_flex()
                    .gap_1()
                    .child(kit::notice(
                        Tone::Warning,
                        tr(bardo, Text::PoolNoBanksOn),
                        cx,
                    ))
                    .child(
                        h_flex().child(
                            Button::new("pool-open-banks")
                                .small()
                                .outline()
                                .label(tr(bardo, Text::PoolOpenBanks))
                                .on_click(|_, window, cx| {
                                    guide::go(
                                        GuidePlace::Settings(SettingsTab::MediaBanks),
                                        window,
                                        cx,
                                    )
                                }),
                        ),
                    )
                    .into_any_element()
            } else {
                small(bardo.text_with(Text::PoolBanksOn, &[("banks", &banks.join(", "))]))
                    .into_any_element()
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("pool-search")
                            .small()
                            .primary()
                            .label(label)
                            .disabled(!has_terms || banks.is_empty() || pool.searching.is_some())
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.search(cx))),
                    )
                    .child(kit::status(Tone::Success, tr(bardo, Text::PoolFree), cx))
                    .children(searching),
            )
            .children(lines.into_iter().map(small))
            .children(failures)
            .into_any_element()
    }

    /// *Review the candidates*: what it reads and costs, how far a run got,
    /// and the question asked past a budget.
    fn render_review(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let small = |text: String| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let pool = self.pool.clone().unwrap_or_default();
        let plan = self.review_plan.as_ref();
        let reviewing = pool.reviewing;
        let label = match plan.map_or(0, |plan| plan.candidates) {
            1 => bardo.text(Text::ReviewRunOne).into_owned(),
            0 => bardo.text(Text::ReviewTitle).into_owned(),
            count => bardo.text_with(Text::ReviewRun, &[("count", &count.to_string())]),
        };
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
        let progress = reviewing.map(|progress| {
            h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(small(bardo.text_with(
                    Text::ReviewRunningNow,
                    &[("percent", &progress.percent().to_string())],
                )))
        });
        let any_reviewed = pool
            .shown
            .iter()
            .chain(&pool.watermarked)
            .any(|item| item.candidate.review.is_some());
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::ReviewTitle)))
                    .child(guide::info(
                        bardo,
                        "pool-review-info",
                        tr(bardo, Text::ReviewHint),
                        guide::refs::DOSSIER_MEDIA_REVIEW,
                    )),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::ReviewHint)),
            )
            .children(ask)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("pool-review")
                            .small()
                            .primary()
                            .label(label)
                            .loading(reviewing.is_some())
                            .disabled(
                                plan.is_none() || reviewing.is_some() || self.review_ask.is_some(),
                            )
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.review(BudgetConsent::Ask, cx)
                            })),
                    )
                    .children(progress),
            )
            .children(
                plan.filter(|_| reviewing.is_none())
                    .and_then(|plan| estimate_note(bardo, &plan.estimate, Text::ReviewCost, cx)),
            )
            .children(plan.filter(|plan| plan.left > 0).map(|plan| {
                small(if plan.left == 1 {
                    bardo.text(Text::ReviewLeftOne).into_owned()
                } else {
                    bardo.text_with(Text::ReviewLeft, &[("count", &plan.left.to_string())])
                })
            }))
            .when(
                plan.is_none() && reviewing.is_none() && any_reviewed,
                |card| card.child(small(bardo.text(Text::ReviewAllDone).into_owned())),
            )
            .into_any_element()
    }

    /// What the review wrote of a candidate: its fit and why, what it
    /// shows, the entries it illustrates and its look line, editable.
    fn render_reviewed(&self, item: &PoolItem, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = item.candidate.review.as_ref()?;
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let id = item.candidate.id;
        let ix = id.as_uuid().as_u128() as usize;
        let small = |text: String| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let fit_tone = match review.fit {
            70.. => Tone::Success,
            40.. => Tone::Info,
            _ => Tone::Warning,
        };
        let look: AnyElement = if self.editing_look == Some(id) {
            v_flex()
                .gap_1()
                .child(Input::new(&self.look_input).small())
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new(("pool-look-save", ix))
                                .xsmall()
                                .primary()
                                .label(tr(bardo, Text::DossierSave))
                                .on_click(
                                    cx.listener(|this, _: &ClickEvent, _, cx| this.save_look(cx)),
                                ),
                        )
                        .child(
                            Button::new(("pool-look-cancel", ix))
                                .xsmall()
                                .ghost()
                                .label(tr(bardo, Text::DossierCancel))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.editing_look = None;
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element()
        } else {
            v_flex()
                .gap_0p5()
                .when(!review.look.is_empty(), |column| {
                    column.child(small(
                        bardo.text_with(Text::ReviewLook, &[("look", &review.look)]),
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
                    kit::notice(Tone::Warning, text, cx).text_xs()
                }))
                .child(
                    h_flex().child(
                        Button::new(("pool-look-edit", ix))
                            .xsmall()
                            .ghost()
                            .label(tr(bardo, Text::ReviewLookEdit))
                            // One look line is edited at a time.
                            .disabled(self.editing_look.is_some())
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.edit_look(id, window, cx)
                            })),
                    ),
                )
                .into_any_element()
        };
        Some(
            v_flex()
                .gap_1()
                .child(h_flex().child(kit::status(
                    fit_tone,
                    bardo.text_with(Text::ReviewFit, &[("fit", &review.fit.to_string())]),
                    cx,
                )))
                .when(!review.reason.is_empty(), |column| {
                    column.child(small(review.reason.clone()))
                })
                .when(!review.summary.is_empty(), |column| {
                    column.child(div().text_xs().child(review.summary.clone()))
                })
                .when(!item.illustrates.is_empty(), |column| {
                    column.child(small(bardo.text_with(
                        Text::ReviewIllustrates,
                        &[("names", &item.illustrates.join(", "))],
                    )))
                })
                .child(look)
                .into_any_element(),
        )
    }

    /// One candidate: its thumbnail, title, author, bank, licence and
    /// kind, where its file is, and what can be done to it.
    fn render_candidate(&self, item: &PoolItem, cx: &mut Context<Self>) -> AnyElement {
        let reviewed = self.render_reviewed(item, cx);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let candidate = &item.candidate;
        let id = candidate.id;
        let ix = id.as_uuid().as_u128() as usize;
        let small = |text: String| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let picture = div()
            .w_full()
            .h(px(TILE_WIDTH * 2.0 / 3.0))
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
                None => small(bardo.text(Text::PoolNoThumbnail).into_owned()).into_any_element(),
            });
        let kind = match (candidate.kind, candidate.seconds) {
            (FoundKind::Footage, Some(seconds)) => {
                bardo.text_with(Text::PoolFootageLength, &[("length", &clock(seconds))])
            }
            (FoundKind::Footage, None) => bardo.text(Text::DeclaredKindFootage).into_owned(),
            (FoundKind::Picture, _) => bardo.text(Text::DeclaredKindPicture).into_owned(),
        };
        let author = if candidate.author.is_empty() {
            String::new()
        } else {
            bardo.text_with(Text::PoolBy, &[("author", &candidate.author)])
        };
        let state: Option<(Tone, Text)> = match (candidate.state, item.download) {
            (_, Download::Done) => Some((Tone::Success, Text::PoolInProject)),
            (_, Download::Running) => Some((Tone::Info, Text::PoolDownloadingNow)),
            (_, Download::Failed) => Some((Tone::Danger, Text::PoolDownloadFailed)),
            (_, Download::Wanted) => Some((Tone::Info, Text::PoolApprovedState)),
            (CandidateState::Rejected, _) => Some((Tone::Neutral, Text::PoolRejectedState)),
            _ => match item.not_approvable {
                Some(PoolError::NeedsReview) => Some((Tone::Neutral, Text::PoolWaitsReview)),
                Some(PoolError::WarnedOfLogo) => Some((Tone::Warning, Text::PoolWarnedLogoState)),
                _ => None,
            },
        };
        // The bank's restrictions have a line of their own.
        let warnings: Vec<AnyElement> = candidate
            .warnings()
            .into_iter()
            .filter(|warning| *warning != Warning::Restriction)
            .map(|warning| {
                kit::status(Tone::Warning, tr(bardo, Text::WarningName(warning)), cx)
                    .into_any_element()
            })
            .collect();
        let page = candidate.page.clone();
        let can_approve = item.not_approvable.is_none();
        let actions =
            h_flex()
                .flex_wrap()
                .gap_1()
                .when(
                    candidate.state != CandidateState::Approved && can_approve,
                    |row| {
                        row.child(
                            Button::new(("pool-approve", ix))
                                .xsmall()
                                .primary()
                                .label(tr(bardo, Text::PoolApprove))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.approve(id, cx)
                                })),
                        )
                    },
                )
                .when(
                    matches!(item.download, Download::Failed | Download::Wanted),
                    |row| {
                        row.child(
                            Button::new(("pool-download", ix))
                                .xsmall()
                                .outline()
                                .label(tr(bardo, Text::PoolDownloadAgain))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.download(id, cx)
                                })),
                        )
                    },
                )
                .when(
                    candidate.state != CandidateState::Rejected && item.download != Download::Done,
                    |row| {
                        row.child(
                            Button::new(("pool-reject", ix))
                                .xsmall()
                                .ghost()
                                .label(tr(bardo, Text::PoolReject))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.reject(id, cx)
                                })),
                        )
                    },
                )
                .child(
                    Button::new(("pool-preview", ix))
                        .xsmall()
                        .ghost()
                        .label(tr(bardo, Text::PoolPreview))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.open_preview(id, cx)
                        })),
                )
                // A page only opens over https: a package may carry any text.
                .when(is_https(&page) && !on_a_network(&page), |row| {
                    row.child(
                        Button::new(("pool-page", ix))
                            .xsmall()
                            .ghost()
                            .label(tr(bardo, Text::PoolOpenPage))
                            .on_click(move |_, _, cx| cx.open_url(&page)),
                    )
                });
        v_flex()
            .w(px(TILE_WIDTH))
            .flex_none()
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .child(picture)
            .child(
                div()
                    .text_sm()
                    .min_w_0()
                    .child(if candidate.title.is_empty() {
                        bardo.text(Text::PoolUntitled).into_owned()
                    } else {
                        candidate.title.clone()
                    }),
            )
            .when(!author.is_empty(), |tile| tile.child(small(author)))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(kit::status(Tone::Neutral, candidate.bank.name(), cx))
                    .child(kit::status(
                        Tone::Neutral,
                        tr(bardo, Text::LicenceName(candidate.licence)),
                        cx,
                    ))
                    .child(kit::status(Tone::Neutral, kind, cx)),
            )
            .when(!candidate.restrictions.is_empty(), |tile| {
                tile.child(small(bardo.text_with(
                    Text::PoolRestrictions,
                    &[("restrictions", &candidate.restrictions.join("; "))],
                )))
            })
            .when(!warnings.is_empty(), |tile| {
                tile.child(h_flex().flex_wrap().gap_1().children(warnings))
            })
            .children(state.map(|(tone, text)| kit::status(tone, tr(bardo, text), cx)))
            .children(reviewed)
            .child(actions)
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
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::PoolPreviewLoading)),
                )
                .into_any_element(),
            Preview::Shown(image) => div()
                .w_full()
                .h(px(TILE_WIDTH * 2.0))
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
                            &[("bank", item.candidate.bank.name())],
                        ),
                    BankFailure::Unreachable | BankFailure::Answer => bardo.text_with(
                        Text::PoolPreviewFailed,
                        &[("bank", item.candidate.bank.name())],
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
                            Button::new("pool-preview-close")
                                .xsmall()
                                .ghost()
                                .label(tr(bardo, Text::PoolPreviewClose))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.preview = None;
                                    cx.notify();
                                })),
                        ),
                )
                .child(body)
                .when(item.candidate.kind == FoundKind::Footage, |well| {
                    well.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, Text::PoolPreviewStill)),
                    )
                })
                .into_any_element(),
        )
    }

    /// The candidates, with the banks' own credit where their results
    /// appear, and the rejected ones on request.
    fn render_pool(&self, cx: &mut Context<Self>) -> AnyElement {
        let pool = self.pool.clone().unwrap_or_default();
        let shown: Vec<AnyElement> = pool
            .shown
            .iter()
            .map(|item| self.render_candidate(item, cx))
            .collect();
        let watermarked: Vec<AnyElement> = if self.show_watermarked {
            pool.watermarked
                .iter()
                .map(|item| self.render_candidate(item, cx))
                .collect()
        } else {
            Vec::new()
        };
        let rejected: Vec<AnyElement> = if self.show_rejected {
            pool.rejected
                .iter()
                .map(|item| self.render_candidate(item, cx))
                .collect()
        } else {
            Vec::new()
        };
        let preview = self.render_preview(cx);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let small = |text: String| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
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
                Button::new(("pool-bank-credit", bank as usize))
                    .xsmall()
                    .ghost()
                    .label(tr(bardo, text))
                    .on_click(move |_, _, cx| cx.open_url(home))
                    .into_any_element()
            })
            .collect();
        let rejected_count = pool.rejected.len();
        let watermarked_count = pool.watermarked.len();
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::PoolCandidatesTitle)))
            .when(!credits.is_empty(), |card| {
                card.child(h_flex().flex_wrap().gap_1().children(credits))
            })
            .when(pool.shown.is_empty(), |card| {
                card.child(small(bardo.text(Text::PoolNone).into_owned()))
            })
            .when(pool.hidden > 0, |card| {
                card.child(small(if pool.hidden == 1 {
                    bardo.text(Text::PoolHiddenOne).into_owned()
                } else {
                    bardo.text_with(Text::PoolHidden, &[("count", &pool.hidden.to_string())])
                }))
            })
            .children(preview)
            .child(h_flex().flex_wrap().items_start().gap_3().children(shown))
            .when(watermarked_count > 0, |card| {
                card.child(
                    h_flex().child(
                        Button::new("pool-show-watermarked")
                            .xsmall()
                            .ghost()
                            .label(if self.show_watermarked {
                                bardo.text(Text::PoolHideWatermarked).into_owned()
                            } else if watermarked_count == 1 {
                                bardo.text(Text::PoolShowWatermarkedOne).into_owned()
                            } else {
                                bardo.text_with(
                                    Text::PoolShowWatermarked,
                                    &[("count", &watermarked_count.to_string())],
                                )
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.show_watermarked = !this.show_watermarked;
                                this.editing_look = None;
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .children(watermarked),
            )
            .when(rejected_count > 0, |card| {
                card.child(
                    h_flex().child(
                        Button::new("pool-show-rejected")
                            .xsmall()
                            .ghost()
                            .label(if self.show_rejected {
                                bardo.text(Text::PoolHideRejected).into_owned()
                            } else {
                                bardo.text_with(
                                    Text::PoolShowRejected,
                                    &[("count", &rejected_count.to_string())],
                                )
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.show_rejected = !this.show_rejected;
                                this.editing_look = None;
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .children(rejected),
            )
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
        let search = self.render_search(cx);
        let review = self.render_review(cx);
        let pool = self.render_pool(cx);
        v_flex()
            .gap_4()
            .children(said)
            .child(kit::anchor(
                TourAnchor::Control(Control::DossierMediaTerms),
                terms,
            ))
            .child(kit::anchor(
                TourAnchor::Control(Control::DossierBankSearch),
                search,
            ))
            .child(kit::anchor(
                TourAnchor::Control(Control::DossierMediaReview),
                review,
            ))
            .child(kit::anchor(TourAnchor::Control(Control::DossierPool), pool))
    }
}
