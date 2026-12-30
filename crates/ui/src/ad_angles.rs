//! The Ad angles tab of a product: the ways an ad for it could speak to
//! one channel's audience. It says what the product still lacks, starts
//! a run in which Claude proposes angles and the decision engine ranks
//! them (with its estimate and the budget question), and lists the
//! angles for review: edit, discard, or approve one into an ad project.
//! A global product's angles may instead speak to a loose audience the
//! user describes (#692): the **For** picker offers them under *No
//! project*, and approving one of their angles starts a loose ad.
//! Rules, storage and the job live in `bardo_app`; this file maps them
//! to the screen.

mod audience;

use std::time::Duration;

use bardo_app::bardo_domain::{
    AdAngleFieldError, AdAngleId, AdFramework, AngleTarget, ClaimId, JobKind, JobState, ProductId,
    ProjectId, ThemeStatus, VideoProjectId,
};
use bardo_app::{
    AD_ANGLES_PER_RUN, AdAngleDraft, AdAngleError, AdAngleRow, AdAnglesView, AngleVideo, Bardo,
    BudgetConsent, Control, SpendEstimate, Text, TourAnchor,
};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, ScrollHandle, SharedString, Subscription,
    Task, Window, div,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::spend::{budget_question, usual_price};
use crate::themes::{reason, sureness};

/// How often a run in progress is checked.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// How wide the name of a part of an angle is, so the parts line up.
const PART_NAME_WIDTH: f32 = 92.;

/// Below this the tags of an angle wrap under its title.
const ANGLE_TITLE_MIN_WIDTH: f32 = 260.;

/// The user asked to see an ad project: the one an angle started, in
/// the place it is now.
pub struct OpenProject {
    pub video: VideoProjectId,
    pub opens: Opens,
}

/// What the shell opens first to show an angle's video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opens {
    /// The open project holds it: a channel's angle.
    Here,
    /// *No project*: a loose ad (#692).
    NoProject,
    /// The project a loose ad moved into.
    Project(ProjectId),
}

impl OpenProject {
    /// The video an approved angle started, where it is now; `None` once
    /// it was deleted.
    fn of(row: &AdAngleRow) -> Option<Self> {
        let opens = match &row.video {
            None => Opens::Here,
            Some(AngleVideo::Loose(_)) => Opens::NoProject,
            Some(AngleVideo::Moved { project, .. }) => Opens::Project(*project),
            Some(AngleVideo::Deleted) => return None,
        };
        Some(Self {
            video: row.project?,
            opens,
        })
    }
}

impl EventEmitter<OpenProject> for AnglesSection {}

/// An angle being edited: what is not typed in a field, and what the
/// last save refused.
struct AngleEdit {
    id: AdAngleId,
    framework: AdFramework,
    claims: Vec<ClaimId>,
    errors: Vec<AdAngleFieldError>,
}

pub struct AnglesSection {
    bardo: Entity<Bardo>,
    /// The scroll of the form the tab sits in, so a tour finds its parts.
    scroll: ScrollHandle,
    /// The product on show; `None` while creating one.
    product: Option<ProductId>,
    /// The channel or loose audience picked; `None` shows the first one.
    target: Option<AngleTarget>,
    view: Option<AdAnglesView>,
    load_failed: bool,
    editing: Option<AngleEdit>,
    title: Entity<InputState>,
    angle: Entity<TextareaState>,
    segment: Entity<InputState>,
    hook: Entity<InputState>,
    /// A run past the budget, waiting for the user's answer: whether it
    /// only ranks, and what it would cost.
    ask: Option<(bool, SpendEstimate)>,
    error: Option<Text>,
    /// The angle the error is about, so it shows on that angle's card;
    /// `None` when it is about a run.
    error_on: Option<AdAngleId>,
    /// The ad project the last approval started.
    started: Option<VideoProjectId>,
    /// *New audience…* or *Edit the audience*, while open.
    audience_form: Option<audience::AudienceForm>,
    /// The audience on show waits for the user to confirm its deletion.
    deleting: bool,
    /// *Start a loose ad*, asked on an audience's angle.
    approving: Option<audience::ApproveForm>,
    revision: u64,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl AnglesSection {
    pub fn new(
        bardo: Entity<Bardo>,
        scroll: ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = cx.new(|cx| InputState::new(window, cx));
        let angle = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 8));
        let segment = cx.new(|cx| InputState::new(window, cx));
        let hook = cx.new(|cx| InputState::new(window, cx));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let subscriptions = vec![
            cx.subscribe(&title, |this, _, event, cx| this.typed(event, cx)),
            cx.subscribe(&angle, |this, _, event, cx| this.typed(event, cx)),
            cx.subscribe(&segment, |this, _, event, cx| this.typed(event, cx)),
            cx.subscribe(&hook, |this, _, event, cx| this.typed(event, cx)),
        ];
        let revision = bardo.read(cx).jobs_revision();
        Self {
            bardo,
            scroll,
            product: None,
            target: None,
            view: None,
            load_failed: false,
            editing: None,
            title,
            angle,
            segment,
            hook,
            ask: None,
            error: None,
            error_on: None,
            started: None,
            audience_form: None,
            deleting: false,
            approving: None,
            revision,
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the angles of `product` as they are stored, or the note to
    /// save the product first.
    pub fn show(&mut self, product: Option<ProductId>, cx: &mut Context<Self>) {
        if self.product != product {
            self.product = product;
            self.target = None;
            self.editing = None;
            self.audience_form = None;
        }
        self.deleting = false;
        self.approving = None;
        // What the last visit asked or said is over: the product, its
        // sheet or its budget may have changed since.
        self.ask = None;
        self.error = None;
        self.error_on = None;
        self.started = None;
        self.load(cx);
        cx.notify();
    }

    /// Shows `product`'s angles for its first audience, or opens the new
    /// audience form when it has none (*New ad…* on Videos, ADR-0064).
    pub fn show_new_ad(&mut self, product: ProductId, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Some(product), cx);
        let first = self
            .view
            .as_ref()
            .filter(|view| view.audiences_offered)
            .map(|view| view.audiences.first().map(|audience| audience.id));
        match first {
            Some(Some(audience)) => self.pick_target(AngleTarget::Audience(audience), cx),
            Some(None) => self.open_audience_form(None, window, cx),
            None => {}
        }
    }

    fn typed(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change)
            && let Some(editing) = self.editing.as_mut()
            && !editing.errors.is_empty()
        {
            editing.errors.clear();
            cx.notify();
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(product) = self.product else {
            self.view = None;
            self.load_failed = false;
            return;
        };
        match self.bardo.read(cx).ad_angles(product, self.target) {
            Ok(view) => {
                self.target = view.target;
                // An angle that left the list (discarded, approved) has
                // nothing left to edit.
                if self.editing.as_ref().is_some_and(|editing| {
                    !view.angles.iter().any(|row| {
                        row.angle.id == editing.id && row.angle.status() == ThemeStatus::Suggested
                    })
                }) {
                    self.editing = None;
                }
                if self.approving.as_ref().is_some_and(|form| {
                    !view.angles.iter().any(|row| {
                        row.angle.id == form.angle && row.angle.status() == ThemeStatus::Suggested
                    })
                }) {
                    self.approving = None;
                }
                self.view = Some(view);
                self.load_failed = false;
            }
            // The channel or audience picked is gone: the first one, then.
            Err(AdAngleError::ChannelNotFound | AdAngleError::AudienceNotFound)
                if self.target.is_some() =>
            {
                self.target = None;
                self.load(cx);
            }
            Err(_) => {
                self.view = None;
                self.load_failed = true;
            }
        }
    }

    /// Reloads when a job moved: a run that ended shows its angles.
    fn poll(&mut self, cx: &mut Context<Self>) {
        if self.product.is_none() {
            return;
        }
        let revision = self.bardo.read(cx).jobs_revision();
        if revision != self.revision {
            self.revision = revision;
            self.load(cx);
            cx.notify();
        }
    }

    fn running(&self) -> bool {
        self.view
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .is_some_and(|job| job.state().is_active())
    }

    fn pick_target(&mut self, target: AngleTarget, cx: &mut Context<Self>) {
        self.deleting = false;
        self.audience_form = None;
        if self.target == Some(target) {
            // An edited audience reads again.
            self.load(cx);
            cx.notify();
            return;
        }
        self.target = Some(target);
        self.editing = None;
        self.approving = None;
        self.ask = None;
        self.error = None;
        self.error_on = None;
        self.started = None;
        self.load(cx);
        cx.notify();
    }

    /// Starts a run that proposes and ranks angles, or one that only
    /// ranks the angles waiting; past the budget, asks first unless
    /// `consent` says the user already agreed.
    fn suggest(&mut self, rank_only: bool, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.ask = None;
        let (Some(product), Some(target)) = (self.product, self.target) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let started = if rank_only {
            bardo.rank_ad_angles(product, target, consent)
        } else {
            bardo.suggest_ad_angles(product, target, consent)
        };
        self.error_on = None;
        self.error = match started {
            Ok(_) => None,
            Err(AdAngleError::OverBudget(estimate)) => {
                self.ask = Some((rank_only, estimate));
                None
            }
            Err(error) => Some(error.message()),
        };
        self.started = None;
        self.load(cx);
        cx.notify();
    }

    fn start_edit(&mut self, row: &AdAngleRow, window: &mut Window, cx: &mut Context<Self>) {
        let draft = AdAngleDraft::of(row.angle.idea());
        self.title
            .update(cx, |input, cx| input.set_value(draft.title, window, cx));
        self.angle
            .update(cx, |input, cx| input.set_value(draft.angle, window, cx));
        self.segment
            .update(cx, |input, cx| input.set_value(draft.segment, window, cx));
        self.hook
            .update(cx, |input, cx| input.set_value(draft.hook, window, cx));
        self.editing = Some(AngleEdit {
            id: row.angle.id,
            framework: draft.framework,
            claims: draft.claims,
            errors: Vec::new(),
        });
        self.error = None;
        self.error_on = None;
        cx.notify();
    }

    /// The angle being edited as it is typed now.
    fn edited(&self, editing: &AngleEdit, cx: &App) -> AdAngleDraft {
        AdAngleDraft {
            title: self.title.read(cx).value().to_string(),
            angle: self.angle.read(cx).value().to_string(),
            framework: editing.framework,
            segment: self.segment.read(cx).value().to_string(),
            hook: self.hook.read(cx).value().to_string(),
            claims: editing.claims.clone(),
        }
    }

    /// Whether an angle or an audience typed here is not saved.
    pub fn unsaved(&self, cx: &App) -> bool {
        let angle = self.editing.as_ref().is_some_and(|editing| {
            (self.view.iter())
                .flat_map(|view| &view.angles)
                .find(|row| row.angle.id == editing.id)
                .is_some_and(|row| AdAngleDraft::of(row.angle.idea()) != self.edited(editing, cx))
        });
        angle || (self.audience_form.as_ref()).is_some_and(|form| form.typed(cx))
    }

    /// The first field typed in and not saved.
    pub fn to_save(&self, cx: &App) -> Option<kit::LeadTo> {
        if let Some(form) = self.audience_form.as_ref().filter(|form| form.typed(cx)) {
            return Some(form.to_save(cx));
        }
        self.editing.as_ref()?;
        Some(kit::LeadTo::field(&self.title, cx))
    }

    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_ref() else {
            return;
        };
        let draft = self.edited(editing, cx);
        let id = editing.id;
        let saved = self.bardo.read(cx).edit_ad_angle(id, &draft);
        match saved {
            Ok(_) => {
                self.editing = None;
                self.error = None;
                self.error_on = None;
            }
            Err(error) if !error.field_errors().is_empty() => {
                if let Some(editing) = self.editing.as_mut() {
                    editing.errors = error.field_errors().to_vec();
                }
            }
            Err(error) => {
                self.editing = None;
                self.error = Some(error.message());
                self.error_on = Some(id);
            }
        }
        self.load(cx);
        cx.notify();
    }

    fn discard(&mut self, id: AdAngleId, cx: &mut Context<Self>) {
        self.error = self
            .bardo
            .read(cx)
            .discard_ad_angle(id)
            .err()
            .map(|error| error.message());
        self.error_on = self.error.map(|_| id);
        self.started = None;
        self.load(cx);
        cx.notify();
    }

    fn approve(&mut self, id: AdAngleId, window: &mut Window, cx: &mut Context<Self>) {
        // An audience's angle starts a loose ad: *Settings from* first.
        if matches!(self.target, Some(AngleTarget::Audience(_))) {
            self.open_approve(id, window, cx);
            return;
        }
        match self.bardo.read(cx).approve_ad_angle(id) {
            Ok(project) => {
                self.error = None;
                self.error_on = None;
                self.started = Some(project.id);
            }
            Err(error) => {
                self.error = Some(error.message());
                self.error_on = Some(id);
            }
        }
        self.load(cx);
        cx.notify();
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::title(tr(bardo, Text::AdAnglesTitle)))
                    .child(guide::info(
                        bardo,
                        "ad-angles-info",
                        tr(bardo, Text::AdAnglesInfo),
                        guide::refs::PRODUCTS_ANGLES,
                    )),
            )
            .child(
                div()
                    .text_body()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::AdAnglesHint)),
            )
            .into_any_element()
    }

    /// Progress of a running job, or why the last one stopped.
    fn render_job(&self, view: &AdAnglesView, cx: &App) -> Option<AnyElement> {
        let job = view.job.as_ref()?;
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        match job.state() {
            JobState::Queued | JobState::Running => {
                let percent = job.progress().percent();
                let label = match job.kind() {
                    JobKind::AdAngleRanking => {
                        tr(bardo, Text::JobKindName(JobKind::AdAngleRanking))
                    }
                    _ => tr(bardo, Text::AdAnglesRunning),
                };
                Some(
                    v_flex()
                        .gap_1()
                        .child(div().text_body().child(label))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(div().flex_1().child(kit::progress(
                                    "ad-angles-progress",
                                    f32::from(percent),
                                    None,
                                    cx,
                                )))
                                .child(
                                    div()
                                        .text_caption()
                                        .text_color(theme.muted_foreground)
                                        .child(SharedString::from(format!("{percent}%"))),
                                ),
                        )
                        .into_any_element(),
                )
            }
            JobState::Failed => {
                let failure = job.failure()?;
                Some(
                    v_flex()
                        .gap_1()
                        .child(kit::notice(
                            Tone::Danger,
                            tr(bardo, Text::AdAnglesStopped),
                            cx,
                        ))
                        .child(kit::failure(
                            "ad-angles-failure-details",
                            tr(bardo, Text::JobFailureKindName(failure.kind)),
                            tr(bardo, Text::Details),
                            failure.detail.clone(),
                        ))
                        .into_any_element(),
                )
            }
            JobState::Cancelled | JobState::Done => None,
        }
    }

    /// **For**: the open project's channels under its name, then, for a
    /// global product, its loose audiences under *No project* and *New
    /// audience…*. The chosen one is drawn as a selection (#696); while a
    /// new audience is being described none is. Under the picker, the
    /// audience on show in one line, or the audience form in its place.
    fn render_for(
        &self,
        view: &AdAnglesView,
        running: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if view.channels.is_empty() && view.audiences.is_empty() && !view.audiences_offered {
            return None;
        }
        let describing = self
            .audience_form
            .as_ref()
            .is_some_and(|form| form.is_new());
        let chosen = |target: AngleTarget| !describing && view.target == Some(target);
        let offered = view.audiences_offered;
        let count = view.channels.len() + view.audiences.len();
        let this = cx.entity().downgrade();
        let pick = move |target: AngleTarget| {
            let this = this.clone();
            move |_: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| this.pick_target(target, cx));
            }
        };
        // One choice per channel or audience, so a long list wraps; the
        // arrow keys walk them all, channels and audiences alike.
        let mut chips: Vec<AnyElement> = Vec::with_capacity(count);
        for (ix, channel) in view.channels.iter().enumerate() {
            let target = AngleTarget::Channel(channel.id);
            let choice = kit::target_choice(
                ("ad-angles-channel", ix),
                SharedString::from(channel.details.name().to_owned()),
                chosen(target),
                running,
                pick(target),
                window,
                cx,
            );
            chips.push(
                kit::in_group(choice, ix, count)
                    .max_w_full()
                    .into_any_element(),
            );
        }
        let mut audience_chips: Vec<AnyElement> = Vec::with_capacity(view.audiences.len());
        for (ix, audience) in view.audiences.iter().enumerate() {
            let target = AngleTarget::Audience(audience.id);
            let choice = kit::target_choice(
                ("ad-angles-audience", ix),
                SharedString::from(audience.name().to_owned()),
                chosen(target),
                running,
                pick(target),
                window,
                cx,
            );
            audience_chips.push(
                kit::in_group(choice, view.channels.len() + ix, count)
                    .debug_selector(|| format!("ad-angles-audience-{ix}"))
                    .max_w_full()
                    .into_any_element(),
            );
        }
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let caption = |text: SharedString| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        // A project's own product lists only the audiences a package
        // carried, read only, and takes no new one (ADR-0064).
        let audiences =
            (offered || !view.audiences.is_empty()).then(|| {
                let buttons = h_flex().flex_wrap().gap_1().children(audience_chips).when(
                    offered,
                    |buttons| {
                        buttons.child(
                            kit::button(
                                "new-loose-audience",
                                tr(bardo, Text::LooseAudienceNew),
                                kit::Rank::Quiet,
                            )
                            .disabled(running || self.audience_form.is_some())
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.open_audience_form(None, window, cx)
                                },
                            )),
                        )
                    },
                );
                v_flex()
                    .gap_1()
                    .child(caption(tr(
                        bardo,
                        if offered {
                            Text::AdAnglesNoProject
                        } else {
                            Text::AdAnglesCarried
                        },
                    )))
                    .child(buttons)
            });
        // The channels are named by their project when the audiences show
        // under a caption of their own; alone, they need none.
        let channels = (!view.channels.is_empty()).then(|| {
            v_flex()
                .gap_1()
                .children(
                    view.project
                        .clone()
                        .filter(|_| audiences.is_some())
                        .map(|name| caption(SharedString::from(name))),
                )
                .child(h_flex().flex_wrap().gap_1().children(chips))
        });
        let shown = match view.target {
            Some(AngleTarget::Audience(id)) if self.audience_form.is_none() => {
                view.audiences.iter().find(|audience| audience.id == id)
            }
            _ => None,
        };
        let line = shown
            .cloned()
            .map(|audience| self.render_audience_line(&audience, running, view.read_only, cx));
        let form = self.render_audience_form(cx);
        let bardo = self.bardo.read(cx);
        let picker = v_flex()
            .gap_2()
            .children(channels)
            .children(audiences)
            .children(line);
        Some(
            v_flex()
                .gap_3()
                .child(kit::field(
                    tr(bardo, Text::AdAnglesFor),
                    Some(guide::info(
                        bardo,
                        "ad-angles-channel-info",
                        tr(bardo, Text::AdAnglesForHint),
                        guide::refs::PRODUCTS_ANGLES,
                    )),
                    picker.into_any_element(),
                    None,
                ))
                .children(form)
                .into_any_element(),
        )
    }

    /// The channel the angles are for, and the buttons that start a run.
    fn render_propose(
        &self,
        view: &AdAnglesView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let running = self.running();
        let held = running || self.ask.is_some();
        let picker = self.render_for(view, running, window, cx);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let missing = view
            .missing
            .map(|missing| kit::said(Tone::Warning, Text::AdAnglesMissing(missing), bardo, cx));
        let ready = view.missing.is_none();
        // An error about an angle on show is told on that angle's card.
        let on_card = self
            .error_on
            .is_some_and(|id| view.angles.iter().any(|row| row.angle.id == id));
        let suggest = kit::paid(
            "suggest-ad-angles",
            tr(bardo, Text::SuggestAdAngles),
            kit::lead_if(!(held || !ready), kit::Lead::NextStep),
            (ready && !running)
                .then(|| usual_price(bardo, &view.suggest_estimate))
                .flatten(),
        )
        .loading(running)
        .disabled(held || !ready)
        .on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| this.suggest(false, BudgetConsent::Ask, cx)),
        );
        let rank =
            (view.unranked > 0).then(|| {
                kit::paid(
                    "rank-ad-angles",
                    tr(bardo, Text::RankAdAngles),
                    kit::Rank::Secondary,
                    view.rank_estimate
                        .as_ref()
                        .filter(|_| !running)
                        .and_then(|estimate| usual_price(bardo, estimate)),
                )
                .disabled(held)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.suggest(true, BudgetConsent::Ask, cx)
                }))
            });
        let info = guide::info(
            bardo,
            "suggest-ad-angles-info",
            SharedString::from(bardo.text_with(
                Text::SuggestAdAnglesHint,
                &[
                    ("n", &AD_ANGLES_PER_RUN.to_string()),
                    ("version", &view.template.number.to_string()),
                ],
            )),
            guide::refs::PRODUCTS_ANGLES,
        );
        // The mark goes with the last button (#636).
        let buttons = h_flex().gap_2().flex_wrap().items_center();
        let buttons = match rank {
            Some(rank) => buttons.child(suggest).child(rank.mark(info)),
            None => buttons.child(suggest.mark(info)),
        };
        let ask = self.ask.as_ref().map(|(rank_only, estimate)| {
            let rank_only = *rank_only;
            budget_question(
                "ad-angles-budget",
                bardo,
                estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.suggest(rank_only, BudgetConsent::Confirmed, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.ask = None;
                    cx.notify();
                }),
            )
        });
        if view.read_only {
            return kit::card(cx)
                .p_4()
                .gap_3()
                .child(kit::section_heading(tr(bardo, Text::AdAnglesProposeTitle)))
                .children(picker)
                .child(kit::notice(
                    Tone::Info,
                    tr(bardo, Text::AdAnglesReadOnly),
                    cx,
                ))
                .children(
                    self.error
                        .filter(|_| !on_card)
                        .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
                )
                .into_any_element();
        }
        // While the audience form is open, what speaks of the audience on
        // show (its run, its cost) waits behind it (#696).
        if self.audience_form.is_some() {
            return kit::card(cx)
                .p_4()
                .gap_3()
                .child(kit::section_heading(tr(bardo, Text::AdAnglesProposeTitle)))
                .children(picker)
                .children(
                    self.error
                        .filter(|_| !on_card)
                        .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
                )
                .into_any_element();
        }
        kit::card(cx)
            .debug_selector(|| "ad-angles-propose".to_owned())
            .p_4()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::AdAnglesProposeTitle)))
            .children(picker)
            .children(missing)
            .child(buttons)
            .when(view.unranked > 0, |card| {
                card.child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(bardo.text_with(
                            Text::AdAnglesUnranked,
                            &[("n", &view.unranked.to_string())],
                        ))),
                )
            })
            .children(ask)
            .children(
                self.error
                    .filter(|_| !on_card)
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
            )
            .children(self.render_job(view, cx))
            .into_any_element()
    }

    /// The ad project the last approval started, one click away.
    fn render_started(&self, view: &AdAnglesView, cx: &mut Context<Self>) -> Option<AnyElement> {
        let project = self.started?;
        // Only while the angle that started it is on show.
        let row = view
            .angles
            .iter()
            .find(|row| row.project == Some(project))?;
        let open = OpenProject::of(row)?;
        let (said, button) = match open.opens {
            Opens::Here => (Text::AdAngleStarted, Text::AdAngleOpenProject),
            Opens::NoProject | Opens::Project(_) => {
                (Text::AdAngleLooseStarted, Text::AdAngleOpenVideo)
            }
        };
        let bardo = self.bardo.read(cx);
        Some(
            h_flex()
                .flex_wrap()
                .gap_3()
                .items_center()
                .child(kit::said(Tone::Success, said, bardo, cx).flex_1().min_w_0())
                .child(
                    kit::button(
                        "open-started-ad-project",
                        tr(bardo, button),
                        kit::Lead::Decision,
                    )
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(OpenProject {
                            video: open.video,
                            opens: open.opens,
                        })
                    })),
                )
                .into_any_element(),
        )
    }

    /// One part of an angle: its name, then what it says.
    fn part(&self, name: Text, value: AnyElement, cx: &App) -> gpui_kit::Div {
        let bardo = self.bardo.read(cx);
        h_flex()
            .gap_2()
            .items_start()
            .child(
                div()
                    .flex_none()
                    .w(kit::scaled(PART_NAME_WIDTH))
                    .pt(kit::scaled(2.))
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(bardo, name)),
            )
            .child(div().flex_1().min_w_0().text_body().child(value))
    }

    fn render_angle(
        &self,
        ix: usize,
        toured: bool,
        row: &AdAngleRow,
        view: &AdAnglesView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let angle = &row.angle;
        let idea = angle.idea();
        let approved = angle.status() == ThemeStatus::Approved;
        let editing = self
            .editing
            .as_ref()
            .filter(|editing| editing.id == angle.id);

        // Beside the title, or under it where they do not fit; in a card
        // narrower than all of them, on as many lines as they take.
        let tags = h_flex()
            .debug_selector(|| format!("ad-angle-tags-{ix}"))
            .gap_1()
            .min_w_0()
            .max_w_full()
            .flex_wrap()
            .when(approved, |tags| {
                // An audience's angle whose loose ad is gone says so.
                let (tone, said) = match row.video {
                    Some(AngleVideo::Deleted) => (Tone::Neutral, Text::AdAngleVideoDeleted),
                    _ => (Tone::Success, Text::AdAngleApproved),
                };
                tags.child(kit::chip(tone, tr(bardo, said), cx))
            })
            .when(row.sensitive, |tags| {
                tags.child(kit::chip(
                    Tone::Warning,
                    tr(bardo, Text::AdAngleSensitive),
                    cx,
                ))
            })
            .children(angle.ranking().map(|ranking| {
                kit::facts(
                    &[
                        crate::parts::Fact::labeled(
                            tr(bardo, Text::ThemePriority),
                            ranking.priority().value().to_string(),
                        )
                        .figure(),
                        crate::parts::Fact::labeled(
                            tr(bardo, Text::ThemeConfidence),
                            format!("{}%", ranking.confidence().percent()),
                        )
                        .figure(),
                    ],
                    cx,
                )
            }));

        let header = h_flex()
            .flex_wrap()
            .gap_x_3()
            .gap_y_1()
            .justify_between()
            .items_start()
            .child(
                h_flex()
                    .flex_grow(1.)
                    .flex_basis(kit::scaled(ANGLE_TITLE_MIN_WIDTH))
                    .gap_2()
                    .min_w_0()
                    .items_start()
                    .child(
                        div()
                            .text_body()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(format!("{}.", ix + 1))),
                    )
                    .child(
                        v_flex()
                            .gap(kit::scaled(2.))
                            .min_w_0()
                            .child(
                                div()
                                    .text_body()
                                    .font_semibold()
                                    .child(SharedString::from(idea.title().to_owned())),
                            )
                            .when(!idea.angle().is_empty(), |text| {
                                text.child(
                                    div()
                                        .text_body()
                                        .text_color(theme.muted_foreground)
                                        .child(SharedString::from(idea.angle().to_owned())),
                                )
                            }),
                    ),
            )
            .child(tags);

        if let Some(editing) = editing {
            let editor = self.render_editor(editing, view, cx);
            return kit::card(cx)
                .id(("ad-angle", ix))
                .p_3()
                .gap_3()
                .child(header)
                .child(editor)
                .into_any_element();
        }

        let framework = idea.framework();
        let format = v_flex()
            .gap(kit::scaled(2.))
            .child(tr(bardo, Text::AdFrameworkName(framework)))
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::AdFrameworkSteps(framework))),
            );
        let claims = v_flex().gap_1().children(row.claims.iter().map(|claim| {
            match &claim.text {
                Some(text) => h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(div().min_w_0().child(SharedString::from(text.clone())))
                    .when(claim.sensitive, |line| {
                        line.child(kit::chip(
                            Tone::Warning,
                            tr(bardo, Text::ClaimSensitive),
                            cx,
                        ))
                    })
                    .into_any_element(),
                // The sheet no longer confirms it. A sentence, so a line
                // that wraps and not a chip.
                None => kit::notice(Tone::Warning, tr(bardo, Text::AdAngleClaimGone), cx)
                    .debug_selector(|| format!("ad-angle-gone-{ix}"))
                    .into_any_element(),
            }
        }));
        let parts = v_flex()
            .gap_2()
            .child(self.part(Text::AdAngleFramework, format.into_any_element(), cx))
            .when(!idea.segment().is_empty(), |parts| {
                parts.child(self.part(
                    Text::AdAngleSegment,
                    SharedString::from(idea.segment().to_owned()).into_any_element(),
                    cx,
                ))
            })
            .child(self.part(
                Text::AdAngleHook,
                SharedString::from(idea.hook().to_owned()).into_any_element(),
                cx,
            ))
            .child(self.part(
                Text::AdAngleClaims,
                if row.claims.is_empty() {
                    div()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::AdAngleClaimsNone))
                        .into_any_element()
                } else {
                    claims.into_any_element()
                },
                cx,
            ));

        let reasons: Option<AnyElement> = match angle.ranking() {
            Some(ranking) => Some(
                h_flex()
                    .flex_wrap()
                    .gap_x_6()
                    .gap_y_2()
                    .child(reason(bardo, cx, Text::AdAngleHookScore, ranking.hook))
                    .child(reason(
                        bardo,
                        cx,
                        Text::AdAngleAudienceFit,
                        ranking.audience_fit,
                    ))
                    .child(reason(bardo, cx, Text::AdAngleClarity, ranking.clarity))
                    .child(div().self_end().child(kit::details(
                        ("ad-angle-ranking-details", ix),
                        tr(bardo, Text::Details),
                        vec![
                            sureness(bardo, Text::AdAngleHookScore, &ranking.hook),
                            sureness(bardo, Text::AdAngleAudienceFit, &ranking.audience_fit),
                            sureness(bardo, Text::AdAngleClarity, &ranking.clarity),
                            SharedString::from(format!(
                                "{} · {}",
                                bardo.text_with(Text::ThemeRankedBy, &[("model", &ranking.model)]),
                                bardo.exact_time(ranking.ranked_at)
                            )),
                        ],
                    )))
                    .into_any_element(),
            ),
            // An approved angle is ranked no more.
            None => (!approved).then(|| {
                kit::notice(Tone::Warning, tr(bardo, Text::AdAngleNotRanked), cx)
                    .debug_selector(|| format!("ad-angle-unranked-{ix}"))
                    .into_any_element()
            }),
        };
        let failed = self
            .error
            .filter(|_| self.error_on == Some(angle.id))
            .map(|error| kit::said(Tone::Danger, error, bardo, cx));

        let approving = self
            .approving
            .as_ref()
            .filter(|form| form.angle == angle.id);
        let actions: AnyElement = if approved {
            let archived = matches!(row.video, Some(AngleVideo::Moved { archived: true, .. }));
            let moved = match &row.video {
                Some(AngleVideo::Moved {
                    place, archived, ..
                }) => Some(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(bardo.text_with(
                            if *archived {
                                Text::AdAngleMovedToArchived
                            } else {
                                Text::AdAngleMovedTo
                            },
                            &[("place", place)],
                        ))),
                ),
                _ => None,
            };
            let label = match row.video {
                None => Text::AdAngleOpenProject,
                Some(_) => Text::AdAngleOpenVideo,
            };
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .children(OpenProject::of(row).map(|open| {
                    kit::button(
                        ("open-ad-project", ix),
                        tr(bardo, label),
                        kit::Rank::Secondary,
                    )
                    // An archived project opens from *Archived projects*.
                    .disabled(archived)
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(OpenProject {
                            video: open.video,
                            opens: open.opens,
                        })
                    }))
                }))
                .children(moved)
                .into_any_element()
        } else if view.read_only {
            // A carried audience's angle is history: nothing to change.
            div().into_any_element()
        } else if let Some(form) = approving {
            self.render_approve_form(form, cx)
        } else {
            let id = angle.id;
            let edited = row.clone();
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(
                    kit::button(
                        ("approve-ad-angle", ix),
                        tr(bardo, Text::ApproveAdAngle),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| this.approve(id, window, cx),
                    )),
                )
                .child(
                    kit::button(
                        ("edit-ad-angle", ix),
                        tr(bardo, Text::EditTheme),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.start_edit(&edited, window, cx)
                        },
                    )),
                )
                .child(
                    kit::button(
                        ("discard-ad-angle", ix),
                        tr(bardo, Text::DiscardTheme),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.discard(id, cx))),
                )
                .child(guide::info(
                    bardo,
                    ("approve-ad-angle-info", ix),
                    tr(bardo, Text::ApproveAdAngleHint),
                    guide::refs::PRODUCTS_ANGLE_REVIEW,
                ))
                .into_any_element()
        };

        // One angle's parts are tagged for the tour.
        let scroll = Some(&self.scroll);
        let said = v_flex()
            .gap_3()
            .child(header)
            .child(parts)
            .children(reasons)
            .into_any_element();
        let (said, actions) = if toured {
            (
                kit::anchor_in(
                    TourAnchor::Control(Control::ProductAngleReview),
                    said,
                    scroll,
                )
                .into_any_element(),
                kit::anchor_in(
                    TourAnchor::Control(Control::ProductAngleActions),
                    actions,
                    scroll,
                )
                .into_any_element(),
            )
        } else {
            (said, actions)
        };
        kit::card(cx)
            .id(("ad-angle", ix))
            .debug_selector(|| format!("ad-angle-{ix}"))
            .p_3()
            .gap_3()
            .child(said)
            .children(failed)
            .child(actions)
            .into_any_element()
    }

    fn render_editor(
        &self,
        editing: &AngleEdit,
        view: &AdAnglesView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let error = |fields: &[AdAngleFieldError]| -> Option<AnyElement> {
            let error = editing.errors.iter().find(|e| fields.contains(e))?;
            Some(
                div()
                    .text_caption()
                    .text_color(theme.danger)
                    .child(tr(bardo, Text::AdAngleFieldError(*error)))
                    .into_any_element(),
            )
        };
        let frameworks = kit::choice_select(
            "ad-angle-framework",
            AdFramework::ALL.map(|choice| tr(bardo, Text::AdFrameworkName(choice))),
            AdFramework::ALL
                .into_iter()
                .position(|choice| choice == editing.framework),
            false,
            cx.listener(|this, picked: &usize, _, cx| {
                if let (Some(editing), Some(choice)) =
                    (this.editing.as_mut(), AdFramework::ALL.get(*picked))
                {
                    editing.framework = *choice;
                    cx.notify();
                }
            }),
        );
        let framework = v_flex().gap_1().items_start().child(frameworks).child(
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::AdFrameworkSteps(editing.framework))),
        );
        // Only the claims on show count: one the sheet no longer confirms
        // has no box to untick, and saving drops it.
        let ticked = view
            .claims
            .iter()
            .filter(|claim| editing.claims.contains(&claim.id))
            .count();
        let full = ticked >= bardo_app::bardo_domain::AdAngleIdea::MAX_CLAIMS;
        let claims = v_flex()
            .gap_1()
            .children(view.claims.iter().enumerate().map(|(ix, claim)| {
                let id = claim.id;
                let checked = editing.claims.contains(&id);
                kit::checkbox(
                    ("ad-angle-claim", ix),
                    SharedString::from(claim.text().to_owned()),
                    checked,
                )
                .disabled(!checked && full)
                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                    if let Some(editing) = this.editing.as_mut() {
                        editing.claims.retain(|claim| *claim != id);
                        if *checked {
                            editing.claims.push(id);
                        }
                        cx.notify();
                    }
                }))
            }));
        v_flex()
            .gap_3()
            .child(kit::field(
                tr(bardo, Text::ThemeTitle),
                None,
                kit::input(&self.title).into_any_element(),
                error(&[
                    AdAngleFieldError::TitleRequired,
                    AdAngleFieldError::TitleTooLong,
                ]),
            ))
            .child(kit::field(
                tr(bardo, Text::ThemeAngle),
                None,
                kit::text_area(&self.angle).into_any_element(),
                error(&[AdAngleFieldError::AngleTooLong]),
            ))
            .child(kit::field(
                tr(bardo, Text::AdAngleFramework),
                None,
                framework.into_any_element(),
                None,
            ))
            .child(kit::field(
                tr(bardo, Text::AdAngleSegment),
                None,
                kit::input(&self.segment).into_any_element(),
                error(&[AdAngleFieldError::SegmentTooLong]),
            ))
            .child(kit::field(
                tr(bardo, Text::AdAngleHook),
                None,
                kit::input(&self.hook).into_any_element(),
                error(&[
                    AdAngleFieldError::HookRequired,
                    AdAngleFieldError::HookTooLong,
                ]),
            ))
            .child(kit::field(
                tr(bardo, Text::AdAngleClaims),
                None,
                claims.into_any_element(),
                None,
            ))
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::AdAngleEditHint)),
            )
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            "save-ad-angle",
                            tr(bardo, Text::SaveTheme),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_edit(cx))),
                    )
                    .child(
                        kit::button(
                            "cancel-ad-angle",
                            tr(bardo, Text::CancelThemeEdit),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.editing = None;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .into_any_element()
    }
}

impl Render for AnglesSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.render_header(cx);
        let column = v_flex().max_w(kit::scaled(720.)).gap_4().child(header);
        if self.product.is_none() {
            let bardo = self.bardo.read(cx);
            return column.child(
                div()
                    .text_body()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(bardo, Text::AdAnglesSaveFirst)),
            );
        }
        let Some(view) = self.view.clone() else {
            let bardo = self.bardo.read(cx);
            return column.child(kit::notice(
                Tone::Danger,
                tr(bardo, Text::AdAnglesNotLoaded),
                cx,
            ));
        };
        let scroll = Some(&self.scroll);
        let propose = self.render_propose(&view, window, cx);
        let started = self.render_started(&view, cx);
        // A new audience being described has no angles yet: nothing of
        // the audience picked before shows under the form (#696).
        let describing = self
            .audience_form
            .as_ref()
            .is_some_and(|form| form.is_new());
        // The tour shows the first angle still waiting for a review, so
        // its actions are the ones the step explains.
        let toured = view
            .angles
            .iter()
            .position(|row| row.angle.status() != ThemeStatus::Approved)
            .unwrap_or(0);
        let angles: Vec<AnyElement> = view
            .angles
            .iter()
            .filter(|_| !describing)
            .enumerate()
            .map(|(ix, row)| self.render_angle(ix, ix == toured, row, &view, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let muted = |text: SharedString| {
            div()
                .text_body()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let empty_text = match view.target {
            Some(AngleTarget::Audience(_)) => Text::AdAnglesEmptyAudience,
            _ => Text::AdAnglesEmpty,
        };
        let empty = (angles.is_empty() && view.missing.is_none() && !describing)
            .then(|| muted(tr(bardo, empty_text)));
        let discarded = (view.discarded > 0 && !describing).then(|| {
            muted(SharedString::from(bardo.text_with(
                Text::AdAnglesDiscarded,
                &[("n", &view.discarded.to_string())],
            )))
            .text_caption()
        });
        column
            .child(kit::anchor_in(
                TourAnchor::Control(Control::ProductAngles),
                propose,
                scroll,
            ))
            .children(started)
            .children(empty)
            .children(angles)
            .children(discarded)
    }
}
