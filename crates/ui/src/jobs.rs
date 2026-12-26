//! Jobs panel: what runs, waits, failed or finished, with cancel and retry,
//! plus buttons that start the built-in test job. The queue runs in
//! `bardo_app`; this view polls its revision and re-reads jobs when it moves,
//! so the UI thread never waits on a job.

use std::cell::Cell;
use std::rc::Rc;

use std::time::Duration;

use bardo_app::bardo_domain::{
    ClaudeRoute, Job, JobId, JobState, Progress as JobProgress, Provider,
};
use bardo_app::{
    Bardo, BudgetConsent, ClipsSent, Control, JobActionError, JobGroups, ProjectFilter, Side,
    SpendEstimate, TestJob, Text, TourAnchor, job_failure,
};
use gpui_kit::component::select::SelectEvent;
use gpui_kit::component::{ActiveTheme as _, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Entity, ScrollHandle, SharedString, Subscription, Task, Window, div,
};

use crate::appearance::look;
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, FilterChoice, FilterSelect, Tone};
use crate::shell::tr;
use crate::spend::budget_question;
use crate::tour::Anchored as _;

/// How often the panel checks the queue for changes. Reading the revision
/// is one atomic load, so this costs nothing while jobs are idle.
const POLL_EVERY: Duration = Duration::from_millis(100);

pub struct JobsPanel {
    bardo: Entity<Bardo>,
    /// The jobs the filter keeps.
    groups: JobGroups,
    /// Jobs running or waiting in the whole profile, whatever the filter.
    active: usize,
    filter: ProjectFilter,
    filter_select: FilterSelect,
    revision: u64,
    error: Option<Text>,
    /// The job whose retry waits for an answer about its cost, with the
    /// estimate asked about.
    asking: Option<(JobId, Box<SpendEstimate>)>,
    /// Whether that question is about running the job on the other Claude
    /// route (#549) rather than a plain retry.
    asking_other_route: bool,
    /// The clip job whose cancel waits for an answer, with what it has at
    /// the providers (#291).
    cancelling: Option<(JobId, ClipsSent)>,
    /// The question just opened: it scrolls itself into view once.
    cancel_shown: Rc<Cell<bool>>,
    /// The list's scroll, so a tour brings the job it lights into view.
    scroll: ScrollHandle,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl JobsPanel {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        let filter = bardo.read(cx).starting_filter();
        let choices = kit::filter_choices(bardo.read(cx));
        let filter_select = kit::filter_select(choices, filter, window, cx);
        // Labels follow the interface language.
        let subscriptions = vec![
            cx.observe(&bardo, |_, _, cx| cx.notify()),
            cx.subscribe(
                &filter_select,
                |this,
                 _,
                 event: &SelectEvent<
                    gpui_kit::component::searchable_list::SearchableVec<FilterChoice>,
                >,
                 cx| {
                    if let SelectEvent::Confirm(Some(filter)) = event {
                        this.filter = *filter;
                        this.regroup(cx);
                    }
                },
            ),
        ];
        let (groups, active, revision) = {
            let bardo = bardo.read(cx);
            (
                bardo.job_groups_for(filter),
                bardo.job_groups().active(),
                bardo.jobs_revision(),
            )
        };
        Self {
            bardo,
            groups,
            active,
            filter,
            filter_select,
            revision,
            error: None,
            asking: None,
            asking_other_route: false,
            cancelling: None,
            cancel_shown: Rc::default(),
            scroll: ScrollHandle::new(),
            _poll: poll,
            _subscriptions: subscriptions,
        }
    }

    /// Whether the panel lists any job: its tour is offered then.
    pub fn has_content(&self) -> bool {
        !self.groups.is_empty()
    }

    /// Jobs still running or waiting in the whole profile, for the badge
    /// on the panel's toggle.
    pub fn active(&self) -> usize {
        self.active
    }

    /// Projects were made or archived: the filter lists them as they are
    /// now, and keeps its project while it is still listed.
    pub fn projects_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices = kit::filter_choices(self.bardo.read(cx));
        if !choices.iter().any(|choice| choice.value == self.filter) {
            self.filter = self.bardo.read(cx).starting_filter();
            self.regroup(cx);
        }
        kit::refill_filter(&self.filter_select, choices, self.filter, window, cx);
    }

    /// Another project opened: the filter starts on it, and lists the
    /// projects as they are now.
    pub fn project_switched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter = self.bardo.read(cx).starting_filter();
        let choices = kit::filter_choices(self.bardo.read(cx));
        kit::refill_filter(&self.filter_select, choices, self.filter, window, cx);
        self.regroup(cx);
    }

    fn regroup(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.groups = bardo.job_groups_for(self.filter);
        self.active = bardo.job_groups().active();
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let revision = bardo.jobs_revision();
        if revision != self.revision {
            self.groups = bardo.job_groups_for(self.filter);
            self.active = bardo.job_groups().active();
            self.revision = revision;
            // A question on screen follows the queue: what another job
            // drew or sent since is no longer asked about, and a job that
            // would now go ahead (or ran) gets its button back.
            if let Some((id, _)) = self.asking {
                let question = if self.asking_other_route {
                    bardo.other_route_question(id)
                } else {
                    bardo.retry_question(id)
                };
                self.asking = question.map(|estimate| (id, Box::new(estimate)));
            }
            // The clips sent change while the question is up; once none is
            // out any more, there is nothing to ask about.
            if let Some((id, _)) = self.cancelling {
                self.cancelling = bardo.clips_sent(id).map(|sent| (id, sent));
            }
            cx.notify();
        }
    }

    fn start_test_job(&mut self, job: TestJob, cx: &mut Context<Self>) {
        let result = self.bardo.read(cx).start_test_job(job);
        self.error = result.err().map(|_| Text::JobNotStarted);
        self.refresh(cx);
        cx.notify();
    }

    /// Cancels the job. A clip job with clips at the providers says first
    /// what will still be billed (#291).
    fn ask_cancel(&mut self, id: JobId, cx: &mut Context<Self>) {
        match self.bardo.read(cx).clips_sent(id) {
            Some(sent) => {
                self.cancelling = Some((id, sent));
                self.cancel_shown.set(true);
                cx.notify();
            }
            None => self.cancel(id, cx),
        }
    }

    fn cancel(&mut self, id: JobId, cx: &mut Context<Self>) {
        self.cancelling = None;
        let result = self.bardo.read(cx).cancel_job(id);
        self.error = result.err().map(|error| error.message());
        self.refresh(cx);
        cx.notify();
    }

    /// Runs the job again. One whose images or clips still to pay for
    /// would reach a budget or pass the video's cap, or have no price,
    /// asks on its card first; `consent` is the answer.
    fn retry(&mut self, id: JobId, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.asking = None;
        self.asking_other_route = false;
        self.error = match self.bardo.read(cx).retry_job_with(id, consent) {
            Ok(()) => None,
            Err(JobActionError::OverBudget(estimate)) => {
                self.asking = Some((id, estimate));
                None
            }
            Err(error) => Some(error.message()),
        };
        self.refresh(cx);
        cx.notify();
    }

    /// Runs a job a Claude limit stopped on the other Claude route, for
    /// that job only (#549). On the key it is checked like any retry, so
    /// the row may ask first.
    fn retry_on_other_route(&mut self, id: JobId, consent: BudgetConsent, cx: &mut Context<Self>) {
        self.asking = None;
        self.asking_other_route = false;
        self.error = match self.bardo.read(cx).retry_job_on_other_route(id, consent) {
            Ok(()) => None,
            Err(JobActionError::OverBudget(estimate)) => {
                self.asking = Some((id, estimate));
                self.asking_other_route = true;
                None
            }
            Err(error) => Some(error.message()),
        };
        self.refresh(cx);
        cx.notify();
    }

    /// Lets Bardo use the ChatGPT plan while it works on its own, and runs
    /// the job it refused again (#572).
    fn allow_plan_on_its_own(&mut self, id: JobId, cx: &mut Context<Self>) {
        self.asking = None;
        self.asking_other_route = false;
        self.error = self
            .bardo
            .update(cx, |bardo, _| bardo.allow_plan_on_its_own_and_retry(id))
            .err()
            .map(|error| error.message());
        self.refresh(cx);
        cx.notify();
    }

    /// Queues a job the plan's limit stopped for after the limit resets.
    fn retry_after_reset(&mut self, id: JobId, cx: &mut Context<Self>) {
        self.asking = None;
        self.asking_other_route = false;
        self.error = self
            .bardo
            .read(cx)
            .retry_job_after_reset(id)
            .err()
            .map(|error| error.message());
        self.refresh(cx);
        cx.notify();
    }

    fn stop_asking(&mut self, cx: &mut Context<Self>) {
        self.asking = None;
        self.asking_other_route = false;
        cx.notify();
    }

    fn render_job(&self, job: &Job, tagged: &mut Tagged, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let id = job.id();
        let state = job.state();
        let percent = job.progress().percent();

        let header = h_flex()
            .gap_2()
            .justify_between()
            .child(
                h_flex()
                    .min_w_0()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .min_w_0()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, bardo.job_name(job))),
                    )
                    .when(job.run_ahead().is_some(), |row| {
                        row.child(kit::chip_with(
                            Tone::Neutral,
                            Lucide::ChevronsRight,
                            tr(bardo, Text::RunAheadTag),
                            cx,
                        ))
                    }),
            )
            .child({
                let (tone, icon) = match state {
                    JobState::Running => (Tone::Info, IconName::Loader),
                    JobState::Queued => (Tone::Neutral, IconName::Inbox),
                    JobState::Failed => (Tone::Danger, IconName::CircleX),
                    JobState::Done => (Tone::Success, IconName::CircleCheck),
                    JobState::Cancelled => (Tone::Neutral, IconName::Ban),
                };
                kit::chip_with(tone, icon, tr(bardo, Text::JobStateName(state)), cx)
            });

        // What the job is for, with the names it had then (#333).
        let origin = job.origin();
        let names: Vec<&str> = [
            origin.project_name.as_deref(),
            origin.channel_name.as_deref(),
            origin.video_title.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let origin = (!names.is_empty()).then(|| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .truncate()
                .child(SharedString::from(names.join(" · ")))
        });

        // Done jobs need no bar; others show it once there is progress.
        let show_progress = state == JobState::Running
            || (state != JobState::Done && job.progress() > JobProgress::ZERO);
        let progress = show_progress.then(|| {
            let bar = h_flex()
                .gap_2()
                .child(div().flex_1().child(kit::progress(
                    SharedString::from(format!("job-progress-{id}")),
                    f32::from(percent),
                    None,
                    cx,
                )))
                .child(
                    // A figure, in the column every row's percent ends at.
                    div()
                        .w(kit::scaled(36.))
                        .flex_none()
                        .text_right()
                        .text_caption()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(format!("{percent}%"))),
                );
            self.tag_first(
                &mut tagged.progress,
                TourAnchor::Control(Control::JobProgress),
                bar,
            )
        });

        let max_attempts = bardo.job_settings().retry.max_attempts;
        let status: Option<AnyElement> = match (state, job.failure()) {
            (JobState::Queued, Some(failure)) => Some(
                v_flex()
                    .gap(kit::scaled(2.))
                    .child(
                        kit::notice(
                            Tone::Warning,
                            bardo.text_with(
                                Text::JobRetryScheduled,
                                &[
                                    ("attempt", &job.attempts().to_string()),
                                    ("max", &max_attempts.to_string()),
                                ],
                            ),
                            cx,
                        )
                        .text_caption(),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(tr(bardo, job_failure(failure.kind, Some(job)))),
                    )
                    .into_any_element(),
            ),
            (JobState::Failed, Some(failure)) => Some(
                h_flex()
                    .gap_1()
                    .child(
                        kit::notice(
                            Tone::Danger,
                            tr(bardo, Text::JobFailureKindName(failure.kind)),
                            cx,
                        )
                        .text_caption(),
                    )
                    .child(kit::details(
                        SharedString::from(format!("job-details-{id}")),
                        tr(bardo, Text::Details),
                        vec![
                            SharedString::from(bardo.text_with(
                                Text::JobFailedAfter,
                                &[("attempts", &job.attempts().to_string())],
                            )),
                            SharedString::from(failure.detail_shown().to_string()),
                        ],
                    ))
                    .into_any_element(),
            ),
            // A job held back until its project's folder is found (#335).
            (JobState::Queued, None) if bardo.waits_for_folder(job) => Some(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::JobWaitsForFolder))
                    .into_any_element(),
            ),
            // A job held back while its project or video is archived (#336).
            (JobState::Queued, None) if bardo.waits_archived(job) => Some(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::JobWaitsArchived))
                    .into_any_element(),
            ),
            // A job that waits for its time (a scheduled post) says when.
            (JobState::Queued, None) => job.run_at().map(|at| {
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(bardo.text_with(
                        Text::JobWaitsUntil,
                        &[("when", &bardo.publish_time_text(at))],
                    )))
                    .into_any_element()
            }),
            _ => None,
        };

        // The question about a cancel takes its button's place, and its
        // place in the tour.
        let cancel_question = self
            .cancelling
            .filter(|(asked, _)| *asked == id && job.can_cancel())
            .map(|(_, sent)| {
                let question = kit::card(cx)
                    .relative()
                    .p_3()
                    .gap_2()
                    .border_color(theme.warning)
                    .child(
                        kit::notice(
                            Tone::Warning,
                            SharedString::from(bardo.clips_sent_text(sent)),
                            cx,
                        )
                        .text_body(),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                kit::button(
                                    SharedString::from(format!("job-cancel-confirm-{id}")),
                                    tr(bardo, Text::JobCancelConfirm),
                                    kit::Rank::Danger,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, _, cx| this.cancel(id, cx),
                                )),
                            )
                            .child(
                                kit::button(
                                    SharedString::from(format!("job-cancel-keep-{id}")),
                                    tr(bardo, Text::JobCancelKeep),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.cancelling = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(kit::reveal_once(
                        self.cancel_shown.clone(),
                        Some(&self.scroll),
                    ));
                self.tag_first(
                    &mut tagged.cancel,
                    TourAnchor::Control(Control::JobCancel),
                    question,
                )
            });
        let cancel = (job.can_cancel() && cancel_question.is_none()).then(|| {
            let button = kit::button(
                SharedString::from(format!("job-cancel-{id}")),
                tr(bardo, Text::CancelJob),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.ask_cancel(id, cx)));
            self.tag_first(
                &mut tagged.cancel,
                TourAnchor::Control(Control::JobCancel),
                button,
            )
        });
        let retry = (cancel.is_none() && job.can_retry()).then(|| {
            kit::button(
                SharedString::from(format!("job-retry-{id}")),
                tr(bardo, Text::RetryJob),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.retry(id, BudgetConsent::Ask, cx)
            }))
        });

        // The retry's question takes the button's place until answered,
        // and its place in the tour.
        let question = self
            .asking
            .as_ref()
            .filter(|(asked, _)| *asked == id && job.can_retry())
            .map(|(_, estimate)| {
                budget_question(
                    format!("job-budget-{id}"),
                    bardo,
                    estimate,
                    cx,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if this.asking_other_route {
                            this.retry_on_other_route(id, BudgetConsent::Confirmed, cx)
                        } else {
                            this.retry(id, BudgetConsent::Confirmed, cx)
                        }
                    }),
                    cx.listener(|this, _: &ClickEvent, _, cx| this.stop_asking(cx)),
                )
            });
        let (question, retry) = match (question, retry) {
            (Some(question), _) => (
                Some(self.tag_first(
                    &mut tagged.retry,
                    TourAnchor::Control(Control::JobRetry),
                    question,
                )),
                None,
            ),
            (None, retry) => (
                None,
                retry.map(|button| {
                    self.tag_first(
                        &mut tagged.retry,
                        TourAnchor::Control(Control::JobRetry),
                        button,
                    )
                }),
            ),
        };
        // A job a Claude limit stopped offers the other route for that job
        // only, and the wait for the plan's reset (#549), beside Retry.
        let offer = (question.is_none() && cancel.is_none())
            .then(|| bardo.claude_route_offer(job))
            .flatten();
        let offers: Vec<AnyElement> = offer
            .map(|offer| {
                let mut buttons = Vec::new();
                if offer.waits_for_reset {
                    let label = match offer.resets_at {
                        Some(at) => bardo.text_with(
                            Text::JobRetryAfterResetAt,
                            &[("time", &bardo.claude_limit_resets(at))],
                        ),
                        None => tr(bardo, Text::JobRetryAfterReset).to_string(),
                    };
                    buttons.push(
                        kit::button(
                            SharedString::from(format!("job-after-reset-{id}")),
                            SharedString::from(label),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.retry_after_reset(id, cx)
                        }))
                        .into_any_element(),
                    );
                }
                if let Some(other) = offer.other {
                    let google = offer.plan == Provider::GooglePlan;
                    let label = match (other, offer.price) {
                        (ClaudeRoute::ApiKey, Some(price)) => bardo.text_with(
                            if google {
                                Text::JobUseGeminiKeyPriced
                            } else {
                                Text::JobUseApiKeyPriced
                            },
                            &[("price", &bardo.money(price))],
                        ),
                        (ClaudeRoute::ApiKey, None) if google => {
                            tr(bardo, Text::JobUseGeminiKey).to_string()
                        }
                        (ClaudeRoute::ApiKey, None) => tr(bardo, Text::JobUseApiKey).to_string(),
                        (ClaudeRoute::Plan, _) if google => {
                            tr(bardo, Text::JobUseGooglePlan).to_string()
                        }
                        (ClaudeRoute::Plan, _) if offer.plan == Provider::ChatGptPlan => {
                            tr(bardo, Text::JobUseChatGptPlan).to_string()
                        }
                        (ClaudeRoute::Plan, _) => tr(bardo, Text::JobUsePlan).to_string(),
                    };
                    buttons.push(
                        kit::button(
                            SharedString::from(format!("job-other-route-{id}")),
                            SharedString::from(label),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.retry_on_other_route(id, BudgetConsent::Ask, cx)
                        }))
                        .into_any_element(),
                    );
                }
                // A job the ChatGPT plan refused while Bardo worked on its
                // own: *Allow it* lets the plan take such jobs and runs it
                // again (#572).
                if offer.allow_on_its_own {
                    buttons.push(
                        kit::button(
                            SharedString::from(format!("job-allow-plan-{id}")),
                            tr(bardo, Text::JobAllowPlanOnItsOwn),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.allow_plan_on_its_own(id, cx)
                        }))
                        .into_any_element(),
                    );
                }
                // OpenAI gives the plan's limit no reset time: the job
                // points at where ChatGPT shows the usage.
                if let Some(page) = offer.usage_page {
                    buttons.push(
                        kit::button(
                            SharedString::from(format!("job-chatgpt-usage-{id}")),
                            tr(bardo, Text::JobOpenChatGptUsage),
                            kit::Rank::Secondary,
                        )
                        .on_click(move |_: &ClickEvent, _, cx| cx.open_url(page))
                        .into_any_element(),
                    );
                }
                buttons
            })
            .unwrap_or_default();
        // Which route wrote a job that was asked onto the other one or
        // switched: the first route needs no line.
        let ran_on = bardo.job_ran_on(id).into_iter().map(|(route, plan)| {
            div()
                .text_caption()
                .text_color(theme.muted_foreground)
                .child(tr(
                    bardo,
                    match route {
                        ClaudeRoute::ApiKey if plan == Provider::GooglePlan => {
                            Text::JobRanOnGeminiKey
                        }
                        ClaudeRoute::ApiKey => Text::JobRanOnApiKey,
                        ClaudeRoute::Plan if plan == Provider::GooglePlan => {
                            Text::JobRanOnGooglePlan
                        }
                        ClaudeRoute::Plan if plan == Provider::ChatGptPlan => {
                            Text::JobRanOnChatGptPlan
                        }
                        ClaudeRoute::Plan => Text::JobRanOnPlan,
                    },
                ))
        });
        let action = cancel.or(retry);

        // A row of the group's table, the panel's whole width: a hairline
        // separates it from the row above, and no box sits in the panel.
        let t = &look(cx).tokens;
        v_flex()
            .py_3()
            .gap_2()
            .border_t(t.border_width)
            .border_color(t.border)
            .child(header)
            .children(origin)
            .children(progress)
            .children(status)
            .children(ran_on)
            .children(cancel_question)
            .children(question)
            .children((action.is_some() || !offers.is_empty()).then(|| {
                h_flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .children(offers)
                    .children(action)
            }))
            .into_any_element()
    }

    /// Tags `element` as `anchor` for the tour when no job before it was.
    fn tag_first(
        &self,
        done: &mut bool,
        anchor: TourAnchor,
        element: impl IntoElement,
    ) -> AnyElement {
        if std::mem::replace(done, true) {
            element.into_any_element()
        } else {
            kit::anchor_in(anchor, element, Some(&self.scroll)).into_any_element()
        }
    }

    fn render_group(
        &self,
        title: Text,
        jobs: &[Job],
        tagged: &mut Tagged,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if jobs.is_empty() {
            return None;
        }
        let heading = div()
            .text_caption()
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
            .child(SharedString::from(format!(
                "{} · {}",
                tr(self.bardo.read(cx), title),
                jobs.len()
            )));
        let cards: Vec<AnyElement> = jobs
            .iter()
            .map(|job| self.render_job(job, tagged, cx))
            .collect();
        Some(
            v_flex()
                .child(div().pb_2().child(heading))
                .children(cards)
                .into_any_element(),
        )
    }
}

impl Render for JobsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = std::mem::take(&mut self.groups);
        let mut tagged = Tagged::default();
        let sections: Vec<AnyElement> = [
            (Text::JobsRunning, &groups.running),
            (Text::JobsQueued, &groups.queued),
            (Text::JobsFailed, &groups.failed),
            (Text::JobsFinished, &groups.finished),
        ]
        .into_iter()
        .filter_map(|(title, jobs)| self.render_group(title, jobs, &mut tagged, cx))
        .collect();
        let empty = groups.is_empty();
        let has_jobs = !empty;
        self.groups = groups;

        let bardo = self.bardo.read(cx);
        let theme = cx.theme();

        let test_jobs = kit::well(cx)
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(tr(bardo, Text::TestJobsTitle)),
            )
            // The info mark went (#403): a test job spends nothing.
            .child(
                v_flex()
                    .items_start()
                    .child(kit::field_note(tr(bardo, Text::TestJobsHint), cx))
                    .child(
                        kit::link("test-jobs-guide", tr(bardo, Text::GuideMoreInGuide)).on_click(
                            |_, window, cx| guide::open_section(guide::refs::JOBS_TEST, window, cx),
                        ),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        kit::button(
                            "start-test-job",
                            tr(bardo, Text::StartTestJob),
                            kit::Rank::Secondary,
                        )
                        .max_w_full()
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.start_test_job(TestJob::succeeding(), cx)
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "start-failing-test-job",
                            tr(bardo, Text::StartFailingTestJob),
                            kit::Rank::Secondary,
                        )
                        .max_w_full()
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.start_test_job(TestJob::failing(), cx)
                            },
                        )),
                    ),
            );

        let error = self
            .error
            .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx));
        // The Claude plan near its limit or refusing runs (#549): said
        // where the jobs that write on it are, while it holds.
        let plan_limit = {
            use bardo_app::bardo_domain::PlanLimitStatus as Status;
            let lines = bardo.claude_plan_limit_lines();
            let tone = if lines.iter().any(|line| line.status == Status::Refused) {
                Some(Tone::Danger)
            } else if lines.iter().any(|line| line.status == Status::Warning) {
                Some(Tone::Warning)
            } else {
                None
            };
            tone.map(|tone| {
                let said: Vec<String> = lines.into_iter().map(|line| line.text).collect();
                kit::notice(tone, said.join(" "), cx)
            })
        };
        let empty = empty.then(|| {
            div()
                .text_body()
                .text_color(theme.muted_foreground)
                .child(tr(bardo, Text::JobsEmpty))
        });

        // The panel sits at the window's right edge: its card goes left.
        v_flex()
            .relative()
            .w(kit::scaled(crate::layout::JOBS_WIDTH))
            .h_full()
            .bg(look(cx).tokens.surface)
            .border_l_1()
            .border_color(theme.border)
            // Where the title and the tour do not fit on one line, the
            // tour goes under the title, inside the panel's padding (#636).
            .child(
                h_flex()
                    .p_3()
                    .gap_2()
                    .flex_wrap()
                    .justify_between()
                    .child(
                        div()
                            .min_w_0()
                            .text_heading()
                            .font_semibold()
                            .child(tr(bardo, Text::JobsTitle)),
                    )
                    .children(guide::panel_tour(bardo, has_jobs, cx)),
            )
            .child(
                v_flex()
                    .id("jobs-panel")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px_3()
                    .pb_3()
                    .gap_4()
                    .child(kit::anchor_in(
                        TourAnchor::Control(Control::JobsFilter),
                        kit::field(
                            tr(bardo, Text::FilterProjectLabel),
                            None,
                            kit::select(&self.filter_select).into_any_element(),
                            None,
                        ),
                        Some(&self.scroll),
                    ))
                    .child(test_jobs)
                    .children(error)
                    .children(plan_limit)
                    .children(empty)
                    .children(sections),
            )
            .tour_anchor(TourAnchor::Control(Control::JobsPanel), Side::Left, None)
    }
}

/// Which controls a tour lights are tagged already: each on the first job
/// that has one.
#[derive(Default)]
struct Tagged {
    progress: bool,
    cancel: bool,
    retry: bool,
}
